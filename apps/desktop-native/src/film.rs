// Videos with the system's own player: a still of one, and one that plays.
// AVFoundation on a Mac, Media Foundation on Windows, GStreamer on Linux.

use slint::{Rgba8Pixel, SharedPixelBuffer};

#[cfg(target_os = "macos")]
#[path = "film/mac.rs"]
mod system;
#[cfg(windows)]
#[path = "film/windows.rs"]
mod system;
#[cfg(target_os = "linux")]
#[path = "film/linux.rs"]
mod system;

/// A picture from near its start, no wider or higher than `side`. Waits for the web.
#[cfg(not(target_os = "macos"))]
fn still_of(url: &str, side: u32) -> Option<image::RgbaImage> {
    let film = Film::open(url, side, true)?;
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut went = false;
    while std::time::Instant::now() < until && !film.failed() {
        // The very first one is often black.
        if !went && film.seconds().1 > 0.0 { film.go(0.4_f64.min(film.seconds().1 / 2.0)); went = true; }
        if let Some(frame) = film.frame().filter(|_| went) { return image::RgbaImage::from_raw(frame.width(), frame.height(), frame.as_bytes().to_vec()) }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    None
}

/// Blue, green, red to red, green, blue, leaving out pixels of one much bigger than it is shown.
fn smaller(all: &[u8], wide: usize, tall: usize, row: usize, side: usize) -> SharedPixelBuffer<Rgba8Pixel> {
    let step = (wide.max(tall) / side.max(1)).max(1);
    let (across, down) = (wide / step, tall / step);
    let mut picture = SharedPixelBuffer::new(across as u32, down as u32);
    for (line, out) in picture.make_mut_slice().chunks_exact_mut(across.max(1)).enumerate() {
        let from = &all[line * step * row..][..wide * 4];
        for (pixel, one) in out.iter_mut().zip(from.chunks_exact(4).step_by(step)) { *pixel = Rgba8Pixel { r: one[2], g: one[1], b: one[0], a: 255 }; }
    }
    picture
}

pub use system::{Film, can, still};

#[cfg(test)]
mod tests {
    #[test]
    fn a_frame_is_turned_round_and_made_smaller() {
        // Four by two, with eight bytes after each row that aren't part of it.
        let mut all = Vec::new();
        for line in 0..2u8 { for one in 0..4u8 { all.extend([one, line, 9, 0]); } all.extend([77; 8]); }
        let picture = super::smaller(&all, 4, 2, 24, 2);
        assert_eq!((picture.width(), picture.height()), (2, 1));
        assert_eq!(picture.as_slice().iter().map(|one| (one.r, one.g, one.b, one.a)).collect::<Vec<_>>(), [(9, 0, 0, 255), (9, 0, 2, 255)]);
    }
}
