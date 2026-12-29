// The things only the window can do for work that runs here on its own: save
// a chat to your account, hand over a sign-in token. It opens one line when it
// loads; sub-agents and requests from other agents ask through it.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::WebviewWindow;
use tokio::sync::watch;

use crate::session::Session;

/// How long to wait for a window that is still loading.
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DeskEvent {
    Ask { call_id: u64, kind: &'static str, payload: Value },
}

type Line = Option<Arc<Session<DeskEvent>>>;

static DESK: LazyLock<watch::Sender<Line>> = LazyLock::new(|| watch::Sender::new(None));

/// Open for as long as the page is.
#[tauri::command]
pub async fn desk_open(window: WebviewWindow, run_id: String, on_event: Channel<DeskEvent>) {
    let line = Arc::new(Session::start(&window, &run_id, on_event));
    DESK.send_replace(Some(line.clone()));
    line.until_stopped().await;
    // Unless a newer page has taken over.
    DESK.send_if_modified(|now| {
        let ours = now.as_ref().is_some_and(|open| Arc::ptr_eq(open, &line));
        if ours {
            *now = None;
        }
        ours
    });
}

pub fn is_open() -> bool {
    DESK.borrow().is_some()
}

pub async fn ask(kind: &'static str, payload: Value) -> Result<Value, String> {
    let mut desk = DESK.subscribe();
    let line = match tokio::time::timeout(PATIENCE, desk.wait_for(Option::is_some)).await {
        Ok(Ok(line)) => line.clone(),
        _ => None,
    };
    let line = line.ok_or("Kontinue's window isn't open.")?;
    line.ask(|call_id| DeskEvent::Ask { call_id, kind, payload }).await
}

#[derive(Debug, Clone, Deserialize)]
pub struct Folder {
    pub id: String,
    pub path: String,
}

/// A thread you haven't archived.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub updated_at: f64,
    /// On screen, or an agent works in it.
    pub busy: bool,
}

#[derive(Debug, Deserialize)]
pub struct Workspace {
    pub folders: Vec<Folder>,
    pub chats: Vec<Chat>,
}

/// Your projects and threads right now; Err while they are still loading.
pub async fn workspace() -> Result<Workspace, String> {
    let now: Option<Workspace> = serde_json::from_value(ask("workspace", json!({})).await?).map_err(|error| error.to_string())?;
    now.ok_or_else(|| "Your threads are still loading. Try again in a moment.".into())
}
