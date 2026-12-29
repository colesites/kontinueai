// Work that runs here for a window: it reports through one channel, may ask the
// window something and wait for the answer, and can be stopped. Used by Kode's
// agent (agent/) and by reviews (review/engine.rs).

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use serde::Serialize;
use serde_json::Value;
use tauri::ipc::{Channel, IpcResponse};
use tauri::WebviewWindow;
use tokio::sync::{oneshot, watch};

const RUNNING: u8 = 0;
const STOPPED: u8 = 1;
/// The page that started it is gone: nobody will answer any more.
const GONE: u8 = 2;

pub type Answer = Result<Value, String>;

struct Run {
    window: String,
    state: watch::Sender<u8>,
    waiting: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
    next_call: AtomicU64,
}

impl Run {
    fn new(window: &str) -> Arc<Self> {
        Arc::new(Self {
            window: window.to_string(),
            state: watch::Sender::new(RUNNING),
            waiting: Default::default(),
            next_call: Default::default(),
        })
    }

    async fn reached(&self, state: u8) {
        let _ = self.state.subscribe().wait_for(|now| *now >= state).await;
    }

    fn raise(&self, state: u8) {
        self.state.send_modify(|now| *now = (*now).max(state));
    }

    async fn ask(&self, send: impl FnOnce(u64)) -> Answer {
        let call_id = self.next_call.fetch_add(1, Ordering::Relaxed);
        let (sender, answer) = oneshot::channel();
        self.waiting.lock().unwrap().insert(call_id, sender);
        send(call_id);
        let answer = tokio::select! {
            answer = answer => answer.unwrap_or_else(|_| Err("No answer.".into())),
            () = self.reached(GONE) => Err("The window was closed.".into()),
        };
        self.waiting.lock().unwrap().remove(&call_id);
        answer
    }
}

static RUNS: LazyLock<Mutex<HashMap<String, Arc<Run>>>> = LazyLock::new(Default::default);

fn find(id: &str) -> Option<Arc<Run>> {
    RUNS.lock().unwrap().get(id).cloned()
}

pub struct Session<E> {
    id: String,
    run: Arc<Run>,
    events: Channel<E>,
}

impl<E: IpcResponse + Serialize> Session<E> {
    pub fn start(window: &WebviewWindow, id: &str, events: Channel<E>) -> Self {
        let run = Run::new(window.label());
        RUNS.lock().unwrap().insert(id.to_string(), run.clone());
        Self { id: id.to_string(), run, events }
    }

    pub fn emit(&self, event: E) {
        let _ = self.events.send(event);
    }

    /// Ask the window; `event` makes the question from the call's number.
    pub async fn ask(&self, event: impl FnOnce(u64) -> E) -> Answer {
        self.run.ask(|call_id| self.emit(event(call_id))).await
    }

    pub fn stop(&self) {
        self.run.raise(STOPPED);
    }

    pub fn stopped(&self) -> bool {
        *self.run.state.borrow() >= STOPPED
    }

    pub async fn until_stopped(&self) {
        self.run.reached(STOPPED).await;
    }
}

impl<E> Drop for Session<E> {
    fn drop(&mut self) {
        RUNS.lock().unwrap().remove(&self.id);
    }
}

#[tauri::command]
pub fn run_answer(run_id: String, call_id: u64, value: Value, error: Option<String>) {
    let sender = find(&run_id).and_then(|run| run.waiting.lock().unwrap().remove(&call_id));
    if let Some(sender) = sender {
        let _ = sender.send(error.map_or(Ok(value), Err));
    }
}

#[tauri::command]
pub fn run_stop(run_id: String) {
    if let Some(run) = find(&run_id) {
        run.raise(STOPPED);
    }
}

/// A page that just loaded has no runs yet: end what the last one left.
#[tauri::command]
pub fn run_stop_all(window: WebviewWindow) {
    stop_window(window.label());
}

fn stop_window(label: &str) {
    for run in RUNS.lock().unwrap().values().filter(|run| run.window == label) {
        run.raise(GONE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_reach_the_question_they_belong_to() {
        let run = Run::new("a");
        RUNS.lock().unwrap().insert("answers".into(), run.clone());
        let first = run.ask(|id| assert_eq!(id, 0));
        let second = run.ask(|id| {
            run_answer("answers".into(), id, "two".into(), None);
            run_answer("answers".into(), 0, Value::Null, Some("no".into()));
        });
        let (first, second) = tokio::join!(biased; first, second);
        assert_eq!((first, second), (Err("no".into()), Ok("two".into())));
        assert!(run.waiting.lock().unwrap().is_empty());
        RUNS.lock().unwrap().remove("answers");
    }

    #[tokio::test]
    async fn a_reloaded_window_ends_its_own_runs_only() {
        let (mine, other) = (Run::new("reloaded"), Run::new("still-open"));
        RUNS.lock().unwrap().extend([("m".to_string(), mine.clone()), ("o".to_string(), other.clone())]);
        let (answer, ()) = tokio::join!(mine.ask(|_| {}), async { stop_window("reloaded") });
        assert!(answer.is_err());
        assert_eq!(*other.state.borrow(), RUNNING);
        // Stopping by hand still lets the window answer.
        run_stop("o".into());
        assert_eq!(*other.state.borrow(), STOPPED);
        RUNS.lock().unwrap().retain(|id, _| id != "m" && id != "o");
    }
}
