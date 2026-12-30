// Kode's agent loop: ask the model, run the tools it calls (asking you first
// where the mode says so), hand back the results, and go on until it is done.
//
// It runs here, not in the window. The window starts a run, shows the events
// that come back, and answers the few things only it can: your approval, your
// choices, the sign-in token, tools and plugin hooks that belong to the app.

mod allow;
mod prompts;
mod rules;
mod run_loop;
pub mod skills;
mod text;
mod tools;

pub use rules::{Args, Todo};

use std::future::Future;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::plugin_hooks::{self, Outcome};
use crate::session::Session;
use crate::subagents::Model;
use crate::{KodeChatRequest, KodeChatResponse, KodeChatUsage, KodeStreamEvent};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRequest {
    run_id: String,
    model_id: String,
    /// Earlier turns, in the OpenAI message shape.
    history: Vec<Value>,
    user_text: String,
    /// Text and images; used instead of `user_text` when set.
    user_content: Option<Value>,
    mode: String,
    project_root: Option<String>,
    chat_id: Option<String>,
    extra_system_context: Option<String>,
    /// One reply: may read the project, keeps no checklist, asks nothing.
    #[serde(default)]
    answer_only: bool,
    #[serde(default)]
    active_skills: Vec<String>,
    #[serde(default)]
    disabled_skills: Vec<String>,
    #[serde(default)]
    mcp_tools: Vec<Value>,
    #[serde(default)]
    extra_tools: Vec<ExtraTool>,
    /// Models it may start sub-agents with; empty: none.
    #[serde(default)]
    subagents: Vec<Model>,
    max_iterations: Option<usize>,
    context_budget: Option<usize>,
    reasoning_enabled: Option<bool>,
    reasoning_effort: Option<String>,
    #[serde(default)]
    fast: bool,
    /// Work it all the way through: more steps, stricter rules.
    #[serde(default)]
    ultra: bool,
    #[serde(default)]
    token_saver: bool,
}

/// A tool the app runs itself (memory, connectors).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExtraTool {
    definition: Value,
    #[serde(default)]
    needs_approval: bool,
}

/// One tool call as its card on screen.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub id: String,
    pub name: String,
    pub args: rules::Args,
    pub description: String,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// While it waits for you: what "Always allow" would let through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remember: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentResult {
    pub content: String,
    /// The last call's usage: how full the context is now.
    usage: Option<KodeChatUsage>,
    /// All calls together: what the turn cost.
    tokens_consumed: u64,
    loaded_skills: Vec<String>,
    pub stopped: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum AgentEvent {
    Text { delta: String },
    Reasoning { delta: String },
    Step { step: Step },
    Todos { todos: Vec<rules::Todo> },
    FileChange { root: String, path: String, kind: String },
    McpPermission { name: String, permission: &'static str },
    /// Something only the window can answer (`run_answer`).
    Ask { call_id: u64, kind: &'static str, payload: Value },
    // Last on the same channel, so nothing said before it can arrive after it.
    Done { result: AgentResult },
    Failed { message: String },
}

/// What the loop needs from the outside. A real run talks to the window and
/// the model; tests script both.
pub(crate) trait Host: Send + Sync {
    fn emit(&self, event: AgentEvent);
    fn ask(&self, kind: &'static str, payload: Value) -> impl Future<Output = Result<Value, String>> + Send;
    fn chat(
        &self,
        request: KodeChatRequest,
        on_event: &(dyn Fn(KodeStreamEvent) + Send + Sync),
    ) -> impl Future<Output = Result<KodeChatResponse, String>> + Send;
    fn mcp(&self, server: &str, tool: &str, args: Value) -> impl Future<Output = Result<Value, String>> + Send;
    fn stop(&self);
    fn stopped(&self) -> bool;
    fn until_stopped(&self) -> impl Future<Output = ()> + Send;
    fn app(&self) -> Option<&AppHandle>;

    /// Your plugins' say before a call, and after it once there is a result.
    fn hook(&self, cwd: &str, session: &str, call: &run_loop::Call, result: Option<&str>) -> impl Future<Output = Outcome> + Send {
        plugin_hooks::around_tool(cwd, session, &call.name, &call.args, result)
    }

    fn file_changed(&self, root: &str, path: &str, kind: &str) {
        self.emit(AgentEvent::FileChange { root: root.into(), path: path.into(), kind: kind.into() });
    }

    /// The sign-in token for our server. They last a minute, so it is asked
    /// for each time instead of kept.
    fn token(&self, fresh: bool) -> impl Future<Output = Option<String>> + Send {
        async move { self.ask("token", json!({ "fresh": fresh })).await.ok()?.as_str().map(str::to_string) }
    }
}

/// A model call with your sign-in.
pub(crate) async fn signed_in_chat(
    host: &impl Host,
    mut request: KodeChatRequest,
    on_event: &(dyn Fn(KodeStreamEvent) + Send + Sync),
) -> Result<KodeChatResponse, String> {
    request.session_token = host.token(false).await;
    match crate::stream_chat(request.clone(), on_event).await {
        // A token can expire between being read and being checked (or while
        // the Mac slept): once more with a fresh one before "sign in".
        Err(error) if error.contains("[[auth-expired]]") => {
            request.session_token = host.token(true).await;
            crate::stream_chat(request, on_event).await.map_err(|error| {
                let error = error.replace("[[auth-expired]]", "");
                format!("{} If you are signed in, quit and reopen Kontinue.", error.trim())
            })
        }
        reply => reply,
    }
}

/// One task from start to end, for work no window is following.
pub(crate) async fn run_task(host: &impl Host, model_id: String, task: String, mode: String, root: String) -> Result<AgentResult, String> {
    let disabled_skills = crate::device::store().json("kode.disabledSkills.v1");
    run_loop::run(host, AgentRequest { model_id, user_text: task, mode, project_root: Some(root), disabled_skills, ..Default::default() }).await
}

// ─── A run started by a window ──────────────────────────────────────────────

struct WindowHost {
    app: AppHandle,
    session: Session<AgentEvent>,
}

impl Host for WindowHost {
    fn emit(&self, event: AgentEvent) {
        self.session.emit(event);
    }

    async fn ask(&self, kind: &'static str, payload: Value) -> Result<Value, String> {
        self.session.ask(|call_id| AgentEvent::Ask { call_id, kind, payload }).await
    }

    async fn chat(&self, request: KodeChatRequest, on_event: &(dyn Fn(KodeStreamEvent) + Send + Sync)) -> Result<KodeChatResponse, String> {
        signed_in_chat(self, request, on_event).await
    }

    async fn mcp(&self, server: &str, tool: &str, args: Value) -> Result<Value, String> {
        self.app.state::<crate::mcp::McpManager>().call(server, tool, args).await
    }

    fn stop(&self) {
        self.session.stop();
    }

    fn stopped(&self) -> bool {
        self.session.stopped()
    }

    async fn until_stopped(&self) {
        self.session.until_stopped().await;
    }

    fn app(&self) -> Option<&AppHandle> {
        Some(&self.app)
    }
}

/// Run one turn. How it went arrives as the last event (`done` or `failed`).
#[tauri::command]
pub async fn agent_run(app: AppHandle, window: WebviewWindow, request: AgentRequest, on_event: Channel<AgentEvent>) -> Result<(), String> {
    let host = WindowHost { app, session: Session::start(&window, &request.run_id, on_event) };
    let last = match run_loop::run(&host, request).await {
        Ok(result) => AgentEvent::Done { result },
        Err(message) => AgentEvent::Failed { message },
    };
    host.emit(last);
    Ok(())
}

/// Whether a waiting step still needs your answer after a mode change.
#[tauri::command]
pub fn agent_needs_approval(name: String, mode: String, args: rules::Args) -> bool {
    !rules::is_file_or_shell(&name) || rules::needs_approval(&name, &mode, &args)
}
