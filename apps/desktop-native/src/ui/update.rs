// New versions in the window: when to look, what Settings says about it, and
// starting the app again. The work itself is in src/update.rs.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use engine::device::settings;
use kontinue_ui::Work;
use slint::ComponentHandle;

use super::settings::{later, news};
use super::{App, MainWindow, Question};
use crate::update::{self, State};

/// Once the window has had time to settle, then a few times a day.
const FIRST: Duration = Duration::from_secs(15);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

static AGAIN: AtomicBool = AtomicBool::new(false);

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static LOOKS: slint::Timer = slint::Timer::default();
}

/// Whether the app should start again once it has quit.
pub fn again() -> bool { AGAIN.load(Ordering::Relaxed) }

fn set(window: &MainWindow, state: State) {
    let version = match &state { State::Found(one) | State::Getting(one, _) => one.version.clone(), State::Ready(version) => version.clone(), _ => String::new() };
    let app = window.global::<App>();
    app.set_update(version.into());
    app.set_update_ready(matches!(state, State::Ready(_)));
    STATE.set(state.clone());
    news(window, state);
}

/// Asks for the newest version. `quietly`: nobody asked, so nothing is said when it can't be reached.
pub fn look(window: &MainWindow, quietly: bool) {
    if STATE.with_borrow(|state| matches!(state, State::Checking | State::Getting(..) | State::Ready(_))) { return }
    let before = STATE.with_borrow(Clone::clone);
    if !quietly { set(window, State::Checking) }
    later(window, update::look(), move |window, found| {
        let state = if quietly && matches!(found, State::Failed(_)) { before } else { found };
        let install = matches!(state, State::Found(_)) && settings::read().text("updates") == "install" && update::can();
        set(window, state);
        if install { get(window) }
    });
}

/// Downloads the version that was found and puts it in place.
pub fn get(window: &MainWindow) {
    let Some(release) = STATE.with_borrow(|state| if let State::Found(one) = state { Some(one.clone()) } else { None }) else { return };
    if !update::can() { return super::open_link(crate::links::to("changelog")) }
    set(window, State::Getting(release.clone(), 0.0));
    let (weak, one) = (window.as_weak(), release.clone());
    let mut shown = 0.0;
    let progress = move |share: f32| {
        if share - shown < 0.02 && share < 1.0 { return }
        shown = share;
        let one = one.clone();
        let _ = weak.upgrade_in_event_loop(move |window| set(&window, State::Getting(one, share)));
    };
    let version = release.version.clone();
    later(window, update::get(release, progress), move |window, done| match done {
        Ok(()) => set(window, State::Ready(version)),
        Err(error) => { tracing::warn!(%error, "the update stopped"); set(window, State::Failed(error.to_string())) }
    });
}

/// Quits and starts again; asks first while agents are at work.
pub fn restart(window: &MainWindow) {
    let working = window.global::<Work>().get_running();
    if working == 0 { AGAIN.store(true, Ordering::Relaxed); let _ = slint::quit_event_loop(); return }
    let about = if working == 1 { "A thread is still working. Restarting stops it.".to_string() } else { format!("{working} threads are still working. Restarting stops them.") };
    super::confirm(window, Question { title: "Restart Kontinue AI?".into(), about, action: "Restart".into(), danger: true, ..Question::default() }, |_| {
        AGAIN.store(true, Ordering::Relaxed);
        let _ = slint::quit_event_loop();
    });
}

pub fn wire(window: &MainWindow) {
    let app = window.global::<App>();
    app.set_version(update::version().into());
    macro_rules! on {
        ($callback:ident, |$window:ident| $body:expr) => {{ let weak = window.as_weak(); app.$callback(move || if let Some($window) = weak.upgrade() { $body }); }};
    }
    on!(on_look_for_update, |window| { super::settings::open(&window, "general"); look(&window, false) });
    on!(on_restart, |window| restart(&window));
    if cfg!(any(debug_assertions, feature = "drive")) && std::env::var_os("KONTINUE_DRIVE").is_some() { return }
    let weak = window.as_weak();
    slint::Timer::single_shot(FIRST, move || {
        let quiet = |window: &MainWindow| if settings::read().text("updates") != "off" { look(window, true) };
        if let Some(window) = weak.upgrade() { quiet(&window) }
        LOOKS.with(|looks| looks.start(slint::TimerMode::Repeated, EVERY, move || if let Some(window) = weak.upgrade() { quiet(&window) }));
    });
}
