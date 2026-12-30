//! What only the web view of Linux can do, WebKitGTK.
//!
//! It lies in a window of its own inside ours, which X has and Wayland hasn't.
//! So the app opens as an X window (Wayland desktops run those too), and GTK,
//! which draws the page, gets its turn from our event loop.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use gtk::cairo::{Format, ImageSurface};
use gtk::prelude::*;
use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt};
use wry::WebViewExtUnix;

use super::{Picture, View};

thread_local! {
    static HERE: Cell<Option<bool>> = const { Cell::new(None) };
    /// GTK's turns, for as long as there is a page.
    static TURNS: RefCell<Option<slint::Timer>> = const { RefCell::new(None) };
    static PAGES: Cell<usize> = const { Cell::new(0) };
}

/// Whether pages work here: they need an X display.
pub fn here() -> bool {
    HERE.with(|here| here.get().unwrap_or_else(|| {
        gtk::gdk::set_allowed_backends("x11");
        let ready = std::env::var_os("DISPLAY").is_some() && gtk::init().is_ok();
        if !ready { tracing::warn!("no X display, so pages open in your own browser") }
        here.set(Some(ready));
        ready
    }))
}

fn turn() { for _ in 0..200 { if !gtk::events_pending() { break } gtk::main_iteration_do(false); } }

/// A page lives as long as this does.
pub struct Turns;

impl Turns {
    pub fn begin() -> Self {
        PAGES.set(PAGES.get() + 1);
        TURNS.with_borrow_mut(|turns| if turns.is_none() {
            let timer = slint::Timer::default();
            timer.start(slint::TimerMode::Repeated, Duration::from_millis(8), turn);
            *turns = Some(timer);
        });
        Self
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        PAGES.set(PAGES.get().saturating_sub(1));
        // Not from inside a turn: the page may close itself from what it said.
        slint::Timer::single_shot(Duration::from_millis(50), || if PAGES.get() == 0 { turn(); TURNS.take(); });
    }
}

/// WebKitGTK follows the look of GTK, which is the same for all pages.
pub fn dark(_: &View, dark: bool) { if let Some(settings) = gtk::Settings::default() { settings.set_gtk_application_prefer_dark_theme(dark); } }

pub fn has_keyboard(view: &View) -> bool { view.inner.webview().has_focus() }

/// It goes on for as long as its window is there.
pub fn awake(_: &View) {}

pub fn picture(view: &View, done: Box<dyn FnOnce(Option<Picture>)>) {
    view.inner.webview().snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, None::<&gtk::gio::Cancellable>, move |shot| {
        done(shot.ok().and_then(|surface| ImageSurface::try_from(surface).ok()).and_then(pixels));
    });
}

fn pixels(mut shot: ImageSurface) -> Option<Picture> {
    if !matches!(shot.format(), Format::ARgb32 | Format::Rgb24) { return None }
    let (width, height, row) = (shot.width() as usize, shot.height() as usize, shot.stride() as usize);
    shot.flush();
    let all = shot.data().ok()?;
    let mut out = Vec::with_capacity(width * height * 4);
    // Four bytes a pixel, in the order of this computer: blue, green, red.
    for line in all.chunks_exact(row).take(height) { for one in line[..width * 4].chunks_exact(4) { out.extend_from_slice(&[one[2], one[1], one[0], 255]) } }
    Picture::from_raw(width as u32, height as u32, out)
}
