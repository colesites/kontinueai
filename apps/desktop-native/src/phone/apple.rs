// The screen and the touches of one simulator, in a process of its own. It uses
// Apple's own libraries from Xcode, the ones the Simulator app is made of.
// They can change with any version, and the app must outlive that.
//
// Pictures go out (wide, tall, then RGBA), one touch or key a line comes in.

use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use objc2::ffi::{objc_getClass, objc_msgSend, sel_registerName};
use objc2::rc::autoreleasepool;

type Id = *mut c_void;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceGetSeed(of: Id) -> u32;
    fn IOSurfaceGetWidth(of: Id) -> usize;
    fn IOSurfaceGetHeight(of: Id) -> usize;
    fn IOSurfaceGetBytesPerRow(of: Id) -> usize;
    fn IOSurfaceGetBaseAddress(of: Id) -> *mut c_void;
    fn IOSurfaceLock(of: Id, how: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(of: Id, how: u32, seed: *mut u32) -> i32;
}

#[repr(C)]
struct Pixels { data: *mut c_void, tall: usize, wide: usize, row: usize }

#[link(name = "Accelerate", kind = "framework")]
unsafe extern "C" {
    fn vImageScale_ARGB8888(from: *const Pixels, to: *const Pixels, room: *mut c_void, how: u32) -> isize;
    fn vImagePermuteChannels_ARGB8888(from: *const Pixels, to: *const Pixels, order: *const [u8; 4], how: u32) -> isize;
    fn vImageOverwriteChannelsWithScalar_ARGB8888(value: u8, from: *const Pixels, to: *const Pixels, which: u8, how: u32) -> isize;
}

unsafe extern "C" {
    fn dlopen(path: *const c_char, how: i32) -> *mut c_void;
    fn dlsym(from: *mut c_void, name: *const c_char) -> *mut c_void;
}

#[repr(C)]
struct Point { x: f64, y: f64 }

type Mouse = unsafe extern "C" fn(*const Point, *const Point, u32, u64, Point, u64) -> *mut c_void;
type Button = unsafe extern "C" fn(i32, i32, i32) -> *mut c_void;
type Key = unsafe extern "C" fn(i32, i32) -> *mut c_void;

fn sel(name: &CStr) -> *const c_void { unsafe { std::mem::transmute(sel_registerName(name.as_ptr())) } }

/// Sends a message to one of Apple's objects, some of which only pretend to be
/// here: so nothing about them is checked first.
macro_rules! send {
    ($to:expr, $name:literal $(, $given:expr => $kind:ty)* ; $back:ty) => {{
        let how: unsafe extern "C-unwind" fn(Id, *const c_void $(, $kind)*) -> $back = std::mem::transmute(objc_msgSend as *const c_void);
        how($to, sel($name) $(, $given)*)
    }};
}

unsafe fn text(words: &str) -> Id { unsafe {
    let words = CString::new(words).unwrap_or_default();
    send!(objc_getClass(c"NSString".as_ptr()) as Id, c"stringWithUTF8String:", words.as_ptr() => *const c_char; Id)
} }
unsafe fn words(of: Id) -> String { unsafe {
    if of.is_null() { return String::new() }
    let raw = send!(of, c"UTF8String"; *const c_char);
    if raw.is_null() { String::new() } else { CStr::from_ptr(raw).to_string_lossy().into_owned() }
} }
unsafe fn each(list: Id) -> Vec<Id> { unsafe {
    if list.is_null() { return Vec::new() }
    (0..send!(list, c"count"; usize)).map(|at| send!(list, c"objectAtIndex:", at => usize; Id)).collect()
} }
unsafe fn knows(one: Id, name: &CStr) -> bool { unsafe { !one.is_null() && send!(one, c"respondsToSelector:", sel(name) => *const c_void; bool) } }
unsafe fn why(error: Id) -> String { unsafe { if error.is_null() { String::new() } else { words(send!(error, c"localizedDescription"; Id)) } } }

struct Phone { device: Id, touches: Id, mouse: Mouse, button: Button, key: Key }

impl Phone {
    unsafe fn find(udid: &str, developer: &str) -> Result<Self, String> { unsafe {
        let open = |path: &str| CString::new(path).ok().map(|path| dlopen(path.as_ptr(), 2)).filter(|it| !it.is_null());
        open("/Library/Developer/PrivateFrameworks/CoreSimulator.framework/CoreSimulator").ok_or("This Mac has no simulators. Open Xcode once to add them.")?;
        let kit = open(&format!("{developer}/Library/PrivateFrameworks/SimulatorKit.framework/SimulatorKit")).ok_or("This Xcode has no simulator tools.")?;
        let mut error: Id = std::ptr::null_mut();
        let context = send!(objc_getClass(c"SimServiceContext".as_ptr()) as Id, c"sharedServiceContextForDeveloperDir:error:", text(developer) => Id, &raw mut error => *mut Id; Id);
        if context.is_null() { return Err(why(error)) }
        let set = send!(context, c"defaultDeviceSetWithError:", &raw mut error => *mut Id; Id);
        if set.is_null() { return Err(why(error)) }
        let device = each(send!(set, c"availableDevices"; Id)).into_iter().find(|one| words(send!(send!(*one, c"UDID"; Id), c"UUIDString"; Id)).eq_ignore_ascii_case(udid)).ok_or("That simulator is gone.")?;
        let class = objc_getClass(c"_TtC12SimulatorKit24SimDeviceLegacyHIDClient".as_ptr()) as Id;
        let call = |name: &CStr| Some(dlsym(kit, name.as_ptr())).filter(|it| !it.is_null()).ok_or("Touches don't work with this version of Xcode.");
        if class.is_null() { return Err("Touches don't work with this version of Xcode.".into()) }
        let touches = send!(send!(class, c"alloc"; Id), c"initWithDevice:error:", device => Id, &raw mut error => *mut Id; Id);
        if touches.is_null() { return Err(why(error)) }
        send!(device, c"retain"; Id);
        Ok(Self {
            device, touches,
            mouse: std::mem::transmute::<*mut c_void, Mouse>(call(c"IndigoHIDMessageForMouseNSEvent")?),
            button: std::mem::transmute::<*mut c_void, Button>(call(c"IndigoHIDMessageForButton")?),
            key: std::mem::transmute::<*mut c_void, Key>(call(c"IndigoHIDMessageForKeyboardArbitrary")?),
        })
    } }

    /// What its main screen shows; None while it starts.
    unsafe fn screen(&self) -> Option<Id> { unsafe {
        let io = send!(self.device, c"io"; Id);
        if io.is_null() { return None }
        let mut other = None;
        for port in each(send!(io, c"ioPorts"; Id)) {
            if !knows(port, c"descriptor") { continue }
            let shown = send!(port, c"descriptor"; Id);
            let surface = if knows(shown, c"framebufferSurface") { send!(shown, c"framebufferSurface"; Id) } else if knows(shown, c"ioSurface") { send!(shown, c"ioSurface"; Id) } else { continue };
            if surface.is_null() { continue }
            // 0 is the phone's own screen; others are for a car or a TV.
            let state = if knows(shown, c"state") { send!(shown, c"state"; Id) } else { std::ptr::null_mut() };
            if knows(state, c"displayClass") && send!(state, c"displayClass"; u16) == 0 { return Some(surface) }
            other = other.or(Some(surface));
        }
        other
    } }

    unsafe fn tell(&self, message: *mut c_void) { unsafe {
        if message.is_null() { return }
        let nothing: Id = std::ptr::null_mut();
        send!(self.touches, c"sendWithMessage:freeWhenDone:completionQueue:completion:", message => *mut c_void, true => bool, nothing => Id, nothing => Id; ());
    } }

    /// One line of what the app asks for.
    unsafe fn act(&self, line: &str, edge: &mut u64) { unsafe {
        let mut parts = line.split(' ');
        let what = parts.next().unwrap_or_default();
        let given: Vec<f64> = parts.filter_map(|part| part.parse().ok()).collect();
        let at = |place: usize| given.get(place).copied().unwrap_or_default();
        match what {
            // 0 down, 1 moved, 2 up; then where, as shares of the screen.
            "touch" => {
                const TOUCH: u32 = 0x32;
                let point = Point { x: at(1).clamp(0.0, 1.0), y: at(2).clamp(0.0, 1.0) };
                // What begins at an edge of the screen is a gesture of the system.
                if at(0) == 0.0 { *edge = if point.y > 0.985 { 3 } else if point.y < 0.006 { 1 } else if point.x < 0.012 { 2 } else if point.x > 0.988 { 4 } else { 0 }; }
                let kind = match at(0) as i32 { 0 => 1, 1 => 6, _ => 2 };
                self.tell((self.mouse)(&raw const point, std::ptr::null(), TOUCH, kind, Point { x: 1.0, y: 1.0 }, *edge));
            }
            "button" => {
                const OF_THE_PHONE: i32 = 0x33;
                self.tell((self.button)(at(0) as i32, 1, OF_THE_PHONE));
                std::thread::sleep(Duration::from_millis(60));
                self.tell((self.button)(at(0) as i32, 2, OF_THE_PHONE));
            }
            // A key by its number on a USB keyboard, 1 down and 2 up.
            "key" => self.tell((self.key)(at(0) as i32, at(1) as i32)),
            _ => {}
        }
    } }
}

/// The picture, no wider than asked. Its buffers are kept from one to the next.
#[derive(Default)]
struct Camera { small: Vec<u8>, out: Vec<u8> }

impl Camera {
    unsafe fn take(&mut self, surface: Id, most: usize) -> Option<(usize, usize, &[u8])> { unsafe {
        const ONLY_READ: u32 = 1;
        if IOSurfaceLock(surface, ONLY_READ, std::ptr::null_mut()) != 0 { return None }
        let from = Pixels { data: IOSurfaceGetBaseAddress(surface), tall: IOSurfaceGetHeight(surface), wide: IOSurfaceGetWidth(surface), row: IOSurfaceGetBytesPerRow(surface) };
        let wide = from.wide.min(most.max(120));
        let tall = (from.tall * wide).checked_div(from.wide).unwrap_or_default();
        if from.data.is_null() || wide == 0 || tall == 0 { IOSurfaceUnlock(surface, ONLY_READ, std::ptr::null_mut()); return None }
        self.small.resize(wide * tall * 4, 0);
        self.out.resize(wide * tall * 4, 0);
        let small = Pixels { data: self.small.as_mut_ptr().cast(), tall, wide, row: wide * 4 };
        let out = Pixels { data: self.out.as_mut_ptr().cast(), tall, wide, row: wide * 4 };
        let done = vImageScale_ARGB8888(&raw const from, &raw const small, std::ptr::null_mut(), 0);
        IOSurfaceUnlock(surface, ONLY_READ, std::ptr::null_mut());
        // It comes as blue, green, red.
        if done != 0 || vImagePermuteChannels_ARGB8888(&raw const small, &raw const out, &[2, 1, 0, 3], 0) != 0 { return None }
        vImageOverwriteChannelsWithScalar_ARGB8888(255, &raw const out, &raw const out, 1, 0);
        Some((wide, tall, &self.out))
    } }
}

fn listen() -> Receiver<String> {
    let (send, hear) = channel();
    std::thread::spawn(move || for line in std::io::stdin().lock().lines() { if line.is_err() || send.send(line.unwrap_or_default()).is_err() { break } });
    hear
}

/// Until the app closes our input, or the simulator is off for good.
pub fn run(udid: &str, developer: &str) {
    let hear = listen();
    let mut out = std::io::stdout().lock();
    let phone = match unsafe { Phone::find(udid, developer) } { Ok(phone) => phone, Err(problem) => { eprintln!("{problem}"); return } };
    let (mut camera, mut most, mut edge) = (Camera::default(), 900, 0);
    let (mut surface, mut looked, mut seed): (Option<Id>, Option<Instant>, u32) = (None, None, 0);
    const PAUSE: Duration = Duration::from_millis(16);
    loop {
        let mut next = hear.recv_timeout(PAUSE);
        while let Ok(line) = &next {
            match line.strip_prefix("wide ") {
                Some(wide) => { most = wide.parse().unwrap_or(most); seed = 0; }
                None => autoreleasepool(|_| unsafe { phone.act(line, &mut edge) }),
            }
            next = hear.try_recv().map_err(|error| if error == std::sync::mpsc::TryRecvError::Empty { RecvTimeoutError::Timeout } else { RecvTimeoutError::Disconnected });
        }
        if next == Err(RecvTimeoutError::Disconnected) { return }
        // The screen it draws on can be another one after a restart.
        if looked.is_none_or(|at| at.elapsed() > Duration::from_millis(700)) {
            looked = Some(Instant::now());
            let now = autoreleasepool(|_| unsafe { phone.screen().map(|one| send!(one, c"retain"; Id)) });
            if let Some(old) = surface { unsafe { send!(old, c"release"; ()) } }
            if now != surface { seed = 0; }
            surface = now;
        }
        let Some(surface) = surface else { continue };
        let now = unsafe { IOSurfaceGetSeed(surface) };
        if now == seed { continue }
        seed = now;
        let Some((wide, tall, pixels)) = (unsafe { camera.take(surface, most) }) else { continue };
        let head = [wide as u32, tall as u32].map(u32::to_le_bytes).concat();
        if out.write_all(&head).and_then(|()| out.write_all(pixels)).and_then(|()| out.flush()).is_err() { return }
    }
}
