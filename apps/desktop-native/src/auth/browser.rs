// The way back from the browser: a listener on this computer that takes one
// answer, and only the one this app asked for. A kontinueai:// link can bring
// the same answer, for browsers that may not open the listener.

use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result};
use rand::RngCore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use url::Url;

const PATIENCE: Duration = Duration::from_secs(10 * 60);
const MAX_REQUEST: usize = 16 * 1024;

static LINKS: LazyLock<broadcast::Sender<String>> = LazyLock::new(|| broadcast::channel(4).0);

/// The browser opened this link. It counts only while a sign-in waits for it.
pub fn came_back(link: &str) { let _ = LINKS.send(link.trim().into()); }

pub struct BrowserSignIn {
    listener: TcpListener,
    links: broadcast::Receiver<String>,
    state: String,
    pub url: String,
}

/// The ticket, if this request is the answer to our question.
fn ticket(target: &str, state: &str) -> Option<String> { answer(&Url::parse("http://127.0.0.1").ok()?.join(target).ok()?, state) }

fn from_link(link: &str, state: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    (url.host_str() == Some("auth") && url.path() == "/callback").then(|| answer(&url, state)).flatten()
}

fn answer(url: &Url, state: &str) -> Option<String> {
    let field = |name: &str| url.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned());
    (field("state")? == state).then(|| field("ticket")).flatten().filter(|ticket| !ticket.is_empty())
}

async fn target(stream: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    let mut chunk = [0; 2048];
    while request.len() < MAX_REQUEST && !request.windows(4).any(|end| end == b"\r\n\r\n") {
        match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut chunk)).await {
            Ok(Ok(read)) if read > 0 => request.extend_from_slice(&chunk[..read]),
            _ => break,
        }
    }
    let line = String::from_utf8_lossy(&request).lines().next()?.to_string();
    let mut words = line.split_whitespace();
    (words.next()? == "GET").then(|| words.next().map(str::to_string)).flatten().filter(|target| target.starts_with('/'))
}

async fn reply(stream: &mut TcpStream, status: &str, title: &str, text: &str) {
    let page = format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title><style>body{{background:#000;color:#f2f2f2;font:15px system-ui;display:grid;place-content:center;height:100vh;margin:0;text-align:center}}p{{color:#9c9c9c}}</style><h1>{title}</h1><p>{text}</p><script>history.replaceState(null,'','/')</script>"
    );
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", page.len());
    let _ = stream.write_all(format!("{head}{page}").as_bytes()).await;
    let _ = stream.shutdown().await;
}

impl BrowserSignIn {
    pub async fn start(web_url: &str, new_account: bool) -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.context("The app couldn't listen for your browser.")?;
        let mut bytes = [0; 32];
        rand::rng().fill_bytes(&mut bytes);
        let state: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut url = Url::parse(web_url)?.join("/desktop-auth")?;
        url.query_pairs_mut()
            .append_pair("state", &state)
            .append_pair("mode", if new_account { "sign-up" } else { "sign-in" })
            .append_pair("callback_port", &listener.local_addr()?.port().to_string());
        Ok(Self { listener, links: LINKS.subscribe(), state, url: url.into() })
    }

    /// Waits for the browser. Anything else that knocks is turned away.
    pub async fn ticket(mut self) -> Result<String> {
        let wait = async {
            loop {
                let mut stream = tokio::select! {
                    call = self.listener.accept() => call?.0,
                    Ok(link) = self.links.recv() => match from_link(&link, &self.state) { Some(ticket) => return Ok(ticket), None => continue },
                };
                let found = target(&mut stream).await.and_then(|target| ticket(&target, &self.state));
                if let Some(ticket) = found {
                    reply(&mut stream, "200 OK", "You're signed in", "Go back to Kontinue. You can close this tab.").await;
                    return Ok(ticket);
                }
                reply(&mut stream, "404 Not Found", "Nothing here", "Start signing in from the Kontinue app.").await;
            }
        };
        tokio::time::timeout(PATIENCE, wait).await.context("Signing in took too long. Try again.")?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_answer_to_this_sign_in_is_taken() {
        let sign_in = BrowserSignIn::start("https://chat.example.com", false).await.unwrap();
        let url = Url::parse(&sign_in.url).unwrap();
        let field = |name: &str| url.query_pairs().find(|(key, _)| key == name).unwrap().1.into_owned();
        let (port, state) = (field("callback_port"), field("state"));
        assert_eq!((url.path(), state.len(), field("mode")), ("/desktop-auth", 64, "sign-in".into()));
        let waiting = tokio::spawn(sign_in.ticket());
        let status = |query: String| async move { reqwest::get(format!("http://127.0.0.1:{}/?{query}", query_port(&query))).await.unwrap().status().as_u16() };
        assert_eq!(status(format!("ticket=evil&state={}&port={port}", "0".repeat(64))).await, 404);
        assert_eq!(status(format!("state={state}&port={port}")).await, 404);
        assert_eq!(status(format!("ticket=good&state={state}&port={port}")).await, 200);
        assert_eq!(waiting.await.unwrap().unwrap(), "good");
    }

    #[tokio::test]
    async fn a_link_brings_the_same_answer() {
        let sign_in = BrowserSignIn::start("https://chat.example.com", false).await.unwrap();
        let state = sign_in.state.clone();
        let waiting = tokio::spawn(sign_in.ticket());
        for wrong in ["kontinueai://auth/callback?ticket=evil&state=0".into(), format!("kontinueai://other/callback?ticket=evil&state={state}"), format!("kontinueai://auth/callback?state={state}"), "nonsense".into()] { came_back(&wrong); tokio::task::yield_now().await; }
        came_back(&format!("kontinueai://auth/callback?ticket=good&state={state}"));
        assert_eq!(waiting.await.unwrap().unwrap(), "good");
    }

    fn query_port(query: &str) -> &str {
        query.rsplit_once("port=").unwrap().1
    }
}
