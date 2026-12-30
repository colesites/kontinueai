// The live connection: sound goes up, words come down while you talk.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use super::words::Transcript;

/// How long to wait for the last words after stopping,
const LAST_WORDS: Duration = Duration::from_secs(6);
/// and once every sentence is closed and nothing more comes.
const QUIET: Duration = Duration::from_secs(1);

/// What opens one transcription; it runs out within a minute.
pub struct Pass { pub url: String, pub protocols: Vec<String>, pub start: Value }

impl Pass {
    pub fn read(answer: &Value) -> Option<Self> {
        let protocols = answer["protocols"].as_array()?.iter().filter_map(|one| Some(one.as_str()?.to_string())).collect();
        Some(Self { url: answer["url"].as_str()?.into(), protocols, start: answer["start"].clone() })
    }
}

pub enum Up { Sound(Vec<i16>), /** You stopped talking. */ Done }

/// Runs until everything was said. None when the connection failed: then the
/// recording has to do.
pub async fn run(pass: Pass, mut sound: UnboundedReceiver<Up>, mut words: impl FnMut(String)) -> Option<String> {
    let mut request = pass.url.as_str().into_client_request().ok()?;
    request.headers_mut().insert("Sec-WebSocket-Protocol", pass.protocols.join(", ").parse().ok()?);
    let (socket, _) = tokio_tungstenite::connect_async(request).await.map_err(|error| tracing::warn!(%error, "no live dictation")).ok()?;
    let (mut up, mut down) = socket.split();
    up.send(Message::text(pass.start.to_string())).await.ok()?;
    let mut said = Transcript::default();
    // Nothing more is heard after you stopped; not a failure when words came.
    let so_far = |said: &Transcript| Some(said.text()).filter(|text| !text.is_empty());
    let mut stopped: Option<tokio::time::Instant> = None;
    let mut quiet: Option<tokio::time::Instant> = None;
    loop {
        let until = [stopped, quiet].into_iter().flatten().min();
        let wait = async { match until { Some(at) => tokio::time::sleep_until(at).await, None => std::future::pending().await } };
        tokio::select! {
            () = wait => return if quiet.is_some() { Some(said.text()) } else { so_far(&said) },
            next = sound.recv(), if stopped.is_none() => match next {
                Some(Up::Sound(block)) => {
                    let bytes: Vec<u8> = block.iter().flat_map(|one| one.to_le_bytes()).collect();
                    if up.send(Message::binary(bytes)).await.is_err() { return None }
                }
                Some(Up::Done) => {
                    if up.send(Message::text(json!({ "type": "transcription-stream.audio-done" }).to_string())).await.is_err() { return so_far(&said) }
                    stopped = Some(tokio::time::Instant::now() + LAST_WORDS);
                    quiet = said.settled().then(|| tokio::time::Instant::now() + QUIET);
                }
                // Cancelled.
                None => return None,
            },
            part = down.next() => {
                let part = match part {
                    Some(Ok(Message::Text(text))) => serde_json::from_str::<Value>(&text).unwrap_or_default(),
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return so_far(&said).filter(|_| stopped.is_some()),
                    Some(Ok(_)) => continue,
                };
                match part["type"].as_str() {
                    Some("error") => { tracing::warn!(%part, "live dictation failed"); return so_far(&said).filter(|_| stopped.is_some()) }
                    Some("finish") => return Some(said.text()),
                    _ => {}
                }
                if said.add(&part) { words(said.text()); }
                quiet = (stopped.is_some() && said.settled()).then(|| tokio::time::Instant::now() + QUIET);
            }
        }
    }
}

pub fn pipe() -> (UnboundedSender<Up>, UnboundedReceiver<Up>) { unbounded_channel() }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    async fn served(answers: Vec<Value>, close: bool) -> (Pass, tokio::task::JoinHandle<Vec<Message>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        let serve = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let accept = |request: &tokio_tungstenite::tungstenite::handshake::server::Request, mut response: tokio_tungstenite::tungstenite::handshake::server::Response| {
                assert_eq!(request.headers()["Sec-WebSocket-Protocol"], "v1, auth.x");
                response.headers_mut().insert("Sec-WebSocket-Protocol", "v1".parse().unwrap());
                Ok(response)
            };
            let mut socket = tokio_tungstenite::accept_hdr_async(stream, accept).await.unwrap();
            let mut heard = Vec::new();
            for answer in answers {
                // One answer for each thing that comes, after the start.
                if heard.is_empty() { heard.push(socket.next().await.unwrap().unwrap()); }
                heard.push(socket.next().await.unwrap().unwrap());
                socket.send(Message::text(answer.to_string())).await.unwrap();
            }
            if close { let _ = socket.close(None).await; }
            while let Some(Ok(more)) = socket.next().await { heard.push(more); }
            heard
        });
        (Pass { url, protocols: vec!["v1".into(), "auth.x".into()], start: json!({ "type": "start" }) }, serve)
    }

    #[tokio::test]
    async fn words_come_while_you_talk_and_the_last_ones_after() {
        let answers = vec![json!({ "type": "transcript-partial", "id": "a", "text": "run the" }), json!({ "type": "transcript-final", "id": "a", "text": "Run the tests." }), json!({ "type": "finish" })];
        let (pass, server) = served(answers, false).await;
        let (send, sound) = pipe();
        send.send(Up::Sound(vec![1, -1])).unwrap();
        send.send(Up::Sound(vec![2])).unwrap();
        send.send(Up::Done).unwrap();
        let shown = Arc::new(Mutex::new(Vec::new()));
        let keep = shown.clone();
        assert_eq!(run(pass, sound, move |text| keep.lock().unwrap().push(text)).await.as_deref(), Some("Run the tests."));
        assert_eq!(*shown.lock().unwrap(), ["run the", "Run the tests."]);
        let heard = server.await.unwrap();
        assert_eq!((heard[0].clone(), heard[1].clone()), (Message::text(r#"{"type":"start"}"#), Message::binary(vec![1u8, 0, 255, 255])));
        assert!(heard[3].to_text().unwrap().contains("audio-done"));
    }

    #[tokio::test]
    async fn a_lost_connection_says_so() {
        let (pass, _server) = served(vec![json!({ "type": "transcript-partial", "id": "a", "text": "run" })], true).await;
        let (send, sound) = pipe();
        send.send(Up::Sound(vec![1])).unwrap();
        assert_eq!(run(pass, sound, |_| {}).await, None);
        drop(send);
    }
}
