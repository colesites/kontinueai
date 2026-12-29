// One turn with an agent from Settings → Providers: what Kontinue adds to the
// prompt, which plugins and connectors go along, and how its work is shown.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Map, Value};
use tauri::ipc::Channel;

use super::launch_config;
use crate::agent::{Args, Step};
use crate::cli_agents::{self, CliEvent, CliProvider, CliRunRequest, CliRunResult, CliRunState, McpSpec, KONTINUE_MCP};
use crate::device::settings::Provider;
use crate::device::store;
use crate::kode_mcp_server::todos_file;
use crate::plugins::InstalledPlugin;

/// The picker's "Default model": the agent decides.
const DEFAULT_MODEL: &str = "default";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnRequest {
    pub instance: Provider,
    pub root: String,
    pub prompt: String,
    /// Pictures that go with it, as `data:` addresses.
    #[serde(default)]
    pub images: Vec<String>,
    pub session_id: Option<String>,
    /// With `session_id`: branch a new session from it instead of continuing it.
    #[serde(default)]
    pub fork: bool,
    pub model: Option<String>,
    pub mode: String,
    pub effort: Option<String>,
    /// Tokens it may keep in mind; `None` is all the model has.
    #[serde(default)]
    pub context: Option<u64>,
    /// The Kontinue chat this belongs to. Set for a main agent: it gets
    /// Kontinue's MCP server (sub-agents, threads) tied to this chat. Left out
    /// for sub-agents, so they can't start sub-agents of their own.
    pub parent_chat_id: Option<String>,
    #[serde(default)]
    pub ultra: bool,
    #[serde(default)]
    pub token_saver: bool,
    /// Personalization and memory, added to the instructions.
    #[serde(default)]
    pub personal_context: String,
    /// "Always allow" command prefixes for this project (Claude Code honors them).
    #[serde(default)]
    pub allow_commands: Vec<String>,
}

// ─── What Kontinue adds to the prompt ───────────────────────────────────────

pub const ULTRA_RULES: [&str; 6] = [
    "Ultra is on: the user wants this done completely and well, not quickly.",
    "Before changing anything, read enough of the code to understand it, then write the plan as your checklist.",
    "When parts of the work are independent (separate files, areas or questions), hand them to sub-agents in parallel and combine their results, instead of doing everything one by one.",
    "Verify as you go: run the project's typecheck, tests, linter or build where it has them, and fix what fails.",
    "Before finishing, review your whole change once as a reviewer would: bugs, edge cases, leftovers, anything the user asked for that is missing.",
    "Do not stop at a partial or 'good enough' result and do not ask whether to continue: keep working until every checklist item is done, or until you are truly blocked on something only the user can decide.",
];

pub const SAVER_RULES: [&str; 5] = [
    "Keep token use low without cutting corners on the result.",
    "Search before you read: find the place with a search, then read only the lines you need, not whole large files.",
    "Don't read the same file twice unless it changed, and don't print whole files or long logs back to the user.",
    "Show changes as short summaries or small excerpts, not full listings.",
    "Keep progress notes and the final report short: what changed, what was checked, what is left.",
];

/// The tool each agent keeps its checklist with; Kontinue shows it as the plan.
/// Claude Code no longer has one of its own when another program runs it, so it
/// gets Kontinue's, which any agent can use.
fn plan_tool(kind: CliProvider) -> &'static str {
    match kind {
        CliProvider::Claude => "the mcp__kontinue__update_todos tool",
        CliProvider::Codex => "the update_plan tool",
        CliProvider::Cursor => "your todo list tool (or Kontinue's update_todos tool)",
        CliProvider::Acp => "your plan or todo tool (or Kontinue's update_todos tool, if you have none)",
    }
}

/// Kontinue's working rules: the same words in every turn of an agent. Kode's
/// own agent opens every multi-step task with a checklist the user watches fill
/// in; these agents have the same kind of tool but use it only when they feel
/// like it.
fn working_rules(request: &TurnRequest) -> String {
    let checklist = format!("For any task with more than one step, your first action is a short checklist with {}, exactly one item in progress.", plan_tool(request.instance.kind));
    let mut rules = Vec::new();
    // A sub-agent has no list on screen.
    if request.parent_chat_id.is_some() {
        rules.extend([
            checklist.as_str(),
            "Update it the moment each item finishes (mark it completed and the next one in progress), so the user sees live progress.",
            "Do not end the turn while an item is still pending or in progress, unless you are deliberately dropping it.",
            "Skip the checklist for a simple question or a one-step change.",
        ]);
    }
    rules.extend([
        // Without these an agent can work for ten minutes in silence, and then
        // answer with a page nobody can scan.
        "The user watches you work: before your first tool call, and whenever you find something out or turn to another part, write one short plain sentence about it. Never go on for minutes without a word, and don't wait in silence for a long command: say what you are waiting for.",
        "If the user asks a question, answer it first, before any other work.",
        "Finish with the result: what changed, what you checked, what is left. Keep it short and use Markdown that is easy to scan (short paragraphs, lists where they help, code in code blocks).",
    ]);
    rules.join(" ")
}

/// What holds for this turn and can be another way in the next one.
fn turn_rules(request: &TurnRequest) -> String {
    let mut rules = Vec::new();
    // Nobody can approve a command during the run, so these modes refuse them.
    if matches!(request.mode.as_str(), "supervised" | "ask" | "auto_edits" | "design") {
        rules.push("In this mode, commands that need approval are refused automatically, because nobody can approve them during the run.");
        rules.push("If one is refused, do not retry it or work around it: finish what you can, then list the commands for the user to run or suggest switching Kode to Auto or Full access.");
    }
    if request.ultra {
        rules.extend(ULTRA_RULES);
        rules.push(if request.instance.kind == CliProvider::Claude {
            "Use your Task/Agent tool (or workflows, where available) for the parallel parts."
        } else {
            "Use your own sub-agent or task tool for the parallel parts when you have one; otherwise work through them in order."
        });
    }
    if request.token_saver {
        rules.extend(SAVER_RULES);
    }
    [rules.join(" "), request.personal_context.trim().to_string()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// What each session was last told, by its id. What is said once stays in the
/// conversation and is read again with every step, so it is said again only
/// when it changed, or when the conversation was summed up.
static TOLD: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn told(session: &str) -> Option<String> {
    TOLD.lock().unwrap().as_ref()?.get(session).cloned()
}

fn remember_told(session: &str, what: Option<String>) {
    let mut told = TOLD.lock().unwrap();
    let told = told.get_or_insert_with(HashMap::new);
    match what {
        Some(what) => drop(told.insert(session.into(), what)),
        None => drop(told.remove(session)),
    }
}

/// What goes to the agent, and what its session has been told once it did.
struct Words {
    /// For Claude Code's own instructions.
    system: String,
    prompt: String,
    told: String,
}

fn words(request: &TurnRequest, before: Option<&str>) -> Words {
    let claude = request.instance.kind == CliProvider::Claude;
    let (rules, now) = (working_rules(request), turn_rules(request));
    let (system, told) = if claude { (rules, now) } else { (String::new(), format!("{rules}\n\n{now}").trim().to_string()) };
    let say = match before {
        Some(before) if before == told => String::new(),
        // The rules of an earlier turn no longer hold.
        Some(_) if told.is_empty() => "The earlier Kontinue instructions about approval and effort no longer apply.".into(),
        _ => told.clone(),
    };
    // Claude Code's own trigger for a workflow run; ignored where it has none.
    let keyword = if request.ultra && claude { "\n\nultracode" } else { "" };
    let prompt = if say.is_empty() { format!("{}{keyword}", request.prompt) } else { format!("<kontinue-instructions>\n{say}\n</kontinue-instructions>\n\n{}{keyword}", request.prompt) };
    Words { system, prompt, told }
}

// ─── Plugins and connectors ─────────────────────────────────────────────────

/// A connector as Settings saves it, and as a plugin declares it.
#[derive(Debug, Deserialize)]
struct Connector {
    #[serde(default)]
    name: String,
    command: Option<String>,
    args: Option<Vec<String>>,
    env: Option<HashMap<String, String>>,
    url: Option<String>,
    enabled: Option<bool>,
}

impl Connector {
    fn spec(self, name: String) -> McpSpec {
        McpSpec { name, command: self.command, args: self.args.unwrap_or_default(), env: self.env.unwrap_or_default(), url: self.url }
    }
}

/// "plugin-<plugin>-<server>": how a plugin's connector is switched off.
fn plugin_server_id(plugin: &str, server: &str) -> String {
    format!("plugin-{plugin}-{server}").chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' }).collect()
}

/// Claude Code loads enabled plugins itself, which brings their connectors, so
/// it only gets the ones you added. Others get yours plus the plugins'.
fn extensions(kind: CliProvider, saved: Vec<Value>, plugins: &[InstalledPlugin], off: &[String]) -> (Vec<String>, Vec<McpSpec>) {
    let read = |value: &Value| serde_json::from_value::<Connector>(value.clone()).ok();
    let mut servers: Vec<McpSpec> =
        saved.iter().filter_map(read).filter(|c| c.enabled == Some(true)).map(|c| { let name = c.name.clone(); c.spec(name) }).collect();
    let on = plugins.iter().filter(|plugin| plugin.entry.enabled);
    if kind == CliProvider::Claude {
        return (on.map(|plugin| plugin.dir.clone()).collect(), servers);
    }
    for plugin in on {
        for (name, server) in plugin.mcp_servers.as_object().into_iter().flatten() {
            if !off.contains(&plugin_server_id(&plugin.entry.name, name)) {
                servers.extend(read(server).map(|c| c.spec(name.clone())));
            }
        }
    }
    (Vec::new(), servers)
}

/// The servers that are on, yours and those of plugins that are on, each with an id.
#[cfg(feature = "native")]
pub fn own_servers() -> Vec<Value> {
    let mut servers: Vec<Value> = store().json::<Vec<Value>>("kode.mcpServers.v1").into_iter().filter(|server| server["enabled"] == true).collect();
    let off: Vec<String> = store().json("kode.plugin-mcp-disabled");
    for plugin in crate::plugins::plugin_list().unwrap_or_default().iter().filter(|plugin| plugin.entry.enabled) {
        for (name, server) in plugin.mcp_servers.as_object().into_iter().flatten() {
            let id = plugin_server_id(&plugin.entry.name, name);
            if off.contains(&id) { continue }
            let mut server = server.clone();
            server["id"] = id.into();
            servers.push(server);
        }
    }
    servers
}

/// Kontinue's own MCP server for a main agent's turn.
fn kontinue_server(chat_id: &str, root: &str) -> Option<McpSpec> {
    Some(McpSpec {
        name: KONTINUE_MCP.into(),
        command: Some(std::env::current_exe().ok()?.to_string_lossy().into_owned()),
        args: vec!["--kode-mcp".into()],
        env: HashMap::from([("KODE_PARENT_CHAT_ID".into(), chat_id.into()), ("KODE_PROJECT_ROOT".into(), root.into())]),
        url: None,
    })
}

fn run_request(request: TurnRequest, words: Words) -> CliRunRequest {
    let plugins = crate::plugins::plugin_list().unwrap_or_default();
    let (plugin_dirs, mut mcp_servers) = extensions(
        request.instance.kind,
        store().json("kode.mcpServers.v1"),
        &plugins,
        &store().json::<Vec<String>>("kode.plugin-mcp-disabled"),
    );
    if let Some(ours) = request.parent_chat_id.as_deref().and_then(|chat| kontinue_server(chat, &request.root)) {
        // Replaces a copy the user added by hand (that one has no chat id).
        mcp_servers.retain(|server| server.name != KONTINUE_MCP);
        mcp_servers.push(ours);
    }
    CliRunRequest {
        provider: request.instance.kind,
        config: launch_config(&request.instance),
        prompt: words.prompt,
        images: request.images,
        system: words.system,
        plugin_dirs,
        mcp_servers,
        fork: request.fork && request.session_id.is_some(),
        root: request.root,
        session_id: request.session_id,
        model: request.model.filter(|model| !model.is_empty() && model != DEFAULT_MODEL),
        mode: request.mode,
        effort: request.effort,
        context: request.context,
        allow_commands: request.allow_commands,
    }
}

// ─── Its work, as steps ─────────────────────────────────────────────────────

fn shorten(text: &str) -> String {
    const MAX: usize = 90;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX {
        return line;
    }
    format!("{}…", line.chars().take(MAX - 1).collect::<String>())
}

fn or(text: String, other: &str) -> String {
    if text.is_empty() { other.into() } else { text }
}

/// Kontinue's own tools, as every agent calls them: by one name, with what it
/// gave them. Codex, Cursor and ACP agents each wrap the call their own way.
fn ours(name: &str, input: &Args) -> Option<(String, Args)> {
    const NAMES: [&str; 14] = ["design_check", "browser", "phone", "update_todos", "start_thread", "message_thread", "read_thread", "run_subagents", "wait_for_subagents", "list_models", "list_threads", "list_projects", "search_threads", "handoff_context"];
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default();
    let said = match name {
        "mcp_tool_call" if text("server") == KONTINUE_MCP => text("tool"),
        "mcp" => or_else(text("toolName"), text("name")),
        "acp" => text("title"),
        _ => name.strip_prefix("mcp__")?.strip_prefix(KONTINUE_MCP)?.strip_prefix("__")?,
    };
    // "browser" alone is a word like any other in the title of someone else's step.
    // "kontinue_read_thread", "read_thread (kontinue MCP Server)", "read_thread"
    let words = |c: char| !(c.is_ascii_alphanumeric() || c == '_');
    let tool = NAMES.into_iter().find(|tool| said.split(words).any(|word| (word == *tool && (!matches!(*tool, "browser" | "phone") || said == *tool || said.contains(KONTINUE_MCP))) || word.strip_suffix(tool).is_some_and(|start| start.trim_end_matches('_').ends_with(KONTINUE_MCP))))?;
    let object = |value: &Value| match value {
        Value::Object(args) => Some(args.clone()),
        Value::String(text) => serde_json::from_str(text).ok(),
        _ => None,
    };
    let mut args = ["arguments", "args"].iter().find_map(|key| object(input.get(*key)?)).unwrap_or_else(|| input.clone());
    if name == "acp" {
        args.remove("title");
        args.remove("kind");
    }
    Some((format!("mcp__{KONTINUE_MCP}__{tool}"), args))
}

fn or_else<'a>(text: &'a str, other: &'a str) -> &'a str {
    if text.is_empty() { other } else { text }
}

fn describe_ours(tool: &str, args: &Args) -> String {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
    match tool {
        "update_todos" => "Updated the plan".into(),
        "start_thread" => format!("Started thread {}", shorten(or_else(text("title"), text("prompt").lines().next().unwrap_or_default()))),
        "message_thread" => "Wrote to a thread".into(),
        "read_thread" => "Read a thread".into(),
        "run_subagents" => match args.get("models").and_then(Value::as_array).map_or(0, Vec::len) {
            0 | 1 => "Started a sub-agent".into(),
            n => format!("Started {n} sub-agents"),
        },
        "wait_for_subagents" => "Waited for its sub-agents".into(),
        "list_models" => "Listed your models".into(),
        "list_projects" => "Listed your projects".into(),
        "list_threads" => "Listed your threads".into(),
        "search_threads" => format!("Searched your threads for {}", shorten(text("query"))),
        "handoff_context" => "Handed the work to a new thread".into(),
        #[cfg(feature = "native")]
        "browser" | "design_check" | "phone" => crate::pages::describe(tool, args),
        other => other.into(),
    }
}

fn describe(name: &str, input: &Args) -> String {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default();
    let first = |keys: &[&str]| keys.iter().map(|key| text(key)).find(|value| !value.is_empty()).unwrap_or_default();
    let path = first(&["file_path", "path", "notebook_path"]);
    match name {
        // Claude Code's tools (Cursor's get these names in cli_agents.rs)
        "Bash" | "command_execution" => format!("Ran {}", shorten(text("command"))),
        "Read" => format!("Read {path}"),
        "Edit" | "MultiEdit" | "NotebookEdit" => format!("Edited {path}"),
        "Write" => format!("Wrote {path}"),
        "Delete" => format!("Deleted {path}"),
        "LS" => format!("Listed {}", if path.is_empty() { "files" } else { path }),
        "Grep" | "Glob" => format!("Searched {}", shorten(first(&["pattern", "globPattern"]))),
        "WebFetch" => format!("Fetched {}", shorten(text("url"))),
        "WebSearch" | "web_search" => format!("Searched the web for {}", shorten(text("query"))),
        "TodoWrite" => "Updated the plan".into(),
        name if name.starts_with("mcp__kontinue__") => describe_ours(&name["mcp__kontinue__".len()..], input),
        "Task" | "Agent" => or(shorten(text("description")), "Sub-agent"),
        // Codex
        "file_change" => {
            let changes = input.get("changes").and_then(Value::as_array).into_iter().flatten();
            let paths: Vec<&str> = changes.filter_map(|change| change.get("path")?.as_str()).filter(|path| !path.is_empty()).collect();
            if paths.is_empty() { "Edited files".into() } else { format!("Edited {}", shorten(&paths.join(", "))) }
        }
        "mcp_tool_call" => format!("Used {}.{}", text("server"), text("tool")),
        // ACP agents send a title of their own.
        "acp" => or(shorten(text("title")), "Used a tool"),
        _ => name.into(),
    }
}

/// Folds an agent's tool events into steps.
struct Steps {
    /// The project folder with a slash: files in it are named from there.
    root: String,
    seen: HashMap<String, Step>,
}

impl Steps {
    fn new(root: &str) -> Self {
        Self { root: format!("{}/", root.trim_end_matches('/')), seen: HashMap::new() }
    }

    fn fold(&mut self, event: CliEvent) -> CliEvent {
        let step = match event {
            CliEvent::ToolStart { id, name, input } => {
                let args = match input {
                    Value::Object(args) => args,
                    _ => Map::new(),
                };
                let (name, args) = ours(&name, &args).unwrap_or((name, args));
                let description = describe(&name, &args).replace(&self.root, "");
                // Told about again with more detail after it ended.
                let ended = self.seen.remove(&id).filter(|step| step.state != "running");
                let (state, result) = ended.map_or(("running", None), |step| (step.state, step.result));
                Step { id, name, args, description, state, result, remember: None }
            }
            CliEvent::ToolEnd { id, output, is_error } => {
                let state = if is_error { "error" } else { "done" };
                match self.seen.remove(&id) {
                    Some(step) => Step { state, result: Some(output), ..step },
                    None => Step { id, name: "tool".into(), args: Map::new(), description: "Tool".into(), state, result: Some(output), remember: None },
                }
            }
            other => return other,
        };
        self.seen.insert(step.id.clone(), step.clone());
        CliEvent::Step { step }
    }
}

// ─── Running ────────────────────────────────────────────────────────────────

/// Run a turn; `on_event` gets what happens, tools as steps.
pub async fn run_turn(
    state: &CliRunState,
    run_id: u32,
    request: TurnRequest,
    on_event: impl Fn(CliEvent) + Send + Sync + 'static,
) -> Result<CliRunResult, String> {
    let steps = Mutex::new(Steps::new(&request.root));
    let words = words(&request, request.session_id.as_deref().and_then(told).as_deref());
    let (told, compacted) = (words.told.clone(), Arc::new(AtomicBool::new(false)));
    let list = request.parent_chat_id.as_deref().and_then(todos_file);
    if let Some(list) = &list {
        let _ = std::fs::remove_file(list);
    }
    let request = tokio::task::spawn_blocking(move || run_request(request, words)).await.map_err(|error| error.to_string())?;
    let hear: cli_agents::OnEvent = {
        let compacted = compacted.clone();
        Arc::new(move |event| {
            if matches!(event, CliEvent::Compacted) {
                compacted.store(true, Ordering::Relaxed);
            }
            on_event(steps.lock().unwrap().fold(event))
        })
    };
    let ended = {
        let run = cli_agents::run(state, run_id, request, hear.clone());
        tokio::pin!(run);
        let mut every = tokio::time::interval(LIST_EVERY);
        let mut shown = String::new();
        loop {
            tokio::select! {
                ended = &mut run => break ended,
                _ = every.tick(), if list.is_some() => show_list(list.as_deref(), &mut shown, &hear),
            }
        }
    };
    if let Some(list) = &list {
        let mut shown = String::new();
        show_list(Some(list), &mut shown, &hear);
        let _ = std::fs::remove_file(list);
    }
    if let Some(session) = ended.as_ref().ok().and_then(|ended| ended.session_id.as_deref()) {
        remember_told(session, (!compacted.load(Ordering::Relaxed)).then_some(told));
    }
    ended
}

/// How often the list an agent keeps with Kontinue's tool is looked at.
const LIST_EVERY: Duration = Duration::from_millis(400);

fn show_list(list: Option<&Path>, shown: &mut String, hear: &cli_agents::OnEvent) {
    let Some(now) = list.and_then(|list| std::fs::read_to_string(list).ok()).filter(|now| now != shown) else { return };
    if let Ok(items) = serde_json::from_str(&now) {
        hear(CliEvent::Todos { items });
    }
    *shown = now;
}

#[tauri::command]
pub async fn kode_cli_run(
    state: tauri::State<'_, CliRunState>,
    run_id: u32,
    request: TurnRequest,
    on_event: Channel<CliEvent>,
) -> Result<CliRunResult, String> {
    run_turn(&state, run_id, request, move |event| {
        let _ = on_event.send(event);
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn turn(kind: &str, more: Value) -> TurnRequest {
        let mut request = json!({ "instance": { "id": kind, "kind": kind }, "root": "/p", "prompt": "Do it", "mode": "auto" });
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(request).unwrap()
    }

    fn asked(request: TurnRequest) -> CliRunRequest {
        let words = words(&request, None);
        run_request(request, words)
    }

    #[test]
    fn kontinues_tools_look_the_same_from_every_agent() {
        let args = |value: Value| value.as_object().cloned().unwrap();
        let calls = [
            ("mcp__kontinue__start_thread", json!({ "prompt": "Add CI", "title": "CI" })),
            ("mcp_tool_call", json!({ "id": "i", "server": "kontinue", "tool": "start_thread", "arguments": { "prompt": "Add CI", "title": "CI" } })),
            ("mcp", json!({ "name": "kontinue-start_thread", "providerIdentifier": "kontinue", "toolName": "start_thread", "args": { "prompt": "Add CI", "title": "CI" } })),
        ];
        for (name, input) in calls {
            let (name, input) = ours(name, &args(input)).unwrap();
            assert_eq!((name.as_str(), describe(&name, &input).as_str(), input.len()), ("mcp__kontinue__start_thread", "Started thread CI", 2));
        }
        for title in ["kontinue_start_thread", "start_thread (kontinue MCP Server)", "mcp__kontinue__start_thread", "start_thread"] {
            let (name, input) = ours("acp", &args(json!({ "prompt": "Add CI\nnow", "title": title, "kind": "other" }))).unwrap();
            assert_eq!((name.as_str(), describe(&name, &input).as_str()), ("mcp__kontinue__start_thread", "Started thread Add CI"));
        }
        assert!(ours("mcp_tool_call", &args(json!({ "server": "other", "tool": "start_thread" }))).is_none());
        assert!(ours("acp", &args(json!({ "title": "Edit restart_thread.rs" }))).is_none() && ours("Bash", &Args::new()).is_none());
    }

    #[test]
    fn each_agent_is_asked_for_its_own_checklist() {
        let codex = words(&turn("codex", json!({ "personalContext": " Call me Sam. ", "parentChatId": "chat" })), None);
        assert!(codex.prompt.starts_with("<kontinue-instructions>\n") && codex.prompt.ends_with("Call me Sam.\n</kontinue-instructions>\n\nDo it"));
        assert!(codex.prompt.contains("update_plan") && !codex.prompt.contains("refused") && codex.system.is_empty());
        let claude = words(&turn("claude", json!({ "mode": "supervised", "parentChatId": "chat" })), None);
        assert!(claude.prompt.contains("do not retry it") && !claude.prompt.contains("update_todos") && claude.system.contains("update_todos"));
        // Nobody sees the list of a sub-agent.
        assert!(!words(&turn("claude", json!({})), None).system.contains("update_todos"));
    }

    #[test]
    fn a_session_is_told_the_rules_once() {
        for kind in ["claude", "codex", "cursor", "acp"] {
            let request = turn(kind, json!({ "personalContext": "Call me Sam.", "tokenSaver": true, "sessionId": "s" }));
            let first = words(&request, None);
            assert!(first.prompt.contains("Call me Sam."));
            let next = words(&request, Some(&first.told));
            assert_eq!((next.prompt.as_str(), &next.system), ("Do it", &first.system), "{kind}");
            // Something you changed is said again.
            assert!(words(&turn(kind, json!({ "personalContext": "Call me Ann." })), Some(&first.told)).prompt.contains("Ann"));
        }
        let before = words(&turn("claude", json!({ "mode": "ask" })), None).told;
        assert!(words(&turn("claude", json!({})), Some(&before)).prompt.contains("no longer apply"));
    }

    #[test]
    fn ultra_uses_claude_codes_own_word_only_there() {
        let ultra = json!({ "ultra": true, "tokenSaver": true });
        assert!(words(&turn("claude", ultra.clone()), None).prompt.ends_with("Do it\n\nultracode"));
        let codex = words(&turn("codex", ultra), None).prompt;
        assert!(codex.ends_with("Do it") && codex.contains(ULTRA_RULES[0]) && codex.contains(SAVER_RULES[0]));
    }

    #[test]
    fn a_main_agent_gets_kontinues_server_and_a_sub_agent_does_not() {
        let main = asked(turn("codex", json!({ "parentChatId": "chat", "model": "default", "fork": true })));
        let ours: Vec<_> = main.mcp_servers.iter().filter(|server| server.name == KONTINUE_MCP).collect();
        assert_eq!(ours.len(), 1);
        assert_eq!(ours[0].env["KODE_PARENT_CHAT_ID"], "chat");
        // No session to branch from, and the agent's own default model.
        assert_eq!((main.fork, main.model), (false, None));
        assert!(asked(turn("codex", json!({}))).mcp_servers.iter().all(|server| server.name != KONTINUE_MCP));
    }

    #[test]
    fn plugin_connectors_go_to_agents_that_cannot_load_plugins() {
        let plugin = |name: &str, enabled: bool| {
            InstalledPlugin::sample(name, enabled, json!({ "db one": { "command": "db" }, "web": { "url": "https://x.dev" } }))
        };
        let plugins = [plugin("tools", true), plugin("off", false)];
        let saved = || vec![json!({ "id": "1", "name": "mine", "command": "m", "enabled": true }), json!({ "id": "2", "name": "no", "enabled": false }), json!(4)];
        let names = |servers: &[McpSpec]| servers.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        let (dirs, servers) = extensions(CliProvider::Claude, saved(), &plugins, &[]);
        assert_eq!((dirs, names(&servers)), (vec!["/plugins/tools".to_string()], vec!["mine".to_string()]));
        let (dirs, servers) = extensions(CliProvider::Codex, saved(), &plugins, &["plugin-tools-db-one".into()]);
        assert_eq!((dirs.len(), names(&servers)), (0, vec!["mine".to_string(), "web".into()]));
    }

    #[test]
    fn tool_events_become_steps() {
        let mut steps = Steps::new("/p");
        let mut fold = |event| match steps.fold(event) {
            CliEvent::Step { step } => (step.description, step.state, step.result),
            _ => panic!("not a step"),
        };
        let start = |name: &str, input: Value| CliEvent::ToolStart { id: "1".into(), name: name.into(), input };
        assert_eq!(fold(start("Read", json!({ "file_path": "/p/src/a.ts" }))), ("Read src/a.ts".into(), "running", None));
        assert_eq!(fold(CliEvent::ToolEnd { id: "1".into(), output: "x".into(), is_error: false }), ("Read src/a.ts".into(), "done", Some("x".into())));
        // Repeated with more detail: it stays finished.
        assert_eq!(fold(start("Read", json!({ "path": "/p/b.ts" }))), ("Read b.ts".into(), "done", Some("x".into())));
        assert_eq!(fold(CliEvent::ToolEnd { id: "2".into(), output: "no".into(), is_error: true }).1, "error");
        assert_eq!(describe("file_change", json!({ "changes": [{ "path": "a" }, {}, { "path": "b" }] }).as_object().unwrap()), "Edited a, b");
        assert_eq!(describe("acp", &Map::new()), "Used a tool");
        assert_eq!(shorten(&"é".repeat(100)).chars().count(), 90);
    }
}
