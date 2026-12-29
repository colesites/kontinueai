// Kode's own MCP server, for other agents (Claude Code, Codex, Cursor…).
//
// Run as `<Kontinue binary> --kode-mcp` over stdio. It never talks to the
// network; it works through files in ~/.kontinue/kode:
// - state.json   written by the app: projects and threads (chats) with previews
// - inbox.jsonl  written here: requests the app carries out (start a thread,
//                message a thread, hand off context)
// - events.jsonl checkpoints, which make the app sync the imported session now
//
// - results/<id>.json written by the app: progress and results of sub-agents
//                a run_subagents request started
//
// Tools: checkpoint_kontinue_session, list_projects, list_threads,
// search_threads, start_thread, message_thread, handoff_context, list_models,
// run_subagents, wait_for_subagents, remember, update_todos.
//
// Sub-agents: Kode attaches this server to the main agent's turn with
// KODE_PARENT_CHAT_ID (and KODE_PROJECT_ROOT) set, so the group shows under
// that chat. Sub-agents' own turns don't get it, so they can't start more.

use crate::kode_hooks::{append_event, desk_dir};
use crate::threads;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

const PROTOCOL_VERSION: &str = "2025-06-18";

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
    })
}

/// Where the to-do list of a chat's running turn is, for the app to show.
pub(crate) fn todos_file(chat: &str) -> Option<PathBuf> {
    let name: String = chat.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    (!name.is_empty()).then(|| desk_dir().map(|dir| dir.join("todos").join(format!("{name}.json"))))?
}

pub(crate) const UPDATE_TODOS: &str = "update_todos";

fn update_todos(args: &Value, chat: &str) -> Result<String, String> {
    let items = args.get("todos").and_then(Value::as_array).ok_or("todos is required: the whole list, in order.")?;
    let items: Vec<Value> = items
        .iter()
        .filter_map(|item| {
            let title = item.get("content").or_else(|| item.get("title")).and_then(Value::as_str)?.trim();
            let status = item.get("status").and_then(Value::as_str).filter(|status| ["in_progress", "completed"].contains(status)).unwrap_or("pending");
            (!title.is_empty()).then(|| json!({ "title": title.chars().take(200).collect::<String>(), "status": status }))
        })
        .take(50)
        .collect();
    let file = todos_file(chat).ok_or("No home folder.")?;
    std::fs::create_dir_all(file.parent().ok_or("No folder.")?).map_err(|error| error.to_string())?;
    // Written beside it first, so the app never reads half a list.
    let new = file.with_extension("new");
    std::fs::write(&new, json!(items).to_string()).and_then(|()| std::fs::rename(&new, &file)).map_err(|error| error.to_string())?;
    Ok("Shown to the user.".into())
}

pub(crate) fn tool_list() -> Value {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let mut todos = tool(
        UPDATE_TODOS,
        "Show the user your to-do list for this task and keep it current. Send the whole list each time, in order, with exactly one item in_progress. The user follows your work on it.",
        json!({ "todos": { "type": "array", "items": { "type": "object", "required": ["content", "status"], "properties": {
            "content": s("The step, in a few plain words."),
            "status": { "type": "string", "enum": ["pending", "in_progress", "completed"] },
        } } } }),
        &["todos"],
    );
    // Claude Code looks other tools up only when it needs one; this one it needs first.
    todos["_meta"] = json!({ "anthropic/alwaysLoad": true });
    todos["annotations"] = json!({ "readOnlyHint": true });
    let threads = threads::tools(max_wait_secs().saturating_sub(5)).into_iter().map(|one| {
        let mut made = tool(one.name, one.about, one.fields, one.required);
        if one.name == threads::READ {
            made["annotations"] = json!({ "readOnlyHint": true });
        }
        made
    });
    let mut all = json!([
        todos,
        tool(
            "checkpoint_kontinue_session",
            "Save a checkpoint of this coding session to Kontinue so the imported chat syncs now. Call it after finishing a step, before compacting, or before you stop.",
            json!({
                "session_id": s("This session's id, if you know it."),
                "transcript_path": s("Path to this session's transcript file, if you know it."),
                "cwd": s("Working directory of the session. Defaults to the server's folder."),
                "note": s("One line on what was just done or decided."),
            }),
            &[],
        ),
        tool("list_projects", "List the projects (folders) open in Kontinue.", json!({}), &[]),
        tool(
            "list_threads",
            "List Kontinue threads (chats), newest first, optionally for one project.",
            json!({ "project": s("Project name or folder path."), "limit": { "type": "number" } }),
            &[],
        ),
        tool(
            "search_threads",
            "Search Kontinue threads by title and recent content.",
            json!({ "query": s("Words to look for."), "limit": { "type": "number" } }),
            &["query"],
        ),
        tool(
            "list_models",
            "List the models Kontinue can run as sub-agents or in threads of their own (Kode models and the user's own agents such as Claude Code, Codex, Cursor and OpenCode).",
            json!({}),
            &[],
        ),
        tool(
            "run_subagents",
            &format!("Send one task to several models at once. Each gets its own Kontinue chat, shown under this chat, and the user sees them live. Runs that may edit work in their own git branch and worktree; plan (read-only) runs work in the project folder and need no worktree, so use plan for research, reviews and audits. Use it when the user asks for sub-agents, several models, or to compare models. Each sub-agent starts fresh, so write a complete, self-contained task. Returns within about {}: the results if they finished, or an id to pass to wait_for_subagents.", wait_label(max_wait_secs())),
            json!({
                "task": s("The full task each sub-agent should do."),
                "models": { "type": "array", "items": { "type": "string" }, "description": "Model names or ids from list_models, as many as the user asked for." },
                "mode": { "type": "string", "enum": ["auto_edits", "full_access", "plan"], "description": "auto_edits (default): edits applied, risky commands skipped, own worktree. full_access: commands run too, own worktree. plan: read-only, no worktree (use for analysis, audits and reviews)." },
                "project_path": s("Folder to work in. Defaults to this session's project."),
            }),
            &["task", "models"],
        ),
        tool(
            "wait_for_subagents",
            "Wait for sub-agents started by run_subagents and get their status, or their results once they finish. Call again while they are still running.",
            json!({ "id": s("The id run_subagents returned."), "wait_seconds": { "type": "number", "description": format!("How long to wait in seconds, up to {} (default).", max_wait_secs()) } }),
            &["id"],
        ),
        tool(
            "remember",
            "Save a short fact to Kontinue's memory so future chats (with any model) know it: a lasting preference of the user, or a fact about this project. One sentence. Use it when the user says \"remember\" or states a preference that should last. Not for secrets or one-off task details.",
            json!({
                "text": s("The fact, as one short sentence."),
                "scope": { "type": "string", "enum": ["project", "global"], "description": "project (default): only this project. global: every chat (about the user themselves)." },
            }),
            &["text"],
        ),
        tool(
            "handoff_context",
            "Hand the current work to a new Kontinue thread: a summary, the next step and the files involved.",
            json!({
                "project_path": s("Folder of the project."),
                "summary": s("What was done and decided so far."),
                "next_step": s("What the new thread should do next."),
                "files": { "type": "array", "items": { "type": "string" } },
            }),
            &["project_path", "summary"],
        ),
    ]);
    all.as_array_mut().expect("a list").extend(threads);
    #[cfg(feature = "native")]
    all.as_array_mut().expect("a list").extend(crate::pages::tools(std::env::var("KODE_PROJECT_ROOT").ok().as_deref()).into_iter().map(|one| tool(one.name, one.about, one.fields, one.required)));
    all
}

fn read_state() -> Value {
    desk_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join("state.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({ "projects": [], "threads": [] }))
}

fn queue(request: Value) -> Result<String, String> {
    let dir = desk_dir().ok_or("No home folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let id = format!("req-{}-{}", now_ms(), rand::random::<u32>());
    let mut request = request;
    request["id"] = json!(id);
    request["at"] = json!(now_ms());
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("inbox.jsonl"))
        .map_err(|e| e.to_string())?;
    writeln!(file, "{request}").map_err(|e| e.to_string())?;
    Ok(id)
}

fn arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty())
}

fn limit(args: &Value, default: usize) -> usize {
    args.get("limit").and_then(Value::as_u64).map(|n| n as usize).unwrap_or(default).clamp(1, 200)
}

fn matches_project(thread: &Value, project: &str) -> bool {
    let p = project.to_lowercase();
    ["projectPath", "projectName"].iter().any(|key| {
        thread.get(*key).and_then(Value::as_str).map(|v| v.to_lowercase() == p || v.to_lowercase().ends_with(&format!("/{p}"))).unwrap_or(false)
    })
}

/// Run one tool against a state snapshot. Pure apart from `queue`/events.
pub(crate) fn call_tool(name: &str, args: &Value, state: &Value) -> Result<String, String> {
    let threads = state.get("threads").and_then(Value::as_array).cloned().unwrap_or_default();
    match name {
        "checkpoint_kontinue_session" => {
            let cwd = arg(args, "cwd")
                .map(str::to_string)
                .or_else(|| std::env::current_dir().ok().map(|p| p.to_string_lossy().to_string()));
            append_event(&json!({
                "event": "checkpoint",
                "at": now_ms(),
                "sessionId": arg(args, "session_id"),
                "transcriptPath": arg(args, "transcript_path"),
                "cwd": cwd,
                "note": arg(args, "note"),
            }))?;
            Ok("Checkpoint saved. Kontinue will sync this session's imported chat.".into())
        }
        UPDATE_TODOS => {
            let chat = std::env::var("KODE_PARENT_CHAT_ID").ok().filter(|chat| !chat.is_empty()).ok_or("Only an agent in a Kontinue chat has a list to show.")?;
            update_todos(args, &chat)
        }
        "list_projects" => Ok(serde_json::to_string_pretty(state.get("projects").unwrap_or(&json!([]))).unwrap_or_default()),
        "list_threads" => {
            let mut list: Vec<Value> = threads
                .into_iter()
                .filter(|t| arg(args, "project").map(|p| matches_project(t, p)).unwrap_or(true))
                .collect();
            list.truncate(limit(args, 30));
            Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
        "search_threads" => {
            let query = arg(args, "query").ok_or("query is required")?.to_lowercase();
            let words: Vec<&str> = query.split_whitespace().collect();
            let mut scored: Vec<(usize, Value)> = threads
                .into_iter()
                .filter_map(|t| {
                    let hay = format!(
                        "{} {} {}",
                        t.get("title").and_then(Value::as_str).unwrap_or(""),
                        t.get("preview").and_then(Value::as_str).unwrap_or(""),
                        t.get("projectName").and_then(Value::as_str).unwrap_or("")
                    )
                    .to_lowercase();
                    let score = words.iter().filter(|w| hay.contains(*w)).count();
                    (score > 0).then_some((score, t))
                })
                .collect();
            scored.sort_by(|a, b| b.0.cmp(&a.0));
            let list: Vec<Value> = scored.into_iter().take(limit(args, 20)).map(|(_, t)| t).collect();
            Ok(serde_json::to_string_pretty(&list).unwrap_or_default())
        }
        name if threads::answers(name) => {
            let own = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
            // It answers before the agent that asked gives up on the call.
            let mut args = args.clone();
            let wait = args["wait_seconds"].as_f64().unwrap_or(0.0).clamp(0.0, max_wait_secs().saturating_sub(5) as f64);
            args["wait_seconds"] = json!(wait);
            let id = queue(json!({ "type": "thread_tool", "name": name, "args": args, "chatId": own("KODE_PARENT_CHAT_ID"), "projectPath": own("KODE_PROJECT_ROOT") }))?;
            #[cfg(feature = "native")]
            let wait = if crate::pages::TOOLS.contains(&name) { crate::pages::PATIENCE as f64 } else { wait };
            match wait_for_answer(&id, (wait as u64 + 30).min(max_wait_secs())) {
                Ok(done) => {
                    let said = done["report"].as_str().unwrap_or_default().to_string();
                    // Nobody asks for it again.
                    let _ = desk_dir().map(|dir| std::fs::remove_file(dir.join("results").join(format!("{id}.json"))));
                    if done["failed"] == true { Err(said) } else { Ok(said) }
                }
                Err(_) => Err("Kontinue hasn't answered. Is the app open? It does this as soon as it is.".into()),
            }
        }
        "remember" => {
            let text = arg(args, "text").map(str::trim).filter(|t| !t.is_empty()).ok_or("text is required")?;
            let global = arg(args, "scope") == Some("global");
            let project = std::env::var("KODE_PROJECT_ROOT").ok().filter(|v| !v.is_empty());
            let chat = std::env::var("KODE_PARENT_CHAT_ID").ok().filter(|v| !v.is_empty());
            let scope = if global || project.is_none() { "global" } else { "project" };
            let text: String = text.chars().take(500).collect();
            let id = queue(json!({ "type": "remember", "text": text, "scope": scope, "projectPath": project, "chatId": chat }))?;
            Ok(format!("Queued ({id}). Kontinue will save it to memory ({}).", if scope == "global" { "all chats" } else { "this project" }))
        }
        "list_models" => {
            let models = state.get("models").cloned().unwrap_or_else(|| json!([]));
            if models.as_array().map_or(true, Vec::is_empty) {
                return Err("Kontinue hasn't published its models yet. Open Kontinue and try again.".into());
            }
            Ok(serde_json::to_string_pretty(&models).unwrap_or_default())
        }
        "run_subagents" => {
            let parent = std::env::var("KODE_PARENT_CHAT_ID").ok().filter(|v| !v.is_empty()).ok_or(
                "Only the main agent of a Kontinue chat can start sub-agents (this session isn't one, or is a sub-agent itself).",
            )?;
            let task = arg(args, "task").ok_or("task is required")?;
            let models: Vec<String> = args
                .get("models")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            if models.is_empty() {
                return Err("models is required: pick some from list_models.".into());
            }
            let project = arg(args, "project_path")
                .map(str::to_string)
                .or_else(|| std::env::var("KODE_PROJECT_ROOT").ok())
                .ok_or("project_path is required")?;
            let id = queue(json!({
                "type": "run_subagents",
                "parentChatId": parent,
                "projectPath": project,
                "task": task,
                "models": models,
                "mode": arg(args, "mode"),
            }))?;
            Ok(wait_for_result(&id, max_wait_secs()))
        }
        "wait_for_subagents" => {
            let id = arg(args, "id").ok_or("id is required")?;
            if !id.starts_with("req-") || id.contains(['/', '\\', '.']) {
                return Err(format!("{id} isn't a sub-agent id from run_subagents."));
            }
            let secs = args.get("wait_seconds").and_then(Value::as_u64).unwrap_or(max_wait_secs()).min(max_wait_secs());
            Ok(wait_for_result(id, secs))
        }
        "handoff_context" => {
            let project = arg(args, "project_path").ok_or("project_path is required")?;
            let summary = arg(args, "summary").ok_or("summary is required")?;
            let files: Vec<String> = args
                .get("files")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let id = queue(json!({ "type": "handoff", "projectPath": project, "summary": summary, "nextStep": arg(args, "next_step"), "files": files }))?;
            Ok(format!("Queued ({id}). Kontinue will start a thread with this hand-off."))
        }
        other => Err(format!("Unknown tool: {other}")),
    }
}

/// Longest a tool call blocks unless the app says otherwise: some agents
/// give up on a tool after about a minute.
const DEFAULT_MAX_WAIT_SECS: u64 = 45;

/// How long a call may block. The app raises it (KODE_MAX_WAIT_SECS) for
/// agents whose tool timeout it also raises, so sub-agents can finish within
/// one call instead of the model polling every 45 seconds.
fn max_wait_secs() -> u64 {
    std::env::var("KODE_MAX_WAIT_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|secs| secs.clamp(15, 3_600))
        .unwrap_or(DEFAULT_MAX_WAIT_SECS)
}

fn wait_label(secs: u64) -> String {
    if secs >= 120 { format!("{} minutes", secs / 60) } else { format!("{secs} seconds") }
}

/// Wait (up to `secs`) for the app to finish a request. Err holds how far it
/// is, or nothing when the app never picked it up.
fn wait_for_answer(id: &str, secs: u64) -> Result<Value, Option<Value>> {
    let path = desk_dir().map(|dir| dir.join("results").join(format!("{id}.json"))).ok_or(None)?;
    let started = std::time::Instant::now();
    let deadline = started + std::time::Duration::from_secs(secs);
    let mut last: Option<Value> = None;
    loop {
        // Nothing picked it up within a minute: the app is likely closed, so
        // say so now instead of blocking for the whole wait.
        if last.is_none() && !path.exists() && started.elapsed() > std::time::Duration::from_secs(60) {
            return Err(None);
        }
        if let Some(result) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            if result.get("done").and_then(Value::as_bool) == Some(true) {
                return Ok(result);
            }
            last = Some(result);
        }
        if std::time::Instant::now() >= deadline {
            return Err(last);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// The final report of sub-agents once done, else progress and the id.
fn wait_for_result(id: &str, secs: u64) -> String {
    let last = match wait_for_answer(id, secs) {
        Ok(done) => return done["report"].as_str().unwrap_or("Sub-agents finished.").to_string(),
        Err(last) => last,
    };
    match last {
        None => format!(
            "Queued ({id}), but Kontinue hasn't picked it up yet. Is the app open? Call wait_for_subagents with this id to check again."
        ),
        Some(progress) => {
            let lines: Vec<String> = progress
                .get("runs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|run| {
                    let field = |key: &str| run.get(key).and_then(Value::as_str).unwrap_or("");
                    format!("- {}: {}", field("model"), field("status"))
                })
                .collect();
            format!(
                "Sub-agents still working ({id}):\n{}\nCall wait_for_subagents with this id to keep waiting.",
                lines.join("\n")
            )
        }
    }
}

/// Handle one JSON-RPC message; None for notifications.
pub(crate) fn handle(message: &Value) -> Option<Value> {
    let id = message.get("id").cloned()?;
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": message.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL_VERSION),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "kontinue", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_list() }),
        "tools/call" => {
            let name = message.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = message.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            let state = read_state();
            match call_tool(name, &args, &state) {
                Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
                Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
            }
        }
        _ => {
            return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Unknown method {method}") } }));
        }
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Blocking stdio loop (newline-delimited JSON-RPC).
pub fn run_stdio() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<Value>(line.trim()) else { continue };
        if let Some(reply) = handle(&message) {
            let _ = writeln!(stdout, "{reply}");
            let _ = stdout.flush();
        }
    }
}

// ---------------------------------------------------------------------------
// App side: publish state, take inbox requests, show how to connect.
// ---------------------------------------------------------------------------

pub fn kode_orch_write_state(state: Value) -> Result<(), String> {
    let dir = desk_dir().ok_or("No home folder.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join("state.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&state).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join("state.json")).map_err(|e| e.to_string())
}

/// Read and clear queued requests.
pub fn kode_orch_take_inbox() -> Vec<Value> {
    let Some(dir) = desk_dir() else { return Vec::new() };
    let path = dir.join("inbox.jsonl");
    let taking = dir.join("inbox.taking");
    if std::fs::rename(&path, &taking).is_err() {
        return Vec::new();
    }
    let text = std::fs::read_to_string(&taking).unwrap_or_default();
    let _ = std::fs::remove_file(&taking);
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Progress or the final report of a run_subagents request, for the waiting
/// MCP server (see wait_for_result).
pub fn kode_orch_write_result(id: String, result: Value) -> Result<(), String> {
    if !id.starts_with("req-") || id.contains(['/', '\\', '.']) {
        return Err(format!("`{id}` is not a request id."));
    }
    let dir = desk_dir().ok_or("No home folder.")?.join("results");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{id}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(&result).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(format!("{id}.json"))).map_err(|e| e.to_string())
}

/// The command other agents use to start this server.
#[tauri::command(async)]
pub fn kode_mcp_server_command() -> Result<Value, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(json!({ "command": exe.to_string_lossy(), "args": ["--kode-mcp"] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Value {
        json!({
            "projects": [{ "name": "web", "path": "/repo/web" }],
            "threads": [
                { "id": "t1", "title": "Fix login redirect", "projectPath": "/repo/web", "projectName": "web", "preview": "clerk" },
                { "id": "t2", "title": "Billing page", "projectPath": "/repo/api", "projectName": "api", "preview": "stripe webhooks" }
            ]
        })
    }

    #[test]
    fn a_to_do_list_reaches_the_app() {
        let chat = format!("test-{}/..", std::process::id());
        let file = todos_file(&chat).unwrap();
        assert!(file.ends_with(format!("todos/test-{}.json", std::process::id())) && todos_file("../").is_none());
        let list = json!({ "todos": [{ "content": " Look ", "status": "completed" }, { "content": "Fix", "status": "in_progress" }, { "content": "Test", "status": "later" }, { "content": "" }] });
        update_todos(&list, &chat).unwrap();
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(kept, json!([{ "title": "Look", "status": "completed" }, { "title": "Fix", "status": "in_progress" }, { "title": "Test", "status": "pending" }]));
        assert!(update_todos(&json!({}), &chat).is_err());
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn answers_initialize_and_lists_tools() {
        let init = handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } })).unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        let tools = handle(&json!({ "id": 2, "method": "tools/list" })).unwrap();
        let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"checkpoint_kontinue_session"));
        assert!(["start_thread", "message_thread", "read_thread"].iter().all(|name| names.contains(name)));
        assert!(names.contains(&"run_subagents"));
        assert!(handle(&json!({ "method": "notifications/initialized" })).is_none());
    }

    #[test]
    fn lists_published_models() {
        let state = json!({ "models": [{ "id": "cli:codex:gpt", "name": "GPT (Codex)" }] });
        assert!(call_tool("list_models", &json!({}), &state).unwrap().contains("GPT (Codex)"));
        assert!(call_tool("list_models", &json!({}), &json!({})).is_err());
    }

    #[test]
    fn subagents_need_a_main_chat_and_a_real_id() {
        // Sub-agents' own sessions run without KODE_PARENT_CHAT_ID.
        if std::env::var("KODE_PARENT_CHAT_ID").is_err() {
            let error = call_tool("run_subagents", &json!({ "task": "t", "models": ["a"] }), &json!({})).unwrap_err();
            assert!(error.contains("main agent"));
        }
        assert!(call_tool("wait_for_subagents", &json!({ "id": "../../etc/passwd" }), &json!({})).is_err());
    }

    #[test]
    fn lists_and_searches_threads() {
        let list = call_tool("list_threads", &json!({ "project": "web" }), &state()).unwrap();
        assert!(list.contains("t1") && !list.contains("t2"));
        let found = call_tool("search_threads", &json!({ "query": "stripe" }), &state()).unwrap();
        assert!(found.contains("t2") && !found.contains("t1"));
    }
}
