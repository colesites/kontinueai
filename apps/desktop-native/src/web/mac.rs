//! What only a Mac's web view can do.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::{AnyThread, MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSBitmapFormat, NSBitmapImageFileType, NSBitmapImageRep, NSColorRenderingIntent, NSColorSpace, NSImage, NSView};
use objc2_foundation::{NSDictionary, NSError};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebView};
use wry::WebViewExtMacOS;

use super::{Picture, View};

pub fn dark(view: &View, dark: bool) {
    // SAFETY: the names are constants of AppKit.
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    if let Some(look) = NSAppearance::appearanceNamed(name) { view.inner.webview().setAppearance(Some(&look)); }
}

/// macOS stops a page's clock when its window is covered or on another desktop.
/// A page an agent uses, or that is being measured, must go on.
pub fn awake(view: &View) {
    let page = view.inner.webview();
    let page: &WKWebView = &page;
    let ask = sel!(_setWindowOcclusionDetectionEnabled:);
    // SAFETY: WebKit's own setting, which takes one yes or no; only sent when this system has it.
    unsafe { if msg_send![page, respondsToSelector: ask] { let _: () = msg_send![page, _setWindowOcclusionDetectionEnabled: false]; } }
}

pub fn picture(view: &View, done: Box<dyn FnOnce(Option<Picture>)>) {
    let Some(here) = MainThreadMarker::new() else { return done(None) };
    let page = view.inner.webview();
    let page: &WKWebView = &page;
    let done = std::cell::Cell::new(Some(done));
    let finished = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
        // SAFETY: WebKit gives a picture that lives through this call, or null.
        let picture = unsafe { image.as_ref() }.and_then(|image| { let data = image.TIFFRepresentation()?; NSBitmapImageRep::initWithData(NSBitmapImageRep::alloc(), &data) }).and_then(|bitmap| pixels(&bitmap));
        if let Some(done) = done.take() { done(picture) }
    });
    // SAFETY: called on the main thread, with a block that owns all it uses.
    unsafe { page.takeSnapshotWithConfiguration_completionHandler(Some(&WKSnapshotConfiguration::new(here)), &finished) }
}

fn pixels(bitmap: &NSBitmapImageRep) -> Option<Picture> {
    // The same colours whatever screen it is on.
    let srgb = bitmap.bitmapImageRepByConvertingToColorSpace_renderingIntent(&NSColorSpace::sRGBColorSpace(), NSColorRenderingIntent::Default);
    let bitmap = srgb.as_deref().unwrap_or(bitmap);
    let (width, height, each, row) = (bitmap.pixelsWide() as usize, bitmap.pixelsHigh() as usize, bitmap.samplesPerPixel() as usize, bitmap.bytesPerRow() as usize);
    let from = bitmap.bitmapData();
    let plain = bitmap.bitsPerSample() == 8 && (3..=4).contains(&each) && bitmap.bitsPerPixel() as usize == each * 8 && !bitmap.isPlanar() && !bitmap.bitmapFormat().intersects(NSBitmapFormat::AlphaFirst | NSBitmapFormat::ThirtyTwoBitLittleEndian | NSBitmapFormat::FloatingPointSamples);
    if plain && !from.is_null() && row >= width * each {
        // SAFETY: the bitmap holds `row` bytes for each of its `height` lines, and outlives this.
        let all = unsafe { std::slice::from_raw_parts(from, row * height) };
        let mut out = Vec::with_capacity(width * height * 4);
        for line in all.chunks_exact(row) { for one in line[..width * each].chunks_exact(each) { out.extend_from_slice(&[one[0], one[1], one[2], 255]) } }
        return Picture::from_raw(width as u32, height as u32, out);
    }
    // SAFETY: no properties are given, so there are none of the wrong type.
    let png = unsafe { bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) }?.to_vec();
    Some(image::load_from_memory(&png).ok()?.into_rgba8())
}

/// The page that has the keyboard.
fn typing(here: MainThreadMarker) -> Option<Retained<WKWebView>> {
    let mut now = NSApplication::sharedApplication(here).keyWindow()?.firstResponder()?.downcast::<NSView>().ok();
    while let Some(view) = now {
        match view.downcast::<WKWebView>() {
            Ok(page) => return Some(page),
            // SAFETY: only read, on the main thread.
            Err(view) => now = unsafe { view.superview() },
        }
    }
    None
}

pub fn has_keyboard(view: &View) -> bool {
    let page = view.inner.webview();
    let page: &WKWebView = &page;
    MainThreadMarker::new().and_then(typing).is_some_and(|one| std::ptr::eq(&*one, page))
}

/// Sends copy, paste and the like to the page that has the keyboard.
pub fn edit(what: &str) -> bool {
    let Some(here) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(here);
    let in_page = typing(here).is_some();
    let action = match what { "copy" => sel!(copy:), "cut" => sel!(cut:), "paste" => sel!(paste:), "all" => sel!(selectAll:), "undo" => sel!(undo:), "redo" => sel!(redo:), _ => return in_page };
    // SAFETY: these actions take one sender, which may be null.
    if in_page { unsafe { app.sendAction_to_from(action, None, None) }; }
    in_page
}
