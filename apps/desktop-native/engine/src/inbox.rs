// What other agents ask Kontinue for through its MCP server
// (kode_mcp_server.rs): start, message or read a thread, hand work over,
// remember something, run sub-agents. The server reads what is published here and
// queues requests; this carries them out.

use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::device::{self, settings};
use crate::kode_mcp_server::{kode_orch_take_inbox, kode_orch_write_result, kode_orch_write_state};
use crate::schedule::{self, now_ms};
use crate::subagents::{self, Model};
use crate::threads::{self, Who};
use crate::desk;

const LOOK_EVERY: Duration = Duration::from_millis(400);
const MAX_THREADS: usize = 300;

#[derive(Debug, Clone, Deserialize)]
pub struct Folder {
    id: String,
    name: String,
    path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    id: String,
    title: String,
    project_id: Option<String>,
    updated_at: f64,
    imported_from: Option<String>,
    imported_path: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Published {
    folders: Vec<Folder>,
    threads: Vec<Thread>,
    /// Models that can run as sub-agents.
    pub models: Vec<Model>,
    /// What a thread started from outside runs on.
    pub default_model: String,
}

static PUBLISHED: Mutex<Option<Published>> = Mutex::new(None);

/// What the window last said it has; nothing before that.
pub fn published() -> Published {
    PUBLISHED.lock().unwrap().clone().unwrap_or_default()
}

impl Published {
    pub fn title(&self, chat: &str) -> Option<String> {
        self.threads.iter().find(|thread| thread.id == chat).map(|thread| thread.title.clone())
    }
}

fn public_state(all: &Published, now: f64) -> Value {
    let mut threads: Vec<&Thread> = all.threads.iter().collect();
    threads.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
    let folder = |thread: &Thread| all.folders.iter().find(|folder| Some(&folder.id) == thread.project_id.as_ref());
    json!({
        "updatedAt": now,
        "projects": all.folders.iter().map(|f| json!({ "id": f.id, "name": f.name, "path": f.path })).collect::<Vec<_>>(),
        "threads": threads.iter().take(MAX_THREADS).map(|thread| json!({
            "id": thread.id,
            "title": thread.title,
            "projectName": folder(thread).map(|f| &f.name),
            "projectPath": folder(thread).map(|f| &f.path).or(thread.imported_path.as_ref()),
            "updatedAt": thread.updated_at,
            "importedFrom": thread.imported_from,
        })).collect::<Vec<_>>(),
        "models": all.models.iter().map(|m| json!({ "id": m.id, "name": m.name })).collect::<Vec<_>>(),
    })
}

#[tauri::command(async)]
pub fn inbox_publish(state: Published) -> Result<(), String> {
    let public = public_state(&state, now_ms());
    *PUBLISHED.lock().unwrap() = Some(state);
    kode_orch_write_state(public)
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
enum Request {
    ThreadTool { id: String, name: String, args: crate::agent::Args, chat_id: Option<String>, project_path: Option<String> },
    Handoff { project_path: String, summary: String, next_step: Option<String>, files: Option<Vec<String>> },
    Remember { text: String, scope: String, project_path: Option<String>, chat_id: Option<String> },
    RunSubagents { id: String, parent_chat_id: Option<String>, project_path: String, task: String, models: Vec<String>, mode: Option<String> },
}

pub fn first_line(text: &str, max: usize) -> String {
    text.trim().lines().next().unwrap_or_default().chars().take(max).collect()
}

fn handoff_prompt(summary: &str, next_step: Option<&str>, files: &[String]) -> String {
    let mut text = format!("## Hand-off from another agent\n\n{}", summary.trim());
    if !files.is_empty() {
        text.push_str("\n\nFiles involved:");
        files.iter().take(50).for_each(|file| text.push_str(&format!("\n- {file}")));
    }
    let next = next_step.map(str::trim).filter(|step| !step.is_empty()).map_or("Continue from here.".into(), |step| format!("Next step: {step}"));
    text.push_str(&format!("\n\n{next}\n\nCheck the files on disk before editing; they may have changed since this hand-off."));
    text
}

/// What a hand-off's thread is called and what it says; None ignores it.
fn hand_off(summary: &str, next_step: Option<&str>, files: &[String]) -> Option<(String, String)> {
    let title = format!("Hand-off: {}", first_line(next_step.unwrap_or(summary), 50));
    (!summary.trim().is_empty()).then(|| (title, handoff_prompt(summary, next_step, files)))
}

fn is_temporary(chat: &str) -> bool {
    let prefs: Vec<(String, Value)> = device::store().json("kontinue.kode.chat-prefs");
    prefs.iter().any(|(id, prefs)| id == chat && prefs["temporary"] == true)
}

/// Start sub-agents and keep their results file current until they finish.
async fn run_subagents(app: &AppHandle, id: String, root: String, args: Value, parent: Option<String>, models: Vec<Model>) {
    let write = |result: Value| {
        let _ = kode_orch_write_result(id.clone(), result);
    };
    let args = args.as_object().cloned().unwrap_or_default();
    let asked = match subagents::begin(app, &root, &args, &models, parent) {
        Ok(asked) => asked,
        Err(error) => return write(json!({ "done": true, "report": error })),
    };
    let subagents::Asked { mut started, unknown, over } = asked;
    let mut every = tokio::time::interval(Duration::from_secs(1));
    let mut told = Value::Null;
    let runs = loop {
        let now: Vec<Value> = started.progress().iter().map(|run| json!({ "model": run.model_name, "status": run.status })).collect();
        let now = json!({ "done": false, "runs": now });
        if now != told {
            write(now.clone());
            told = now;
        }
        tokio::select! {
            runs = started.finished() => break runs,
            _ = every.tick() => {}
        }
    };
    write(json!({ "done": true, "report": subagents::report(&runs, &unknown, &over) }));
}

async fn carry_out(app: AppHandle, request: Request) -> Result<(), String> {
    match request {
        Request::ThreadTool { id, name, args, chat_id, project_path } => {
            let answer = threads::call(&app, &name, &args, &Who { chat: chat_id, root: project_path }).await;
            kode_orch_write_result(id, json!({ "done": true, "failed": answer.is_err(), "report": answer.unwrap_or_else(|error| error) }))
        }
        Request::Remember { text, scope, project_path, chat_id } => {
            let settings = settings::read();
            // Memory is off, or this chat leaves no trace.
            if !settings.flag("kodeMemory") || !settings.flag("kodeMemorySave") || chat_id.is_some_and(|chat| is_temporary(&chat)) {
                return Ok(());
            }
            let scope = project_path.filter(|path| scope == "project" && !path.is_empty()).unwrap_or_else(|| "global".into());
            desk::ask("remember", json!({ "text": text, "scope": scope })).await.map(drop)
        }
        Request::RunSubagents { id, parent_chat_id, project_path, task, models, mode } => {
            let args = json!({ "task": task, "models": models, "mode": mode });
            run_subagents(&app, id, project_path, args, parent_chat_id, published().models).await;
            Ok(())
        }
        Request::Handoff { project_path, summary, next_step, files } => {
            let Some((title, text)) = hand_off(&summary, next_step.as_deref(), &files.unwrap_or_default()).filter(|_| !project_path.is_empty()) else { return Ok(()) };
            let chat = desk::ask("newThread", json!({ "projectPath": project_path, "title": title })).await?;
            let chat = chat.as_str().ok_or("No chat was made.")?.to_string();
            schedule::queue(&app, chat, title, text, published().default_model, "supervised", "manual");
            Ok(())
        }
    }
}

/// Take requests for as long as the app is open. They wait on disk until the
/// window is there and has said which threads and models it has.
pub async fn watch(app: AppHandle) {
    loop {
        tokio::time::sleep(LOOK_EVERY).await;
        if !desk::is_open() || PUBLISHED.lock().unwrap().is_none() {
            continue;
        }
        for request in kode_orch_take_inbox() {
            let request = match serde_json::from_value::<Request>(request) {
                Ok(request) => request,
                Err(error) => {
                    eprintln!("Skipped a request from another agent: {error}");
                    continue;
                }
            };
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(error) = carry_out(app, request).await {
                    eprintln!("Could not do what another agent asked: {error}");
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(value: Value) -> Request {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn threads_are_published_newest_first_with_their_project() {
        let all: Published = serde_json::from_value(json!({
            "folders": [{ "id": "f1", "name": "web", "path": "/repo/web" }],
            "threads": [
                { "id": "c1", "title": "Old", "projectId": "f1", "updatedAt": 1 },
                { "id": "c2", "title": "New", "projectId": null, "updatedAt": 2, "importedFrom": "codex", "importedPath": "/repo/api" },
            ],
            "models": [{ "id": "m", "name": "M", "provider": "x" }],
            "defaultModel": "kode",
        }))
        .unwrap();
        let state = public_state(&all, 9.0);
        assert_eq!((&state["threads"][0]["id"], &state["threads"][0]["projectPath"]), (&json!("c2"), &json!("/repo/api")));
        assert_eq!((&state["threads"][1]["projectName"], &state["models"]), (&json!("web"), &json!([{ "id": "m", "name": "M" }])));
    }

    #[test]
    fn a_thread_tool_says_whose_it_is() {
        let asked = request(json!({ "id": "req-1-2", "type": "thread_tool", "name": "start_thread", "args": { "prompt": "Add CI" }, "chatId": "c1", "projectPath": null }));
        assert!(matches!(asked, Request::ThreadTool { chat_id: Some(chat), project_path: None, args, .. } if chat == "c1" && args["prompt"] == "Add CI"));
    }

    #[test]
    fn a_hand_off_carries_summary_files_and_next_step() {
        let handoff = json!({ "id": "x", "type": "handoff", "projectPath": "/r", "summary": "Did X", "nextStep": "Do Y", "files": ["a.ts"] });
        let Request::Handoff { summary, next_step, files, .. } = request(handoff) else { panic!("not a hand-off") };
        let (title, text) = hand_off(&summary, next_step.as_deref(), &files.unwrap()).unwrap();
        assert_eq!((title.as_str(), hand_off(" ", None, &[])), ("Hand-off: Do Y", None));
        assert!(["Did X", "\n- a.ts", "Next step: Do Y"].iter().all(|part| text.contains(part)));
    }
}
