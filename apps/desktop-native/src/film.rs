// Videos with the system's own player: a still of one, and one that plays.
// macOS only so far; elsewhere `CAN` is false and a video opens in your browser.

use image::RgbaImage;
use slint::{Rgba8Pixel, SharedPixelBuffer};

pub const CAN: bool = cfg!(target_os = "macos");

#[cfg(not(target_os = "macos"))]
mod system {
    use super::*;

    pub fn still(_: &str, _: u32) -> Option<RgbaImage> { None }

    pub struct Film;
    impl Film {
        pub fn open(_: &str, _: u32, _: bool) -> Option<Self> { None }
        pub fn play(&self, _: bool) {}
        pub fn mute(&self, _: bool) {}
        pub fn failed(&self) -> bool { true }
        pub fn seconds(&self) -> (f64, f64) { (0.0, 0.0) }
        pub fn go(&self, _: f64) {}
        pub fn frame(&self) -> Option<SharedPixelBuffer<Rgba8Pixel>> { None }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::c_void;

    use objc2::encode::{Encode, Encoding, RefEncode};
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSNumber, NSSize, NSString};

    use super::*;

    /// A moment in a video, as AVFoundation counts it.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Moment { value: i64, scale: i32, flags: u32, epoch: i64 }
    unsafe impl Encode for Moment { const ENCODING: Encoding = Encoding::Struct("?", &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING]); }
    unsafe impl RefEncode for Moment { const ENCODING_REF: Encoding = Encoding::Pointer(&Self::ENCODING); }

    impl Moment {
        fn at(seconds: f64) -> Self { Self { value: (seconds.max(0.0) * 600.0) as i64, scale: 600, flags: 1, epoch: 0 } }
        /// Some have no end, or none that is known yet.
        fn seconds(self) -> f64 { if self.flags & 1 == 1 && self.flags & 28 == 0 && self.scale > 0 { self.value as f64 / f64::from(self.scale) } else { 0.0 } }
    }

    #[repr(C)]
    struct Picture { _of: [u8; 0] }
    unsafe impl RefEncode for Picture { const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGImage", &[])); }
    #[repr(C)]
    struct Pixels { _of: [u8; 0] }
    unsafe impl RefEncode for Pixels { const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CVBuffer", &[])); }

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" { fn CACurrentMediaTime() -> f64; }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" { fn CGImageRelease(image: *mut Picture); }
    #[link(name = "CoreVideo", kind = "framework")]
    unsafe extern "C" {
        fn CVPixelBufferLockBaseAddress(pixels: *mut Pixels, flags: u64) -> i32;
        fn CVPixelBufferUnlockBaseAddress(pixels: *mut Pixels, flags: u64) -> i32;
        fn CVPixelBufferGetBaseAddress(pixels: *mut Pixels) -> *mut c_void;
        fn CVPixelBufferGetBytesPerRow(pixels: *mut Pixels) -> usize;
        fn CVPixelBufferGetWidth(pixels: *mut Pixels) -> usize;
        fn CVPixelBufferGetHeight(pixels: *mut Pixels) -> usize;
        fn CVPixelBufferRelease(pixels: *mut Pixels);
    }

    type Thing = Retained<AnyObject>;

    fn address(url: &str) -> Option<Thing> { unsafe { msg_send![class!(NSURL), URLWithString: &*NSString::from_str(url)] } }

    /// A picture from near its start, no wider or higher than `side`. Waits for the web.
    pub fn still(url: &str, side: u32) -> Option<RgbaImage> {
        autoreleasepool(|_| unsafe {
            let from = address(url)?;
            let asset: Option<Thing> = msg_send![class!(AVURLAsset), URLAssetWithURL: &*from, options: std::ptr::null::<AnyObject>()];
            let maker: Option<Thing> = msg_send![class!(AVAssetImageGenerator), assetImageGeneratorWithAsset: &*asset?];
            let maker = maker?;
            let _: () = msg_send![&*maker, setAppliesPreferredTrackTransform: true];
            let _: () = msg_send![&*maker, setMaximumSize: NSSize::new(f64::from(side), f64::from(side))];
            // The very first one is often black.
            let picture: *mut Picture = msg_send![&*maker, copyCGImageAtTime: Moment::at(0.4), actualTime: std::ptr::null_mut::<Moment>(), error: std::ptr::null_mut::<*mut AnyObject>()];
            if picture.is_null() { return None }
            let empty: *mut AnyObject = msg_send![class!(NSBitmapImageRep), alloc];
            let read: Option<Thing> = Retained::from_raw(msg_send![empty, initWithCGImage: picture]);
            CGImageRelease(picture);
            let nothing: Thing = msg_send![class!(NSDictionary), dictionary];
            const PNG: usize = 4;
            let png: Option<Retained<objc2_foundation::NSData>> = msg_send![&*read?, representationUsingType: PNG, properties: &*nothing];
            Some(image::load_from_memory(&png?.to_vec()).ok()?.into_rgba8())
        })
    }

    /// One video that plays, over and over. Only for the main thread.
    pub struct Film { player: Thing, item: Thing, out: Thing, side: u32 }

    impl Film {
        pub fn open(url: &str, side: u32, muted: bool) -> Option<Self> {
            autoreleasepool(|_| unsafe {
                let item: Option<Thing> = msg_send![class!(AVPlayerItem), playerItemWithURL: &*address(url)?];
                let item = item?;
                const BGRA: u32 = 0x4247_5241;
                let shape: Thing = msg_send![class!(NSDictionary), dictionaryWithObject: &*NSNumber::new_u32(BGRA), forKey: &*NSString::from_str("PixelFormatType")];
                let empty: *mut AnyObject = msg_send![class!(AVPlayerItemVideoOutput), alloc];
                let out: Thing = Retained::from_raw(msg_send![empty, initWithPixelBufferAttributes: &*shape])?;
                let _: () = msg_send![&*item, addOutput: &*out];
                let player: Option<Thing> = msg_send![class!(AVPlayer), playerWithPlayerItem: &*item];
                let player = player?;
                let _: () = msg_send![&*player, setMuted: muted];
                // Stays at its end, where `frame` starts it again.
                let _: () = msg_send![&*player, setActionAtItemEnd: 2isize];
                Some(Self { player, item, out, side })
            })
        }

        pub fn play(&self, on: bool) { unsafe { if on { let _: () = msg_send![&*self.player, play]; } else { let _: () = msg_send![&*self.player, pause]; } } }
        pub fn mute(&self, on: bool) { unsafe { let _: () = msg_send![&*self.player, setMuted: on]; } }
        pub fn failed(&self) -> bool { let status: isize = unsafe { msg_send![&*self.item, status] }; status == 2 }

        /// Where it is, and how long it is.
        pub fn seconds(&self) -> (f64, f64) {
            let (at, long): (Moment, Moment) = unsafe { (msg_send![&*self.player, currentTime], msg_send![&*self.item, duration]) };
            (at.seconds(), long.seconds())
        }

        pub fn go(&self, seconds: f64) {
            unsafe { let _: () = msg_send![&*self.player, seekToTime: Moment::at(seconds), toleranceBefore: Moment::at(0.0), toleranceAfter: Moment::at(0.0)]; }
        }

        /// The picture to show now, if it is a new one.
        pub fn frame(&self) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
            let (at, long) = self.seconds();
            if long > 0.0 && at >= long - 0.03 { self.go(0.0); self.play(true); }
            unsafe {
                let now: Moment = msg_send![&*self.out, itemTimeForHostTime: CACurrentMediaTime()];
                let new: bool = msg_send![&*self.out, hasNewPixelBufferForItemTime: now];
                if !new { return None }
                let pixels: *mut Pixels = msg_send![&*self.out, copyPixelBufferForItemTime: now, itemTimeForDisplay: std::ptr::null_mut::<Moment>()];
                if pixels.is_null() { return None }
                const ONLY_READ: u64 = 1;
                let picture = (CVPixelBufferLockBaseAddress(pixels, ONLY_READ) == 0).then(|| {
                    let (wide, tall, row) = (CVPixelBufferGetWidth(pixels), CVPixelBufferGetHeight(pixels), CVPixelBufferGetBytesPerRow(pixels));
                    let start = CVPixelBufferGetBaseAddress(pixels).cast::<u8>();
                    let all = (!start.is_null()).then(|| std::slice::from_raw_parts(start, row * tall));
                    let picture = all.map(|all| smaller(all, wide, tall, row, self.side as usize));
                    CVPixelBufferUnlockBaseAddress(pixels, ONLY_READ);
                    picture
                }).flatten();
                CVPixelBufferRelease(pixels);
                picture
            }
        }
    }

    impl Drop for Film {
        fn drop(&mut self) {
            self.play(false);
            unsafe { let _: () = msg_send![&*self.player, replaceCurrentItemWithPlayerItem: std::ptr::null::<AnyObject>()]; }
        }
    }
}

/// Blue, green, red to red, green, blue, leaving out pixels of one much bigger than it is shown.
#[cfg(any(target_os = "macos", test))]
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

pub use system::{Film, still};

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
