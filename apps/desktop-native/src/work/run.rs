// Runs one turn through the engine: with an agent on this computer (Claude
// Code, Codex, …) or Kontinue's own. The rest of Workspaces only sees what is
// heard here, so tests can put a pretend agent in its place.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use engine::cli_agents::CliRunState;
use engine::{agent, panel, providers, prs, schedule, session, worktrees};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::Channel;
use tokio::sync::oneshot;

use super::around::{Change, Restore};
use super::models::agent_model;
use super::pulls::Pull;
use super::steps::{Step, Todo};
use crate::auth::Clerk;
use crate::backend::Data;
use crate::composer::slash::{self, Guide};

/// The model that names threads, and what it is asked.
const TITLES: &str = "kontinue/kode-1.0";
const NAME_IT: &str = "Name this coding chat from the user's first message. Reply with only the title: 2 to 4 words, at most 30 characters, sentence case, no quotes, no trailing punctuation, no emoji. Name the task, not the user (\"Fix terminal tab counting\", not \"User wants help\").";

#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub chat: String,
    pub root: Option<String>,
    pub model: String,
    pub mode: String,
    pub text: String,
    /// Data URLs, for models that can look at them.
    pub pictures: Vec<String>,
    /// Earlier turns, for Kontinue's agent; the others keep their own.
    pub history: Vec<(bool, String)>,
    pub session: Option<String>,
    pub effort: Option<String>,
    /// The agent's id for the model at this level, where each has its own.
    pub form: Option<String>,
    /// An agent sums up what came first past this many tokens.
    pub keeps: Option<f64>,
    pub ultra: bool,
    /// Who you are, what is remembered, and a bot's job.
    pub personal: String,
    pub budget: Option<f64>,
    /// May save what it learns.
    pub remembers: bool,
    /// id, name and logo of models it may start sub-agents with.
    pub helpers: Vec<(String, String, String)>,
}

pub enum Heard {
    Text(String),
    Thought(String),
    Step(Step),
    Todos(Vec<Todo>),
    /// The conversation got too long and was summed up.
    Compacted,
    Notice(String),
    Session(String),
    /// Tokens in the context now, and the size of the window.
    Context(Option<u64>, Option<u64>),
    Efforts(Vec<String>),
    /// A message sent mid-turn was picked up; what follows answers it.
    Picked(String),
    Approve(Step, oneshot::Sender<bool>),
    Choose(Step, oneshot::Sender<Vec<String>>),
    Ended(End),
}

#[derive(Debug, Clone, Default)]
pub struct End {
    /// The whole reply, when the agent gives it at the end.
    pub text: String,
    pub stopped: bool,
    pub error: Option<String>,
    /// When the limit that stopped it lifts, in ms.
    pub resets_at: Option<f64>,
    pub tokens: Option<f64>,
}

pub type Hear = Arc<dyn Fn(Heard) + Send + Sync>;

/// A turn that is running.
pub trait Running: Send + Sync {
    fn stop(&self);
    /// Says something to it mid-turn. False when it can't listen.
    fn say(&self, id: &str, text: &str, pictures: &[String]) -> bool;
    /// Counts from the next step.
    fn set_mode(&self, mode: &str);
}

/// What Workspaces asks of this computer.
/// A turn that is over, for finding its pull requests.
pub struct Finished { pub chat: String, pub title: String, pub model: String, pub root: String, pub steps: Vec<Step>, pub reply: String }

pub trait Agents: Send + Sync {
    fn run(&self, turn: Turn, hear: Hear) -> Arc<dyn Running>;
    /// Stops the sub-agents a thread started.
    fn stop_helpers(&self, _chat: &str) {}
    /// The project's `GitStatus`, or null outside a repository.
    fn git(&self, root: String) -> BoxFuture<'static, Value>;
    /// The files as they are now, to go back to.
    fn checkpoint(&self, root: String) -> BoxFuture<'static, Option<String>>;
    /// What changed since a checkpoint.
    fn changes(&self, _root: String, _tree: String) -> BoxFuture<'static, Vec<Change>> { Box::pin(async { Vec::new() }) }
    /// Puts the files back as they were then; with `look`, only says what that would do.
    fn restore(&self, _root: String, _tree: String, _look: bool) -> BoxFuture<'static, Result<Restore, String>> { Box::pin(async { Ok(Restore::default()) }) }
    /// Runs your plugins' hooks: why the turn may not go on, and what the model is told.
    fn hooks(&self, _event: &'static str, _root: String, _chat: String, _said: Option<String>) -> BoxFuture<'static, (Option<String>, Vec<String>)> { Box::pin(async { Default::default() }) }
    /// Finds the pull requests a finished turn opened or pushed to.
    fn link(&self, _turn: Finished) {}
    /// Does something with a thread's pull request; gives back what was done, and what was left alone (true).
    fn pull(&self, _chat: String, _root: String, _pull: Pull, _what: String, _how: String) -> BoxFuture<'static, Result<Vec<(String, bool)>, String>> { Box::pin(async { Ok(Vec::new()) }) }
    /// A new worktree of the project, on its own branch; gives its folder.
    fn worktree(&self, root: String, branch: String, base: Option<String>) -> BoxFuture<'static, Result<String, String>>;
    /// A short name for a thread, from its first message.
    fn title(&self, message: String) -> BoxFuture<'static, Option<String>>;
    /// Changes the prompts that wait for their time, and gives them all back.
    fn schedule(&self, change: Value) -> Vec<schedule::Prompt>;
    /// Lets the engine ask for what needs your account.
    fn desk(&self, _ask: super::desk::Asks) {}
    fn answer(&self, _call: u64, _answer: Result<Value, String>) {}
    /// Your projects, threads and models, for other agents.
    fn publish(&self, _state: Value) {}
    /// Adds, changes or drops a schedule.
    fn automate(&self, _change: Value) {}
    /// What `/` can turn into in a project: commands and skills.
    fn guides(&self, _root: Option<String>) -> BoxFuture<'static, Vec<Guide>> { Box::pin(async { Vec::new() }) }
    /// What is installed and what is wrong, for `/triage`.
    fn triage(&self, _root: Option<String>) -> BoxFuture<'static, String> { Box::pin(async { String::new() }) }
    fn run_automation(&self, _id: String) -> BoxFuture<'static, Result<String, String>> { Box::pin(async { Err("Not here.".into()) }) }
}

// ── On this computer ────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct Local {
    pub app: tauri::AppHandle,
    pub clerk: Arc<Clerk>,
    pub data: Arc<dyn Data>,
}

struct Live {
    app: tauri::AppHandle,
    /// The run's number with an agent of yours, 0 with Kontinue's.
    cli: u32,
    run: String,
    stopped: AtomicBool,
    mode: Mutex<String>,
    /// Said mid-turn and not read yet.
    said: Mutex<Vec<(String, String)>>,
}

impl Running for Live {
    fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        session::run_stop(self.run.clone());
        if self.cli > 0 {
            let _ = self.app.state::<CliRunState>().stop(self.cli);
        }
    }

    fn say(&self, id: &str, text: &str, pictures: &[String]) -> bool {
        if self.cli > 0 {
            return engine::cli_agents::steer(&self.app.state::<CliRunState>(), self.cli, id.into(), text, pictures);
        }
        // Kontinue's own agent looks at pictures at the start of a turn.
        if !pictures.is_empty() { return false }
        self.said.lock().unwrap().push((id.into(), text.into()));
        true
    }

    fn set_mode(&self, mode: &str) {
        *self.mode.lock().unwrap() = mode.into();
    }
}

fn step(event: &Value) -> Option<Step> {
    serde_json::from_value(event["step"].clone()).ok()
}

/// The part both kinds of agent say the same way.
fn common(event: &Value) -> Option<Heard> {
    let delta = || event["delta"].as_str().map(str::to_string);
    match event["type"].as_str()? {
        "text" => delta().map(Heard::Text),
        "reasoning" => delta().map(Heard::Thought),
        "step" => step(event).map(Heard::Step),
        "todos" => serde_json::from_value(event.get("items").or(event.get("todos"))?.clone()).ok().map(Heard::Todos),
        "notice" => event["message"].as_str().map(|said| Heard::Notice(said.into())),
        "session" => event["sessionId"].as_str().map(|id| Heard::Session(id.into())),
        "usage" => Some(Heard::Context(event["used"].as_u64(), event["window"].as_u64())),
        "efforts" => serde_json::from_value(event["levels"].clone()).ok().map(Heard::Efforts),
        "compacted" => Some(Heard::Compacted),
        "steered" => event["id"].as_str().map(|id| Heard::Picked(id.into())),
        _ => None,
    }
}

impl Agents for Local {
    fn guides(&self, root: Option<String>) -> BoxFuture<'static, Vec<Guide>> {
        let app = self.app.clone();
        Box::pin(async move {
            let read = move || {
                let json = |found: Result<Value, serde_json::Error>| found.unwrap_or_default();
                let yours = engine::plugins::kode_list_user_commands(root.clone()).map(|all| json(serde_json::to_value(all))).unwrap_or_default();
                let plugins = engine::plugins::plugin_list().map(|all| json(serde_json::to_value(all))).unwrap_or_default();
                let mut all = slash::guides(&yours, &plugins);
                let off: Vec<String> = engine::device::store().json("kode.disabledSkills.v1");
                all.extend(engine::api::skills(&app, root.as_deref()).iter().filter(|one| !off.contains(&one.name)).map(|one| slash::skill(&one.name, &one.description, one.render(), one.in_project)));
                all
            };
            tokio::task::spawn_blocking(read).await.unwrap_or_default()
        })
    }

    fn triage(&self, root: Option<String>) -> BoxFuture<'static, String> {
        Box::pin(async move { engine::triage::kode_triage_report(root).await.unwrap_or_else(|_| "## Diagnostics\nCould not collect diagnostics.".into()) })
    }

    fn stop_helpers(&self, chat: &str) {
        engine::subagents::stop_for(chat);
    }

    fn run(&self, turn: Turn, hear: Hear) -> Arc<dyn Running> {
        let cli = if agent_model(&turn.model).is_some() { self.app.state::<CliRunState>().new_run() } else { 0 };
        let live = Arc::new(Live {
            app: self.app.clone(),
            cli,
            run: format!("turn-{:032x}", rand::random::<u128>()),
            stopped: AtomicBool::new(false),
            mode: Mutex::new(turn.mode.clone()),
            said: Mutex::default(),
        });
        let (local, running) = (self.clone(), live.clone());
        tokio::spawn(async move {
            let end = local.turn(turn, running.clone(), hear.clone()).await;
            hear(Heard::Ended(end.unwrap_or_else(|error| End { stopped: running.stopped.load(Ordering::Relaxed), error: Some(error), ..End::default() })));
        });
        live
    }

    fn git(&self, root: String) -> BoxFuture<'static, Value> {
        Box::pin(async move {
            let status = tokio::task::spawn_blocking(move || panel::panel_git_status(root)).await;
            status.ok().and_then(Result::ok).and_then(|status| serde_json::to_value(status).ok()).unwrap_or_default()
        })
    }

    fn checkpoint(&self, root: String) -> BoxFuture<'static, Option<String>> {
        Box::pin(async move { tokio::task::spawn_blocking(move || engine::checkpoint::kode_checkpoint_create(root)).await.ok()?.ok()? })
    }

    fn changes(&self, root: String, tree: String) -> BoxFuture<'static, Vec<Change>> {
        Box::pin(async move {
            let found = tokio::task::spawn_blocking(move || engine::checkpoint::kode_checkpoint_changes(root, tree)).await;
            found.ok().and_then(Result::ok).and_then(|list| serde_json::from_value(json!(list)).ok()).unwrap_or_default()
        })
    }

    fn restore(&self, root: String, tree: String, look: bool) -> BoxFuture<'static, Result<Restore, String>> {
        Box::pin(async move {
            let done = tokio::task::spawn_blocking(move || engine::checkpoint::kode_checkpoint_restore(root, tree, look)).await.map_err(|error| error.to_string())??;
            serde_json::from_value(json!(done)).map_err(|error| error.to_string())
        })
    }

    fn hooks(&self, event: &'static str, root: String, chat: String, said: Option<String>) -> BoxFuture<'static, (Option<String>, Vec<String>)> {
        Box::pin(async move {
            let Ok(event) = serde_json::from_value(json!(event)) else { return Default::default() };
            let outcome = engine::plugin_hooks::plugin_hooks_run(event, root, chat, said).await;
            (outcome.blocked, outcome.context)
        })
    }

    fn link(&self, turn: Finished) {
        let app = self.app.clone();
        tokio::spawn(async move {
            let link = prs::links::Link { chat_id: turn.chat.clone(), chat_title: turn.title };
            let steps = serde_json::from_value(json!(turn.steps)).unwrap_or_default();
            if let Err(error) = prs::links::pr_link_turn(app.clone(), link, turn.root, steps, turn.reply).await {
                tracing::warn!(%error, "couldn't look for the thread's pull requests");
            }
            if !prs::links::read().values().any(|link| link.chat_id == turn.chat) { return }
            // Fixes it asks for by itself run on the model the thread uses.
            if let Ok(change) = serde_json::from_value(json!({ "op": "model", "chatId": turn.chat, "modelId": turn.model })) { prs::watch::pr_watch_change(app, change) }
            prs::watch::pr_watch_check();
        });
    }

    fn pull(&self, chat: String, root: String, pull: Pull, what: String, how: String) -> BoxFuture<'static, Result<Vec<(String, bool)>, String>> {
        let (app, forget) = (self.app.clone(), self.app.clone());
        Box::pin(async move {
            let url = pull.url.clone();
            let patch = move |patch: Value| match serde_json::from_value(json!({ "op": "patch", "url": url, "chatId": chat, "patch": patch })) {
                Ok(change) => prs::watch::pr_watch_change(app.clone(), change),
                Err(error) => tracing::error!(%error, "the pull request watch didn't change"),
            };
            match what.as_str() {
                "merge" => {
                    panel::panel_pr_merge(root, pull.number, how).await?;
                    // It shows at once; the next look confirms it.
                    patch(json!({ "state": "MERGED", "mergedAt": crate::when::now(), "mergeHandled": false }));
                }
                "switch" => tokio::task::spawn_blocking(move || panel::panel_git_switch(root, pull.head, false)).await.map_err(|error| error.to_string())??,
                "back" => {
                    let done = tokio::task::spawn_blocking(move || panel::panel_pr_cleanup_merged(root, pull.head, pull.base)).await.map_err(|error| error.to_string())??;
                    return Ok(done.done.into_iter().map(|line| (line, false)).chain(done.kept.into_iter().map(|line| (line, true))).collect());
                }
                "dismiss" => patch(json!({ "mergeHandled": true })),
                "fix" => patch(json!({ "autoFix": how == "on" })),
                "forget" => prs::links::pr_unlink(forget, pull.url),
                _ => {}
            }
            Ok(Vec::new())
        })
    }

    fn worktree(&self, root: String, branch: String, base: Option<String>) -> BoxFuture<'static, Result<String, String>> {
        Box::pin(worktrees::worktree_create(self.app.clone(), root, branch, base))
    }

    fn title(&self, message: String) -> BoxFuture<'static, Option<String>> {
        let clerk = self.clerk.clone();
        Box::pin(async move {
            let token = clerk.token("", false).await.ok()?;
            let message: String = message.chars().take(4000).collect();
            engine::ask_once(TITLES, token, &format!("{NAME_IT}\n\nMessage:\n{message}")).await.ok()
        })
    }

    fn schedule(&self, change: Value) -> Vec<schedule::Prompt> {
        serde_json::from_value(change).map(|change| schedule::schedule_change(self.app.clone(), change)).unwrap_or_default()
    }

    fn desk(&self, ask: super::desk::Asks) {
        // One at a time: signing in again takes over.
        session::run_stop(DESK.into());
        let (app, clerk) = (self.app.clone(), self.clerk.clone());
        let events = Channel::json(move |event| {
            let (Some(call), Some(kind)) = (event["callId"].as_u64(), event["kind"].as_str()) else { return };
            if kind != "token" { return ask(call, kind.into(), event["payload"].clone()) }
            let (clerk, fresh) = (clerk.clone(), event["payload"]["fresh"] == true);
            tokio::spawn(async move { answer(call, clerk.token("", fresh).await.map(Value::from).map_err(|error| error.to_string())); });
        });
        tokio::spawn(async move {
            // The one before lets go first.
            tokio::task::yield_now().await;
            engine::desk::desk_open(app.window(), DESK.into(), events).await;
        });
    }

    fn answer(&self, call: u64, given: Result<Value, String>) { answer(call, given); }

    fn publish(&self, state: Value) {
        let told = serde_json::from_value(state).map_err(|error| error.to_string()).and_then(engine::inbox::inbox_publish);
        if let Err(error) = told { tracing::warn!(%error, "other agents can't see your threads"); }
    }

    fn automate(&self, change: Value) {
        match serde_json::from_value(change) {
            Ok(change) => engine::automations::automations_change(self.app.clone(), change),
            Err(error) => tracing::warn!(%error, "a schedule wasn't saved"),
        }
    }

    fn run_automation(&self, id: String) -> BoxFuture<'static, Result<String, String>> { Box::pin(engine::automations::automation_run(self.app.clone(), id)) }
}

const DESK: &str = "desk";

fn answer(call: u64, given: Result<Value, String>) {
    let (value, error) = match given { Ok(value) => (value, None), Err(error) => (Value::Null, Some(error)) };
    session::run_answer(DESK.into(), call, value, error);
}

impl Local {
    async fn turn(&self, mut turn: Turn, live: Arc<Live>, hear: Hear) -> Result<End, String> {
        // A new worktree may still be installing: the agent starts after that.
        if let Some(root) = turn.root.clone() {
            let note = Arc::new(Mutex::new(String::new()));
            let (told, noted) = (hear.clone(), note.clone());
            let events = Channel::json(move |event| match event["type"].as_str() {
                Some("done") => *noted.lock().unwrap() = event["note"].as_str().unwrap_or_default().into(),
                _ => drop(step(&event).map(|step| told(Heard::Step(step)))),
            });
            worktrees::worktree_finish_setup(self.app.window(), live.run.clone(), root, events).await;
            turn.text.insert_str(0, &note.lock().unwrap());
        }
        if live.stopped.load(Ordering::Relaxed) {
            return Ok(End { stopped: true, ..End::default() });
        }
        if live.cli > 0 { self.with_yours(turn, live, hear).await } else { self.with_ours(turn, live, hear).await }
    }

    async fn with_yours(&self, turn: Turn, live: Arc<Live>, hear: Hear) -> Result<End, String> {
        let (agent, model) = agent_model(&turn.model).ok_or("This model can't be used here.")?;
        let settings = super::environment::settings(turn.root.as_deref());
        let provider = settings.providers().into_iter().find(|provider| provider.id == agent).ok_or("This provider was removed. Pick another model, or add it again in Settings, Agents.")?;
        let root = turn.root.ok_or("Open a project folder to use your Claude Code or Codex subscription.")?;
        let label = provider.label.clone();
        let sign_in = super::models::about(&provider)["loginCommand"].as_str().map(|command| format!(" (or run `{command}` in a terminal)")).unwrap_or_default();
        let allowed: Vec<Value> = settings.list("kodeAllowRules");
        let allowed = allowed.iter().filter(|rule| rule["root"].as_str() == Some(&root)).filter_map(|rule| rule["pattern"].as_str().map(str::to_string));
        let request = providers::TurnRequest {
            instance: provider,
            allow_commands: allowed.collect(),
            root,
            prompt: turn.text,
            images: turn.pictures,
            session_id: turn.session,
            fork: false,
            model: Some(turn.form.unwrap_or_else(|| model.to_string())),
            mode: turn.mode,
            effort: turn.effort,
            context: turn.keeps.map(|size| size as u64),
            parent_chat_id: Some(turn.chat),
            ultra: turn.ultra,
            token_saver: settings.flag("kodeTokenSaver"),
            personal_context: turn.personal,
        };
        // Agents that don't say how much of a plan is left are counted here.
        let counted = (request.instance.kind == engine::cli_agents::CliProvider::Acp).then(|| request.instance.id.clone());
        if let Some(agent) = &counted { crate::side::ledger::record(agent, 1, 0) }
        let (told, spent) = (hear.clone(), Arc::new(std::sync::atomic::AtomicU64::new(0)));
        let sum = spent.clone();
        let events = Channel::json(move |event| match event["type"].as_str() {
            Some("spent") => drop(sum.fetch_add(event["tokens"].as_u64().unwrap_or_default(), Ordering::Relaxed)),
            _ => drop(common(&event).map(&*told)),
        });
        let result = providers::kode_cli_run(self.app.state(), live.cli, request, events).await;
        if let Some(agent) = counted {
            tokio::spawn(async move {
                // The count can land just after the answer.
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                crate::side::ledger::record(&agent, 0, spent.load(Ordering::Relaxed));
            });
        }
        let result = result?;
        if let Some(session) = result.session_id {
            hear(Heard::Session(session));
        }
        let error = result.error.map(|error| {
            let said = error.to_lowercase();
            let any = |words: &[&str]| words.iter().any(|word| said.contains(word));
            if any(&["log in", "login", "logged out", "not logged", "authenticat"]) {
                format!("{error}\n\nSign in from Settings, Agents, {label}{sign_in}, then send again.")
            } else if any(&["model"]) {
                format!("{error}\n\n{label} could not use {model}. It may be too old (use Update in Settings, Agents) or your plan may not include this model.")
            } else {
                error
            }
        });
        Ok(End { text: result.text, stopped: result.stopped, error, resets_at: result.limit_resets_at.map(|at| at as f64), tokens: None })
    }

    async fn with_ours(&self, turn: Turn, live: Arc<Live>, hear: Hear) -> Result<End, String> {
        let settings = super::environment::settings(turn.root.as_deref());
        let history: Vec<Value> = turn.history.iter().map(|(yours, text)| json!({ "role": if *yours { "user" } else { "assistant" }, "content": text })).collect();
        let pictures = turn.pictures.iter().map(|url| json!({ "type": "image_url", "image_url": { "url": url } }));
        let content = (!turn.pictures.is_empty()).then(|| [json!({ "type": "text", "text": turn.text })].into_iter().chain(pictures).collect::<Vec<_>>());
        let skills: Vec<String> = engine::device::store().json("kode.disabledSkills.v1");
        let request = json!({
            "runId": live.run, "modelId": turn.model, "history": history, "userText": turn.text, "userContent": content, "mode": turn.mode,
            "projectRoot": turn.root, "chatId": turn.chat, "extraSystemContext": (!turn.personal.is_empty()).then_some(&turn.personal),
            "disabledSkills": skills, "ultra": turn.ultra, "tokenSaver": settings.flag("kodeTokenSaver"), "fast": settings.flag("kodeFastMode"),
            "contextBudget": turn.budget.map(|size| size as u64), "reasoningEnabled": turn.ultra || turn.effort.is_some(), "reasoningEffort": turn.effort,
            "subagents": turn.helpers.iter().map(|(id, name, logo)| json!({ "id": id, "name": name, "provider": logo })).collect::<Vec<_>>(),
            "mcpTools": engine::mcp::own_tools(&self.app).await,
            "disabledSkills": engine::device::store().json::<Vec<String>>("kode.disabledSkills.v1"),
            "extraTools": if turn.remembers { vec![json!({ "definition": remember_tool(), "needsApproval": false })] } else { Vec::new() },
        });
        let request: agent::AgentRequest = serde_json::from_value(request).map_err(|error| error.to_string())?;
        let end = Arc::new(Mutex::new(Err("Kode ended without a reply.".to_string())));
        let (last, local, running) = (end.clone(), self.clone(), live.clone());
        let place = turn.root.clone();
        let events = Channel::json(move |event| match event["type"].as_str() {
            Some("ask") => {
                let (local, running, hear, place) = (local.clone(), running.clone(), hear.clone(), place.clone());
                tokio::spawn(async move {
                    let call = event["callId"].as_u64().unwrap_or_default();
                    let (value, error) = match local.answer(&event, &running, &hear, place.as_deref()).await {
                        Ok(value) => (value, None),
                        Err(error) => (Value::Null, Some(error)),
                    };
                    session::run_answer(running.run.clone(), call, value, error);
                });
            }
            Some("done") => {
                let result = &event["result"];
                *last.lock().unwrap() = Ok(End {
                    text: result["content"].as_str().unwrap_or_default().into(),
                    stopped: result["stopped"].as_bool().unwrap_or_default(),
                    tokens: result["tokensConsumed"].as_f64(),
                    ..End::default()
                });
                hear(Heard::Context(result["usage"]["totalTokens"].as_u64().or(result["usage"]["total_tokens"].as_u64()), None));
            }
            // Your answer about a server's tool holds from now on.
            Some("mcpPermission") => if let Some(name) = event["name"].as_str() {
                let mut known: serde_json::Map<String, Value> = engine::device::store().json("kode.mcpPermissions.v1");
                known.insert(name.into(), event["permission"].clone());
                engine::device::put(&local.app, "kode.mcpPermissions.v1", serde_json::to_string(&known).ok());
            },
            Some("failed") => *last.lock().unwrap() = Err(event["message"].as_str().unwrap_or("Kode could not reach the model.").into()),
            _ => drop(common(&event).map(&*hear)),
        });
        agent::agent_run(self.app.clone(), self.app.window(), request, events).await?;
        let end = end.lock().unwrap().clone();
        end
    }

    /// What Kontinue's agent needs from the app while it works.
    async fn answer(&self, event: &Value, live: &Live, hear: &Hear, root: Option<&str>) -> Result<Value, String> {
        let asked = &event["payload"];
        match event["kind"].as_str().unwrap_or_default() {
            "mcpPermission" => {
                let known: serde_json::Map<String, Value> = engine::device::store().json("kode.mcpPermissions.v1");
                Ok(asked["name"].as_str().and_then(|name| known.get(name)).cloned().unwrap_or(Value::Null))
            }
            "state" => {
                let said = if asked["take"] == true { std::mem::take(&mut *live.said.lock().unwrap()) } else { Vec::new() };
                let sent: Vec<String> = said.into_iter().map(|(id, text)| {
                    hear(Heard::Picked(id));
                    text
                }).collect();
                Ok(json!({ "mode": *live.mode.lock().unwrap(), "sent": sent, "stopped": live.stopped.load(Ordering::Relaxed) }))
            }
            "token" => self.clerk.token("", asked["fresh"] == true).await.map(Value::from).map_err(|error| error.to_string()),
            "approval" => {
                let (reply, answer) = oneshot::channel();
                hear(Heard::Approve(step(asked).ok_or("Unknown step.")?, reply));
                Ok(json!({ "approved": answer.await.unwrap_or_default() }))
            }
            "options" => {
                let (reply, answer) = oneshot::channel();
                hear(Heard::Choose(step(asked).ok_or("Unknown step.")?, reply));
                Ok(json!(answer.await.unwrap_or_default()))
            }
            "describe" => Ok(json!(format!("Remember: {}", asked["args"]["text"].as_str().unwrap_or_default().chars().take(80).collect::<String>()))),
            "tool" if asked["name"] == "save_memory" => {
                let project = root.filter(|_| asked["args"]["scope"] != "global");
                let text = asked["args"]["text"].as_str().unwrap_or_default();
                Ok(json!(match self.data.remember(text, project).await {
                    Ok(()) => format!("Saved to memory ({}).", if project.is_some() { "this project" } else { "all chats" }),
                    Err(error) => format!("Could not save to memory: {error}"),
                }))
            }
            _ => Ok(Value::Null),
        }
    }
}

fn remember_tool() -> Value {
    json!({ "type": "function", "function": {
        "name": "save_memory",
        "description": "Save a short fact for future chats: a lasting preference of the user, or a fact about this project. One sentence. Not for secrets or one-off task details.",
        "parameters": { "type": "object", "required": ["text"], "properties": {
            "text": { "type": "string", "description": "The fact, as one short sentence." },
            "scope": { "type": "string", "enum": ["project", "global"], "description": "project: only this project. global: every chat (about the user themselves)." },
        } },
    } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_both_kinds_of_agent_say_reads_the_same() {
        assert!(matches!(common(&json!({ "type": "text", "delta": "hi" })), Some(Heard::Text(text)) if text == "hi"));
        for event in [json!({ "type": "todos", "items": [{ "title": "a", "status": "completed" }] }), json!({ "type": "todos", "todos": [{ "title": "a", "status": "completed" }] })] {
            assert!(matches!(common(&event), Some(Heard::Todos(todos)) if todos[0].state() == 2));
        }
        assert!(matches!(common(&json!({ "type": "step", "step": { "id": "1", "name": "bash", "args": {}, "description": "Run: ls", "state": "running" } })), Some(Heard::Step(step)) if step.command() == Some("ls")));
        assert!(common(&json!({ "type": "fileChange" })).is_none());
    }
}
