// Task reminders on this computer, while Kontinue is open. Your account sends
// its own by email and to your phone.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use engine::device::settings;
use slint::{Timer, TimerMode};

use crate::tasks::{Task, to_remind};
use crate::when;

/// The old app keeps them in the same place, so nothing is told twice.
const SENT: &str = "kontinue.taskReminders.sent";
const KEPT: usize = 400;
/// A computer that slept looks again this soon after it wakes.
const LOOK: f64 = 60_000.0;

thread_local! {
    static TASKS: RefCell<Vec<Task>> = const { RefCell::new(Vec::new()) };
    static TIMER: Timer = Timer::default();
}

/// Your tasks, or none when you signed out.
pub fn heard(tasks: &[Task]) {
    TASKS.with(|kept| *kept.borrow_mut() = tasks.to_vec());
    check();
}

/// Tells what is due, and waits for the next.
pub fn check() {
    let all = settings::read();
    if !all.flag("taskReminders") { return TIMER.with(Timer::stop) }
    let (store, now) = (engine::device::store(), when::now());
    let mut sent: HashMap<String, f64> = store.get(SENT).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    TASKS.with_borrow(|tasks| {
        let (due, next) = to_remind(tasks, now, &sent);
        let names: Vec<String> = due.iter().map(|(name, _)| name.clone()).collect();
        for (_, task) in due { crate::notify::show(&task.title, &task.reminded()) }
        if !names.is_empty() {
            sent.extend(names.into_iter().map(|name| (name, now)));
            let mut newest: Vec<(String, f64)> = sent.into_iter().collect();
            newest.sort_by(|a, b| b.1.total_cmp(&a.1));
            newest.truncate(KEPT);
            store.set(SENT, serde_json::to_string(&newest.into_iter().collect::<HashMap<_, _>>()).unwrap_or_default());
            if all.flag("notificationSound") {
                let name = all.text("notificationSoundName").to_string();
                std::thread::spawn(move || if let Err(error) = engine::settings_info::play_sound(name) { tracing::debug!(%error, "no sound") });
            }
        }
        TIMER.with(|timer| match next {
            Some(next) => timer.start(TimerMode::SingleShot, Duration::from_millis((next - now).clamp(500.0, LOOK) as u64), check),
            None => timer.stop(),
        });
    });
}
