//! GStreamer, which WebKitGTK brings along. What it can play goes by the
//! plugins that are installed; the packages of this app ask for the usual ones.

use std::cell::Cell;

use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app::AppSink;
use slint::{Rgba8Pixel, SharedPixelBuffer};

use super::smaller;

pub fn can() -> bool { gst::init().is_ok() && gst::ElementFactory::find("playbin").is_some() }

pub fn still(url: &str, side: u32) -> Option<image::RgbaImage> { super::still_of(url, side) }

/// One video that plays, over and over.
pub struct Film { player: gst::Element, out: AppSink, side: u32, failed: Cell<bool>, runs: Cell<bool> }

impl Film {
    pub fn open(url: &str, side: u32, muted: bool) -> Option<Self> {
        if !can() { return None }
        let shape = gst::Caps::builder("video/x-raw").field("format", "BGRx").build();
        let out = AppSink::builder().caps(&shape).max_buffers(2).drop(true).build();
        let player = gst::ElementFactory::make("playbin").property("uri", url).property("video-sink", &out).property("mute", muted).build().ok()?;
        let film = Self { player, out, side, failed: Cell::new(false), runs: Cell::new(false) };
        film.player.set_state(gst::State::Paused).ok()?;
        Some(film)
    }

    pub fn play(&self, on: bool) {
        self.runs.set(on);
        if self.player.set_state(if on { gst::State::Playing } else { gst::State::Paused }).is_err() { self.failed.set(true); }
    }
    pub fn mute(&self, on: bool) { self.player.set_property("mute", on); }

    pub fn failed(&self) -> bool {
        if let Some(said) = self.player.bus().and_then(|bus| bus.pop_filtered(&[gst::MessageType::Error])) {
            if let gst::MessageView::Error(error) = said.view() { tracing::warn!(error = %error.error(), "a video didn't play"); }
            self.failed.set(true);
        }
        self.failed.get()
    }

    /// Where it is, and how long it is.
    pub fn seconds(&self) -> (f64, f64) {
        let seconds = |time: Option<gst::ClockTime>| time.map_or(0.0, |time| time.nseconds() as f64 / 1e9);
        (seconds(self.player.query_position()), seconds(self.player.query_duration()))
    }

    pub fn go(&self, seconds: f64) {
        let _ = self.player.seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, gst::ClockTime::from_nseconds((seconds.max(0.0) * 1e9) as u64));
    }

    /// The picture to show now, if it is a new one.
    pub fn frame(&self) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
        if self.runs.get() && self.out.is_eos() { self.go(0.0); }
        let now = gst::ClockTime::ZERO;
        // While it stands still, the one it was put at.
        let mut sample = self.out.try_pull_preroll(now);
        while let Some(next) = self.out.try_pull_sample(now) { sample = Some(next); }
        let sample = sample?;
        let shape = sample.caps()?.structure(0)?;
        let (wide, tall) = (shape.get::<i32>("width").ok()? as usize, shape.get::<i32>("height").ok()? as usize);
        let bytes = sample.buffer()?.map_readable().ok()?;
        let row = bytes.len() / tall.max(1);
        (tall > 0 && row >= wide * 4).then(|| smaller(&bytes, wide, tall, row, self.side as usize))
    }
}

impl Drop for Film { fn drop(&mut self) { let _ = self.player.set_state(gst::State::Null); } }
