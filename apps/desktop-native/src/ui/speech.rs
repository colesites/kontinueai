// Dictation in a message box, and replies read aloud.

use std::cell::RefCell;
use std::time::Instant;

use kontinue_ui::{Placed, Speech, Talk};
use slint::{ComponentHandle, Model, SharedString, Timer, TimerMode, VecModel};

use super::MainWindow;
use crate::speech::words::{Spot, follow, move_caret, place};
use crate::speech::{self, Dictation, News, Post, read};
use crate::work::view::PaneView;

/// One press of the button, until the last words are in.
struct Session {
    /// Tells news of an older one apart.
    number: u64,
    owner: String,
    /// What the owner showed when it started: it belongs to that thread.
    thread: String,
    dictation: Dictation,
    spot: Spot,
    spoken: String,
    /// The message as it was last seen.
    shown: Option<String>,
    since: Instant,
    clock: Timer,
    /// The loudest since the wave last moved.
    loud: f32,
}

/// Bars in the wave: enough for the widest message box.
const BARS: usize = 160;
const BEAT: std::time::Duration = std::time::Duration::from_millis(60);

#[derive(Default)]
struct Kept { session: Option<Session>, count: u64, post: Option<(tokio::runtime::Handle, Post)>, threads: Vec<(String, String)>, reading: Option<(u64, read::Reading)>, wave: std::rc::Rc<VecModel<f32>> }

thread_local!(static KEPT: RefCell<Kept> = RefCell::default());

fn news(window: &MainWindow, sends: bool) {
    let speech = window.global::<Speech>();
    speech.set_sends(sends);
    speech.set_news(speech.get_news().wrapping_add(1));
}

fn start(window: &MainWindow, owner: &str, anchor: i32, cursor: i32) {
    let speech = window.global::<Speech>();
    let weak = window.as_weak();
    let started = KEPT.with_borrow_mut(|kept| {
        let (runtime, post) = kept.post.clone()?;
        kept.count += 1;
        let number = kept.count;
        let dictation = speech::start(&runtime, post, move |what| drop(weak.upgrade_in_event_loop(move |window| hear(&window, number, what))));
        let (from, to) = (anchor.min(cursor).max(0) as usize, anchor.max(cursor).max(0) as usize);
        let thread = kept.threads.iter().find(|(id, _)| id == owner).map(|(_, thread)| thread.clone()).unwrap_or_default();
        kept.session = Some(Session { number, owner: owner.into(), thread, dictation, spot: Spot { start: from, end: to, settled: String::new() }, spoken: String::new(), shown: None, since: Instant::now(), clock: Timer::default(), loud: 0.0 });
        kept.wave.set_vec(vec![0.0; BARS]);
        Some(())
    });
    if started.is_none() { return }
    speech.set_owner(owner.into());
    speech.set_problem(SharedString::default());
    speech.set_live(true);
    speech.set_time("0:00".into());
    speech.set_sends(false);
    speech.set_talk(Talk::Starting);
}

fn hear(window: &MainWindow, number: u64, what: News) {
    let speech = window.global::<Speech>();
    if !KEPT.with_borrow(|kept| kept.session.as_ref().is_some_and(|session| session.number == number)) { return }
    let spoke = |text: String| KEPT.with_borrow_mut(|kept| if let Some(session) = &mut kept.session { session.spoken = text; });
    match what {
        News::Listening => {
            speech.set_talk(Talk::Listening);
            let weak = window.as_weak();
            KEPT.with_borrow_mut(|kept| if let Some(session) = &mut kept.session {
                session.since = Instant::now();
                let since = session.since;
                session.clock.start(TimerMode::Repeated, BEAT, move || if let Some(window) = weak.upgrade() {
                    let seconds = since.elapsed().as_secs();
                    KEPT.with_borrow_mut(|kept| {
                        let Some(session) = &mut kept.session else { return };
                        push(&kept.wave, std::mem::take(&mut session.loud));
                    });
                    window.global::<Speech>().set_time(format!("{}:{:02}", seconds / 60, seconds % 60).into());
                });
            });
        }
        News::Words(text) => { spoke(text); news(window, false); }
        News::Level(level) => KEPT.with_borrow_mut(|kept| if let Some(session) = &mut kept.session { session.loud = session.loud.max(level); }),
        News::NotLive => speech.set_live(false),
        News::Limit => stop(window),
        News::Ended(result) => {
            let sends = speech.get_sends();
            match result {
                Ok(text) if text.is_empty() => speech.set_problem("Didn't hear anything. Try again closer to the microphone.".into()),
                Ok(text) => spoke(text),
                Err(problem) => speech.set_problem(problem.into()),
            }
            speech.set_talk(Talk::Idle);
            news(window, sends);
        }
    }
}

/// The wave moves on by one bar.
pub fn push(wave: &VecModel<f32>, loud: f32) {
    let last = wave.row_count().saturating_sub(1);
    for at in 0..last {
        let next = wave.row_data(at + 1).unwrap_or_default();
        if wave.row_data(at) != Some(next) { wave.set_row_data(at, next); }
    }
    wave.set_row_data(last, loud.clamp(0.0, 1.0));
}

fn stop(window: &MainWindow) {
    let speech = window.global::<Speech>();
    if speech.get_talk() != Talk::Listening { return }
    KEPT.with_borrow(|kept| if let Some(session) = &kept.session {
        session.clock.stop();
        session.dictation.stop();
    });
    speech.set_talk(Talk::Finishing);
}

/// Stops at once and keeps what is written.
pub fn cancel(window: &MainWindow) {
    if KEPT.with_borrow_mut(|kept| kept.session.take()).is_some() { window.global::<Speech>().set_talk(Talk::Idle); }
}

/// The words so far, in the message as it is now.
fn write(window: &MainWindow, text: &str, anchor: i32, cursor: i32) -> Placed {
    KEPT.with_borrow_mut(|kept| {
        let same = Placed { text: text.into(), anchor, cursor };
        let Some(session) = &mut kept.session else { return same };
        note(session, text);
        let fits = |at: usize| text.is_char_boundary(at);
        if !fits(session.spot.start) || !fits(session.spot.end) || session.spot.start > session.spot.end { return same }
        let was = session.spot.clone();
        let (value, spot, caret) = if session.spoken.is_empty() { (text.to_string(), was.clone(), was.start) } else { place(text, &was, &session.spoken) };
        let moved = |at: i32| if value == text { at } else { move_caret(at.max(0) as usize, &was, &spot, caret).min(value.len()) as i32 };
        let placed = Placed { anchor: moved(anchor), cursor: moved(cursor), text: value.as_str().into() };
        session.spot = spot;
        session.shown = Some(value);
        if window.global::<Speech>().get_talk() == Talk::Idle { kept.session = None; }
        placed
    })
}

fn note(session: &mut Session, text: &str) {
    if let Some(shown) = session.shown.as_deref().filter(|shown| *shown != text) { session.spot = follow(shown, text, session.spot.clone(), &session.spoken); }
    session.shown = Some(text.into());
}

/// Each message box and the thread it writes to. One that shows another thread
/// now, or is gone, ends its dictation.
fn seen(window: &MainWindow, all: Vec<(String, String)>, chat: bool) {
    let over = KEPT.with_borrow_mut(|kept| {
        kept.threads.retain(|(id, _)| (id == "chat") != chat);
        kept.threads.extend(all);
        kept.session.as_ref().is_some_and(|session| (session.owner == "chat") == chat && !kept.threads.iter().any(|(id, thread)| *id == session.owner && *thread == session.thread))
    });
    if over { cancel(window); }
}

pub fn panes(window: &MainWindow, panes: &[PaneView]) {
    let tab = |pane: &PaneView| pane.tabs.iter().find(|tab| tab.active).map(|tab| tab.id.clone()).unwrap_or_default();
    seen(window, panes.iter().map(|pane| (pane.id.clone(), tab(pane))).collect(), false);
}

pub fn chat(window: &MainWindow, id: &str) { seen(window, vec![("chat".into(), id.into())], true); }

pub fn wire(window: &MainWindow, runtime: tokio::runtime::Handle, post: Post) {
    KEPT.with_borrow_mut(|kept| kept.post = Some((runtime, post)));
    let speech = window.global::<Speech>();
    KEPT.with_borrow(|kept| speech.set_wave(kept.wave.clone().into()));
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            speech.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_toggle, |window, owner, anchor, cursor| {
        let speech = window.global::<Speech>();
        let other = speech.get_owner() != owner;
        match speech.get_talk() {
            Talk::Listening if !other => stop(&window),
            Talk::Finishing if !other => {}
            Talk::Starting if !other => cancel(&window),
            _ => { cancel(&window); start(&window, &owner, anchor, cursor) }
        }
    });
    on!(on_send, |window| {
        window.global::<Speech>().set_sends(true);
        match window.global::<Speech>().get_talk() {
            Talk::Starting => { cancel(&window); news(&window, true) }
            _ => stop(&window),
        }
    });
    let weak = window.as_weak();
    speech.on_write(move |text, anchor, cursor| match weak.upgrade() { Some(window) => write(&window, &text, anchor, cursor), None => Placed { text, anchor, cursor } });
    on!(on_edited, |_window, owner, text| KEPT.with_borrow_mut(|kept| if let Some(session) = kept.session.as_mut().filter(|session| session.owner == owner.as_str()) { note(session, &text) }));
    on!(on_dismiss, |window| window.global::<Speech>().set_problem(SharedString::default()));
    on!(on_read, |window, id, text| {
        let speech = window.global::<Speech>();
        // Whatever is read stops first, like pressing it again.
        let was = speech.get_reading();
        KEPT.with_borrow_mut(|kept| drop(kept.reading.take()));
        speech.set_reading(SharedString::default());
        let words = read::plain(&text);
        if !was.is_empty() || words.is_empty() { return }
        let number = KEPT.with_borrow_mut(|kept| { kept.count += 1; kept.count });
        let weak = window.as_weak();
        let done = move || drop(weak.upgrade_in_event_loop(move |window| {
            let mine = KEPT.with_borrow_mut(|kept| kept.reading.take_if(|(at, _)| *at == number)).is_some();
            if mine { window.global::<Speech>().set_reading(SharedString::default()); }
        }));
        match read::Reading::start(&words, done) {
            Ok(reading) => { KEPT.with_borrow_mut(|kept| kept.reading = Some((number, reading))); speech.set_reading(id); }
            Err(problem) => window.global::<super::App>().set_notice(problem.into()),
        }
    });
}
