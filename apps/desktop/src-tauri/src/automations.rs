// Automations: prompts that run on a schedule, each time in a new thread of
// their project, or in the thread of the bot they belong to. They run on this
// computer, where the agent and the files are, by joining the prompt queue
// (schedule.rs).

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use chrono::{DateTime, Datelike, Days, Local, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::sync::Notify;

use crate::device::{self, settings};
use crate::schedule::{self, now_ms};
use crate::{desk, KODE_MODEL_ID};

const KEY: &str = "kontinue.automations";
const BOTS: &str = "kontinue.bots";
const LOOK_EVERY: Duration = Duration::from_secs(20);
const HOUR_MS: f64 = 3_600_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Repeat {
    Hourly,
    Daily,
    Weekdays,
    Weekly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Input {
    name: String,
    prompt: String,
    /// The project's folder; None runs without files.
    project_path: Option<String>,
    model_id: Option<String>,
    mode: String,
    /// The bot whose work this is. It brings its own project, model and mode.
    #[serde(default)]
    bot_id: Option<String>,
    repeat: Repeat,
    /// "HH:MM", local time. Hourly uses the minutes.
    time: String,
    /// Weekly: 0 is Sunday.
    day: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Automation {
    id: String,
    #[serde(flatten)]
    input: Input,
    enabled: bool,
    created_at: f64,
    last_run_at: Option<f64>,
    last_chat_id: Option<String>,
    next_run_at: f64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    Save { id: Option<String>, input: Input },
    Enable { id: String, enabled: bool },
    Remove { id: String },
    RemoveBot { bot_id: String },
}

static CHANGING: Mutex<()> = Mutex::new(());
static CHANGED: LazyLock<Notify> = LazyLock::new(Notify::new);

/// A wall-clock time as a moment. One the clocks skip in spring runs an hour
/// later; one they repeat in autumn runs the first time.
fn moment<Z: TimeZone>(zone: &Z, at: NaiveDateTime) -> Option<DateTime<Z>> {
    zone.from_local_datetime(&at).earliest().or_else(|| zone.from_local_datetime(&(at + TimeDelta::hours(1))).earliest())
}

/// The next time after `from` that fits the schedule.
fn next_run<Z: TimeZone>(zone: &Z, input: &Input, from: f64) -> f64 {
    let time = NaiveTime::parse_from_str(&input.time, "%H:%M").unwrap_or_default();
    let Some(start) = zone.timestamp_millis_opt(from as i64).single() else { return from + HOUR_MS };
    if input.repeat == Repeat::Hourly {
        let hour = from - f64::from(start.minute() * 60 + start.second()) * 1000.0 - f64::from(start.timestamp_subsec_millis());
        let at = hour + f64::from(time.minute()) * 60_000.0;
        return if at > from { at } else { at + HOUR_MS };
    }
    let fits = |day: Weekday| match input.repeat {
        Repeat::Weekly => day.num_days_from_sunday() == input.day,
        Repeat::Weekdays => day.number_from_monday() <= 5,
        _ => true,
    };
    let days = (0..=8).filter_map(|ahead| start.date_naive().checked_add_days(Days::new(ahead)));
    days.filter(|day| fits(day.weekday()))
        .filter_map(|day| moment(zone, day.and_time(time)))
        .map(|at| at.timestamp_millis() as f64)
        .find(|at| *at > from)
        .unwrap_or(from + 24.0 * HOUR_MS)
}

fn changed(mut all: Vec<Automation>, change: Change, now: f64) -> Vec<Automation> {
    match change {
        Change::Save { id, input } => {
            let next_run_at = next_run(&Local, &input, now);
            match all.iter_mut().find(|item| Some(&item.id) == id.as_ref()) {
                Some(item) => (item.input, item.next_run_at) = (input, next_run_at),
                // Deleted while its form was open: saving brings it back.
                None => all.push(Automation {
                    id: id.unwrap_or_else(|| format!("auto-{:016x}", rand::random::<u64>())),
                    input,
                    enabled: true,
                    created_at: now,
                    last_run_at: None,
                    last_chat_id: None,
                    next_run_at,
                }),
            }
        }
        Change::Enable { id, enabled } => {
            if let Some(item) = all.iter_mut().find(|item| item.id == id) {
                item.enabled = enabled;
                item.next_run_at = next_run(&Local, &item.input, now);
            }
        }
        Change::Remove { id } => all.retain(|item| item.id != id),
        Change::RemoveBot { bot_id } => all.retain(|item| item.input.bot_id.as_ref() != Some(&bot_id)),
    }
    all
}

/// Entries that can't be read are skipped, not the whole list.
fn read() -> Vec<Automation> {
    let saved: Vec<Value> = device::store().json(KEY);
    saved.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
}

fn update<T>(app: &AppHandle, change: impl FnOnce(Vec<Automation>) -> (Vec<Automation>, T)) -> T {
    let _one = CHANGING.lock().unwrap();
    let (all, answer) = change(read());
    device::put(app, KEY, serde_json::to_string(&all).ok());
    answer
}

#[tauri::command(async)]
pub fn automations_change(app: AppHandle, change: Change) {
    update(&app, |all| (changed(all, change, now_ms()), ()));
    CHANGED.notify_one();
}

fn bot_exists(id: &str) -> bool {
    device::store().json::<Vec<Value>>(BOTS).iter().any(|bot| bot["id"] == id)
}

/// Queue its prompt; answers with the thread it runs in.
async fn run(app: &AppHandle, automation: Automation) -> Result<String, String> {
    let Automation { id, input, .. } = automation;
    let bot = input.bot_id.as_deref().filter(|bot| bot_exists(bot));
    // A bot's own thread, with the work already queued in it, or a new one.
    let thread = match bot {
        Some(bot) => desk::ask("assign", json!({ "botId": bot, "text": input.prompt })).await?,
        None => desk::ask("openThread", json!({ "projectPath": input.project_path, "title": input.name })).await?,
    };
    let chat_id = thread.as_str().ok_or("Kontinue couldn't open a thread.")?.to_string();
    if bot.is_none() {
        let settings = settings::read();
        let fallback = Some(settings.text("defaultKodeModel")).filter(|model| !model.is_empty()).unwrap_or(KODE_MODEL_ID);
        let model = input.model_id.unwrap_or_else(|| fallback.into());
        schedule::queue(app, chat_id.clone(), input.name, input.prompt, model, &input.mode, "manual");
    }
    update(app, |mut all| {
        if let Some(item) = all.iter_mut().find(|item| item.id == id) {
            (item.last_run_at, item.last_chat_id) = (Some(now_ms()), Some(chat_id.clone()));
        }
        (all, ())
    });
    Ok(chat_id)
}

/// "Run now".
#[tauri::command]
pub async fn automation_run(app: AppHandle, id: String) -> Result<String, String> {
    let automation = read().into_iter().find(|item| item.id == id).ok_or("This automation is gone.")?;
    run(&app, automation).await
}

/// Moves what is due on to its next time, and answers with what should run.
/// It moves first, so one that fails to start isn't tried again and again.
/// One missed by more than `late` (the computer was off) waits for the next time.
fn take_due(mut all: Vec<Automation>, now: f64, late: f64) -> (Vec<Automation>, Vec<Automation>) {
    let mut due = Vec::new();
    for item in all.iter_mut().filter(|item| item.enabled && item.next_run_at <= now) {
        if now - item.next_run_at <= late {
            due.push(item.clone());
        }
        item.next_run_at = next_run(&Local, &item.input, now);
    }
    (all, due)
}

pub async fn watch(app: AppHandle) {
    loop {
        let waiting = read().iter().any(|item| item.enabled && item.next_run_at <= now_ms());
        let settings = settings::read();
        // While all are paused their times go by, as if the computer was off.
        let late = if settings.flag("automationsPaused") { -1.0 } else { settings.number("automationsLateHours").max(1.0 / 6.0) * HOUR_MS };
        // Only once your account's chats are there: a thread can't be made before.
        if waiting && desk::is_open() && desk::workspace().await.is_ok() {
            for automation in update(&app, |all| take_due(all, now_ms(), late)) {
                let name = automation.input.name.clone();
                if let Err(error) = run(&app, automation).await {
                    eprintln!("The automation {name} didn't start: {error}");
                }
            }
        }
        tokio::select! {
            () = CHANGED.notified() => {}
            () = tokio::time::sleep(LOOK_EVERY) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    const LATE: f64 = 6.0 * HOUR_MS;

    fn input(repeat: &str, time: &str, day: u32) -> Input {
        serde_json::from_value(json!({ "name": "n", "prompt": "p", "projectPath": null, "modelId": null, "mode": "auto", "repeat": repeat, "time": time, "day": day })).unwrap()
    }

    /// November 2026; the 2nd is a Monday.
    fn at(day: u32, hour: u32, minute: u32) -> f64 {
        Utc.with_ymd_and_hms(2026, 11, day, hour, minute, 0).unwrap().timestamp_millis() as f64
    }

    #[test]
    fn schedules_find_their_next_time() {
        for (repeat, time, day, from, next) in [
            ("daily", "09:00", 1, at(2, 8, 0), at(2, 9, 0)),
            ("daily", "09:00", 1, at(2, 9, 0), at(3, 9, 0)),
            ("weekdays", "09:00", 1, at(6, 10, 0), at(9, 9, 0)),
            ("weekdays", "09:00", 1, at(7, 1, 0), at(9, 9, 0)),
            ("weekly", "17:30", 5, at(2, 8, 0), at(6, 17, 30)),
            ("weekly", "17:30", 5, at(6, 17, 30), at(13, 17, 30)),
            ("hourly", "00:15", 1, at(2, 8, 0), at(2, 8, 15)),
            ("hourly", "00:15", 1, at(2, 23, 15), at(3, 0, 15)),
            ("hourly", "00:15", 1, at(2, 8, 20) + 5_250.0, at(2, 9, 15)),
        ] {
            assert_eq!(next_run(&Utc, &input(repeat, time, day), from), next, "{repeat} {time} from {from}");
        }
    }

    fn automation(id: &str, next_run_at: f64, enabled: bool) -> Automation {
        Automation { id: id.into(), input: input("daily", "09:00", 1), enabled, created_at: 0.0, last_run_at: None, last_chat_id: None, next_run_at }
    }

    #[test]
    fn due_ones_run_once_and_long_missed_ones_wait() {
        let now = at(10, 12, 0);
        let all = vec![automation("due", now - 1.0, true), automation("missed", now - LATE - 1.0, true), automation("off", now - 1.0, false), automation("later", now + 1.0, true)];
        let (all, due) = take_due(all, now, LATE);
        assert_eq!(due.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["due"]);
        assert!(all.iter().filter(|item| item.enabled).all(|item| item.next_run_at > now));
        assert!(take_due(all, now, LATE).1.is_empty());
    }

    #[test]
    fn changes_keep_what_they_do_not_name() {
        let mut one = automation("a", 0.0, true);
        one.last_chat_id = Some("chat".into());
        let edit = |change: Value| serde_json::from_value::<Change>(change).unwrap();
        let bots = json!({ "name": "new", "prompt": "p", "projectPath": "/r", "modelId": null, "mode": "auto", "botId": "b", "repeat": "hourly", "time": "00:00", "day": 1 });
        let all = changed(vec![one], edit(json!({ "op": "save", "id": "a", "input": bots })), 1.0);
        assert_eq!((all[0].input.name.as_str(), all[0].last_chat_id.as_deref()), ("new", Some("chat")));
        let all = changed(all, edit(json!({ "op": "save", "id": null, "input": input("daily", "09:00", 1) })), 1.0);
        assert_eq!(all.len(), 2);
        let all = changed(all, edit(json!({ "op": "removeBot", "botId": "b" })), 1.0);
        assert_eq!(all.len(), 1);
        assert!(!changed(all.clone(), edit(json!({ "op": "enable", "id": all[0].id, "enabled": false })), 1.0)[0].enabled);
    }

    #[test]
    fn it_reads_and_writes_what_the_web_view_did() {
        let saved = json!({ "id": "a", "name": "n", "prompt": "p", "projectPath": null, "modelId": null, "mode": "auto", "botId": null, "repeat": "weekdays", "time": "09:00", "day": 1, "enabled": true, "createdAt": 1.0, "lastRunAt": null, "lastChatId": null, "nextRunAt": 2.0 });
        let read: Automation = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), saved);
    }
}
