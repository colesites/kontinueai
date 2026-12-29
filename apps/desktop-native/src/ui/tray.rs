// The icon in the menu bar or system tray: what your agents are doing, and a
// way back when the window is closed.

use std::cell::{Cell, RefCell};

use kontinue_ui::{Tray, TrayThread};
use slint::{CloseRequestResponse, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use super::{App, MainWindow, Over, Page, Question, model};
use crate::work::{Do, view::Mood};
use engine::device::settings;

const MAC: bool = cfg!(target_os = "macos");
/// Some Linux desktops show no tray, and then a hidden window would be lost.
const HIDES: bool = !cfg!(target_os = "linux");
const SIDE: u32 = 44;
const NEEDS: [u8; 3] = [0xf2, 0xb8, 0x4b];
const LIVE: [u8; 3] = [0x3e, 0x96, 0xff];

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
    static BUSY: RefCell<Vec<(String, String, Mood)>> = const { RefCell::new(Vec::new()) };
    /// The dot it has now. Nothing is drawn again for the same one.
    static DOT: Cell<Option<Option<[u8; 3]>>> = const { Cell::new(None) };
}

/// Kontinue's face in one colour, with a dot in its corner when agents are at it.
fn face(ink: u8, dot: Option<[u8; 3]>) -> Option<Image> {
    let mask = image::load_from_memory(include_bytes!("../../assets/logos/kontinue.png")).ok()?.to_rgba8();
    let wide = SIDE - 4;
    let tall = wide * mask.height() / mask.width();
    let small = image::imageops::resize(&mask, wide, tall, image::imageops::FilterType::Lanczos3);
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(SIDE, SIDE);
    let (left, top) = ((SIDE - wide) / 2, (SIDE - tall) / 2);
    let (middle, radius, gap) = (SIDE as f32 - 6.5, 6.0, 2.0);
    for (at, pixel) in out.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (at as u32 % SIDE, at as u32 / SIDE);
        let mut alpha = if (left..left + wide).contains(&x) && (top..top + tall).contains(&y) { small.get_pixel(x - left, y - top)[3] as f32 / 255.0 } else { 0.0 };
        let mut colour = [ink; 3];
        if let Some(dot) = dot {
            let far = (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - middle);
            // A ring of nothing keeps the dot off the face.
            alpha *= (far - radius - gap + 0.5).clamp(0.0, 1.0);
            let inside = (radius + 0.5 - far).clamp(0.0, 1.0);
            if inside > 0.0 { (alpha, colour) = (inside, dot) }
        }
        *pixel = Rgba8Pixel { r: colour[0], g: colour[1], b: colour[2], a: (alpha * 255.0).round() as u8 };
    }
    Some(Image::from_rgba8(out))
}

fn draw(tray: &Tray) {
    let dot = BUSY.with_borrow(|busy| if busy.iter().any(|one| one.2 == Mood::Needs) { Some(NEEDS) } else if busy.is_empty() { None } else { Some(LIVE) });
    if DOT.replace(Some(dot)) == Some(dot) { return }
    if let (Some(light), Some(dark)) = (face(0xff, dot), face(0x00, dot)) {
        tray.set_on_dark(light);
        tray.set_on_light(dark);
    }
}

/// The threads at work or waiting for you, with their titles.
pub fn busy(now: Vec<(String, String, Mood)>) {
    if BUSY.with_borrow(|shown| *shown == now) { return }
    BUSY.set(now);
    TRAY.with_borrow(|tray| if let Some(tray) = tray {
        let some = |mood: Mood| BUSY.with_borrow(|busy| model(busy.iter().filter(|one| one.2 == mood).map(|one| TrayThread { id: one.0.clone().into(), title: short(&one.1).into() }).collect::<Vec<_>>()));
        tray.set_waiting(some(Mood::Needs));
        tray.set_working(some(Mood::Working));
        draw(tray);
    });
}

/// A menu gets as wide as its longest line.
fn short(title: &str) -> String {
    match title.char_indices().nth(48) { Some((end, _)) => format!("{}…", title[..end].trim_end()), None if title.is_empty() => "New thread".into(), None => title.into() }
}

pub fn ready(ready: bool) { TRAY.with_borrow(|tray| if let Some(tray) = tray { tray.set_ready(ready) }) }

/// Shows or hides it, as the setting says.
pub fn apply() {
    TRAY.with_borrow(|tray| if let Some(tray) = tray {
        let done = if settings::read().flag("trayIcon") { tray.show() } else { tray.hide() };
        if let Err(error) = done { tracing::warn!(%error, "the tray icon stays as it was") }
    });
}

fn stays() -> bool { HIDES && TRAY.with_borrow(Option::is_some) && settings::read().flag("trayIcon") }

/// Quits, but asks first while agents are at work: they would stop.
pub fn leave(window: &MainWindow) {
    let working = BUSY.with_borrow(|busy| busy.iter().filter(|one| one.2 == Mood::Working).count());
    if working == 0 { let _ = slint::quit_event_loop(); return }
    super::forward(window);
    let about = if working == 1 { "A thread is still working. Quitting stops it.".to_string() } else { format!("{working} threads are still working. Quitting stops them.") };
    let about = if stays() { format!("{about} Close the window instead to let {} finish.", if working == 1 { "it" } else { "them" }) } else { about };
    super::confirm(window, Question { title: "Quit Kontinue AI?".into(), about, action: "Quit".into(), danger: true, ..Question::default() }, |_| drop(slint::quit_event_loop()));
}

fn close(window: &MainWindow) -> CloseRequestResponse {
    if !stays() { leave(window); return CloseRequestResponse::KeepWindowShown }
    if !window.window().is_fullscreen() { return CloseRequestResponse::HideWindow }
    // Hidden while it fills the screen, a Mac would leave you on a black one.
    window.window().set_fullscreen(false);
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(900), move || if let Some(window) = weak.upgrade() { let _ = window.hide(); });
    CloseRequestResponse::KeepWindowShown
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.window().on_close_requested(move || weak.upgrade().map_or(CloseRequestResponse::HideWindow, |window| close(&window)));
    let tray = match Tray::new() {
        Ok(tray) => tray,
        Err(error) => return tracing::warn!(%error, "this system has no tray"),
    };
    let weak = window.as_weak();
    tray.on_open(move |id| if let Some(window) = weak.upgrade() {
        super::forward(&window);
        window.global::<App>().set_over(Over::None);
        window.global::<App>().set_page(Page::Work);
        super::places::tell(Do::Open(id.into()));
    });
    let weak = window.as_weak();
    tray.on_run(move |what| if let Some(window) = weak.upgrade() {
        if what == "quit" { return leave(&window) }
        super::forward(&window);
        let app = window.global::<App>();
        match what.as_str() {
            "thread" => { app.set_over(Over::None); app.set_page(Page::Work); super::places::tell(Do::Start(String::new())) }
            "chat" => { app.set_over(Over::None); app.set_page(Page::Chat); app.invoke_new_chat("".into()) }
            _ => {}
        }
    });
    tray.set_ready(window.global::<App>().get_gate() == kontinue_ui::Gate::In);
    draw(&tray);
    TRAY.set(Some(tray));
    apply();
}

/// The icon as it is on a dark bar and a light one, eight times as large.
#[cfg(any(debug_assertions, feature = "drive"))]
pub fn picture(file: &std::path::Path) -> std::io::Result<()> {
    let dot = DOT.get().flatten();
    let looks: Vec<_> = [(0xff, 0x24_u8), (0x00, 0xe8)].into_iter().flat_map(|(ink, bar)| [None, dot.or(Some(NEEDS))].map(|dot| (face(ink, dot).and_then(|image| image.to_rgba8()), bar))).collect();
    let mut out = format!("P6\n{} {}\n255\n", SIDE * 8 * looks.len() as u32, SIDE * 8).into_bytes();
    for y in 0..SIDE * 8 {
        for (image, bar) in &looks {
            for x in 0..SIDE * 8 {
                let pixel = image.as_ref().map(|image| image.as_slice()[(y / 8 * SIDE + x / 8) as usize]).unwrap_or_default();
                let mix = |ink: u8| ((ink as u32 * pixel.a as u32 + *bar as u32 * (255 - pixel.a as u32)) / 255) as u8;
                out.extend([mix(pixel.r), mix(pixel.g), mix(pixel.b)]);
            }
        }
    }
    std::fs::write(file, out)
}

/// What the setting is called on this system.
pub const NAME: (&str, &str, &str) = if MAC {
    ("Menu bar", "Menu bar icon", "Shows what your agents are doing. With it, closing the window leaves them working.")
} else if HIDES {
    ("System tray", "Tray icon", "Shows what your agents are doing. With it, closing the window leaves them working.")
} else {
    ("System tray", "Tray icon", "Shows what your agents are doing.")
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dot_stands_clear_of_the_face() {
        let at = |image: &Image, x: u32, y: u32| image.to_rgba8().unwrap().as_slice()[(y * SIDE + x) as usize];
        let (plain, busy) = (face(0xff, None).unwrap(), face(0x00, Some(NEEDS)).unwrap());
        assert_eq!((plain.size().width, plain.size().height), (SIDE, SIDE));
        let seen = |image: &Image| image.to_rgba8().unwrap().as_slice().iter().filter(|one| one.a > 200).count();
        assert!(seen(&plain) > 200, "there is a face");
        let dot = at(&busy, SIDE - 7, SIDE - 7);
        assert_eq!([dot.r, dot.g, dot.b, dot.a], [NEEDS[0], NEEDS[1], NEEDS[2], 255]);
        assert_eq!(at(&busy, SIDE - 7, SIDE - 7 - 7).a, 0, "a gap around the dot");
    }

    #[test]
    fn long_titles_are_cut() {
        assert_eq!((short(""), short("Fix the cart")), ("New thread".into(), "Fix the cart".into()));
        assert_eq!(short(&"é".repeat(60)).chars().count(), 49);
    }
}
