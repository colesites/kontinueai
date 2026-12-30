//! Media Foundation. The editions of Windows sold without a media player don't
//! have it, so it is looked for when it is needed rather than when the app starts.

use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::{Rgba8Pixel, SharedPixelBuffer};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmap, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapLockRead, WICRect};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFAttributes, IMFMediaEngine, IMFMediaEngineClassFactory, IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, MF_MEDIA_ENGINE_CALLBACK,
    MF_MEDIA_ENGINE_EVENT_ERROR, MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{BSTR, HRESULT, s, w};
use windows_core::implement;

use super::smaller;

type MakeAttributes = unsafe extern "system" fn(*mut Option<IMFAttributes>, u32) -> HRESULT;

/// Media Foundation, started once; what it needs is made by the call this gives.
fn media() -> Option<MakeAttributes> {
    static MEDIA: OnceLock<Option<MakeAttributes>> = OnceLock::new();
    // SAFETY: both functions have had these shapes since Windows 7, and the library stays loaded.
    *MEDIA.get_or_init(|| unsafe {
        let library = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let start: unsafe extern "system" fn(u32, u32) -> HRESULT = std::mem::transmute(GetProcAddress(library, s!("MFStartup"))?);
        let make: MakeAttributes = std::mem::transmute(GetProcAddress(library, s!("MFCreateAttributes"))?);
        start(MF_VERSION, 0).is_ok().then_some(make)
    })
}

pub fn can() -> bool { media().is_some() }

pub fn still(url: &str, side: u32) -> Option<image::RgbaImage> {
    // SAFETY: this thread is one of ours for waiting work. When it was set up already, that is fine too.
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    super::still_of(url, side)
}

/// It says how it goes from threads of its own.
#[implement(IMFMediaEngineNotify)]
struct Hears(Arc<AtomicBool>);

impl IMFMediaEngineNotify_Impl for Hears_Impl {
    fn EventNotify(&self, event: u32, _: usize, _: u32) -> windows_core::Result<()> {
        if event == MF_MEDIA_ENGINE_EVENT_ERROR.0 as u32 { self.0.store(true, Ordering::Relaxed); }
        Ok(())
    }
}

/// One video that plays, over and over.
pub struct Film { player: IMFMediaEngine, pictures: IWICImagingFactory, page: RefCell<Option<(IWICBitmap, u32, u32)>>, side: u32, failed: Arc<AtomicBool>, last: Cell<i64> }

impl Film {
    pub fn open(url: &str, side: u32, muted: bool) -> Option<Self> {
        let make = media()?;
        let failed = Arc::new(AtomicBool::new(false));
        // SAFETY: each call gets what its documentation asks for, and nothing is used after it failed.
        unsafe {
            let mut wants = None;
            make(&mut wants, 2).ok().ok()?;
            let wants = wants?;
            let hears: IMFMediaEngineNotify = Hears(failed.clone()).into();
            wants.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &hears).ok()?;
            wants.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32).ok()?;
            let maker: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let player = maker.CreateInstance(0, &wants).ok()?;
            let pictures: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            player.SetMuted(muted).ok()?;
            player.SetLoop(true).ok()?;
            player.SetSource(&BSTR::from(url)).ok()?;
            Some(Self { player, pictures, page: RefCell::default(), side, failed, last: Cell::new(-1) })
        }
    }

    // SAFETY, for all of these: the player lives as long as `self`.
    pub fn play(&self, on: bool) { let _ = unsafe { if on { self.player.Play() } else { self.player.Pause() } }; }
    pub fn mute(&self, on: bool) { let _ = unsafe { self.player.SetMuted(on) }; }
    pub fn failed(&self) -> bool { self.failed.load(Ordering::Relaxed) }

    /// Where it is, and how long it is; no length until it knows.
    pub fn seconds(&self) -> (f64, f64) {
        let known = |seconds: f64| if seconds.is_finite() { seconds } else { 0.0 };
        unsafe { (known(self.player.GetCurrentTime()), known(self.player.GetDuration())) }
    }

    pub fn go(&self, seconds: f64) { let _ = unsafe { self.player.SetCurrentTime(seconds.max(0.0)) }; }

    /// The picture to show now, if it is a new one.
    pub fn frame(&self) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
        // SAFETY: the bitmap is ours, its size is what it was made with, and its bytes are only read while it is locked.
        unsafe {
            let now = self.player.OnVideoStreamTick().ok()?;
            if now == self.last.get() { return None }
            let (mut wide, mut tall) = (0, 0);
            self.player.GetNativeVideoSize(Some(&mut wide), Some(&mut tall)).ok()?;
            if wide == 0 || tall == 0 { return None }
            // It makes the picture as small as it is shown.
            let less = (f64::from(self.side) / f64::from(wide.max(tall))).min(1.0);
            let (wide, tall) = (((f64::from(wide) * less) as u32).max(1), ((f64::from(tall) * less) as u32).max(1));
            let mut page = self.page.borrow_mut();
            if page.as_ref().is_none_or(|(_, w, h)| (*w, *h) != (wide, tall)) {
                *page = Some((self.pictures.CreateBitmap(wide, tall, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad).ok()?, wide, tall));
            }
            let (bitmap, ..) = page.as_ref()?;
            self.player.TransferVideoFrame(bitmap, None, &RECT { left: 0, top: 0, right: wide as i32, bottom: tall as i32 }, None).ok()?;
            self.last.set(now);
            let held = bitmap.Lock(&WICRect { X: 0, Y: 0, Width: wide as i32, Height: tall as i32 }, WICBitmapLockRead.0 as u32).ok()?;
            let row = held.GetStride().ok()? as usize;
            let (mut size, mut start) = (0, std::ptr::null_mut());
            held.GetDataPointer(&mut size, &mut start).ok()?;
            if start.is_null() || (size as usize) < row * (tall as usize - 1) + wide as usize * 4 { return None }
            Some(smaller(std::slice::from_raw_parts(start, size as usize), wide as usize, tall as usize, row, self.side as usize))
        }
    }
}

impl Drop for Film { fn drop(&mut self) { let _ = unsafe { self.player.Shutdown() }; } }
