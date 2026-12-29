// Phones in a tab: Apple's simulators, Android's emulators, and Android phones
// on a cable. Xcode's and Android's own tools do the work; none ship with us.

#[cfg(target_os = "macos")]
pub mod apple;
pub mod keys;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use engine::system::command;
use serde_json::Value;
use slint::{Rgba8Pixel, SharedPixelBuffer};

/// Starts this program as the screen of one simulator.
pub const SCREEN: &str = "--phone-screen";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Apple, Android }

#[derive(Debug, Clone, PartialEq)]
pub struct Phone {
    /// What its tool calls it: a UDID, or "avd:Pixel_9" while an emulator is off.
    pub id: String,
    pub name: String,
    /// "iOS 26.1"
    pub system: String,
    pub kind: Kind,
    pub tablet: bool,
    pub on: bool,
    /// A real one, on a cable or the network.
    pub real: bool,
}

/// The tools there are on this computer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tools {
    /// Xcode's own folder.
    pub developer: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub emulator: Option<PathBuf>,
}

fn android_folders() -> Vec<PathBuf> {
    let set = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].iter().filter_map(|name| std::env::var_os(name)).map(PathBuf::from);
    let home = dirs::home_dir().unwrap_or_default();
    let usual = if cfg!(target_os = "macos") { home.join("Library/Android/sdk") } else if cfg!(windows) { dirs::data_local_dir().unwrap_or_default().join("Android").join("Sdk") } else { home.join("Android/Sdk") };
    set.chain([usual]).collect()
}

impl Tools {
    /// Looks at files only, and starts nothing.
    pub fn find() -> Self {
        let named = |name: &str| if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
        let within = |folder: &str, name: &str| android_folders().into_iter().map(|sdk| sdk.join(folder).join(named(name))).find(|file| file.is_file());
        let developer = cfg!(target_os = "macos").then(|| {
            let chosen = std::env::var_os("DEVELOPER_DIR").map(PathBuf::from).or_else(|| std::fs::read_link("/var/db/xcode_select_link").ok());
            chosen.into_iter().chain([PathBuf::from("/Applications/Xcode.app/Contents/Developer")]).find(|folder| folder.join("Platforms/iPhoneSimulator.platform").is_dir())
        }).flatten();
        Self { developer, adb: within("platform-tools", "adb").or_else(|| engine::system::program("adb")), emulator: within("emulator", "emulator") }
    }

    pub fn any(&self) -> bool { self.developer.is_some() || self.adb.is_some() }

    fn simctl(&self, given: &[&str]) -> Result<Vec<u8>, String> {
        let developer = self.developer.as_ref().ok_or("Xcode isn't on this computer.")?;
        run(command(developer.join("usr/bin/simctl")).env("DEVELOPER_DIR", developer).args(given), Duration::from_secs(240))
    }

    fn adb(&self, phone: &str, given: &[&str]) -> Result<Vec<u8>, String> {
        let adb = self.adb.as_ref().ok_or("Android's tools aren't on this computer.")?;
        run(command(adb).args(if phone.is_empty() { vec![] } else { vec!["-s", phone] }).args(given), Duration::from_secs(120))
    }

    /// Every phone there is, the ones that are on first.
    pub fn phones(&self) -> Vec<Phone> {
        let apple = || self.simctl(&["list", "devices", "available", "-j"]).ok().and_then(|said| serde_json::from_slice(&said).ok()).map(|said: Value| simulators(&said)).unwrap_or_default();
        let android = || {
            let Some(said) = self.adb.is_some().then(|| self.adb("", &["devices", "-l"]).ok()).flatten() else { return Vec::new() };
            let mut on = plugged(&String::from_utf8_lossy(&said));
            for phone in &mut on {
                let ask = |given: &[&str]| self.adb(&phone.id, given).ok().map(|said| String::from_utf8_lossy(&said).lines().next().unwrap_or_default().trim().to_string()).filter(|said| !said.is_empty());
                if let Some(version) = ask(&["shell", "getprop", "ro.build.version.release"]) { phone.system = format!("Android {version}"); }
                if !phone.real && let Some(name) = ask(&["emu", "avd", "name"]) { phone.name = name.replace('_', " "); }
            }
            let kept = self.emulator.as_ref().and_then(|emulator| run(command(emulator).arg("-list-avds"), Duration::from_secs(20)).ok()).unwrap_or_default();
            let off: Vec<Phone> = String::from_utf8_lossy(&kept).lines().map(str::trim).filter(|name| !name.is_empty() && !name.contains([' ', '|'])).map(|name| Phone { id: format!("avd:{name}"), name: name.replace('_', " "), system: "Android".into(), kind: Kind::Android, tablet: name.to_lowercase().contains("tablet"), on: false, real: false })
                .filter(|off| !on.iter().any(|one| one.name == off.name)).collect();
            on.into_iter().chain(off).collect()
        };
        let (apple, android) = std::thread::scope(|scope| { let android = scope.spawn(android); (apple(), android.join().unwrap_or_default()) });
        let mut all: Vec<Phone> = apple.into_iter().chain(android).collect();
        all.sort_by_key(|one| !one.on);
        all
    }

    /// Turns it on, and says how it is called from then on.
    pub fn start(&self, phone: &Phone) -> Result<Phone, String> {
        if phone.on { return Ok(phone.clone()) }
        if phone.kind == Kind::Apple {
            // It is on already when someone was faster.
            self.simctl(&["boot", &phone.id]).or_else(|problem| if problem.contains("current state: Booted") { Ok(Vec::new()) } else { Err(problem) })?;
            self.simctl(&["bootstatus", &phone.id])?;
            return Ok(Phone { on: true, ..phone.clone() });
        }
        let emulator = self.emulator.as_ref().ok_or("Android's emulator isn't on this computer.")?;
        let name = phone.id.strip_prefix("avd:").ok_or("That phone isn't connected any more.")?;
        let mut child = command(emulator).args(["-avd", name, "-no-window", "-no-boot-anim", "-no-audio"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| format!("The emulator didn't start: {error}"))?;
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(240) {
            std::thread::sleep(Duration::from_secs(2));
            if let Ok(Some(_)) = child.try_wait() { return Err("The emulator closed while it started. Android Studio's Device Manager says why.".into()) }
            let Some(on) = self.phones().into_iter().find(|one| one.on && one.kind == Kind::Android && one.name == phone.name) else { continue };
            if self.adb(&on.id, &["shell", "getprop", "sys.boot_completed"]).is_ok_and(|said| said.starts_with(b"1")) { return Ok(on) }
        }
        Err("The emulator took too long to start.".into())
    }

    pub fn stop(&self, phone: &Phone) -> Result<(), String> {
        match phone.kind { Kind::Apple => self.simctl(&["shutdown", &phone.id]), Kind::Android => self.adb(&phone.id, &["emu", "kill"]) }.map(drop)
    }

    /// Light or dark.
    pub fn dark(&self, phone: &Phone, on: bool) -> Result<(), String> {
        match phone.kind {
            Kind::Apple => self.simctl(&["ui", &phone.id, "appearance", if on { "dark" } else { "light" }]),
            Kind::Android => self.adb(&phone.id, &["shell", "cmd", "uimode", "night", if on { "yes" } else { "no" }]),
        }.map(drop)
    }

    pub fn is_dark(&self, phone: &Phone) -> bool {
        match phone.kind {
            Kind::Apple => self.simctl(&["ui", &phone.id, "appearance"]).is_ok_and(|said| said.starts_with(b"dark")),
            Kind::Android => self.adb(&phone.id, &["shell", "cmd", "uimode", "night"]).is_ok_and(|said| String::from_utf8_lossy(&said).contains("yes")),
        }
    }

    /// Opens a link, or installs an app's file and starts it.
    pub fn open(&self, phone: &Phone, what: &str) -> Result<String, String> {
        let what = what.trim();
        let file = Path::new(what.strip_prefix("file://").unwrap_or(what));
        let is_app = file.extension().is_some_and(|end| end == "app" || end == "apk");
        if !is_app {
            let link = if what.contains("://") { what.to_string() } else if what.contains(['.', ':']) && !what.contains(' ') { format!("{}{what}", if what.starts_with("localhost") || what.starts_with("127.") { "http://" } else { "https://" }) } else { return Err("Give a link, or the full path of an .app or .apk.".into()) };
            match phone.kind {
                Kind::Apple => self.simctl(&["openurl", &phone.id, &link])?,
                // The phone's shell reads it once more.
                Kind::Android => self.adb(&phone.id, &["shell", "am", "start", "-a", "android.intent.action.VIEW", "-d", &quoted(&link)])?,
            };
            return Ok(format!("Opened {link}."));
        }
        if !file.is_absolute() || !file.exists() { return Err(format!("There is no {} on this computer. Give its full path.", file.display())) }
        let name = file.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let path = file.to_string_lossy();
        match phone.kind {
            Kind::Apple => {
                self.simctl(&["install", &phone.id, &path])?;
                let id = run(command("/usr/libexec/PlistBuddy").args(["-c", "Print CFBundleIdentifier"]).arg(file.join("Info.plist")), Duration::from_secs(10))?;
                self.simctl(&["launch", "--terminate-running-process", &phone.id, String::from_utf8_lossy(&id).trim()])?;
                Ok(format!("Installed {name} and started it."))
            }
            Kind::Android => { self.adb(&phone.id, &["install", "-r", &path])?; Ok(format!("Installed {name}. Tap it on the phone to start it.")) }
        }
    }

    /// Its screen from now on, and the way to touch it.
    pub fn screen(&self, phone: &Phone, wide: u32, hear: impl Fn(Seen) + Send + 'static) -> Result<Screen, String> {
        let hear: Hear = Arc::new(Mutex::new(Box::new(hear)));
        match phone.kind { Kind::Apple => self.watch_apple(phone, wide, hear), Kind::Android => self.watch_android(phone, wide, hear) }
    }

    fn watch_apple(&self, phone: &Phone, wide: u32, hear: Hear) -> Result<Screen, String> {
        let developer = self.developer.as_ref().ok_or("Xcode isn't on this computer.")?;
        let me = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut child = command(me).arg(SCREEN).arg(&phone.id).arg(developer).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|error| error.to_string())?;
        let (mut write, mut read, mut complaints) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let (send, hears) = mpsc::channel::<Touch>();
        let paste = { let (tools, id) = (self.clone(), phone.id.clone()); move |words: &str| tools.pasteboard(&id, words) };
        std::thread::spawn(move || for touch in hears { for line in lines(&touch, &paste) { if write.write_all(line.as_bytes()).and_then(|()| write.flush()).is_err() { return } } });
        let _ = send.send(Touch::Wide(wide));
        std::thread::spawn(move || {
            while let Some(frame) = frame(&mut read) { say(&hear, Seen::Frame(frame)); }
            let mut said = String::new();
            let _ = complaints.read_to_string(&mut said);
            let said = said.lines().next().unwrap_or_default().trim().to_string();
            say(&hear, Seen::Gone(if said.is_empty() { "The simulator's screen can't be shown any more.".into() } else { said }));
        });
        Ok(Screen { say: send, child: Some(child), over: Arc::default() })
    }

    fn pasteboard(&self, id: &str, words: &str) -> bool {
        let Some(developer) = &self.developer else { return false };
        let Ok(mut child) = command(developer.join("usr/bin/simctl")).env("DEVELOPER_DIR", developer).args(["pbcopy", id]).env("LC_ALL", "en_US.UTF-8").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
        child.stdin.take().is_some_and(|mut into| into.write_all(words.as_bytes()).is_ok()) && child.wait().is_ok_and(|done| done.success())
    }

    fn watch_android(&self, phone: &Phone, wide: u32, hear: Hear) -> Result<Screen, String> {
        let adb = self.adb.clone().ok_or("Android's tools aren't on this computer.")?;
        // Touches go into one shell that stays open: starting one for each is slow.
        let mut child = command(&adb).args(["-s", &phone.id, "shell"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|error| error.to_string())?;
        let mut write = child.stdin.take().expect("piped");
        let (send, hears) = mpsc::channel::<Touch>();
        let over = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let most = Arc::new(std::sync::atomic::AtomicU32::new(wide.max(120)));
        let size = Arc::new(Mutex::new((1080u32, 2400u32)));
        let touched = Arc::new(Mutex::new(Instant::now()));
        {
            let (size, most, touched) = (size.clone(), most.clone(), touched.clone());
            std::thread::spawn(move || {
                let mut began = None;
                for touch in hears {
                    if let Touch::Wide(wide) = touch { most.store(wide.max(120), std::sync::atomic::Ordering::Relaxed); continue }
                    *touched.lock().unwrap_or_else(|gone| gone.into_inner()) = Instant::now();
                    let size = *size.lock().unwrap_or_else(|gone| gone.into_inner());
                    let Some(line) = spoken(&touch, size, &mut began) else { continue };
                    if write.write_all(line.as_bytes()).and_then(|()| write.flush()).is_err() { return }
                }
            });
        }
        let (id, over_too) = (phone.id.clone(), over.clone());
        std::thread::spawn(move || {
            let (mut before, mut missed) = (0u64, 0);
            while !over_too.load(std::sync::atomic::Ordering::Relaxed) {
                let shot = run(command(&adb).args(["-s", &id, "exec-out", "screencap"]), Duration::from_secs(10)).ok().and_then(|raw| raw_picture(&raw).map(|(wide, tall, pixels)| (wide, tall, pixels.to_vec())));
                let Some((wide, tall, pixels)) = shot else {
                    missed += 1;
                    if missed > 4 { return say(&hear, Seen::Gone("The phone doesn't answer any more.".into())) }
                    std::thread::sleep(Duration::from_millis(400));
                    continue;
                };
                missed = 0;
                *size.lock().unwrap_or_else(|gone| gone.into_inner()) = (wide, tall);
                let now = { use std::hash::{Hash, Hasher}; let mut hash = std::hash::DefaultHasher::new(); pixels.hash(&mut hash); hash.finish() };
                if now != before {
                    before = now;
                    let most = most.load(std::sync::atomic::Ordering::Relaxed);
                    let Some(picture) = image::RgbaImage::from_raw(wide, tall, pixels) else { continue };
                    let picture = if wide > most { image::imageops::thumbnail(&picture, most, (tall * most / wide).max(1)) } else { picture };
                    say(&hear, Seen::Frame(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height())));
                }
                // Nothing happens on its own for long: it looks less often then.
                let quiet = touched.lock().unwrap_or_else(|gone| gone.into_inner()).elapsed();
                std::thread::sleep(Duration::from_millis(if quiet < Duration::from_secs(3) { 20 } else { 250 }));
            }
        });
        Ok(Screen { say: send, child: Some(child), over })
    }
}

type Hear = Arc<Mutex<Box<dyn Fn(Seen) + Send>>>;
fn say(hear: &Hear, seen: Seen) { hear.lock().unwrap_or_else(|gone| gone.into_inner())(seen) }

/// Runs a tool until it is done, and gives what it wrote.
fn run(command: &mut std::process::Command, patience: Duration) -> Result<Vec<u8>, String> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|error| error.to_string())?;
    let (mut out, mut wrong) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
    let reading = std::thread::spawn(move || { let mut all = Vec::new(); let _ = out.read_to_end(&mut all); all });
    let complaints = std::thread::spawn(move || { let mut all = String::new(); let _ = wrong.read_to_string(&mut all); all });
    let began = Instant::now();
    let done = loop {
        match child.try_wait() {
            Ok(Some(done)) => break done,
            Ok(None) if began.elapsed() < patience => std::thread::sleep(Duration::from_millis(if began.elapsed().as_millis() < 400 { 5 } else { 60 })),
            _ => { let _ = child.kill(); let _ = child.wait(); return Err("It took too long to answer.".into()) }
        }
    };
    let (out, wrong) = (reading.join().unwrap_or_default(), complaints.join().unwrap_or_default());
    if done.success() { return Ok(out) }
    let said = if wrong.trim().is_empty() { String::from_utf8_lossy(&out).into_owned() } else { wrong };
    // simctl's last line is the one that says what is wrong.
    Err(said.lines().map(str::trim).rfind(|line| !line.is_empty()).unwrap_or("It didn't work.").chars().take(240).collect())
}

fn quoted(words: &str) -> String { format!("'{}'", words.replace('\'', "'\\''")) }

/// Simulators of phones and tablets, the newest system first.
fn simulators(said: &Value) -> Vec<Phone> {
    let mut all: Vec<((u32, u32), Phone)> = Vec::new();
    for (runtime, devices) in said["devices"].as_object().into_iter().flatten() {
        let Some(version) = runtime.rsplit('.').next().and_then(|name| name.strip_prefix("iOS-")) else { continue };
        let mut numbers = version.split('-').map(|part| part.parse().unwrap_or(0));
        let order = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        for one in devices.as_array().into_iter().flatten().filter(|one| one["isAvailable"] != false) {
            let (Some(id), Some(name)) = (one["udid"].as_str(), one["name"].as_str()) else { continue };
            all.push((order, Phone { id: id.into(), name: name.into(), system: format!("iOS {}", version.replace('-', ".")), kind: Kind::Apple, tablet: name.starts_with("iPad"), on: one["state"] == "Booted", real: false }));
        }
    }
    all.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.tablet.cmp(&y.tablet)));
    all.into_iter().map(|(_, phone)| phone).collect()
}

/// `adb devices -l`: what is connected and lets us in.
fn plugged(said: &str) -> Vec<Phone> {
    said.lines().skip(1).filter_map(|line| {
        let mut parts = line.split_whitespace();
        let (id, state) = (parts.next()?, parts.next()?);
        if state != "device" { return None }
        let model = parts.find_map(|part| part.strip_prefix("model:")).unwrap_or(id).replace('_', " ");
        Some(Phone { id: id.into(), name: model, system: "Android".into(), kind: Kind::Android, tablet: false, on: true, real: !id.starts_with("emulator-") })
    }).collect()
}

/// `screencap` without a format: wide, tall, the kind of pixels, on newer
/// systems the colours too, then the pixels.
fn raw_picture(raw: &[u8]) -> Option<(u32, u32, &[u8])> {
    let number = |at: usize| Some(u32::from_le_bytes(raw.get(at..at + 4)?.try_into().ok()?));
    let (wide, tall) = (number(0)?, number(4)?);
    let size = (wide as usize).checked_mul(tall as usize)?.checked_mul(4)?;
    let head = raw.len().checked_sub(size)?;
    (size > 0 && (head == 12 || head == 16)).then(|| (wide, tall, &raw[head..]))
}

/// One picture from a simulator's screen.
fn frame(from: &mut impl Read) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let mut head = [0; 8];
    from.read_exact(&mut head).ok()?;
    let [wide, tall] = [0, 4].map(|at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]));
    if wide == 0 || tall == 0 || wide > 8_000 || tall > 8_000 { return None }
    let mut picture = SharedPixelBuffer::<Rgba8Pixel>::new(wide, tall);
    from.read_exact(picture.make_mut_bytes()).ok()?;
    Some(picture)
}

pub enum Seen { Frame(SharedPixelBuffer<Rgba8Pixel>), Gone(String) }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button { Home, Lock, Back, Recents }

#[derive(Debug, Clone, PartialEq)]
pub enum Touch {
    /// Where, as shares of the screen.
    Down(f32, f32), Move(f32, f32), Up(f32, f32),
    Press(Button),
    Type(String),
    /// Its number on a USB keyboard, and on Android.
    Key(u8, u8),
    Rest(Duration),
    /// How many pixels wide its pictures have to be.
    Wide(u32),
}

/// What a simulator's screen is told, a line each.
fn lines(touch: &Touch, paste: &dyn Fn(&str) -> bool) -> Vec<String> {
    let stroke = |code: u8, held: Option<u8>| {
        let mut all = vec![format!("key {code} 1\n"), format!("key {code} 2\n")];
        if let Some(held) = held { all.insert(0, format!("key {held} 1\n")); all.push(format!("key {held} 2\n")); }
        all
    };
    match touch {
        Touch::Down(x, y) => vec![format!("touch 0 {x} {y}\n")],
        Touch::Move(x, y) => vec![format!("touch 1 {x} {y}\n")],
        Touch::Up(x, y) => vec![format!("touch 2 {x} {y}\n")],
        Touch::Press(Button::Home | Button::Back | Button::Recents) => vec!["button 0\n".into()],
        Touch::Press(Button::Lock) => vec!["button 1\n".into()],
        Touch::Key(code, _) => stroke(*code, None),
        Touch::Wide(wide) => vec![format!("wide {wide}\n")],
        Touch::Rest(time) => { std::thread::sleep(*time); Vec::new() }
        Touch::Type(words) => {
            const SHIFT: u8 = 225;
            const COMMAND: u8 = 227;
            const V: u8 = 25;
            let keys: Option<Vec<_>> = words.chars().map(keys::key).collect();
            match keys {
                Some(keys) => keys.into_iter().flat_map(|(code, shift)| stroke(code, shift.then_some(SHIFT))).collect(),
                // Letters that aren't on that keyboard come from its clipboard.
                None => if paste(words) { stroke(V, Some(COMMAND)) } else { Vec::new() },
            }
        }
    }
}

/// What an Android phone's shell is told. It has no touch that lasts, so one
/// is told when it ends: a tap, a long press or a swipe.
fn spoken(touch: &Touch, (wide, tall): (u32, u32), began: &mut Option<(f32, f32, Instant)>) -> Option<String> {
    let at = |x: f32, y: f32| ((x.clamp(0.0, 1.0) * wide as f32) as u32, (y.clamp(0.0, 1.0) * tall as f32) as u32);
    Some(match touch {
        Touch::Down(x, y) => { *began = Some((*x, *y, Instant::now())); return None }
        Touch::Up(x, y) => {
            let (from_x, from_y, when) = began.take()?;
            let (from, to, time) = (at(from_x, from_y), at(*x, *y), when.elapsed().as_millis().clamp(40, 4_000));
            let still = from.0.abs_diff(to.0) + from.1.abs_diff(to.1) < wide / 60;
            if still && time < 400 { format!("input tap {} {}\n", to.0, to.1) } else { format!("input swipe {} {} {} {} {time}\n", from.0, from.1, if still { from.0 } else { to.0 }, if still { from.1 } else { to.1 }) }
        }
        Touch::Press(button) => format!("input keyevent {}\n", match button { Button::Home => 3, Button::Back => 4, Button::Lock => 26, Button::Recents => 187 }),
        Touch::Key(_, code) => format!("input keyevent {code}\n"),
        Touch::Type(words) => match words.as_str() {
            "\n" => "input keyevent 66\n".into(),
            "\u{8}" => "input keyevent 67\n".into(),
            _ => format!("input text {}\n", quoted(&words.replace(' ', "%s").replace(['\n', '\r'], "%s"))),
        },
        Touch::Rest(time) => { std::thread::sleep(*time); return None }
        Touch::Move(..) | Touch::Wide(_) => return None,
    })
}

/// A phone's screen while it is shown. It ends with this.
pub struct Screen { say: mpsc::Sender<Touch>, child: Option<Child>, over: Arc<std::sync::atomic::AtomicBool> }

impl Screen {
    pub fn tell(&self, touch: Touch) { let _ = self.say.send(touch); }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.over.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(mut child) = self.child.take() { let _ = child.kill(); std::thread::spawn(move || child.wait()); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_phones_and_tablets_and_the_newest_first() {
        let one = |name: &str, state: &str| json!({ "udid": name, "name": name, "state": state, "isAvailable": true });
        let said = json!({ "devices": {
            "com.apple.CoreSimulator.SimRuntime.iOS-18-6": [one("iPhone 16", "Booted")],
            "com.apple.CoreSimulator.SimRuntime.iOS-26-1": [one("iPad Air", "Shutdown"), one("iPhone 17", "Shutdown")],
            "com.apple.CoreSimulator.SimRuntime.watchOS-26-1": [one("Watch", "Shutdown")],
        } });
        let all = simulators(&said);
        assert_eq!(all.iter().map(|one| (one.name.as_str(), one.system.as_str(), one.on, one.tablet)).collect::<Vec<_>>(), [("iPhone 17", "iOS 26.1", false, false), ("iPad Air", "iOS 26.1", false, true), ("iPhone 16", "iOS 18.6", true, false)]);
    }

    #[test]
    fn android_phones_that_let_us_in() {
        let all = plugged("List of devices attached\nemulator-5554 device product:sdk model:sdk_gphone64_x86_64 device:emu\nR58M unauthorized usb:1\n28111FD device usb:1 product:oriole model:Pixel_6\n\n");
        assert_eq!(all.iter().map(|one| (one.id.as_str(), one.name.as_str(), one.real)).collect::<Vec<_>>(), [("emulator-5554", "sdk gphone64 x86 64", false), ("28111FD", "Pixel 6", true)]);
    }

    #[test]
    fn a_raw_picture_has_a_short_or_a_long_head() {
        let picture = |head: usize| { let mut raw = vec![0; head + 2 * 3 * 4]; (raw[0], raw[4], raw[head]) = (2, 3, 9); raw };
        for head in [12, 16] { let raw = picture(head); let (wide, tall, pixels) = raw_picture(&raw).unwrap(); assert_eq!((wide, tall, pixels.len(), pixels[0]), (2, 3, 24, 9)); }
        assert!(raw_picture(&picture(20)).is_none() && raw_picture(&[1, 0]).is_none());
    }

    #[test]
    fn a_touch_is_a_tap_a_press_or_a_swipe() {
        let mut began = None;
        let mut say = |touch: Touch| spoken(&touch, (1000, 2000), &mut began);
        assert_eq!(say(Touch::Down(0.5, 0.5)), None);
        assert_eq!(say(Touch::Up(0.5, 0.5)).unwrap(), "input tap 500 1000\n");
        say(Touch::Down(0.5, 0.9));
        assert!(say(Touch::Up(0.5, 0.2)).unwrap().starts_with("input swipe 500 1800 500 400 "));
        assert_eq!(say(Touch::Up(0.1, 0.1)), None, "it never began");
        assert_eq!(say(Touch::Type("it's 5%".into())).unwrap(), "input text 'it'\\''s%s5%'\n");
    }

    #[test]
    fn other_letters_are_pasted() {
        let pasted = Mutex::new(String::new());
        let paste = |words: &str| { *pasted.lock().unwrap() = words.into(); true };
        assert_eq!(lines(&Touch::Type("Ab".into()), &paste).concat(), "key 225 1\nkey 4 1\nkey 4 2\nkey 225 2\nkey 5 1\nkey 5 2\n");
        assert_eq!(lines(&Touch::Type("café".into()), &paste).concat(), "key 227 1\nkey 25 1\nkey 25 2\nkey 227 2\n");
        assert_eq!(*pasted.lock().unwrap(), "café");
    }
}
