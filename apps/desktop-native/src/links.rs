//! Links that open Kontinue. `kontinueai://auth/callback` is a way back from the
//! browser after signing in; any other only brings the window forward.
//!
//! A web page can open such a link too, so nothing in one is done without a
//! check: a sign-in must carry the secret this app gave the browser.

use slint::ComponentHandle;

use crate::ui::MainWindow;

/// The places on the web the app sends you to, from `links.json`; "" for one
/// that isn't there yet.
pub fn to(place: &str) -> &'static str {
    static ALL: std::sync::LazyLock<std::collections::HashMap<String, String>> = std::sync::LazyLock::new(|| serde_json::from_str(include_str!("../links.json")).unwrap_or_default());
    ALL.get(place).map_or("", String::as_str)
}

pub fn show(window: &MainWindow) {
    let ui = window.global::<kontinue_ui::Elsewhere>();
    ui.set_feedback(to("feedback").into());
    ui.set_docs(to("docs").into());
    ui.set_changelog(to("changelog").into());
    ui.set_website(to("website").into());
    ui.set_github(to("github").into());
    ui.set_discord(to("discord").into());
    ui.set_x(to("x").into());
    ui.set_instagram(to("instagram").into());
}

/// The second is for a copy that runs beside the older app, which has the first.
const SCHEMES: [&str; 2] = ["kontinueai:", "kontinueai-native:"];
pub const MOST: usize = 4096;

pub fn ours(text: &str) -> bool {
    let text = text.trim();
    text.len() <= MOST && !text.contains(char::is_whitespace) && SCHEMES.iter().any(|scheme| text.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)))
}

/// Windows and Linux start the app with the link behind its name.
pub fn given() -> Option<String> { std::env::args().skip(1).find(|word| ours(word)) }

pub fn opened(window: &MainWindow, link: Option<&str>) {
    if let Some(link) = link.filter(|link| ours(link)) { crate::auth::came_back(link) }
    crate::ui::forward(window);
}

/// A Mac tells the open app about links and clicks on its Dock icon.
#[cfg(not(target_os = "macos"))]
pub fn listen(_window: &MainWindow) {}

#[cfg(target_os = "macos")]
pub fn listen(window: &MainWindow) { mac::listen(window.as_weak()) }

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::NSString;

    use super::MainWindow;

    const fn code(name: &[u8; 4]) -> u32 { u32::from_be_bytes(*name) }

    thread_local!(static WINDOW: RefCell<Option<(slint::Weak<MainWindow>, Retained<Ears>)>> = const { RefCell::new(None) });

    /// Not at once: the first one arrives before the window's loop runs.
    fn tell(link: Option<String>) {
        WINDOW.with_borrow(|held| if let Some((window, _)) = held {
            let _ = window.upgrade_in_event_loop(move |window| super::opened(&window, link.as_deref()));
        });
    }

    define_class!(
        // SAFETY: NSObject asks nothing of what is built on it, and this has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "KontinueLinks"]
        struct Ears;

        impl Ears {
            /// AppKit sets its own answers while it starts; ours go over them.
            #[unsafe(method(starting:))]
            fn starting(&self, _note: &AnyObject) { hear(self) }

            #[unsafe(method(link:reply:))]
            fn link(&self, event: &AnyObject, _reply: &AnyObject) {
                // SAFETY: AppKit hands over an NSAppleEventDescriptor; both calls may give nothing.
                let said: Option<Retained<NSString>> = unsafe {
                    let value: Option<Retained<AnyObject>> = msg_send![event, paramDescriptorForKeyword: code(b"----")];
                    value.and_then(|value| msg_send![&*value, stringValue])
                };
                tell(said.map(|said| said.to_string()));
            }

            #[unsafe(method(again:reply:))]
            fn again(&self, _event: &AnyObject, _reply: &AnyObject) { tell(None) }
        }
    );

    fn hear(ears: &Ears) {
        let Some(class) = AnyClass::get(c"NSAppleEventManager") else { return };
        // SAFETY: the selectors take the two objects this call promises them, and
        // `ears` lives as long as the app: the manager doesn't keep it.
        unsafe {
            let manager: Retained<AnyObject> = msg_send![class, sharedAppleEventManager];
            let () = msg_send![&*manager, setEventHandler: ears, andSelector: sel!(link:reply:), forEventClass: code(b"GURL"), andEventID: code(b"GURL")];
            let () = msg_send![&*manager, setEventHandler: ears, andSelector: sel!(again:reply:), forEventClass: code(b"aevt"), andEventID: code(b"rapp")];
        }
    }

    pub fn listen(window: slint::Weak<MainWindow>) {
        let (Some(main), Some(class)) = (MainThreadMarker::new(), AnyClass::get(c"NSNotificationCenter")) else { return };
        let empty = Ears::alloc(main).set_ivars(());
        // SAFETY: NSObject's own init, then a method that takes what is given here.
        let ears: Retained<Ears> = unsafe { msg_send![super(empty), init] };
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        unsafe {
            let center: Retained<AnyObject> = msg_send![class, defaultCenter];
            let nothing: Option<&AnyObject> = None;
            let () = msg_send![&*center, addObserver: &*ears, selector: sel!(starting:), name: &*name, object: nothing];
        }
        WINDOW.set(Some((window, ears)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_links_count() {
        for good in ["kontinueai://auth/callback?ticket=a&state=b", "KontinueAI://", "kontinueai-native://x", " kontinueai://x\n"] { assert!(ours(good), "{good}") }
        for bad in ["", "https://kontinueai.com", "kontinueai", "kontinueaix://a", "kontinueai://a b", "--kode-mcp", "é"] { assert!(!ours(bad), "{bad}") }
        assert!(!ours(&format!("kontinueai://{}", "a".repeat(MOST))));
    }

    #[test]
    fn every_place_in_the_file_can_be_opened() {
        let all: std::collections::HashMap<String, String> = serde_json::from_str(include_str!("../links.json")).unwrap();
        for (name, link) in &all { assert!(link.is_empty() || link.starts_with("https://") || link.starts_with("mailto:"), "{name}: {link}") }
        assert!(["feedback", "changelog", "website"].iter().all(|name| !to(name).is_empty()));
    }
}
