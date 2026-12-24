// macOS webview fixes for a window made of several webviews (the app itself
// plus browser tabs), patched onto wry's WKWebView subclass at startup.
//
// 1. Keyboard: wry's `performKeyEquivalent:` answers "not mine" for webviews
//    placed inside a window, so every ⌘ shortcut went straight to the menu bar
//    and the page never saw it (⌘Z, ⌘D, ⌘/ and the rest did nothing in the
//    editor). Restoring WKWebView's own version gives the page the key first;
//    keys it doesn't use still go on to the menu.
// 2. Cursor: webviews are stacked, and each one tracks the mouse over its
//    whole area. The app underneath a browser tab kept setting its own arrow
//    over the page's pointer or text cursor. Only the view that is really
//    under the mouse handles moves now.

use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::{ffi, msg_send, sel};
use objc2_app_kit::NSEvent;
use objc2_foundation::NSPoint;
use std::sync::Once;

/// Turn off macOS's typing corrections in the app's text fields. By default it
/// fixes "typos", and turns `--flag` into a long dash and quotes into curly
/// ones, which breaks commands and code. WebKit reads these once, so this must
/// run before the first webview exists.
pub fn disable_typing_corrections() {
    use objc2_foundation::{NSNumber, NSString, NSUserDefaults};
    let defaults = NSUserDefaults::standardUserDefaults();
    let off = NSNumber::numberWithBool(false);
    for key in [
        "WebAutomaticSpellingCorrectionEnabled",
        "WebAutomaticQuoteSubstitutionEnabled",
        "WebAutomaticDashSubstitutionEnabled",
        "WebAutomaticTextReplacementEnabled",
    ] {
        unsafe { defaults.setObject_forKey(Some(&off), &NSString::from_str(key)) };
    }
}

fn wk_class() -> Option<&'static AnyClass> {
    AnyClass::get(c"WKWebView")
}

/// wry's subclass: the class in `view`'s chain directly below WKWebView.
fn wry_class(view: &AnyObject) -> Option<&'static AnyClass> {
    let wk = wk_class()?;
    let mut class = view.class();
    while let Some(parent) = class.superclass() {
        if parent == wk {
            return AnyClass::get(class.name());
        }
        class = parent;
    }
    None
}

extern "C-unwind" fn perform_key_equivalent(this: &AnyObject, _cmd: Sel, event: *mut AnyObject) -> Bool {
    match wk_class() {
        Some(wk) => unsafe { msg_send![super(this, wk), performKeyEquivalent: event] },
        None => Bool::NO,
    }
}

/// Whether `this` is the webview the user sees under the mouse.
unsafe fn under_mouse(this: &AnyObject, event: *mut AnyObject) -> bool {
    let (Some(wk), false) = (wk_class(), event.is_null()) else { return true };
    let window: *mut AnyObject = msg_send![this, window];
    if window.is_null() {
        return true;
    }
    let content: *mut AnyObject = msg_send![window, contentView];
    if content.is_null() {
        return true;
    }
    let point: NSPoint = (*(event as *mut NSEvent)).locationInWindow();
    let frame_view: *mut AnyObject = msg_send![content, superview];
    let point: NSPoint = if frame_view.is_null() { point } else { msg_send![frame_view, convertPoint: point, fromView: std::ptr::null::<AnyObject>()] };
    let mut hit: *mut AnyObject = msg_send![content, hitTest: point];
    while !hit.is_null() {
        let is_webview: Bool = msg_send![hit, isKindOfClass: wk];
        if is_webview.as_bool() {
            return std::ptr::eq(hit, this);
        }
        hit = msg_send![hit, superview];
    }
    true
}

macro_rules! only_under_mouse {
    ($name:ident, $selector:ident) => {
        extern "C-unwind" fn $name(this: &AnyObject, _cmd: Sel, event: *mut AnyObject) {
            unsafe {
                if !under_mouse(this, event) {
                    return;
                }
                if let Some(wk) = wk_class() {
                    let _: () = msg_send![super(this, wk), $selector: event];
                }
            }
        }
    };
}
only_under_mouse!(mouse_moved, mouseMoved);
only_under_mouse!(cursor_update, cursorUpdate);

/// Patch wry's webview class once. `view` is any of the app's webviews.
///
/// # Safety
/// `view` must point at a live WKWebView, on the main thread.
pub unsafe fn install(view: *mut AnyObject) {
    static ONCE: Once = Once::new();
    let Some(view) = view.as_ref() else { return };
    let Some(class) = wry_class(view) else { return };
    ONCE.call_once(|| {
        let class = class as *const AnyClass as *mut AnyClass;
        let key: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> Bool = perform_key_equivalent;
        let moved: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) = mouse_moved;
        let cursor: extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) = cursor_update;
        // SAFETY: the signatures match the Objective-C type encodings.
        ffi::class_replaceMethod(class, sel!(performKeyEquivalent:), std::mem::transmute::<_, Imp>(key), c"B@:@".as_ptr());
        ffi::class_replaceMethod(class, sel!(mouseMoved:), std::mem::transmute::<_, Imp>(moved), c"v@:@".as_ptr());
        ffi::class_replaceMethod(class, sel!(cursorUpdate:), std::mem::transmute::<_, Imp>(cursor), c"v@:@".as_ptr());
    });
}

/// 3. Keyboard focus: a browser tab is a second webview, and once it has been
///    clicked it stays the window's first responder, even hidden, while the
///    app's own fields get focus from code. The menu's Paste, Copy and Cut then
///    went to the page instead of the field the cursor was in.
///
/// Make `view` the first responder if another webview (or nothing) has it, or,
/// with `only_from`, only if that webview has it. Returns whether it moved.
///
/// # Safety
/// `view` and `only_from` must point at live NSViews, on the main thread.
pub unsafe fn take_keyboard(view: *mut AnyObject, only_from: Option<*mut AnyObject>) -> bool {
    let Some(view) = view.as_ref() else { return false };
    let window: *mut AnyObject = msg_send![view, window];
    if window.is_null() {
        return false;
    }
    let first: *mut AnyObject = msg_send![window, firstResponder];
    if std::ptr::eq(first, view) {
        return false;
    }
    let elsewhere = match only_from {
        Some(from) => std::ptr::eq(first, from),
        // A native control keeps its focus; only a webview's is taken back.
        None => first.is_null() || std::ptr::eq(first, window) || wk_class().is_some_and(|wk| msg_send![first, isKindOfClass: wk]),
    };
    if !elsewhere {
        return false;
    }
    let done: Bool = msg_send![window, makeFirstResponder: view];
    done.as_bool()
}

/// Send an Edit menu action (`paste:`, `copy:`, `cut:`) to the first responder.
///
/// # Safety
/// Main thread only.
pub unsafe fn send_edit_action(action: Sel) {
    let Some(app) = AnyClass::get(c"NSApplication") else { return };
    let app: *mut AnyObject = msg_send![app, sharedApplication];
    if app.is_null() {
        return;
    }
    let nothing = std::ptr::null_mut::<AnyObject>();
    let _: Bool = msg_send![app, sendAction: action, to: nothing, from: nothing];
}

/// Plain text on the clipboard, read natively: WebKit's own clipboard read asks
/// the user with a "Paste" bubble first.
pub fn clipboard_text() -> Option<String> {
    use objc2_foundation::NSString;
    let class = AnyClass::get(c"NSPasteboard")?;
    unsafe {
        let board: *mut AnyObject = msg_send![class, generalPasteboard];
        if board.is_null() {
            return None;
        }
        let kind = NSString::from_str("public.utf8-plain-text");
        let text: *mut NSString = msg_send![board, stringForType: &*kind];
        text.as_ref().map(|text| text.to_string())
    }
}
