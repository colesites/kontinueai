// A real browser surface for the in-app browser tab.
//
// An iframe cannot show google.com: Google refuses to be framed, and the only
// page that allows it (`igu=1`) is a light, reduced results page. A child
// webview is a real WKWebView, so it loads the normal results page and follows
// the window appearance for dark mode.

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Url, Webview, WebviewUrl,
};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};

const CHROME_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Clone, serde::Serialize)]
struct BrowserNavigated {
    label: String,
    url: String,
}

fn valid_label(label: &str) -> Result<(), String> {
    if label.starts_with("browser-")
        && label.len() <= 80
        && label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        Ok(())
    } else {
        Err("Invalid browser view.".into())
    }
}

fn http_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|error| error.to_string())?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err("Only web pages can be opened here.".into())
    }
}

fn allow_http(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

// ---------------------------------------------------------------------------
// Annotating an element in the preview
// ---------------------------------------------------------------------------
//
// The page has no access to the app, so the injected tools (browser_tools.js)
// report by navigating to `kontinue-annotate://pick?d=<json>`. on_navigation
// catches that URL, blocks it, and emits `browser-annotation` to the app.

const ANNOTATE_SCHEME: &str = "kontinue-annotate";
const TOOLS: &str = include_str!("browser_tools.js");

#[derive(Clone, serde::Serialize)]
struct BrowserAnnotation {
    label: String,
    /// JSON from the tools. Its `key` must match the one the app handed out.
    data: Option<String>,
}

/// Handle a link from the tools. Returns true when `url` was one (and must be blocked).
fn handle_annotate_url(app: &AppHandle, label: &str, url: &Url) -> bool {
    if url.scheme() != ANNOTATE_SCHEME {
        return false;
    }
    let data = url
        .query_pairs()
        .find(|(key, _)| key == "d")
        .map(|(_, value)| value.into_owned())
        .filter(|value| value.len() <= 32_000);
    let _ = app.emit(
        "browser-annotation",
        BrowserAnnotation { label: label.to_string(), data },
    );
    true
}

fn tools_script(key: &str, mode: &str) -> Result<String, String> {
    if !matches!(mode, "grab" | "annotate" | "draw") {
        return Err("Unknown browser tool.".into());
    }
    let key = serde_json::to_string(key).map_err(|error| error.to_string())?;
    Ok(TOOLS.replace("__KEY__", &key).replace("__MODE__", &format!("\"{mode}\"")))
}

/// Show the page tools in a browser view, or put them away when `key` is None.
#[tauri::command]
pub fn browser_annotate(app: AppHandle, label: String, key: Option<String>, mode: Option<String>) -> Result<(), String> {
    valid_label(&label)?;
    let view = app
        .get_webview(&label)
        .ok_or_else(|| "Open a page first.".to_string())?;
    let Some(key) = key else {
        return view
            .eval("window.__kontinueTools && window.__kontinueTools.stop();")
            .map_err(|error| error.to_string());
    };
    let script = tools_script(&key, mode.as_deref().unwrap_or("annotate"))?;
    let _ = view.set_focus();
    view.eval(script).map_err(|error| error.to_string())
}

#[derive(serde::Deserialize)]
pub struct PageArea {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

type PngReceiver = std::sync::mpsc::Receiver<Option<Vec<u8>>>;

/// Ask WebKit for a picture of the visible page, or one part of it.
#[cfg(target_os = "macos")]
fn request_picture(view: &Webview, area: Option<PageArea>) -> Result<PngReceiver, String> {
    use block2::RcBlock;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize};
    use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};

    let (tx, rx) = std::sync::mpsc::channel();
    view.with_webview(move |platform| unsafe {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let Some(native) = (platform.inner() as *mut WKWebView).as_ref() else { return };
        let config = WKSnapshotConfiguration::new(mtm);
        if let Some(area) = area {
            config.setRect(NSRect::new(NSPoint::new(area.x, area.y), NSSize::new(area.width, area.height)));
            config.setSnapshotWidth(Some(&NSNumber::new_f64(area.width.min(1000.0))));
        }
        let finished = RcBlock::new(move |image: *mut NSImage, _error: *mut NSError| {
            let png = image.as_ref().and_then(|image| {
                let tiff = image.TIFFRepresentation()?;
                let bitmap = NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &tiff)?;
                let data = bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?;
                Some(data.to_vec())
            });
            let _ = tx.send(png);
        });
        native.takeSnapshotWithConfiguration_completionHandler(Some(&config), &finished);
    })
    .map_err(|error| error.to_string())?;
    Ok(rx)
}

#[cfg(not(target_os = "macos"))]
fn request_picture(_view: &Webview, _area: Option<PageArea>) -> Result<PngReceiver, String> {
    Err("Pictures of a page are only available on macOS for now.".into())
}

/// A PNG (base64) of what the page shows now, then hand the page its tools back.
#[tauri::command]
pub async fn browser_picture(app: AppHandle, label: String, area: Option<PageArea>) -> Result<String, String> {
    use base64::Engine;
    valid_label(&label)?;
    let view = app
        .get_webview(&label)
        .ok_or_else(|| "Open a page first.".to_string())?;
    let area = area.filter(|area| area.width >= 1.0 && area.height >= 1.0);
    let png = match request_picture(&view, area) {
        Ok(rx) => tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(2)).ok().flatten())
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "The page could not be captured.".to_string()),
        Err(error) => Err(error),
    };
    let _ = view.eval("window.__kontinueTools && window.__kontinueTools.done();");
    png.map(|bytes| base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(target_os = "macos")]
fn apply_appearance(view: &Webview, dark: bool) {
    use objc2_app_kit::{
        NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
        NSView,
    };

    let _ = view.with_webview(move |platform| unsafe {
        let ptr = platform.inner() as *mut NSView;
        if ptr.is_null() {
            return;
        }
        let native = &*ptr;
        let name = if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        };
        if let Some(appearance) = NSAppearance::appearanceNamed(name) {
            native.setAppearance(Some(&appearance));
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn apply_appearance(_view: &Webview, _dark: bool) {}

fn place_existing(view: &Webview, x: f64, y: f64, width: f64, height: f64) -> Result<(), String> {
    view.set_position(LogicalPosition::new(x, y))
        .map_err(|error| error.to_string())?;
    view.set_size(LogicalSize::new(width, height))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn browser_place(
    app: AppHandle,
    label: String,
    url: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    navigate: bool,
    dark: bool,
) -> Result<(), String> {
    valid_label(&label)?;
    // The web side measures in CSS pixels; the window places in points.
    let zoom = crate::menu::ui_zoom(&app);
    let (x, y, width, height) = (x * zoom, y * zoom, width * zoom, height * zoom);
    if width < 2.0 || height < 2.0 {
        if let Some(view) = app.get_webview(&label) {
            let _ = view.hide();
        }
        return Ok(());
    }
    let target = http_url(&url)?;

    if let Some(view) = app.get_webview(&label) {
        place_existing(&view, x, y, width, height)?;
        apply_appearance(&view, dark);
        if navigate {
            view.navigate(target).map_err(|error| error.to_string())?;
        }
        view.show().map_err(|error| error.to_string())?;
        return Ok(());
    }

    // Once any child webview exists, Tauri no longer reports this window from
    // get_webview_window. The window itself is still registered as "main".
    let window = app
        .get_window("main")
        .ok_or_else(|| "The main window is not open.".to_string())?;
    let app_for_load = app.clone();
    let label_for_load = label.clone();
    let app_for_window = app.clone();
    let label_for_window = label.clone();
    let app_for_nav = app.clone();
    let label_for_nav = label.clone();

    let builder = WebviewBuilder::new(&label, WebviewUrl::External(target))
        .user_agent(CHROME_UA)
        .accept_first_mouse(true)
        .focused(false)
        .on_navigation(move |url| {
            if handle_annotate_url(&app_for_nav, &label_for_nav, url) {
                return false;
            }
            allow_http(url)
        })
        .on_new_window(move |url, _features| {
            if allow_http(&url) {
                if let Some(view) = app_for_window.get_webview(&label_for_window) {
                    let _ = view.navigate(url);
                }
            }
            NewWindowResponse::Deny
        })
        .on_page_load(move |_view, payload| {
            if payload.event() != PageLoadEvent::Finished || !allow_http(payload.url()) {
                return;
            }
            let _ = app_for_load.emit(
                "browser-navigated",
                BrowserNavigated {
                    label: label_for_load.clone(),
                    url: payload.url().to_string(),
                },
            );
        });

    let view = window
        .add_child(
            builder,
            LogicalPosition::new(x, y),
            LogicalSize::new(width, height),
        )
        .map_err(|error| error.to_string())?;
    // The first load can start before the view appearance is set, so reload
    // once the dark or light appearance is in place.
    apply_appearance(&view, dark);
    view.reload().map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn browser_hide(app: AppHandle, label: String) -> Result<(), String> {
    valid_label(&label)?;
    if let Some(view) = app.get_webview(&label) {
        return_keyboard(&app, Some(&view));
        view.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn browser_close(app: AppHandle, label: String) -> Result<(), String> {
    valid_label(&label)?;
    if let Some(view) = app.get_webview(&label) {
        view.close().map_err(|error| error.to_string())?;
        return_keyboard(&app, None);
    }
    Ok(())
}

#[tauri::command]
pub fn browser_reload(app: AppHandle, label: String, dark: bool) -> Result<(), String> {
    valid_label(&label)?;
    if let Some(view) = app.get_webview(&label) {
        apply_appearance(&view, dark);
        view.reload().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn browser_go(app: AppHandle, label: String, back: bool) -> Result<(), String> {
    valid_label(&label)?;
    if let Some(view) = app.get_webview(&label) {
        let script = if back { "history.back()" } else { "history.forward()" };
        view.eval(script).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// A hidden or closed browser tab can keep the keyboard (macOS first
/// responder), so ⌘V and the rest went to it instead of the app. Hand it back
/// to the app's webview: from `from` only, or from any webview after a close.
#[allow(unused_variables)]
fn return_keyboard(app: &AppHandle, from: Option<&Webview>) {
    #[cfg(target_os = "macos")]
    {
        let Some(main) = app.get_webview("main") else { return };
        let take = move |from: Option<usize>| {
            let _ = main.with_webview(move |own| unsafe {
                crate::macos_webview::take_keyboard(own.inner() as *mut _, from.map(|at| at as *mut _));
            });
        };
        match from {
            Some(view) => {
                let _ = view.with_webview(move |page| take(Some(page.inner() as usize)));
            }
            None => take(None),
        }
    }
}

fn from_app(webview: &Webview) -> Result<(), String> {
    if webview.label() == "main" { Ok(()) } else { Err("Only the app can do this.".to_string()) }
}

/// The app's webview asks for the keyboard back when one of its fields gains
/// focus while a browser tab still has it.
#[tauri::command]
pub fn app_take_keyboard(webview: Webview) -> Result<(), String> {
    from_app(&webview)?;
    #[cfg(target_os = "macos")]
    webview
        .with_webview(|own| unsafe {
            crate::macos_webview::take_keyboard(own.inner() as *mut _, None);
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}

/// A ⌘ or Ctrl key nothing in the app's page used: the menu's turn (macOS).
#[tauri::command]
#[allow(unused_variables)]
pub fn app_key_unused(webview: Webview, key: String) -> Result<(), String> {
    from_app(&webview)?;
    #[cfg(target_os = "macos")]
    webview.with_webview(move |_| crate::macos_webview::key_unused(&key)).map_err(|error| error.to_string())?;
    Ok(())
}

/// A frame inside the app's page has the keyboard, so the page can't tell
/// which keys were used: the menu goes first (macOS).
#[tauri::command]
#[allow(unused_variables)]
pub fn app_menu_first(webview: Webview, on: bool) -> Result<(), String> {
    from_app(&webview)?;
    #[cfg(target_os = "macos")]
    webview.with_webview(move |_| crate::macos_webview::set_menu_first(on)).map_err(|error| error.to_string())?;
    Ok(())
}

/// Plain text on the clipboard. On macOS WebKit's own read shows a "Paste"
/// bubble first, so the editor and terminal read it here for ⌘V.
#[tauri::command]
pub fn clipboard_read_text() -> Option<String> {
    #[cfg(target_os = "macos")]
    return crate::macos_webview::clipboard_text();
    #[cfg(not(target_os = "macos"))]
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_carry_the_key_and_mode() {
        let script = tools_script("a\"b", "draw").unwrap();
        assert!(script.trim_end().ends_with(r#"})("a\"b", "draw");"#));
        assert!(!script.contains("__KEY__") && !script.contains("__MODE__"));
        assert!(tools_script("k", "erase").is_err());
    }
}
