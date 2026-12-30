//! What only the web view of Windows can do.

use webview2_com::CapturePreviewCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use wry::{Theme, WebViewExtWindows};

use super::{Picture, View};

pub fn dark(view: &View, dark: bool) { let _ = view.inner.set_theme(if dark { Theme::Dark } else { Theme::Light }); }

/// Windows gives the keyboard back by itself.
pub fn has_keyboard(_: &View) -> bool { false }

/// Set for all pages when they open (mod.rs).
pub fn awake(_: &View) {}

pub fn picture(view: &View, done: Box<dyn FnOnce(Option<Picture>)>) {
    // SAFETY: called on the window's thread; the stream is kept until the answer came.
    unsafe {
        let page = view.inner.controller().CoreWebView2();
        let (Ok(page), Some(stream)) = (page, SHCreateMemStream(None)) else { return done(None) };
        let filled = stream.clone();
        let finished = CapturePreviewCompletedHandler::create(Box::new(move |worked| {
            done(worked.ok().and_then(|()| read(&filled)).and_then(|png| Some(image::load_from_memory(&png).ok()?.into_rgba8())));
            Ok(())
        }));
        let _ = page.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &finished);
    }
}

/// # Safety
/// The stream is one of ours, on this thread.
unsafe fn read(stream: &IStream) -> Option<Vec<u8>> {
    // SAFETY: each read writes at most the length of the part it is given.
    unsafe {
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let (mut all, mut part) = (Vec::new(), [0u8; 65536]);
        loop {
            let mut got = 0u32;
            stream.Read(part.as_mut_ptr().cast(), part.len() as u32, Some(&mut got)).ok().ok()?;
            if got == 0 { return Some(all) }
            all.extend_from_slice(&part[..got as usize]);
        }
    }
}
