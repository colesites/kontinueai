// Notifications outside the window.

use std::sync::atomic::{AtomicBool, Ordering};

static FRONT: AtomicBool = AtomicBool::new(true);

/// Whether you are in Kontinue now, for work that doesn't know the window.
pub fn in_front() -> bool { FRONT.load(Ordering::Relaxed) }
pub fn set_front(on: bool) { FRONT.store(on, Ordering::Relaxed); }

/// macOS shows them as coming from an app it knows. A build that isn't in an
/// app bundle borrows Terminal's name; asking for its own would open a dialog.
#[cfg(target_os = "macos")]
fn introduce() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let bundled = std::env::current_exe().is_ok_and(|path| path.components().any(|part| part.as_os_str().to_string_lossy().ends_with(".app")));
        if let Err(error) = notify_rust::set_application(if bundled { "ai.kontinue.native" } else { "com.apple.Terminal" }) {
            tracing::warn!(%error, "notifications have no app to come from");
        }
    });
}

/// Sending one can wait for the system, so it never does on the caller's thread.
pub fn show(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        introduce();
        if let Err(error) = notify_rust::Notification::new().appname("Kontinue AI").summary(&title).body(&body).show() {
            tracing::warn!(%error, "the notification can't be shown");
        }
    });
}
