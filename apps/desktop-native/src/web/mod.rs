//! Pages inside the window, for the two things that are web pages: the browser
//! and what Design draws on. Each is the system's own web view laid over a space
//! the window leaves free (`WebSlot` in ui/web.slint); everything around it is ours.
//!
//! It always lies on top of what the window draws, so while a menu or a dialog
//! is open a picture of the page takes its place.

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod linux;

use std::path::PathBuf;

use anyhow::Result;
use kontinue_ui::MainWindow;
use serde_json::Value;

/// Points from the window's top left: x, y, width, height.
pub type Place = [f64; 4];

pub enum Kind {
    /// A web page, with your sign-ins kept.
    Page(String),
    /// One of our own, with files it may show from a folder: `asset/…`.
    Ours { html: String, files: Files },
    /// Nobody sees these two: they are measured and photographed.
    Unseen(String),
    /// The same for a page of ours, which can't go anywhere else.
    Shut(String),
    Drawn { html: String, files: Files },
    /// Reads what the app before this one kept in its web view (src/before.rs).
    Before { folder: PathBuf, html: String },
}

/// The file a page asks for by its path, or nothing.
pub type Files = Box<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// Sent with `window.ipc.postMessage`. A website can send these too.
    Message(String),
    Began(String),
    Loaded(String),
    Title(String),
    /// It wanted a window of its own.
    Another(String),
    /// A file it wants to save, which is left to your browser.
    Download(String),
}

/// Where our own page finds its files.
pub const FILES: &str = if cfg!(windows) { "http://kontinue.localhost/" } else { "kontinue://files/" };

/// What a page showed, pixel by pixel.
pub type Picture = image::RgbaImage;

pub fn is_page(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// What you typed as an address: a link, a port, a site, or words to look up.
pub fn address(typed: &str) -> String {
    let typed = typed.trim();
    if is_page(typed) { return typed.into() }
    if !typed.is_empty() && typed.chars().all(|c| c.is_ascii_digit()) { return format!("http://localhost:{typed}") }
    let host = typed.split(['/', '?', '#']).next().unwrap_or_default();
    let name = host.split(':').next().unwrap_or_default();
    if matches!(name, "localhost" | "127.0.0.1" | "0.0.0.0") || name.ends_with(".localhost") { return format!("http://{typed}") }
    let site = name.contains('.') && !typed.contains(' ') && name.split('.').all(|part| !part.is_empty()) && !name.ends_with('.');
    if site { return format!("https://{typed}") }
    url::Url::parse_with_params("https://www.google.com/search", [("q", typed)]).map(String::from).unwrap_or_default()
}

fn mime(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|end| end.to_str()).unwrap_or_default().to_lowercase().as_str() {
        "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", "gif" => "image/gif", "svg" => "image/svg+xml", "avif" => "image/avif",
        "woff2" => "font/woff2", "woff" => "font/woff", "ttf" => "font/ttf", "otf" => "font/otf", "css" => "text/css", "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

mod view {
    use super::*;
    use slint::ComponentHandle;
    use slint::winit_030::WinitWindowAccessor;
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use wry::http::Response;
    use wry::{NewWindowResponse, PageLoadEvent, Rect, WebViewBuilder};

    pub struct View {
        pub(super) inner: wry::WebView,
        /// The folder of `Kind::Before`, for as long as its page is open.
        _kept: Option<Box<wry::WebContext>>,
        #[cfg(target_os = "linux")]
        _turns: platform::Turns,
    }

    /// Sites give the full page to a browser they know.
    const NAME: &str = if cfg!(windows) {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0"
    } else if cfg!(target_os = "linux") {
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15"
    } else {
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15"
    };

    impl View {
        pub fn open(window: &MainWindow, kind: Kind, at: Place, hear: impl Fn(Said) + 'static) -> Result<Self> {
            if !here() { anyhow::bail!("Pages open in your own browser on this computer.") }
            let hear = std::rc::Rc::new(hear);
            let tell = |said: fn(String) -> Said| { let hear = hear.clone(); move |text: String| hear(said(text)) };
            let message = tell(Said::Message);
            let (loads, another, saves) = (hear.clone(), hear.clone(), hear.clone());
            let unseen = matches!(kind, Kind::Unseen(_) | Kind::Shut(_) | Kind::Drawn { .. } | Kind::Before { .. });
            let mut kept = if let Kind::Before { folder, .. } = &kind { Some(Box::new(wry::WebContext::new(Some(folder.clone())))) } else { None };
            let builder = match &mut kept { Some(kept) => WebViewBuilder::new_with_web_context(kept), None => WebViewBuilder::new() };
            // One set of switches for all pages: they share a browser. Covered pages go on.
            #[cfg(target_os = "windows")]
            let builder = wry::WebViewBuilderExtWindows::with_additional_browser_args(builder, "--disable-features=msWebOOUI,msPdfOOUI,CalculateNativeWinOcclusion");
            let mut builder = builder
                .with_ipc_handler(move |asked| message(asked.into_body()))
                .with_document_title_changed_handler(tell(Said::Title))
                .with_on_page_load_handler(move |now, url| loads(match now { PageLoadEvent::Started => Said::Began(url), PageLoadEvent::Finished => Said::Loaded(url) }))
                .with_new_window_req_handler(move |url, _| { if is_page(&url) { another(Said::Another(url)) } NewWindowResponse::Deny })
                .with_download_started_handler(move |url, _| { if is_page(&url) { saves(Said::Download(url)) } false })
                .with_accept_first_mouse(true)
                .with_focused(false)
                .with_devtools(cfg!(debug_assertions))
                .with_visible(unseen)
                .with_bounds(bounds(window, at));
            builder = match kind {
                Kind::Page(url) => builder.with_user_agent(NAME).with_back_forward_navigation_gestures(true).with_hotkeys_zoom(true)
                    .with_navigation_handler(|url| is_page(&url) || url == "about:blank" || url.starts_with("blob:") || url.starts_with("data:"))
                    .with_initialization_script(include_str!("page.js")).with_url(url),
                Kind::Unseen(url) => builder.with_user_agent(NAME).with_navigation_handler(|url| is_page(&url) || url == "about:blank")
                    .with_initialization_script(include_str!("page.js")).with_url(url),
                Kind::Shut(url) => { let ours = url.clone(); builder.with_navigation_handler(move |url| url == ours || url == "about:blank").with_url(url) }
                // The address its pages had; Windows makes it http://tauri.localhost.
                Kind::Before { html, .. } => builder.with_navigation_handler(|url| url.starts_with("tauri://localhost") || url.starts_with("http://tauri.localhost"))
                    .with_custom_protocol("tauri".into(), move |_, _| Response::builder().header("Content-Type", "text/html; charset=utf-8").body(html.clone().into_bytes().into()).unwrap_or_default())
                    .with_url("tauri://localhost/"),
                Kind::Ours { html, files } | Kind::Drawn { html, files } => builder
                    // What an agent drew may link anywhere; the canvas stays what it is.
                    .with_navigation_handler(|url| url == "about:blank" || url.starts_with("about:srcdoc") || url.starts_with("data:") || url.starts_with(FILES))
                    .with_custom_protocol("kontinue".into(), move |_, asked| {
                        let path = asked.uri().path().trim_start_matches('/').to_string();
                        if path.is_empty() { return Response::builder().header("Content-Type", "text/html; charset=utf-8").body(html.clone().into_bytes().into()).unwrap_or_default() }
                        match files(&path).and_then(|file| Some((mime(&file), std::fs::read(&file).ok()?))) {
                            Some((kind, bytes)) => Response::builder().header("Content-Type", kind).header("Access-Control-Allow-Origin", "*").body(bytes.into()).unwrap_or_default(),
                            None => Response::builder().status(404).body(Vec::new().into()).unwrap_or_default(),
                        }
                    }).with_url(FILES),
            };
            let inner = window.window().with_winit_window(|parent| builder.build_as_child(parent)).ok_or_else(|| anyhow::anyhow!("The window isn't open yet."))??;
            let view = Self {
                inner,
                _kept: kept,
                #[cfg(target_os = "linux")]
                _turns: platform::Turns::begin(),
            };
            if unseen { view.awake(); }
            Ok(view)
        }

        pub fn place(&self, window: &MainWindow, at: Place) { let _ = self.inner.set_bounds(bounds(window, at)); }
        pub fn show(&self, on: bool) { let _ = self.inner.set_visible(on); }
        pub fn go(&self, url: &str) { if is_page(url) { let _ = self.inner.load_url(url); } }
        pub fn reload(&self) { let _ = self.inner.reload(); }
        pub fn step(&self, back: bool) { let _ = if back { self.inner.go_back() } else { self.inner.go_forward() }; }
        /// Whether it can go back, and forward.
        pub fn ways(&self) -> (bool, bool) { (self.inner.can_go_back().unwrap_or(false), self.inner.can_go_forward().unwrap_or(false)) }
        pub fn run(&self, script: &str) { if let Err(error) = self.inner.evaluate_script(script) { tracing::warn!(%error, "a page didn't run that"); } }

        /// The answer of an expression, as JSON.
        pub fn ask(&self, script: &str, answer: impl Fn(Value) + Send + 'static) {
            let asked = self.inner.evaluate_script_with_callback(script, move |text| answer(serde_json::from_str(&text).unwrap_or_default()));
            if let Err(error) = asked { tracing::warn!(%error, "a page didn't answer"); }
        }

        /// How big things are in it: a wide page fits a narrow panel.
        pub fn zoom(&self, by: f64) { let _ = self.inner.zoom(by); }
        pub fn keyboard(&self, takes: bool) { let _ = if takes { self.inner.focus() } else { self.inner.focus_parent() }; }
        pub fn has_keyboard(&self) -> bool { platform::has_keyboard(self) }
        /// Pages that follow the system's light or dark follow the app's.
        pub fn dark(&self, dark: bool) { platform::dark(self, dark) }
        /// Goes on while nobody sees it.
        pub fn awake(&self) { platform::awake(self) }
        /// What it shows now.
        pub fn picture(&self, done: impl FnOnce(Option<Picture>) + 'static) { platform::picture(self, Box::new(done)) }
    }

    /// The window counts in its own points, which text size changes; the system in pixels.
    fn bounds(window: &MainWindow, [x, y, width, height]: Place) -> Rect {
        let scale = f64::from(window.window().scale_factor());
        Rect {
            position: PhysicalPosition::new((x * scale).round() as i32, (y * scale).round() as i32).into(),
            size: PhysicalSize::new((width * scale).round().max(1.0) as u32, (height * scale).round().max(1.0) as u32).into(),
        }
    }

    #[cfg(target_os = "macos")]
    use super::mac as platform;
    #[cfg(target_os = "windows")]
    use super::windows as platform;
    #[cfg(target_os = "linux")]
    use super::linux as platform;
}

pub use view::View;

/// Whether pages can be shown inside the window on this computer.
pub fn here() -> bool {
    #[cfg(target_os = "linux")]
    return linux::here();
    #[cfg(not(target_os = "linux"))]
    true
}

/// An edit you asked the menu bar for goes to the page that has the keyboard.
/// Says whether one has it.
pub fn edit(what: &str) -> bool {
    #[cfg(target_os = "macos")]
    return mac::edit(what);
    #[cfg(not(target_os = "macos"))]
    { let _ = what; false }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_a_link_a_port_a_site_or_words() {
        for (typed, goes) in [
            ("3000", "http://localhost:3000"),
            ("localhost:5173/login", "http://localhost:5173/login"),
            ("app.localhost:3000", "http://app.localhost:3000"),
            ("example.com/a?b=c", "https://example.com/a?b=c"),
            (" https://example.com ", "https://example.com"),
            ("how to center a div", "https://www.google.com/search?q=how+to+center+a+div"),
            ("node.js streams", "https://www.google.com/search?q=node.js+streams"),
            ("javascript:alert(1)", "https://www.google.com/search?q=javascript%3Aalert%281%29"),
            ("file:///etc/passwd", "https://www.google.com/search?q=file%3A%2F%2F%2Fetc%2Fpasswd"),
        ] { assert_eq!(address(typed), goes) }
    }
}
