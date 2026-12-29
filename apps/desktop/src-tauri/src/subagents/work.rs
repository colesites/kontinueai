// How a sub-agent's work is really done: a worktree, then your own agent
// (Claude Code, Codex, …) or Kode's, then a chat in your account.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use super::{Change, Helpers, Job, News, Record, Reply, Report, Stop};
use crate::agent::{self, AgentEvent, Host};
use crate::cli_agents::{CliEvent, CliRunState};
use crate::device::settings;
use crate::providers::{run_turn, TurnRequest};
use crate::{desk, panel, worktrees, KodeChatRequest, KodeChatResponse, KodeStreamEvent};

const CHANGED: &str = "subagents-changed";
/// Tokens an ACP agent used, for the window's ledger.
const SPENT: &str = "agent-spent";

pub struct App(pub AppHandle);

impl Helpers for App {
    fn changed(&self, change: Change) {
        let _ = self.0.emit(CHANGED, change);
    }

    async fn worktree(&self, root: &str, branch: &str) -> Result<String, String> {
        // From where its parent is, not where new threads start.
        worktrees::create(&self.0, root.into(), branch.into(), None).await
    }

    async fn setup(&self, root: &str, report: &Report, stop: &Stop) -> String {
        worktrees::finish_setup(root, |step| report(News::Step(step)), stop.until()).await
    }

    async fn work(&self, job: Job, report: Report, stop: &Stop) -> Result<Reply, String> {
        match job.model_id.strip_prefix("cli:").and_then(|rest| rest.split_once(':')) {
            Some((instance, model)) => {
                let (instance, model) = (instance.to_string(), model.to_string());
                own_agent(&self.0, &instance, model, job, report, stop).await
            }
            None => {
                let host = Unattended { app: self.0.clone(), report, stop: stop.clone() };
                let ended = agent::run_task(&host, job.model_id, job.task, job.mode, job.root).await?;
                Ok(Reply { text: ended.content, stopped: ended.stopped })
            }
        }
    }

    async fn changes(&self, root: &str) -> Option<(usize, u32, u32)> {
        let root = root.to_string();
        let status = tokio::task::spawn_blocking(move || panel::panel_git_status(root)).await.ok()?.ok()?;
        Some((status.files.len(), status.additions, status.deletions))
    }

    async fn save(&self, record: Record) -> Result<String, String> {
        let chat = desk::ask("saveRun", json!(record)).await?;
        chat.as_str().map(str::to_string).ok_or_else(|| "No chat was made.".into())
    }
}

/// A turn with an agent from Settings → Providers.
async fn own_agent(app: &AppHandle, id: &str, model: String, job: Job, report: Report, stop: &Stop) -> Result<Reply, String> {
    let instance = settings::read().providers().into_iter().find(|provider| provider.id == id);
    let instance = instance.ok_or("This provider was removed in Settings, Agents.")?;
    let state = app.state::<CliRunState>();
    let run_id = state.new_run();
    let request = TurnRequest {
        instance,
        root: job.root,
        prompt: job.task,
        images: Vec::new(),
        session_id: None,
        fork: false,
        model: Some(model),
        mode: job.mode,
        effort: None,
        context: None,
        parent_chat_id: None,
        ultra: false,
        token_saver: false,
        personal_context: String::new(),
        allow_commands: Vec::new(),
    };
    let spent = Arc::new(AtomicU64::new(0));
    let heard = {
        let (report, spent, id) = (report.clone(), spent.clone(), id.to_string());
        move |event| match event {
            CliEvent::Text { delta } => report(News::Text(delta)),
            CliEvent::Step { step } => report(News::Step(step)),
            CliEvent::Session { session_id, .. } => report(News::Session { instance: id.clone(), id: session_id }),
            CliEvent::Spent { tokens } => {
                spent.fetch_add(tokens, Ordering::Relaxed);
            }
            _ => {}
        }
    };
    let turn = run_turn(&state, run_id, request, heard);
    tokio::pin!(turn);
    let ended = tokio::select! {
        ended = &mut turn => ended,
        () = stop.until() => {
            let _ = state.stop(run_id);
            turn.await
        }
    }?;
    let tokens = spent.load(Ordering::Relaxed);
    if tokens > 0 {
        let _ = app.emit(SPENT, json!({ "instance": id, "tokens": tokens }));
    }
    if let Some(session) = ended.session_id {
        report(News::Session { instance: id.into(), id: session });
    }
    match ended.error {
        Some(error) => Err(error),
        None => Ok(Reply { text: ended.text, stopped: ended.stopped }),
    }
}

/// Kode's own agent with nobody watching.
struct Unattended {
    app: AppHandle,
    report: Report,
    stop: Stop,
}

/// What a question nobody is there for gets.
pub(super) fn unattended_answer(kind: &str, payload: &Value, report: &Report) -> Value {
    match kind {
        "approval" => {
            let step = &payload["step"];
            let what = step["description"].as_str().filter(|text| !text.is_empty()).or(step["name"].as_str()).unwrap_or("a step");
            report(News::Declined(what.into()));
            json!({ "approved": false })
        }
        "options" => json!([]),
        _ => Value::Null,
    }
}

impl Host for Unattended {
    fn emit(&self, event: AgentEvent) {
        match event {
            AgentEvent::Text { delta } => (self.report)(News::Text(delta)),
            AgentEvent::Step { step } => (self.report)(News::Step(step)),
            AgentEvent::Todos { todos } => (self.report)(News::Todos(todos)),
            _ => {}
        }
    }

    async fn ask(&self, kind: &'static str, payload: Value) -> Result<Value, String> {
        match kind {
            "token" => desk::ask("token", payload).await,
            _ => Ok(unattended_answer(kind, &payload, &self.report)),
        }
    }

    async fn chat(&self, request: KodeChatRequest, on_event: &(dyn Fn(KodeStreamEvent) + Send + Sync)) -> Result<KodeChatResponse, String> {
        agent::signed_in_chat(self, request, on_event).await
    }

    async fn mcp(&self, server: &str, tool: &str, args: Value) -> Result<Value, String> {
        self.app.state::<crate::mcp::McpManager>().call(server, tool, args).await
    }

    fn stop(&self) {
        self.stop.stop();
    }

    fn stopped(&self) -> bool {
        self.stop.stopped()
    }

    async fn until_stopped(&self) {
        self.stop.until().await;
    }

    fn app(&self) -> Option<&AppHandle> {
        Some(&self.app)
    }
}
