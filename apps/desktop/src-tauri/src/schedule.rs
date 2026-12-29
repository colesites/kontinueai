// Prompts queued to send later, mostly "send when my limit resets", and what
// other agents ask for. A thread's own view sends its due prompts, because the
// turn it starts is shown there; what is due, and when, is decided here.

use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::device;

const KEY: &str = "kode.scheduled-prompts";
const DUE: &str = "schedule-due";
/// Attachments bigger than this aren't kept.
const MAX_ATTACHMENT_BYTES: usize = 20_000_000;
/// Clocks stop while the computer sleeps, so look at the time at least this often.
const LOOK_AGAIN: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: String,
    pub chat_id: String,
    pub chat_title: Option<String>,
    pub text: String,
    pub model_id: String,
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Value>,
    /// Epoch ms to send at.
    pub fire_at: f64,
    pub created_at: f64,
    /// Why it was queued: "limit", "manual" or "pr".
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    /// Ones already queued are left as they are.
    Add { prompts: Vec<Prompt> },
    Move { id: String, fire_at: f64 },
    Remove { id: String },
}

static CHANGED: LazyLock<Notify> = LazyLock::new(Notify::new);
/// Changes read and write back the whole queue: one at a time.
static CHANGING: Mutex<()> = Mutex::new(());

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|at| at.as_millis() as f64).unwrap_or_default()
}

/// Entries that can't be read are skipped, not the whole queue.
fn read() -> Vec<Prompt> {
    let saved: Vec<Value> = device::store().json(KEY);
    saved.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
}

fn changed(mut queue: Vec<Prompt>, change: Change) -> Vec<Prompt> {
    match change {
        Change::Add { prompts } => {
            for mut prompt in prompts {
                let too_big = prompt.attachments.as_ref().is_some_and(|files| files.to_string().len() > MAX_ATTACHMENT_BYTES);
                if too_big || prompt.attachments == Some(Value::Array(Vec::new())) {
                    prompt.attachments = None;
                }
                if !queue.iter().any(|known| known.id == prompt.id) {
                    queue.push(prompt);
                }
            }
        }
        Change::Move { id, fire_at } => queue.iter_mut().filter(|prompt| prompt.id == id).for_each(|prompt| prompt.fire_at = fire_at),
        Change::Remove { id } => queue.retain(|prompt| prompt.id != id),
    }
    queue.sort_by(|a, b| a.fire_at.total_cmp(&b.fire_at));
    queue
}

fn apply(app: &AppHandle, change: Change) -> Vec<Prompt> {
    let _one = CHANGING.lock().unwrap();
    let queue = changed(read(), change);
    device::put(app, KEY, (!queue.is_empty()).then(|| serde_json::to_string(&queue).unwrap_or_default()));
    CHANGED.notify_one();
    queue
}

/// Send this in a thread as soon as it is free.
pub fn queue(app: &AppHandle, chat_id: String, title: String, text: String, model_id: String, mode: &str, reason: &str) {
    let now = now_ms();
    let prompt = Prompt {
        id: format!("sched-{now}-{:04x}", rand::random::<u16>()),
        chat_id,
        chat_title: Some(title),
        text,
        model_id,
        mode: mode.into(),
        attachments: None,
        fire_at: now,
        created_at: now,
        reason: reason.into(),
    };
    apply(app, Change::Add { prompts: vec![prompt] });
}

/// Answers with the queue as it is now.
#[tauri::command(async)]
pub fn schedule_change(app: AppHandle, change: Change) -> Vec<Prompt> {
    apply(&app, change)
}

/// The next time something is due after `told`.
fn next_due(queue: &[Prompt], told: f64) -> Option<f64> {
    queue.iter().map(|prompt| prompt.fire_at).filter(|at| *at > told).min_by(f64::total_cmp)
}

/// Tell the window the moment a prompt is due.
pub async fn watch(app: AppHandle) {
    let mut told = now_ms();
    loop {
        let now = now_ms();
        let wait = match next_due(&read(), told) {
            Some(at) if at <= now => {
                told = now;
                let _ = app.emit(DUE, ());
                continue;
            }
            Some(at) => Duration::from_millis((at - now) as u64 + 1).min(LOOK_AGAIN),
            // Nothing queued: wait for a change.
            None => Duration::from_secs(60 * 60),
        };
        tokio::select! {
            () = CHANGED.notified() => {}
            () = tokio::time::sleep(wait) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn prompt(id: &str, fire_at: f64) -> Prompt {
        serde_json::from_value(json!({
            "id": id, "chatId": "c", "chatTitle": null, "text": "go", "modelId": "m", "mode": "auto", "fireAt": fire_at, "createdAt": 1, "reason": "manual",
        }))
        .unwrap()
    }

    fn ids(queue: &[Prompt]) -> Vec<&str> {
        queue.iter().map(|prompt| prompt.id.as_str()).collect()
    }

    #[test]
    fn the_queue_stays_in_order_and_never_doubles_a_prompt() {
        let queue = changed(Vec::new(), Change::Add { prompts: vec![prompt("b", 20.0), prompt("a", 10.0), prompt("b", 5.0)] });
        assert_eq!(ids(&queue), ["a", "b"]);
        let queue = changed(queue, serde_json::from_value(json!({ "op": "move", "id": "a", "fireAt": 30 })).unwrap());
        assert_eq!(ids(&queue), ["b", "a"]);
        let queue = changed(queue, serde_json::from_value(json!({ "op": "remove", "id": "b" })).unwrap());
        assert_eq!(ids(&queue), ["a"]);
        assert_eq!(ids(&changed(queue, Change::Remove { id: "gone".into() })), ["a"]);
    }

    #[test]
    fn huge_attachments_are_left_out() {
        let with = |files: Value| changed(Vec::new(), Change::Add { prompts: vec![Prompt { attachments: Some(files), ..prompt("a", 1.0) }] });
        assert!(with(json!([{ "url": "x".repeat(MAX_ATTACHMENT_BYTES) }]))[0].attachments.is_none());
        assert!(with(json!([]))[0].attachments.is_none());
        assert!(with(json!([{ "url": "x" }]))[0].attachments.is_some());
    }

    #[test]
    fn each_due_time_is_told_once() {
        let queue = [prompt("a", 10.0), prompt("b", 20.0)];
        assert_eq!(next_due(&queue, 5.0), Some(10.0));
        assert_eq!(next_due(&queue, 10.0), Some(20.0));
        assert_eq!(next_due(&queue, 20.0), None);
    }
}
