// Diagrams and small pages an agent wrote into a reply. A page nobody sees draws
// each one once and the reply shows the picture; "Open" shows the living thing
// in a page beside the thread. They come from a small server on this computer:
// under an address nobody can guess, cut off from everything else there.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use kontinue_ui::Pictures;
use slint::{ComponentHandle, Image, SharedPixelBuffer};

use super::web;
use super::{MainWindow, Theme};
use crate::web::{Kind, Picture, Said, View};

/// How wide they are drawn: as wide as a reply gets.
const WIDE: f64 = 720.0;
const TALLEST: f64 = 1_800.0;
/// How many are kept, as pictures and as pages.
const KEPT: usize = 60;

#[derive(Clone)]
enum State { Drawing, Ready(Image), Code }

#[derive(Default)]
struct Shelf { known: HashMap<u64, State>, waiting: VecDeque<(u64, String, bool)>, busy: bool }

thread_local!(static SHELF: RefCell<Shelf> = RefCell::default());

fn key(kind: &str, source: &str, dark: bool) -> u64 {
    let mut all = std::hash::DefaultHasher::new();
    (kind, source, dark).hash(&mut all);
    all.finish()
}

// ── The page of one ─────────────────────────────────────────────────────────

fn page(kind: &str, source: &str, dark: bool) -> String {
    let (ground, ink, quiet, edge, box_, accent) = if dark { ("#121213", "#f2f2f2", "#9c9c9c", "#3a3a3a", "#1f1f20", "#62aeff") } else { ("#f7f7f8", "#18181b", "#71717a", "#d4d4d8", "#ffffff", "#0b6bd3") };
    let head = format!(
        "<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><style>:root{{color-scheme:{};--bg:{ground};--fg:{ink};--muted:{quiet};--border:{edge};--accent:{accent}}}\
         html,body{{margin:0;background:var(--bg);color:var(--fg);font:13px/1.5 system-ui,-apple-system,'Segoe UI',sans-serif}}body{{padding:16px;box-sizing:border-box}}</style>",
        if dark { "dark" } else { "light" }
    );
    if kind.eq_ignore_ascii_case("mermaid") {
        let words = source.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        // Its own themes are tinted; this one is ours.
        let look = serde_json::json!({
            "startOnLoad": false, "securityLevel": "strict", "theme": "base", "fontFamily": "system-ui, -apple-system, 'Segoe UI', sans-serif",
            "themeVariables": {
                "darkMode": dark, "background": ground, "fontSize": "14px",
                "primaryColor": box_, "primaryTextColor": ink, "primaryBorderColor": edge,
                "secondaryColor": ground, "secondaryTextColor": ink, "secondaryBorderColor": edge,
                "tertiaryColor": ground, "tertiaryTextColor": ink, "tertiaryBorderColor": edge,
                "lineColor": quiet, "textColor": ink, "edgeLabelBackground": ground, "clusterBkg": "transparent", "clusterBorder": edge,
                "noteBkgColor": box_, "noteTextColor": ink, "noteBorderColor": edge,
                "git0": accent, "pie1": accent, "pie2": "#34c08a", "pie3": "#e9b949", "pie4": "#ef7d5a", "pie5": "#4bb8c4", "pie6": "#9aa3ad", "pieStrokeColor": ground, "pieOuterStrokeColor": edge, "pieTitleTextColor": ink, "pieLegendTextColor": ink
            }
        });
        return format!(
            "<!doctype html><html><head><title>Diagram</title>{head}<style>pre{{margin:0;font:inherit;display:flex;justify-content:center}}svg{{max-width:100%;height:auto}}</style></head>\
             <body><pre class=\"mermaid\">{words}</pre><script src=\"mermaid.js\"></script>\
             <script>mermaid.initialize({look});mermaid.run().then(()=>{{window.__drawn=1}},()=>{{window.__drawn=2}})</script></body></html>"
        );
    }
    let done = "<script>addEventListener('load',()=>setTimeout(()=>{window.__drawn=1},700))</script>";
    let lower = source.to_ascii_lowercase();
    if lower.contains("<html") {
        let at = lower.find("<head").and_then(|start| lower[start..].find('>').map(|end| start + end + 1));
        return match at { Some(at) => format!("{}{head}{done}{}", &source[..at], &source[at..]), None => format!("{head}{done}{source}") };
    }
    format!("<!doctype html><html><head>{head}{done}</head><body>{source}</body></html>")
}

// ── The server ──────────────────────────────────────────────────────────────

struct Shop { port: u16, secret: String, pages: Mutex<VecDeque<(u64, String)>> }

static SHOP: LazyLock<Option<Shop>> = LazyLock::new(|| {
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    std::thread::spawn(move || for stream in listener.incoming().flatten() { std::thread::spawn(move || drop(answer(stream))); });
    Some(Shop { port, secret: format!("{:032x}", rand::random::<u128>()), pages: Mutex::default() })
});

/// What is at an address: its type and its bytes.
fn find(shop: &Shop, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let name = path.strip_prefix('/')?.strip_prefix(shop.secret.as_str())?.strip_prefix('/')?;
    if name == "mermaid.js" {
        let mut script = Vec::new();
        flate2::read::GzDecoder::new(&include_bytes!("../../assets/drawing/mermaid.min.js.gz")[..]).read_to_end(&mut script).ok()?;
        return Some(("text/javascript; charset=utf-8", script));
    }
    let id = u64::from_str_radix(name, 16).ok()?;
    let pages = shop.pages.lock().unwrap_or_else(|gone| gone.into_inner());
    pages.iter().find(|one| one.0 == id).map(|one| ("text/html; charset=utf-8", one.1.clone().into_bytes()))
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(8_192)).read_line(&mut line)?;
    let path = line.strip_prefix("GET ").and_then(|rest| rest.split_whitespace().next()).unwrap_or_default();
    let found = SHOP.as_ref().and_then(|shop| find(shop, path));
    let (status, kind, body) = found.map_or(("404 Not Found", "text/plain", b"This drawing is gone. Open it again from its reply.".to_vec()), |(kind, body)| ("200 OK", kind, body));
    // Scripts may run, but as nobody: no storage, no other page of this computer, and
    // nowhere to send what the reply says. Libraries come from where agents are told.
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nContent-Security-Policy: sandbox allow-scripts allow-forms allow-modals allow-popups; default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' http://localhost:* https://cdn.jsdelivr.net; style-src 'unsafe-inline' https://cdn.jsdelivr.net; font-src data: https://cdn.jsdelivr.net; img-src data: blob:; media-src data: blob:; form-action 'none'\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n", body.len())?;
    stream.write_all(&body)
}

/// Puts one on the shelf and says where it is.
fn offer(id: u64, page: String) -> Option<String> {
    let shop = SHOP.as_ref()?;
    let mut pages = shop.pages.lock().unwrap_or_else(|gone| gone.into_inner());
    pages.retain(|one| one.0 != id);
    if pages.len() >= KEPT { pages.pop_front(); }
    pages.push_back((id, page));
    Some(format!("http://localhost:{}/{}/{id:x}", shop.port, shop.secret))
}

// ── Drawing ─────────────────────────────────────────────────────────────────

async fn draw(window: &MainWindow, url: String, dark: bool) -> Option<Picture> {
    let per = web::per_point(window);
    let place = |tall: f64| [-20_000.0, 0.0, WIDE / per, tall / per];
    let loaded = Rc::new(std::cell::Cell::new(false));
    let hear = { let loaded = loaded.clone(); move |said| if matches!(said, Said::Loaded(_)) { loaded.set(true) } };
    let view = View::open(window, Kind::Shut(url), place(360.0), hear).ok()?;
    view.dark(dark);
    for _ in 0..150 { if loaded.get() { break } web::rest(100).await; }
    for turn in 0.. {
        match web::ask(&view, "window.__drawn || 0").await.as_i64() { Some(1) => break, Some(2) => return None, _ if turn > 80 => return None, _ => web::rest(100).await }
    }
    let tall = web::ask(&view, "Math.ceil(Math.max(document.body.getBoundingClientRect().height, document.body.scrollHeight > innerHeight ? document.body.scrollHeight : 0))").await.as_f64()?.clamp(40.0, TALLEST);
    view.place(window, place(tall));
    web::rest(220).await;
    web::photo(&view).await
}

/// One after the other: each is a page of its own while it is drawn.
fn go_on(window: &MainWindow) {
    let next = SHELF.with_borrow_mut(|shelf| { if shelf.busy { return None } let next = shelf.waiting.pop_back(); shelf.busy = next.is_some(); next });
    let Some((id, page, dark)) = next else { return };
    let weak = window.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(window) = weak.upgrade() else { return };
        let picture = match offer(id, page) { Some(url) => draw(&window, url, dark).await, None => None };
        let state = picture.map_or(State::Code, |picture| State::Ready(Image::from_rgba8(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))));
        SHELF.with_borrow_mut(|shelf| { shelf.known.insert(id, state); shelf.busy = false; });
        let pictures = window.global::<Pictures>();
        pictures.set_known(pictures.get_known() + 1);
        go_on(&window);
    });
}

fn look(weak: &slint::Weak<MainWindow>, kind: &str, source: &str, dark: bool) -> State {
    // Without a web view there is nothing to draw with; "Open" still works.
    if !crate::web::here() { return State::Code }
    let id = key(kind, source, dark);
    if let Some(state) = SHELF.with_borrow(|shelf| shelf.known.get(&id).cloned()) { return state }
    SHELF.with_borrow_mut(|shelf| {
        if shelf.known.len() >= KEPT { shelf.known.retain(|_, state| matches!(state, State::Drawing)); }
        shelf.known.insert(id, State::Drawing);
        shelf.waiting.push_back((id, page(kind, source, dark), dark));
    });
    // The window is being drawn right now.
    let weak = weak.clone();
    slint::Timer::single_shot(Duration::ZERO, move || if let Some(window) = weak.upgrade() { go_on(&window) });
    State::Drawing
}

pub fn wire(window: &MainWindow) {
    let pictures = window.global::<Pictures>();
    let weak = window.as_weak();
    pictures.on_drawing(move |kind, source, dark, _| match look(&weak, &kind, &source, dark) { State::Drawing => 0, State::Ready(_) => 1, State::Code => 2 });
    let weak = window.as_weak();
    pictures.on_drawn(move |kind, source, dark, _| if let State::Ready(picture) = look(&weak, &kind, &source, dark) { picture } else { Image::default() });
    let weak = window.as_weak();
    pictures.on_open_drawing(move |kind, source| {
        let Some(window) = weak.upgrade() else { return };
        let dark = window.global::<Theme>().get_dark();
        if let Some(url) = offer(key(&kind, &source, dark), page(&kind, &source, dark)) { web::show(&window, &url) }
    });
    let weak = window.as_weak();
    pictures.on_run_commands(move |code| {
        let Some(window) = weak.upgrade() else { return };
        let commands = crate::markdown::commands(&code);
        if !commands.is_empty() { super::terminals::run_here(&window, commands.split_whitespace().next().unwrap_or("Terminal").to_string(), commands) }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(path: &str) -> String {
        let shop = SHOP.as_ref().unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", shop.port)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        String::from_utf8_lossy(&all).into_owned()
    }

    #[test]
    fn a_drawing_is_only_at_its_own_address() {
        let url = offer(7, page("mermaid", "graph TD; A[<b>]-->B", true)).unwrap();
        let path = &url[url.rfind('/').unwrap()..];
        assert!(ask(path).starts_with("HTTP/1.1 404"), "without the secret there is nothing");
        let whole = ask(&url[url.find("localhost").unwrap()..][url[url.find("localhost").unwrap()..].find('/').unwrap()..]);
        assert!(whole.starts_with("HTTP/1.1 200") && whole.contains("sandbox allow-scripts") && whole.contains("A[&lt;b&gt;]"));
        let shop = SHOP.as_ref().unwrap();
        assert!(ask(&format!("/{}/mermaid.js", shop.secret)).contains("mermaid"));
        assert!(ask("/../../etc/passwd").starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn a_whole_page_keeps_its_own_head() {
        let mine = page("kode-artifact", "<!doctype html><html><head lang=\"a\"><title>Sales</title></head><body>1</body></html>", false);
        assert!(mine.starts_with("<!doctype html><html><head lang=\"a\"><meta") && mine.contains("--accent") && mine.contains("<title>Sales"));
        assert!(page("html-live", "<p>1</p>", false).contains("<body><p>1</p></body>"));
    }
}
