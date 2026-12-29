// The beat that spinners and the like move on. A turning circle that asks for
// every frame has the whole window drawn 60 times a second for as long as an
// agent works; at this pace it looks the same and costs a third.

use std::cell::{Cell, OnceCell};
use std::time::{Duration, Instant};

use kontinue_ui::{MainWindow, Motion};
use slint::{ComponentHandle, Global, Timer, TimerMode, Weak};

const BEAT: Duration = Duration::from_millis(50);

thread_local! {
    static WINDOW: OnceCell<Weak<MainWindow>> = const { OnceCell::new() };
    static TIMER: Timer = Timer::default();
    /// Something on screen asked for the time since the last beat.
    static WATCHED: Cell<bool> = const { Cell::new(false) };
}

pub fn wire(window: &MainWindow) {
    let began = Instant::now();
    WINDOW.with(|kept| drop(kept.set(window.as_weak())));
    Motion::get(window).on_at(move |_| {
        WATCHED.set(true);
        TIMER.with(|timer| if !timer.running() { timer.start(TimerMode::Repeated, BEAT, beat) });
        began.elapsed().as_millis() as f32
    });
}

fn beat() {
    if !WATCHED.replace(false) { return TIMER.with(Timer::stop) }
    let Some(window) = WINDOW.with(|kept| kept.get().and_then(Weak::upgrade)) else { return };
    let motion = Motion::get(&window);
    motion.set_beat(motion.get_beat().wrapping_add(1));
}

/// The window is drawn anyway, for new words: what moves goes along with that,
/// and its own next beat waits.
pub fn along() {
    TIMER.with(|timer| if timer.running() && WATCHED.get() {
        beat();
        timer.restart();
    });
}
