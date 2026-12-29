// "Ask about your screen": counts down so you can switch to the app you want,
// takes its picture and what it says, and starts a thread with your question.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use base64::Engine as _;
use kontinue_ui::{App, MainWindow, Over, Page, Snap};
use serde::Deserialize;
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode};

use super::{menus, model, settings};
use crate::attachments::{self, Attachment};
use crate::when;
use crate::work::Do;

const MOST_WORDS: usize = 20_000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Snapshot { image: Option<String>, app: Option<String>, window: Option<String>, tree: String, notes: Vec<String>, taken_at: f64 }

struct Taken { shot: Snapshot, picture: Option<Attachment> }

thread_local! {
    static TAKEN: RefCell<Option<Taken>> = RefCell::default();
    static CLOCK: Timer = Timer::default();
    /// Closing it, or taking another, makes one that still runs worthless.
    static ROUND: Cell<u32> = const { Cell::new(0) };
}

fn read() -> engine::device::settings::Settings { engine::device::settings::read() }

fn wait() -> i32 { read().number("snapshotDelay").clamp(0.0, 60.0) as i32 }

pub fn open(window: &MainWindow) {
    if !read().flag("snapshotsEnabled") {
        settings::open(window, "snapshots");
        return window.global::<App>().set_notice("Turn on Snapshots first.".into());
    }
    let snap = window.global::<Snap>();
    clear(window);
    snap.set_ask("".into());
    snap.set_wait(wait());
    window.global::<App>().set_over(Over::Snapshot);
}

fn clear(window: &MainWindow) {
    let snap = window.global::<Snap>();
    ROUND.set(ROUND.get() + 1);
    CLOCK.with(Timer::stop);
    TAKEN.take();
    snap.set_left(-1);
    snap.set_taken(false);
    snap.set_picture(Image::default());
    snap.set_notes(model(Vec::new()));
}

fn take(window: &MainWindow) {
    clear(window);
    let left = wait();
    window.global::<Snap>().set_left(left);
    if left == 0 { return capture(window) }
    let weak = window.as_weak();
    CLOCK.with(|clock| clock.start(TimerMode::Repeated, Duration::from_secs(1), move || {
        let Some(window) = weak.upgrade() else { return };
        let snap = window.global::<Snap>();
        snap.set_left(snap.get_left() - 1);
        if snap.get_left() <= 0 {
            CLOCK.with(Timer::stop);
            capture(&window);
        }
    }));
}

fn capture(window: &MainWindow) {
    let round = ROUND.get();
    let work = async {
        let shot = engine::snapshot::kode_capture_snapshot(None).await?;
        let shot: Snapshot = serde_json::from_value(serde_json::json!(shot)).map_err(|error| error.to_string())?;
        tokio::task::spawn_blocking(move || {
            let picture = shot.image.as_ref().and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok()).and_then(|bytes| image::load_from_memory(&bytes).ok()).map(image::DynamicImage::into_rgba8);
            let small = picture.as_ref().map(|picture| image::DynamicImage::from(picture.clone()).thumbnail(1100, 1100).into_rgba8());
            let small = small.map(|small| SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(small.as_raw(), small.width(), small.height()));
            let picture = picture.and_then(|picture| attachments::pasted(picture.width() as usize, picture.height() as usize, picture.into_raw()).ok()).map(|picture| picture.called("Snapshot"));
            (Taken { shot, picture }, small)
        }).await.map_err(|error| error.to_string())
    };
    settings::later(window, work, move |window, came: Result<_, String>| {
        if ROUND.get() != round { return }
        let snap = window.global::<Snap>();
        snap.set_left(-1);
        let (taken, small) = match came { Ok(came) => came, Err(problem) => return snap.set_notes(model(vec![problem.into()])) };
        snap.set_picture(small.map(Image::from_rgba8).unwrap_or_default());
        snap.set_about(about(&taken.shot, read().flag("snapshotIncludeTree")).into());
        snap.set_notes(model(taken.shot.notes.iter().map(|note| note.as_str().into()).collect::<Vec<_>>()));
        snap.set_taken(true);
        TAKEN.set(Some(taken));
        super::forward(window);
    });
}

fn place(shot: &Snapshot) -> String {
    let named: Vec<&str> = [&shot.app, &shot.window].into_iter().flatten().map(String::as_str).filter(|name| !name.is_empty()).collect();
    if named.is_empty() { "your screen".into() } else { named.join(", ") }
}

fn about(shot: &Snapshot, tree: bool) -> String {
    let parts = shot.tree.lines().filter(|line| !line.trim().is_empty()).count();
    let mut place = place(shot);
    if place == "your screen" { place = "Your screen".into() }
    if tree && parts > 0 { format!("{place}, with {parts} buttons, fields and labels") } else { place }
}

/// The first message: what you asked, then the screen as text.
fn words(shot: &Snapshot, ask: &str, tree: bool, saved: Option<&str>) -> String {
    let ask = ask.trim();
    let mut lines = vec![if ask.is_empty() { "Look at this screen and tell me what you see.".to_string() } else { ask.to_string() }, String::new(), format!("## Snapshot of {}", place(shot)), format!("Taken {}.", when::exact(shot.taken_at))];
    if let Some(saved) = saved { lines.push(format!("The screenshot is attached and saved at {saved}.")) }
    let seen = shot.tree.trim_end();
    if tree && !seen.trim().is_empty() {
        let cut = seen.char_indices().nth(MOST_WORDS).map_or(seen.to_string(), |(end, _)| format!("{}\n…", &seen[..end]));
        lines.extend([String::new(), "Accessibility tree (role \"label\"):".into(), "```".into(), cut, "```".into()]);
    }
    if !shot.notes.is_empty() {
        lines.push(String::new());
        lines.extend(shot.notes.iter().map(|note| format!("Note: {note}")));
    }
    lines.join("\n")
}

fn start(window: &MainWindow) {
    let Some(taken) = TAKEN.take() else { return };
    let ask = window.global::<Snap>().get_ask().to_string();
    let all = read();
    let (tree, root) = (all.flag("snapshotIncludeTree"), super::work::front_root());
    let (model, mode) = (Some(all.text("snapshotModel").to_string()).filter(|id| !id.is_empty()), all.text("snapshotMode").to_string());
    let saves = all.flag("snapshotSaveImage") && !root.is_empty();
    clear(window);
    window.global::<App>().set_over(Over::None);
    window.global::<App>().set_page(Page::Work);
    let work = async move {
        let Taken { mut shot, picture } = taken;
        let data = shot.image.take().filter(|_| saves);
        let saved = match data {
            Some(data) => tokio::task::spawn_blocking(move || engine::api::save_attachment(root, "snapshot.png".into(), data)).await.ok().and_then(Result::ok),
            None => None,
        };
        (words(&shot, &ask, tree, saved.as_deref()), picture)
    };
    settings::later(window, work, move |_, (text, picture)| super::places::tell(Do::StartNow { text, files: picture.into_iter().collect(), model, mode }));
}

pub fn wire(window: &MainWindow) {
    let snap = window.global::<Snap>();
    let with = |act: fn(&MainWindow)| { let weak = window.as_weak(); move || if let Some(window) = weak.upgrade() { act(&window) } };
    snap.on_take(with(take));
    snap.on_start(with(start));
    snap.on_close(with(|window| { clear(window); window.global::<App>().set_over(Over::None); }));
}

/// In the menu of the message box, when snapshots are on.
pub fn offer() -> Option<kontinue_ui::MenuLineItem> {
    read().flag("snapshotsEnabled").then(|| kontinue_ui::MenuLineItem { note: super::shortcuts::hint("kode.snapshot").into(), ..menus::item("snapshot", "Ask about your screen", menus::Mark::Snapshot) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_becomes_the_first_message() {
        let shot = Snapshot { app: Some("Mail".into()), window: Some("Inbox".into()), tree: "Window \"Inbox\"\n  Button \"Send\"\n".into(), notes: vec!["No picture.".into()], ..Snapshot::default() };
        let said = words(&shot, " Which button sends it? ", true, Some(".kode/attachments/1-snapshot.png"));
        assert!(said.starts_with("Which button sends it?\n\n## Snapshot of Mail, Inbox\nTaken "));
        assert!(said.contains("saved at .kode/attachments/1-snapshot.png.") && said.contains("```\nWindow \"Inbox\"\n  Button \"Send\"\n```") && said.ends_with("Note: No picture."));
        assert_eq!(about(&shot, true), "Mail, Inbox, with 2 buttons, fields and labels");
        assert!(words(&shot, "", false, None).starts_with("Look at this screen") && !words(&shot, "", false, None).contains("```"));
    }
}
