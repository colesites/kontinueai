// What the settings pages show that isn't a setting: agents and their
// versions, disk use, plan limits, keys that are saved. Finding it out can
// take a while, so it happens away from the window and comes back as facts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use engine::cli_agents::CliRunState;
use engine::device::settings::{self, Provider};
use engine::{agent_usage, agent_versions, cleanup, cli_agents, providers, remote_host, settings_info};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::Channel;
use tokio::task::JoinHandle;

use crate::backend::Data;
use crate::personal::Memory;
use crate::work::models::Choice;

/// Agents whose folders are measured, each on its own so each shows up as soon as it is known.
pub const MEASURED: [&str; 7] = ["claude", "codex", "cursor", "gemini", "opencode", "copilot", "qwen"];
const LONGEST_OUTPUT: usize = 200;

/// Something to find out.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask { Tools, Worktrees, Disk, DiskOf(&'static str), Sounds, Computer, Newer, Keys, Secrets(String, Vec<String>), Limits(Value), Registry }

#[derive(Debug, Clone)]
pub enum Fact {
    Tools(Result<Value, String>),
    Worktrees(Result<Value, String>),
    Disk(Result<Value, String>),
    DiskOf(&'static str, Result<Value, String>),
    Sounds(Vec<String>),
    Computer(String),
    Newer(HashMap<String, String>),
    /// Which keys are saved, and Agent Router's address.
    Keys(BTreeSet<String>, String),
    Secrets(String, HashMap<String, bool>),
    /// One account's plan limits.
    Limits(Value),
    Registry(Result<Value, String>),
    Usage(Value),
    History(Value),
    Month(Value),
    Research(Value),
    Devices(Value),
}

/// An agent's own command at work: signing in, updating, installing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Task { pub label: String, pub lines: Vec<String>, pub running: bool, pub ok: bool, pub said: String, pub open: bool, pub run: u32 }

impl Task {
    pub fn heard(&mut self, line: String) {
        self.lines.push(line);
        if self.lines.len() > LONGEST_OUTPUT { self.lines.remove(0); }
    }
    /// The last address it printed: where to sign in.
    pub fn link(&self) -> Option<String> {
        self.lines.iter().rev().find_map(|line| {
            let at = line.find("https://").or_else(|| line.find("http://"))?;
            Some(line[at..].chars().take_while(|c| !c.is_whitespace() && !"\"'<>".contains(*c)).collect())
        })
    }
}

/// A variable being added, before it is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft { pub key: u32, pub name: String, pub value: String, pub secret: bool, pub error: String }

/// Everything a page is made from, besides the settings.
#[derive(Default)]
pub struct Facts {
    pub now: f64,
    pub version: String,
    pub web: String,
    // From the rest of the app.
    /// The engine's `providers_state`.
    pub agents: Value,
    pub models: Vec<Choice>,
    pub plan: String,
    pub name: String,
    pub email: String,
    pub picture: String,
    pub personal: crate::personal::Personal,
    pub memories: Vec<Memory>,
    /// id, title, when, and whether it is a Workspaces thread.
    pub archived: Vec<(String, String, String, bool)>,
    /// Threads that opened pull requests: address → thread and its title.
    pub pull_threads: HashMap<String, (String, String)>,
    pub editor: Value,
    pub snapshot_keys: String,
    pub device: String,
    // Found out while a page is open.
    pub tools: Option<Value>,
    pub worktrees: Option<Vec<Value>>,
    pub disk: Option<Vec<Value>>,
    pub disks: BTreeMap<&'static str, Vec<Value>>,
    pub sounds: Vec<String>,
    pub computer: String,
    pub newer: HashMap<String, String>,
    pub keys: BTreeSet<String>,
    pub router: String,
    pub secrets: HashMap<String, HashMap<String, bool>>,
    pub limits: Vec<Value>,
    pub usage: Option<Value>,
    pub history: Option<Value>,
    pub month: Value,
    pub research: Value,
    pub devices: Vec<Value>,
    /// How many answers are still to come, by what was asked.
    pub waiting: HashMap<&'static str, usize>,
    pub errors: HashMap<&'static str, String>,
    // What you did on the page.
    /// The agent whose own page is open.
    pub open: String,
    /// Rows folded open: "last-run", "disk:claude".
    pub unfolded: BTreeSet<String>,
    /// A second click still has to come: "clear", "remove-agent".
    pub sure: String,
    pub cleared: bool,
    pub show_done: bool,
    pub copied: String,
    /// The worktree being removed, the chat being started.
    pub busy: String,
    /// The API key being typed, and what went wrong with it.
    pub key_open: String,
    pub key_error: String,
    pub adding_model: bool,
    pub filter: String,
    pub drafts: Vec<Draft>,
    pub by_hour: bool,
    pub tasks: HashMap<String, Task>,
    pub update: crate::update::State,
    pub automations: Vec<crate::work::shelf::Automation>,
}

fn name_of(ask: &Ask) -> &'static str {
    match ask {
        Ask::Tools => "tools", Ask::Worktrees => "worktrees", Ask::Disk | Ask::DiskOf(_) => "disk", Ask::Sounds => "sounds", Ask::Computer => "computer", Ask::Newer => "newer",
        Ask::Keys => "keys", Ask::Secrets(..) => "secrets", Ask::Limits(_) => "limits", Ask::Registry => "registry",
    }
}

impl Facts {
    pub fn waits(&self, what: &str) -> bool { self.waiting.get(what).is_some_and(|count| *count > 0) }
    pub fn asked(&mut self, ask: &Ask) {
        *self.waiting.entry(name_of(ask)).or_default() += 1;
        self.errors.remove(name_of(ask));
    }

    pub fn take(&mut self, fact: Fact) {
        let mut done = |what: &'static str| { self.waiting.entry(what).and_modify(|count| *count = count.saturating_sub(1)); };
        let list = |value: Value| if let Value::Array(all) = value { all } else { Vec::new() };
        match fact {
            Fact::Tools(said) => {
                done("tools");
                self.tools = Some(said.unwrap_or_else(|error| { self.errors.insert("tools", error); json!([]) }));
            }
            Fact::Worktrees(said) => {
                done("worktrees");
                self.worktrees = Some(said.map(list).unwrap_or_else(|error| { self.errors.insert("worktrees", error); Vec::new() }));
            }
            Fact::Disk(said) => {
                done("disk");
                self.disk = Some(said.map(list).unwrap_or_else(|error| { self.errors.insert("disk", error); Vec::new() }));
            }
            Fact::DiskOf(agent, said) => {
                done("disk");
                match said { Ok(all) => drop(self.disks.insert(agent, list(all))), Err(error) => drop(self.errors.insert("disk", error)) }
            }
            Fact::Sounds(all) => { done("sounds"); self.sounds = all }
            Fact::Computer(name) => { done("computer"); self.computer = name }
            Fact::Newer(all) => { done("newer"); self.newer = all }
            Fact::Keys(saved, router) => { done("keys"); (self.keys, self.router) = (saved, router) }
            Fact::Secrets(agent, saved) => { done("secrets"); self.secrets.insert(agent, saved); }
            Fact::Limits(said) => {
                done("limits");
                self.limits.retain(|one| one["id"] != said["id"]);
                if said["id"].is_string() { self.limits.push(said) }
            }
            // The add-agent dialog keeps its own copy.
            Fact::Registry(_) => done("registry"),
            Fact::Usage(value) => self.usage = Some(value),
            Fact::History(value) => self.history = Some(value),
            Fact::Month(value) => self.month = value,
            Fact::Research(value) => self.research = value,
            Fact::Devices(value) => self.devices = list(value),
        }
    }

    pub fn status(&self, agent: &str) -> &Value { crate::work::models::status(&self.agents, agent) }
}

fn json_of<T: Serialize>(said: Result<T, String>) -> Result<Value, String> { said.and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())) }

/// Where new worktrees go, when it isn't the usual place.
fn place() -> Option<String> { Some(settings::read().text("worktreeLocation").trim().to_string()).filter(|place| !place.is_empty()) }

/// Claude Code and Codex accounts that keep their things in a folder of their own.
fn own_folders() -> Vec<(String, String)> {
    let all = settings::read().providers();
    all.iter().filter(|one| matches!(one.kind, cli_agents::CliProvider::Claude | cli_agents::CliProvider::Codex) && !one.config.home_dir.trim().is_empty())
        .map(|one| (crate::work::models::kind_name(one.kind).to_string(), one.config.home_dir.trim().to_string())).collect()
}

/// Reads the keychain, which can ask you first: only when a page needs it.
async fn quietly<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Option<T> { tokio::task::spawn_blocking(work).await.ok() }

pub async fn find(ask: Ask) -> Fact {
    match ask {
        Ask::Tools => Fact::Tools(json_of(Ok(settings_info::settings_tool_status().await))),
        Ask::Worktrees => Fact::Worktrees(json_of(settings_info::settings_list_worktrees(place()).await)),
        Ask::Disk => Fact::Disk(json_of(settings_info::settings_storage_usage(place()).await)),
        Ask::DiskOf(agent) => {
            let extra = serde_json::from_value(json!(own_folders().into_iter().map(|(agent, path)| json!({ "agent": agent, "path": path })).collect::<Vec<_>>())).ok();
            Fact::DiskOf(agent, json_of(settings_info::settings_agent_storage(extra, Some(agent.into())).await))
        }
        Ask::Sounds => Fact::Sounds(quietly(settings_info::list_sounds).await.unwrap_or_default()),
        Ask::Computer => Fact::Computer(quietly(remote_host::kode_computer_name).await.flatten().unwrap_or_else(|| "This computer".into())),
        Ask::Newer => Fact::Newer(agent_versions::agent_latest_versions().await),
        Ask::Keys => {
            let said = quietly(|| (engine::api::saved_keys(), engine::api::router_address())).await.unwrap_or_default();
            Fact::Keys(said.0.into_iter().collect(), said.1.unwrap_or_else(|| ROUTER.into()))
        }
        Ask::Secrets(agent, names) => {
            let (of, asked) = (agent.clone(), names.clone());
            let saved = quietly(move || cli_agents::kode_cli_secret_status(of, asked)).await.unwrap_or_default();
            Fact::Secrets(agent, names.into_iter().zip(saved).collect())
        }
        Ask::Limits(account) => {
            let Ok(account) = serde_json::from_value(account) else { return Fact::Limits(Value::Null) };
            let said = agent_usage::settings_agent_usage(vec![account]).await;
            if let Ok(all) = serde_json::to_value(&said).and_then(serde_json::from_value) { crate::side::usage::keep(all); }
            Fact::Limits(serde_json::to_value(said).ok().and_then(|all| all.get(0).cloned()).unwrap_or_default())
        }
        Ask::Registry => Fact::Registry(cli_agents::kode_acp_registry().await),
    }
}

const ROUTER: &str = "https://co.agentrouter.org";

type Tell = Arc<dyn Fn(Fact) + Send + Sync>;

/// The account's numbers, for as long as a page shows them.
pub fn follow(data: &Arc<dyn Data>, page: &str, tell: Tell) -> Vec<JoinHandle<()>> {
    let hear = |query: &'static str, make: fn(Value) -> Fact| {
        let tell = tell.clone();
        data.follow(query, Default::default(), Box::new(move |said| match said {
            Ok(value) => tell(make(value)),
            Err(error) => tracing::warn!(%error, query, "a settings page can't show this"),
        }))
    };
    match page {
        "usage" => vec![
            hear("kodeUsage:getUsage", Fact::Usage), hear("kodeUsage:getUsageHistory", Fact::History),
            hear("messages:getMonthlyUsage", Fact::Month), hear("webResearch:getUsage", Fact::Research),
        ],
        "remote" => vec![hear("kodeRemote:listDevices", Fact::Devices)],
        _ => Vec::new(),
    }
}

/// What an agent's own command is asked to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Job { Update, SignIn, SignOut, Install(String) }

pub fn new_run(app: &tauri::AppHandle) -> u32 { app.state::<CliRunState>().new_run() }

pub fn stop(app: &tauri::AppHandle, run: u32) { drop(cli_agents::kode_cli_stop(app.state::<CliRunState>(), run)); }

/// Runs it to the end; `line` hears each line it prints. Says whether it worked and in a word how it went.
pub async fn job(app: tauri::AppHandle, run: u32, agent: Provider, what: Job, line: impl Fn(String) + Send + Sync + 'static) -> (bool, String) {
    let lines = Channel::json(move |said| if let Value::String(said) = said { line(said) });
    let state = app.state::<CliRunState>();
    let said = match what {
        Job::Install(id) => cli_agents::kode_acp_install(state, run, id, lines).await,
        Job::Update => cli_agents::kode_cli_update(state, run, agent, lines).await,
        Job::SignIn => cli_agents::kode_cli_auth(state, run, agent, "login".into(), lines).await,
        Job::SignOut => cli_agents::kode_cli_auth(state, run, agent, "logout".into(), lines).await,
    };
    let ended = match said {
        Err(error) => (false, error),
        Ok(end) => {
            let end = serde_json::to_value(end).unwrap_or_default();
            let ok = end["success"] == true;
            (ok, if end["stopped"] == true { "Stopped" } else if ok { "Done" } else { "It didn't finish" }.to_string())
        }
    };
    providers::providers_refresh(app).await;
    ended
}

// ── Things to do that take a while ──────────────────────────────────────────

pub async fn remove_worktree(path: String, force: bool) -> Result<(), String> { settings_info::settings_remove_worktree(path, force, place()).await }

pub async fn clean(app: tauri::AppHandle) -> Result<(), String> { cleanup::cleanup_run(app).await.map(drop) }

pub async fn reveal(path: String) -> Result<(), String> {
    settings_info::settings_reveal(path, place(), Some(own_folders().into_iter().map(|(_, path)| path).collect())).await
}

pub async fn privacy(pane: &str) -> Result<(), String> { settings_info::settings_open_privacy_pane(pane.into()).await }

pub fn play(sound: String) {
    std::thread::spawn(move || if let Err(error) = settings_info::play_sound(sound) { tracing::warn!(error, "the sound didn't play") });
}

/// Saves one of your own keys. The keychain has it from here on; it never comes back.
pub async fn save_key(provider: &'static str, key: String, address: String, system: String, had: bool) -> Result<(), String> {
    let work = move || {
        let router = provider == "agent_router";
        if key.is_empty() && !(router && had) { return Err("Paste the key first.".to_string()) }
        if !key.is_empty() {
            if key.chars().count() < 8 { return Err("API key must be at least 8 characters.".to_string()) }
            engine::api::save_key(provider.into(), key)?;
        }
        if router && !address.trim().is_empty() { engine::api::save_key("agent_router_base_url".into(), address.trim().into())? }
        if router && !system.trim().is_empty() { engine::api::save_key("agent_router_system_key".into(), system.trim().into())? }
        Ok(())
    };
    quietly(work).await.unwrap_or_else(|| Err("The key wasn't saved.".into()))
}

pub async fn drop_key(provider: &'static str) -> Result<(), String> {
    let work = move || {
        let names: &[&str] = if provider == "agent_router" { &["agent_router", "agent_router_base_url", "agent_router_system_key"] } else { &[provider] };
        names.iter().try_for_each(|name| engine::api::drop_key((*name).into()))
    };
    quietly(work).await.unwrap_or_else(|| Err("The key is still there.".into()))
}

pub async fn save_secret(agent: String, name: String, value: String) -> Result<(), String> {
    quietly(move || cli_agents::kode_cli_secret_set(agent, name, value)).await.unwrap_or_else(|| Err("The secret wasn't saved.".into()))
}

pub async fn drop_secret(agent: String, name: String) {
    if let Some(Err(error)) = quietly(move || cli_agents::kode_cli_secret_remove(agent, name)).await { tracing::warn!(error, "a secret is still in the keychain") }
}
