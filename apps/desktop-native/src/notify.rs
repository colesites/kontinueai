// Notifications outside the window.

use std::sync::atomic::{AtomicBool, Ordering};

static FRONT: AtomicBool = AtomicBool::new(true);

/// Whether you are in Kontinue now, for work that doesn't know the window.
pub fn in_front() -> bool { FRONT.load(Ordering::Relaxed) }
pub fn set_front(on: bool) { FRONT.store(on, Ordering::Relaxed); }

/// macOS shows them as coming from an app it knows. A build that isn't in an
/// app bundle has no id and borrows Terminal's; one macOS doesn't know would open a dialog.
#[cfg(target_os = "macos")]
fn introduce() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let own = objc2_foundation::NSBundle::mainBundle().bundleIdentifier().map(|id| id.to_string());
        if let Err(error) = notify_rust::set_application(own.as_deref().unwrap_or("com.apple.Terminal")) {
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
