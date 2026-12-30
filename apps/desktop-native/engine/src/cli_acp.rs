// Agent Client Protocol (ACP) client: drives agents such as Gemini CLI or
// OpenCode over stdio JSON-RPC (https://agentclientprotocol.com): initialize →
// session/new (or session/load to continue) → session/prompt, streaming
// `session/update` notifications to the frontend. After a turn the agent stays
// ready for the next message for a while: starting one takes seconds, and it
// then reads the whole chat again.
//
// We advertise no file-system or terminal capabilities, so the agent does its
// own reads, writes and commands in the project folder; permission requests
// are answered from Kode's agent mode.

use super::{
    cli_command, kill_tree, clip, resolve_binary, CliConfig, CliEvent, CliModel, CliProvider,
    CliRunRequest, CliRunResult, CliRunState, CliTaskResult, CliTodo, OnEvent, Parser,
};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

/// ACP error code for "sign in first".
const AUTH_REQUIRED: i64 = -32000;

struct AcpError {
    code: i64,
    message: String,
}

impl AcpError {
    fn closed() -> Self {
        Self { code: 0, message: "The agent closed the connection.".to_string() }
    }

    fn into_message(self) -> String {
        // Google stopped serving Gemini CLI to personal Google accounts and
        // answers sign-in with this. Nothing on this computer can fix it.
        if self.message.contains("no longer supported for Gemini Code Assist") {
            return "Google no longer lets personal Google accounts use Gemini CLI. Switch this provider's sign-in to Gemini API key (add GEMINI_API_KEY) or Vertex AI, or use Antigravity instead.".to_string();
        }
        if self.code == AUTH_REQUIRED {
            format!("{}. Set it up in Settings, Agents.", self.message.trim_end_matches('.'))
        } else {
            self.message
        }
    }
}

/// What to do with messages the agent sends while we wait for a reply.
trait Handler {
    fn notification(&mut self, method: &str, params: &Value);
    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, String)>;
}

struct Conn {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
    pid: u32,
    stderr: Arc<Mutex<String>>,
    /// It can look at pictures.
    sees: bool,
}

impl Conn {
    fn spawn(
        binary: &Path,
        config: &CliConfig,
        cwd: &Path,
        on_stderr: Option<Channel<String>>,
    ) -> Result<Self, String> {
        super::registry::repair_macos_par_signature(binary);
        let mut cmd = cli_command(CliProvider::Acp, binary, config);
        // The command's first word is the binary (or the Binary path override).
        let args: Vec<String> = config
            .command
            .iter()
            .skip(1)
            .chain(config.launch_args.iter())
            .cloned()
            .collect();
        cmd.args(&args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .spawn()
            .map_err(|error| format!("Could not start `{}`: {error}", binary.display()))?;
        let stdin = child.stdin.take().ok_or("The agent has no input.")?;
        let stdout = child.stdout.take().ok_or("The agent has no output.")?;
        let pid = child.id().unwrap_or(0);

        // Keep the tail of stderr for error messages; optionally stream it.
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(err) = child.stderr.take() {
            let tail = stderr.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(channel) = &on_stderr {
                        let _ = channel.send(line.clone());
                    }
                    if let Ok(mut all) = tail.lock() {
                        all.push_str(&line);
                        all.push('\n');
                        if all.len() > 8000 {
                            let cut = all.len() - 4000;
                            let mut start = cut;
                            while !all.is_char_boundary(start) {
                                start += 1;
                            }
                            all.drain(..start);
                        }
                    }
                }
            });
        }
        Ok(Self { child, stdin, lines: BufReader::new(stdout).lines(), next_id: 0, pid, stderr, sees: false })
    }

    async fn write(&mut self, message: &Value) -> Result<(), AcpError> {
        let mut line = message.to_string();
        line.push('\n');
        let io = |e: std::io::Error| AcpError { code: 0, message: format!("The agent stopped: {e}") };
        self.stdin.write_all(line.as_bytes()).await.map_err(io)?;
        self.stdin.flush().await.map_err(io)
    }

    async fn request(
        &mut self,
        method: &str,
        params: Value,
        handler: &mut (dyn Handler + Send),
    ) -> Result<Value, AcpError> {
        let id = self.ask(method, params).await?;
        self.answer(id, handler).await
    }

    async fn ask(&mut self, method: &str, params: Value) -> Result<u64, AcpError> {
        self.next_id += 1;
        let id = self.next_id;
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await?;
        Ok(id)
    }

    /// A turn. When you stop it the agent is told so and ends it itself, which
    /// keeps its session open for the next message.
    async fn prompt(
        &mut self,
        session: &str,
        text: &str,
        images: &[String],
        handler: &mut (dyn Handler + Send),
        stopped: impl std::future::Future<Output = ()>,
    ) -> Result<Value, AcpError> {
        let images = images.iter().filter(|_| self.sees).filter_map(|url| super::picture(url));
        let images = images.map(|(kind, data)| json!({ "type": "image", "mimeType": kind, "data": data }));
        let parts: Vec<Value> = images.chain([json!({ "type": "text", "text": text })]).collect();
        let id = self.ask("session/prompt", json!({ "sessionId": session, "prompt": parts })).await?;
        tokio::select! {
            answer = self.answer(id, handler) => return answer,
            () = stopped => {}
        }
        self.write(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } })).await?;
        self.answer(id, handler).await
    }

    async fn answer(&mut self, id: u64, handler: &mut (dyn Handler + Send)) -> Result<Value, AcpError> {
        loop {
            let line = self
                .lines
                .next_line()
                .await
                .map_err(|e| AcpError { code: 0, message: e.to_string() })?
                .ok_or_else(AcpError::closed)?;
            let Ok(message) = serde_json::from_str::<Value>(line.trim()) else {
                continue; // agents sometimes log to stdout
            };
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            match (message.get("method").and_then(Value::as_str), message.get("id")) {
                // A request from the agent: answer it, then keep waiting.
                (Some(name), Some(request_id)) => {
                    let reply = match handler.request(name, &params) {
                        Ok(result) => json!({ "jsonrpc": "2.0", "id": request_id, "result": result }),
                        Err((code, text)) => json!({
                            "jsonrpc": "2.0",
                            "id": request_id,
                            "error": { "code": code, "message": text }
                        }),
                    };
                    self.write(&reply).await?;
                }
                (Some(name), None) => handler.notification(name, &params),
                (None, Some(response_id)) if response_id.as_u64() == Some(id) => {
                    if let Some(error) = message.get("error") {
                        let data_msg = error
                            .pointer("/data/message")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty());
                        return Err(AcpError {
                            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                            message: data_msg
                                .or_else(|| error.get("message").and_then(Value::as_str))
                                .unwrap_or("The agent returned an error.")
                                .to_string(),
                        });
                    }
                    return Ok(message.get("result").cloned().unwrap_or(Value::Null));
                }
                _ => {}
            }
        }
    }

    fn stderr_tail(&self) -> String {
        self.stderr.lock().map(|s| s.trim().to_string()).unwrap_or_default()
    }

    fn stop(&mut self) {
        kill_tree(self.pid);
        let _ = self.child.start_kill();
    }
}

/// How long an agent may take to stop a turn when you ask, before it is ended.
const STOPS_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// How long an agent waits for another message, and how many wait at once
/// (each is a program of a few hundred MB).
const WAITS_FOR: std::time::Duration = std::time::Duration::from_secs(10 * 60);
const WAIT_AT_ONCE: usize = 3;

/// An agent between two turns, with its session open.
struct Waiting {
    conn: Conn,
    session: String,
    /// The answer that opened the session: its models and options.
    setup: Value,
    started_with: Value,
    number: u64,
}

static WAITING: Mutex<Vec<Waiting>> = Mutex::new(Vec::new());

/// Everything an agent is started with. One started with anything else can't
/// take this turn.
fn started_with(binary: &Path, req: &CliRunRequest) -> Value {
    let config = &req.config;
    json!({
        "binary": binary, "command": config.command, "args": config.launch_args, "env": config.env, "secrets": config.secret_env,
        "home": config.home_dir, "instance": config.instance, "root": req.root,
        "mcp": req.mcp_servers.iter().map(|one| json!([one.name, one.command, one.args, one.env])).collect::<Vec<_>>(),
    })
}

/// The agent that has this session open, if it can go on with it.
async fn take_waiting(session: &str, started_with: &Value, fork: bool) -> Option<(Conn, Value)> {
    let mut found = {
        let mut waiting = WAITING.lock().ok()?;
        let at = waiting.iter().position(|one| one.session == session)?;
        waiting.remove(at)
    };
    // What it said since its last turn belongs to nothing on screen.
    let open = loop {
        match tokio::time::timeout(std::time::Duration::from_millis(1), found.conn.lines.next_line()).await {
            Ok(Ok(Some(_))) => {}
            Ok(_) => break false,
            Err(_) => break matches!(found.conn.child.try_wait(), Ok(None)),
        }
    };
    if !open || fork || found.started_with != *started_with {
        found.conn.stop();
        return None;
    }
    if let Ok(mut said) = found.conn.stderr.lock() {
        said.clear();
    }
    Some((found.conn, found.setup))
}

fn keep_waiting(conn: Conn, session: String, setup: Value, started_with: Value) {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let number = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let Ok(mut waiting) = WAITING.lock() else { return };
    waiting.push(Waiting { conn, session, setup, started_with, number });
    if waiting.len() > WAIT_AT_ONCE {
        waiting.remove(0).conn.stop();
    }
    tokio::spawn(async move {
        tokio::time::sleep(WAITS_FOR).await;
        if let Ok(mut waiting) = WAITING.lock() {
            if let Some(at) = waiting.iter().position(|one| one.number == number) {
                waiting.remove(at).conn.stop();
            }
        }
    });
}

/// Stops the agents that wait for a message: the app closes, their sign-in
/// changed, or their folder is going away.
pub fn stop_waiting() {
    let waiting = WAITING.lock().map(|mut all| std::mem::take(&mut *all)).unwrap_or_default();
    for mut one in waiting {
        one.conn.stop();
    }
}

fn initialize_params() -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": {
            "fs": { "readTextFile": false, "writeTextFile": false },
            "terminal": false
        },
        "clientInfo": {
            "name": "kontinue-kode",
            "title": "Kontinue Kode",
            "version": env!("CARGO_PKG_VERSION")
        }
    })
}

/// Answers permission requests "no" and rejects everything else (probes).
struct NullHandler;

impl Handler for NullHandler {
    fn notification(&mut self, _method: &str, _params: &Value) {}
    fn request(&mut self, method: &str, _params: &Value) -> Result<Value, (i64, String)> {
        if method == "session/request_permission" {
            return Ok(json!({ "outcome": { "outcome": "cancelled" } }));
        }
        Err((-32601, format!("{method} is not supported")))
    }
}

/// Pick a permission option from Kode's agent mode.
fn permission_reply(mode: &str, params: &Value) -> (Value, bool) {
    let kind = params.pointer("/toolCall/kind").and_then(Value::as_str).unwrap_or("other");
    let read_only = matches!(kind, "read" | "search" | "think" | "fetch");
    let allow = match mode {
        "full_access" | "auto" => true,
        "auto_edits" | "design" => read_only || matches!(kind, "edit" | "delete" | "move"),
        _ => read_only,
    };
    let options = params.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
    let pick = |kinds: &[&str]| {
        options.iter().find_map(|o| {
            let k = o.get("kind").and_then(Value::as_str)?;
            kinds.contains(&k).then(|| o.get("optionId").cloned()).flatten()
        })
    };
    let chosen = if allow {
        pick(&["allow_once", "allow_always"])
    } else {
        pick(&["reject_once", "reject_always"])
    };
    let reply = match chosen {
        Some(id) => json!({ "outcome": { "outcome": "selected", "optionId": id } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    };
    (reply, allow)
}

struct TurnHandler<'a> {
    parser: &'a mut Parser,
    on_event: &'a OnEvent,
    mode: String,
    /// While `session/load` replays history, ignore its updates.
    replaying: bool,
    denied: Vec<String>,
}

impl TurnHandler<'_> {
    fn emit(&self, events: Vec<CliEvent>) {
        for event in events {
            (self.on_event)(event);
        }
    }
}

impl Handler for TurnHandler<'_> {
    fn notification(&mut self, method: &str, params: &Value) {
        if method == "session/update" && !self.replaying {
            let events = map_update(self.parser, params);
            self.emit(events);
        }
    }

    fn request(&mut self, method: &str, params: &Value) -> Result<Value, (i64, String)> {
        match method {
            "session/request_permission" => {
                let (reply, allowed) = permission_reply(&self.mode, params);
                if !allowed {
                    let title = params
                        .pointer("/toolCall/title")
                        .and_then(Value::as_str)
                        .unwrap_or("a tool")
                        .to_string();
                    self.denied.push(title);
                }
                Ok(reply)
            }
            _ => Err((-32601, format!("{method} is not supported by Kontinue Kode"))),
        }
    }
}

fn tool_output(update: &Value) -> String {
    let from_content = update
        .get("content")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item.get("type").and_then(Value::as_str) {
                    Some("content") => item.pointer("/content/text").and_then(Value::as_str).map(str::to_string),
                    Some("diff") => item
                        .get("path")
                        .and_then(Value::as_str)
                        .map(|path| format!("Edited {path}")),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    if !from_content.is_empty() {
        return from_content;
    }
    match update.get("rawOutput") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Tokens a finished prompt took, without text read again from the cache. In
/// the protocol's `usage`, or where Gemini CLI puts them.
fn turn_tokens(result: &Value) -> Option<u64> {
    let count = |parent: &Value, key: &str| parent.get(key).and_then(Value::as_u64);
    if let Some(usage) = result.get("usage").filter(|usage| usage.is_object()) {
        let parts: Vec<u64> = ["inputTokens", "outputTokens", "thoughtTokens"].iter().filter_map(|key| count(usage, key)).collect();
        return if parts.is_empty() { count(usage, "totalTokens") } else { Some(parts.iter().sum()) };
    }
    let quota = result.pointer("/_meta/quota/token_count")?;
    Some(count(quota, "input_tokens")? + count(quota, "output_tokens").unwrap_or(0))
}

/// Map one `session/update` notification to Kode events.
pub(super) fn map_update(parser: &mut Parser, params: &Value) -> Vec<CliEvent> {
    let mut out = Vec::new();
    let Some(update) = params.get("update") else { return out };
    let text = update.pointer("/content/text").and_then(Value::as_str);
    match update.get("sessionUpdate").and_then(Value::as_str) {
        Some("agent_message_chunk") => {
            if let Some(text) = text {
                parser.push_text(text, &mut out);
            }
        }
        Some("agent_thought_chunk") => {
            if let Some(text) = text.filter(|t| !t.is_empty()) {
                out.push(CliEvent::Reasoning { delta: text.to_string() });
            }
        }
        Some(kind @ ("tool_call" | "tool_call_update")) => {
            let id = update.get("toolCallId").and_then(Value::as_str).unwrap_or_default().to_string();
            if kind == "tool_call" || update.get("title").is_some() {
                parser.tool_since_text = true;
                let mut input = update
                    .get("rawInput")
                    .cloned()
                    .filter(Value::is_object)
                    .unwrap_or_else(|| json!({}));
                input["title"] = update.get("title").cloned().unwrap_or(Value::Null);
                input["kind"] = update.get("kind").cloned().unwrap_or(Value::Null);
                out.push(CliEvent::ToolStart { id: id.clone(), name: "acp".to_string(), input });
            }
            match update.get("status").and_then(Value::as_str) {
                Some(status @ ("completed" | "failed")) => out.push(CliEvent::ToolEnd {
                    id,
                    output: clip(&tool_output(update)),
                    is_error: status == "failed",
                }),
                _ => {}
            }
        }
        // { used, size }: tokens in context and the window size.
        Some("usage_update") => {
            let used = update.get("used").and_then(Value::as_u64);
            let window = update.get("size").and_then(Value::as_u64);
            if used.is_some() || window.is_some() {
                out.push(CliEvent::Usage { used, window });
            }
        }
        Some("plan") => {
            let items = update
                .get("entries")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .map(|entry| CliTodo {
                            title: entry.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
                            status: entry
                                .get("status")
                                .and_then(Value::as_str)
                                .unwrap_or("pending")
                                .to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            out.push(CliEvent::Todos { items });
        }
        _ => {}
    }
    out
}

/// Models offered by a session setup result: the `models` field, or a
/// config option in the "model" category.
fn models_from(setup: &Value) -> Vec<CliModel> {
    if let Some(list) = setup.pointer("/models/availableModels").and_then(Value::as_array) {
        return list
            .iter()
            .filter_map(|m| {
                let id = m.get("modelId").and_then(Value::as_str)?;
                let name = m.get("name").and_then(Value::as_str).unwrap_or(id);
                Some(CliModel { id: id.to_string(), name: name.to_string(), efforts: Vec::new(), asked: false })
            })
            .collect();
    }
    let Some(option) = model_option(setup) else { return Vec::new() };
    let mut models = Vec::new();
    collect_options(option.get("options").unwrap_or(&Value::Null), &mut models);
    models
}

fn model_option(setup: &Value) -> Option<&Value> {
    setup.get("configOptions")?.as_array()?.iter().find(|o| {
        o.get("category").and_then(Value::as_str) == Some("model")
            || o.get("id").and_then(Value::as_str) == Some("model")
    })
}

fn collect_options(options: &Value, out: &mut Vec<CliModel>) {
    for option in options.as_array().into_iter().flatten() {
        if let Some(nested) = option.get("options") {
            collect_options(nested, out); // grouped options
        } else if let Some(value) = option.get("value").and_then(Value::as_str) {
            let name = option.get("name").and_then(Value::as_str).unwrap_or(value);
            out.push(CliModel { id: value.to_string(), name: name.to_string(), efforts: Vec::new(), asked: false });
        }
    }
}

/// Switches the session's model. Returns the agent's updated config options
/// when it sends them (they can change with the model, e.g. its efforts).
async fn select_model(
    conn: &mut Conn,
    handler: &mut (dyn Handler + Send),
    session_id: &str,
    setup: &Value,
    model: &str,
) -> Result<Option<Value>, AcpError> {
    let answer = if setup.get("models").is_some() {
        conn.request("session/set_model", json!({ "sessionId": session_id, "modelId": model }), handler)
            .await?
    } else if let Some(id) = model_option(setup).and_then(|o| o.get("id")).and_then(Value::as_str) {
        let params = json!({ "sessionId": session_id, "configId": id, "value": model });
        conn.request("session/set_config_option", params, handler).await?
    } else {
        return Ok(None);
    };
    Ok(answer.get("configOptions").filter(|o| o.is_array()).cloned())
}

/// Kode's effort names, lowest first.
const EFFORT_ORDER: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/// "Xhigh", "extra-high", "Extra High" → "xhigh"; anything else lowercased.
fn effort_name(text: &str) -> String {
    let t = text.trim().to_ascii_lowercase().replace([' ', '-', '_'], "");
    match t.as_str() {
        "extrahigh" | "veryhigh" => "xhigh".into(),
        "maximum" => "max".into(),
        "med" => "medium".into(),
        "none" | "disabled" => "off".into(),
        other => other.to_string(),
    }
}

/// The agent's reasoning setting: a config option in the "thought_level"
/// category (OpenCode's "effort", for one).
fn thought_option(options: &Value) -> Option<&Value> {
    options.as_array()?.iter().find(|o| {
        o.get("category").and_then(Value::as_str) == Some("thought_level")
            || matches!(o.get("id").and_then(Value::as_str), Some("effort" | "reasoning_effort" | "thought_level"))
    })
}

/// (value, effort name) for each choice of a thought-level option that maps
/// to a Kode effort; "default" and unknown names are left out.
fn thought_choices(option: &Value) -> Vec<(String, String)> {
    let mut flat = Vec::new();
    collect_options(option.get("options").unwrap_or(&Value::Null), &mut flat);
    flat.into_iter()
        .filter_map(|choice| {
            let by_value = effort_name(&choice.id);
            let name = if EFFORT_ORDER.contains(&by_value.as_str()) { by_value } else { effort_name(&choice.name) };
            EFFORT_ORDER.contains(&name.as_str()).then_some((choice.id, name))
        })
        .collect()
}

/// The choice for a requested effort: the same level, else the closest one
/// below it, else the lowest offered.
fn pick_thought(choices: &[(String, String)], effort: &str) -> Option<String> {
    let want = EFFORT_ORDER.iter().position(|e| *e == effort)?;
    let rank = |name: &str| EFFORT_ORDER.iter().position(|e| *e == name).unwrap_or(0);
    // Thinking goes off only when you ask for that.
    let choices: Vec<&(String, String)> = choices.iter().filter(|(_, name)| (name == "off") == (effort == "off")).collect();
    choices
        .iter()
        .filter(|(_, name)| rank(name) <= want)
        .max_by_key(|(_, name)| rank(name))
        .or_else(|| choices.iter().min_by_key(|(_, name)| rank(name)))
        .map(|(value, _)| value.clone())
}

/// Cursor puts the level inside the model id: "gpt-6-sol[context=272k,
/// reasoning=medium,fast=false]". Returns the id with the level replaced, or
/// None when the id carries no level.
pub(super) fn model_with_effort(model: &str, effort: &str) -> Option<String> {
    let open = model.find('[')?;
    let inner = model[open + 1..].strip_suffix(']')?;
    let mut changed = false;
    let parts: Vec<String> = inner
        .split(',')
        .map(|part| match part.split_once('=') {
            Some((key, _)) if matches!(key.trim(), "reasoning_effort" | "effort" | "reasoning") => {
                changed = true;
                format!("{}={effort}", key.trim())
            }
            _ => part.to_string(),
        })
        .collect();
    changed.then(|| format!("{}[{}]", &model[..open], parts.join(",")))
}

/// Non-interactive auth methods can authenticate immediately without opening a
/// browser, so `probe_models` can send `authenticate` when the agent hasn't
/// stored a selection yet.
fn is_noninteractive_auth(method: &str) -> bool {
    !method.is_empty() && !method.starts_with("oauth")
}

/// `session/new`, signing in once with the chosen method if the agent asks.
/// Gemini CLI forgets the sign-in method between processes unless its own
/// settings name one, so without this it reports a missing API key even
/// when the user picked their Google account.
async fn new_session(
    conn: &mut Conn,
    handler: &mut (dyn Handler + Send),
    params: Value,
    config: &CliConfig,
    allow_oauth: bool,
) -> Result<Value, AcpError> {
    let method = config.auth_method.trim();
    match conn.request("session/new", params.clone(), handler).await {
        Err(error)
            if error.code == AUTH_REQUIRED
                && !method.is_empty()
                && (allow_oauth || is_noninteractive_auth(method)) =>
        {
            conn.request("authenticate", json!({ "methodId": method }), handler).await?;
            conn.request("session/new", params, handler).await
        }
        other => other,
    }
}

/// Run one turn with an ACP agent.
pub(super) async fn run(
    state: &CliRunState,
    run_id: u32,
    binary: &Path,
    req: &CliRunRequest,
    on_event: OnEvent,
) -> Result<CliRunResult, String> {
    let root = Path::new(&req.root);
    let started_with = started_with(binary, req);
    let previous = req.session_id.as_deref().filter(|id| !id.is_empty());
    let ready = match previous {
        Some(id) => take_waiting(id, &started_with, req.fork).await,
        None => None,
    };
    let (mut conn, ready) = match ready {
        Some((conn, setup)) => (conn, previous.map(|id| (id.to_string(), setup))),
        None => (Conn::spawn(binary, &req.config, root, None)?, None),
    };
    let mut opened: Option<(String, Value)> = None;
    state.runs.lock().map_err(|_| "Run state unavailable")?.insert(run_id, conn.pid);
    if let Ok(mut asks) = state.asks.lock() {
        asks.insert(run_id);
    }

    let mut parser = Parser::new(CliProvider::Acp, req.session_id.clone());
    let mut notices = Vec::new();
    let mut handler = TurnHandler {
        parser: &mut parser,
        on_event: &on_event,
        mode: req.mode.clone(),
        replaying: false,
        denied: Vec::new(),
    };

    let work = async {
        let mut session = ready;
        if session.is_none() {
            let init = conn.request("initialize", initialize_params(), &mut handler).await?;
            conn.sees = init.pointer("/agentCapabilities/promptCapabilities/image").and_then(Value::as_bool).unwrap_or(false);
            let can_load = init.pointer("/agentCapabilities/loadSession").and_then(Value::as_bool).unwrap_or(false);
            if let Some(previous) = previous {
                if can_load {
                    handler.replaying = true;
                    let params = json!({ "sessionId": previous, "cwd": req.root, "mcpServers": super::acp_mcp_servers(req) });
                    match conn.request("session/load", params, &mut handler).await {
                        Ok(setup) => session = Some((previous.to_string(), setup)),
                        Err(error) if error.code == AUTH_REQUIRED => return Err(error),
                        Err(_) => notices.push("Could not continue the earlier agent session, so this turn started a new one.".to_string()),
                    }
                    handler.replaying = false;
                } else {
                    notices.push("This agent cannot continue earlier sessions, so this turn started a new one.".to_string());
                }
            }
        }
        let (session_id, setup) = match session {
            Some(found) => found,
            None => {
                let params = json!({ "cwd": req.root, "mcpServers": super::acp_mcp_servers(req) });
                let setup = new_session(&mut conn, &mut handler, params, &req.config, true).await?;
                let id = setup.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
                (id, setup)
            }
        };
        opened = Some((session_id.clone(), setup.clone()));
        let mut events = Vec::new();
        handler.parser.set_session(Some(&session_id), None, &mut events);
        handler.emit(events);

        let mut options = setup.get("configOptions").cloned().unwrap_or(Value::Null);
        let effort = req.effort.as_deref().map(effort_name).filter(|e| EFFORT_ORDER.contains(&e.as_str()));
        if let Some(model) = req.model.as_deref().filter(|m| !m.is_empty()) {
            // Cursor: the level is part of the model id. Try it with the chosen
            // level first and fall back to the id as listed.
            let leveled = effort.as_deref().and_then(|e| model_with_effort(model, e)).filter(|m| m != model);
            let mut switched = None;
            if let Some(leveled) = leveled.as_deref() {
                switched = select_model(&mut conn, &mut handler, &session_id, &setup, leveled).await.ok();
            }
            let result = match switched {
                Some(answer) => Ok(answer),
                None => select_model(&mut conn, &mut handler, &session_id, &setup, model).await,
            };
            match result {
                Ok(Some(updated)) => options = updated,
                Ok(None) => {}
                Err(error) => notices.push(format!("Could not switch to {model}: {}", error.message)),
            }
        }
        // Agents with a reasoning setting (OpenCode's "effort"): tell the
        // composer what this model offers, then apply the chat's level.
        if let Some(option) = thought_option(&options).cloned() {
            let choices = thought_choices(&option);
            if !choices.is_empty() {
                let mut levels: Vec<String> = choices.iter().map(|(_, name)| name.clone()).collect();
                levels.dedup();
                handler.emit(vec![CliEvent::Efforts { levels }]);
            }
            let config_id = option.get("id").and_then(Value::as_str);
            if let (Some(config_id), Some(value)) = (config_id, effort.as_deref().and_then(|e| pick_thought(&choices, e))) {
                let current = option.get("currentValue").and_then(Value::as_str);
                if current != Some(value.as_str()) {
                    let params = json!({ "sessionId": session_id, "configId": config_id, "value": value });
                    if let Err(error) = conn.request("session/set_config_option", params, &mut handler).await {
                        notices.push(format!("Could not set the reasoning level: {}", error.message));
                    }
                }
            }
        }

        let result = conn.prompt(&session_id, &req.prompt, &req.images, &mut handler, state.until_stopped(run_id)).await?;
        if let Some(tokens) = turn_tokens(&result) {
            handler.emit(vec![CliEvent::Spent { tokens }]);
        }
        match result.get("stopReason").and_then(Value::as_str) {
            Some("refusal") => notices.push("The agent declined this request.".to_string()),
            Some("max_tokens") => notices.push("The agent stopped at its output limit.".to_string()),
            Some("max_turn_requests") => notices.push("The agent stopped at its step limit.".to_string()),
            _ => {}
        }
        Ok::<(), AcpError>(())
    };
    let given_up = async {
        state.until_stopped(run_id).await;
        tokio::time::sleep(STOPS_WITHIN).await;
    };
    let outcome: Result<(), AcpError> = tokio::select! {
        outcome = work => outcome,
        () = given_up => Err(AcpError::closed()),
    };

    if !handler.denied.is_empty() {
        let mut denied = std::mem::take(&mut handler.denied);
        denied.dedup();
        notices.push(format!(
            "Not allowed in this mode: {}. Switch Kode to a mode with more access to let the agent do this.",
            denied.join(", ")
        ));
    }
    for message in notices {
        on_event(CliEvent::Notice { message });
    }

    let stderr = conn.stderr_tail();
    if let Ok(mut runs) = state.runs.lock() {
        runs.remove(&run_id);
    }
    let stopped = state.stopped.lock().map(|mut set| set.remove(&run_id)).unwrap_or(false);
    if let Ok(mut asks) = state.asks.lock() {
        asks.remove(&run_id);
    }
    match opened.filter(|(id, _)| outcome.is_ok() && !id.is_empty()) {
        Some((session, setup)) => keep_waiting(conn, session, setup, started_with),
        None => conn.stop(),
    }

    let error = match outcome {
        Ok(()) => None,
        Err(_) if stopped => None,
        Err(error) => {
            let message = error.into_message();
            Some(if stderr.is_empty() || message.contains(&stderr) {
                message
            } else {
                let tail: String = stderr.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                format!("{message}\n{tail}")
            })
        }
    };
    Ok(CliRunResult {
        session_id: parser.session_id,
        text: parser.text,
        stopped,
        error,
        limit_resets_at: parser.limit_resets_at,
    })
}

/// List the agent's models by opening a throwaway session (no prompt is sent).
pub(super) async fn probe_models(config: &CliConfig) -> Result<Vec<CliModel>, String> {
    let binary = resolve_binary(CliProvider::Acp, config).ok_or("Set the command that starts this agent.")?;
    let dir = std::env::temp_dir().join("kontinue-acp-probe");
    let _ = std::fs::create_dir_all(&dir);
    let mut conn = Conn::spawn(&binary, config, &dir, None)?;
    let mut handler = NullHandler;
    let cwd = dir.to_string_lossy().to_string();
    let result = tokio::time::timeout(std::time::Duration::from_secs(45), async {
        conn.request("initialize", initialize_params(), &mut handler).await?;
        // Only non-OAuth methods may authenticate here: probes run in the
        // background and must never open a browser.
        let params = json!({ "cwd": cwd, "mcpServers": [] });
        new_session(&mut conn, &mut handler, params, config, false).await
    })
    .await;
    let mut models = match &result {
        Ok(Ok(setup)) => models_from(setup),
        _ => Vec::new(),
    };
    if let Ok(Ok(setup)) = &result {
        // Takes a few milliseconds each; an agent that is slower is cut short.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(8), ask_levels(&mut conn, &mut handler, setup, &mut models)).await;
    }
    conn.stop();
    // The test session is now an empty chat in the agent's own history; clear
    // it (and any left by earlier versions) in the background.
    let (binary, config, probe_dir) = (binary.clone(), config.clone(), dir.clone());
    tokio::spawn(async move { forget_probe_sessions(&binary, &config, &probe_dir).await });
    match result {
        Ok(Ok(_)) => Ok(models),
        Ok(Err(error)) => Err(error.into_message()),
        Err(_) => Err(
            "The agent didn't answer within 45 seconds, so its models couldn't load. Press Update to get its newest version. If it still doesn't answer, the agent itself isn't starting on this computer.".to_string(),
        ),
    }
}

/// Which reasoning levels each model has: the agent only says it of the one
/// that is chosen, so the empty test session goes through them all.
async fn ask_levels(conn: &mut Conn, handler: &mut NullHandler, setup: &Value, models: &mut [CliModel]) {
    if setup.get("models").is_some() || thought_option(setup.get("configOptions").unwrap_or(&Value::Null)).is_none() && model_option(setup).is_none() {
        return;
    }
    let Some(session) = setup.get("sessionId").and_then(Value::as_str) else { return };
    for model in models.iter_mut().take(400) {
        let Ok(Some(options)) = select_model(conn, handler, session, setup, &model.id).await else { continue };
        model.asked = true;
        let mut levels: Vec<String> = thought_option(&options).map(thought_choices).unwrap_or_default().into_iter().map(|(_, name)| name).collect();
        levels.dedup();
        model.efforts = levels;
    }
}

/// Deletes the sessions model probes left in the agent's history. Only
/// sessions in the probe's own temp folder are touched, and only for agents
/// whose storage Kontinue knows (OpenCode, Gemini CLI, Antigravity); others keep them.
async fn forget_probe_sessions(binary: &Path, config: &CliConfig, probe_dir: &Path) {
    let probe = crate::system::real_path(probe_dir).unwrap_or_else(|_| probe_dir.to_path_buf());
    let same_dir = |dir: &str| {
        let dir = Path::new(dir.trim());
        dir == probe_dir || crate::system::real_path(dir).map(|d| d == probe).unwrap_or(false)
    };
    match config.preset.as_str() {
        "opencode" => {
            // `session list` covers the project of the folder it runs in.
            let Ok(out) = cli_command(CliProvider::Acp, binary, config)
                .args(["session", "list", "--format", "json", "--max-count", "1000"])
                .current_dir(probe_dir)
                .stdin(Stdio::null())
                .output()
                .await
            else {
                return;
            };
            let sessions: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap_or_default();
            for session in sessions {
                let (Some(id), Some(dir)) = (
                    session.get("id").and_then(Value::as_str),
                    session.get("directory").and_then(Value::as_str),
                ) else {
                    continue;
                };
                if same_dir(dir) {
                    let _ = cli_command(CliProvider::Acp, binary, config)
                        .args(["session", "delete", id])
                        .current_dir(probe_dir)
                        .stdin(Stdio::null())
                        .output()
                        .await;
                }
            }
        }
        "gemini" => {
            // ~/.gemini/tmp/<project>/ with a `.project_root` naming the folder.
            let base = if !config.home_dir.trim().is_empty() {
                PathBuf::from(super::expand_home(config.home_dir.trim())).join(".gemini")
            } else if let Some(h) = super::login_var("GEMINI_CLI_HOME") {
                PathBuf::from(super::expand_home(&h)).join(".gemini")
            } else {
                let Some(home) = std::env::var_os("HOME") else { return };
                Path::new(&home).join(".gemini")
            };
            let Ok(projects) = std::fs::read_dir(base.join("tmp")) else { return };
            for project in projects.flatten() {
                let root = std::fs::read_to_string(project.path().join(".project_root")).unwrap_or_default();
                if !root.trim().is_empty() && same_dir(&root) {
                    let _ = std::fs::remove_dir_all(project.path().join("chats"));
                }
            }
        }
        "antigravity" => {
            // <gemini_home>/antigravity-acp/conversations/<id>.db + <id>.meta
            let base = if !config.home_dir.trim().is_empty() {
                PathBuf::from(super::expand_home(config.home_dir.trim()))
            } else if let Some(h) = super::login_var("GEMINI_HOME") {
                PathBuf::from(super::expand_home(&h))
            } else {
                let Some(home) = std::env::var_os("HOME") else { return };
                Path::new(&home).join(".gemini")
            };
            let conv_dir = base.join("antigravity-acp").join("conversations");
            let brain_dir = base.join("antigravity-acp").join("brain");
            let Ok(entries) = std::fs::read_dir(&conv_dir) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("meta") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else { continue };
                let Ok(meta) = serde_json::from_str::<Value>(&text) else { continue };
                let Some(cwd) = meta.get("cwd").and_then(Value::as_str) else { continue };
                if same_dir(cwd) {
                    let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
                    let _ = std::fs::remove_file(&path);
                    let _ = std::fs::remove_file(conv_dir.join(format!("{stem}.db")));
                    let _ = std::fs::remove_dir_all(brain_dir.join(&stem));
                }
            }
        }
        _ => {}
    }
}

/// Sign in with the agent's own `authenticate` method (it opens the browser).
pub(super) async fn authenticate(
    state: &CliRunState,
    run_id: u32,
    binary: &Path,
    config: &CliConfig,
    on_line: Channel<String>,
) -> Result<CliTaskResult, String> {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let mut conn = Conn::spawn(binary, config, Path::new(&home), Some(on_line.clone()))?;
    state.runs.lock().map_err(|_| "Run state unavailable")?.insert(run_id, conn.pid);
    let mut handler = NullHandler;

    let result = tokio::time::timeout(std::time::Duration::from_secs(600), async {
        // Sign-in may take minutes in the browser, but starting up must not:
        // an agent that never answers would otherwise spin for ten minutes.
        let init = tokio::time::timeout(
            std::time::Duration::from_secs(60),
            conn.request("initialize", initialize_params(), &mut handler),
        )
        .await
        .map_err(|_| AcpError {
            code: 0,
            message: "The agent didn't start within a minute, so sign-in couldn't begin. Press Update to get its newest version.".to_string(),
        })??;
        let methods = init.get("authMethods").and_then(Value::as_array).cloned().unwrap_or_default();
        if methods.is_empty() {
            let _ = on_line.send("This agent does not need a separate sign-in.".to_string());
            return Ok(());
        }
        let wanted = config.auth_method.trim();
        let method = methods
            .iter()
            .find(|m| m.get("id").and_then(Value::as_str) == Some(wanted))
            .unwrap_or(&methods[0]);
        let id = method.get("id").and_then(Value::as_str).unwrap_or_default();
        let name = method.get("name").and_then(Value::as_str).unwrap_or(id);
        let _ = on_line.send(format!("Signing in with {name}. Finish in your browser if it opens."));
        conn.request("authenticate", json!({ "methodId": id }), &mut handler).await?;
        let _ = on_line.send("Signed in.".to_string());
        Ok::<(), AcpError>(())
    })
    .await;

    conn.stop();
    if let Ok(mut runs) = state.runs.lock() {
        runs.remove(&run_id);
    }
    let stopped = state.stopped.lock().map(|mut set| set.remove(&run_id)).unwrap_or(false);
    let (success, output) = match result {
        Ok(Ok(())) => (true, String::new()),
        Ok(Err(error)) => (false, error.into_message()),
        Err(_) => (false, "Timed out waiting for sign-in.".to_string()),
    };
    if !output.is_empty() {
        let _ = on_line.send(output.clone());
    }
    Ok(CliTaskResult { success: success && !stopped, stopped, output })
}

#[cfg(test)]
mod tests {

    #[test]
    fn opencode_effort_option_maps_to_kode_levels() {
        let options = json!([
            {"id":"model","category":"model","options":[]},
            {"id":"effort","name":"Effort","category":"thought_level","currentValue":"default","options":[
                {"value":"low","name":"Low"},{"value":"medium","name":"Medium"},{"value":"high","name":"High"},
                {"value":"xhigh","name":"Xhigh"},{"value":"max","name":"Max"},{"value":"default","name":"Default"}
            ]}
        ]);
        let option = thought_option(&options).unwrap();
        let choices = thought_choices(option);
        let names: Vec<&str> = choices.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(pick_thought(&choices, "xhigh").as_deref(), Some("xhigh"));
        // Only low/high offered: medium falls to low, minimal to the lowest.
        let few = vec![("l".to_string(), "low".to_string()), ("h".to_string(), "high".to_string())];
        assert_eq!(pick_thought(&few, "medium").as_deref(), Some("l"));
        assert_eq!(pick_thought(&few, "max").as_deref(), Some("h"));
        assert_eq!(pick_thought(&few, "minimal").as_deref(), Some("l"));
    }

    #[test]
    fn cursor_model_ids_carry_the_level() {
        assert_eq!(
            model_with_effort("gpt-6-sol[context=272k,reasoning=medium,fast=false]", "high").as_deref(),
            Some("gpt-6-sol[context=272k,reasoning=high,fast=false]")
        );
        assert_eq!(
            model_with_effort("grok-4.7[context=256k,reasoning_effort=high,fast=true]", "low").as_deref(),
            Some("grok-4.7[context=256k,reasoning_effort=low,fast=true]")
        );
        assert_eq!(model_with_effort("composer-2.5[fast=true]", "high"), None);
        assert_eq!(model_with_effort("default[]", "high"), None);
        assert_eq!(model_with_effort("anthropic/claude-sonnet-5", "high"), None);
    }
    use super::*;

    /// Agents that wait are shared, so these tests take turns.
    #[cfg(unix)]
    static TURNS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// Plays an agent that says how often it was started and opened.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_agent_stays_ready_for_the_next_message() {
        let _turn = TURNS.lock().await;
        let dir = std::env::temp_dir().join(format!("kontinue-acp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let agent = dir.join("agent.sh");
        std::fs::write(
            &agent,
            r#"echo start >> log
while read -r line; do
  id=$(printf '%s' "$line" | sed -E 's/.*"id":([0-9]+).*/\1/')
  case "$line" in
    *'"initialize"'*) r='{"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":true}}}' ;;
    *'"session/new"'*) echo new >> log; r='{"sessionId":"s1"}' ;;
    *'"session/load"'*) echo load >> log; r='{}' ;;
    *) case "$line" in *'"mimeType":"image/png"'*) echo picture >> log ;; *) echo prompt >> log ;; esac
       echo '{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}}}'
       r='{"stopReason":"end_turn"}' ;;
  esac
  echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":$r}"
done
"#,
        )
        .unwrap();
        let request = |session: Option<&str>, args: &[&str]| -> CliRunRequest {
            serde_json::from_value(json!({
                "provider": "acp", "root": dir, "prompt": "Hello", "sessionId": session, "model": null, "mode": "auto",
                "config": { "command": ["/bin/sh", agent], "launchArgs": args },
            }))
            .unwrap()
        };
        let log = || std::fs::read_to_string(dir.join("log")).unwrap().replace('\n', " ");
        let state = CliRunState::default();
        let quiet = || -> OnEvent { Arc::new(|_| {}) };

        let first = run(&state, 1, Path::new("/bin/sh"), &request(None, &[]), quiet()).await.unwrap();
        assert_eq!((first.text.as_str(), first.session_id.as_deref(), first.error), ("Hi", Some("s1"), None));
        // The next message goes to the same agent, which still knows the chat.
        let second = run(&state, 2, Path::new("/bin/sh"), &request(Some("s1"), &[]), quiet()).await.unwrap();
        assert_eq!((second.text.as_str(), second.error), ("Hi", None));
        assert_eq!(log(), "start new prompt prompt ");
        // Other settings need a new one, which opens the chat again.
        run(&state, 3, Path::new("/bin/sh"), &request(Some("s1"), &["--other"]), quiet()).await.unwrap();
        assert_eq!(log(), "start new prompt prompt start load prompt ");
        // So does one that was let go.
        stop_waiting();
        run(&state, 4, Path::new("/bin/sh"), &request(Some("s1"), &["--other"]), quiet()).await.unwrap();
        assert_eq!(log(), "start new prompt prompt start load prompt start load prompt ");
        // An agent that said it can look at pictures gets them, also when it was ready already.
        std::fs::write(dir.join("log"), "").unwrap();
        let seen = CliRunRequest { images: vec!["data:image/png;base64,aGk=".into()], ..request(Some("s1"), &["--other"]) };
        run(&state, 5, Path::new("/bin/sh"), &seen, quiet()).await.unwrap();
        assert_eq!(log(), "picture ");
        stop_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent in the middle of a turn: one that ends it when told to, and one
    /// that doesn't listen.
    #[cfg(unix)]
    #[tokio::test]
    async fn stopping_asks_the_agent_first_and_then_ends_it() {
        let _turn = TURNS.lock().await;
        let dir = std::env::temp_dir().join(format!("kontinue-acp-stop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let agent = dir.join("agent.sh");
        std::fs::write(
            &agent,
            r#"trap '' TERM
echo $$ > "$1.pid"
while read -r line; do
  id=$(printf '%s' "$line" | sed -E 's/.*"id":([0-9]+).*/\1/')
  case "$line" in
    *'"initialize"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{}}" ;;
    *'"session/new"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"sessionId\":\"$1\"}}" ;;
    *'"session/prompt"'*) turn=$id
       echo '{"jsonrpc":"2.0","method":"session/update","params":{"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Working"}}}}' ;;
    *'"session/cancel"'*) echo cancel >> "$1.log"
       [ "$1" = kind ] && echo "{\"jsonrpc\":\"2.0\",\"id\":$turn,\"result\":{\"stopReason\":\"cancelled\"}}" ;;
  esac
done
"#,
        )
        .unwrap();
        for (kind, stays) in [("kind", true), ("deaf", false)] {
            let request: CliRunRequest = serde_json::from_value(json!({
                "provider": "acp", "root": dir, "prompt": "Hello", "sessionId": null, "model": null, "mode": "auto",
                "config": { "command": ["/bin/sh", agent, kind] },
            }))
            .unwrap();
            let state = Arc::new(CliRunState::default());
            let number = state.new_run();
            let hear: OnEvent = {
                let state = state.clone();
                Arc::new(move |event| {
                    if matches!(event, CliEvent::Text { .. }) {
                        state.stop(number).unwrap();
                    }
                })
            };
            let started = std::time::Instant::now();
            let ended = run(&state, number, Path::new("/bin/sh"), &request, hear).await.unwrap();
            assert!(ended.stopped && ended.error.is_none(), "{kind}: {:?}", ended.error);
            assert!(started.elapsed().as_secs() < 6, "{kind} took {:?}", started.elapsed());
            assert_eq!(std::fs::read_to_string(dir.join(format!("{kind}.log"))).unwrap(), "cancel\n");
            let pid: u32 = std::fs::read_to_string(dir.join(format!("{kind}.pid"))).unwrap().trim().parse().unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
            assert_eq!(crate::system::runs(pid), stays, "{kind}");
        }
        stop_waiting();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn maps_updates_and_permissions() {
        let mut parser = Parser::new(CliProvider::Acp, None);
        let mut all = Vec::new();
        for update in [
            json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hi"}}}),
            json!({"update":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"Run ls","kind":"execute","status":"pending"}}),
            json!({"update":{"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"a.txt"}}]}}),
            json!({"update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Done"}}}),
            json!({"update":{"sessionUpdate":"plan","entries":[{"content":"Step","priority":"high","status":"pending"}]}}),
        ] {
            all.extend(map_update(&mut parser, &update));
        }
        assert_eq!(parser.text, "Hi\n\nDone");
        assert!(all.iter().any(|e| matches!(e, CliEvent::ToolEnd { output, is_error: false, .. } if output == "a.txt")));
        assert!(all.iter().any(|e| matches!(e, CliEvent::Todos { items } if items.len() == 1)));

        let params = json!({
            "toolCall": {"kind": "execute"},
            "options": [
                {"optionId": "yes", "kind": "allow_once", "name": "Allow"},
                {"optionId": "no", "kind": "reject_once", "name": "Reject"}
            ]
        });
        assert_eq!(permission_reply("full_access", &params).0["outcome"]["optionId"], "yes");
        assert_eq!(permission_reply("supervised", &params).0["outcome"]["optionId"], "no");
        assert_eq!(permission_reply("auto_edits", &params).0["outcome"]["optionId"], "no");

        let setup = json!({"configOptions":[{"id":"model","category":"model","options":[{"group":"A","options":[{"value":"m1","name":"Model 1"}]}]}]});
        assert_eq!(models_from(&setup)[0].id, "m1");

        assert_eq!(turn_tokens(&json!({"stopReason":"end_turn","usage":{"totalTokens":900100,"inputTokens":90,"outputTokens":10,"cachedReadTokens":900000}})), Some(100));
        assert_eq!(turn_tokens(&json!({"usage":{"totalTokens":70}})), Some(70));
        assert_eq!(turn_tokens(&json!({"_meta":{"quota":{"token_count":{"input_tokens":5,"output_tokens":2}}}})), Some(7));
        assert_eq!(turn_tokens(&json!({"stopReason":"end_turn"})), None);

        assert!(!is_noninteractive_auth(""));
        assert!(!is_noninteractive_auth("oauth-personal"));
        assert!(!is_noninteractive_auth("oauth-business"));
        assert!(is_noninteractive_auth("gemini-api-key"));
        assert!(is_noninteractive_auth("vertex-ai"));
        assert!(is_noninteractive_auth("agent-platform"));
    }
}
