// Asking for sub-agents: which models are meant, the tool Kode's agent calls,
// and the report it gets back.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::{app, start, Run, Start, Started, Status};
use crate::agent::Args;

/// Sanity bound on one request, not a product limit.
pub const MAX_RUNS: usize = 16;
pub const TOOL: &str = "run_subagents";
const MODES: [&str; 3] = ["auto_edits", "full_access", "plan"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

pub fn base36(mut number: u64) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((number % 36) as u32, 36).unwrap_or('0'));
        number /= 36;
        if number == 0 {
            return digits.into_iter().rev().collect();
        }
    }
}

fn slug(text: &str, max: usize) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(max);
    out.trim_end_matches('-').to_string()
}

/// "kode" and "kode/" → "kode/", "" → "".
pub fn branch_prefix(typed: &str) -> String {
    let mut clean = String::new();
    for c in typed.trim().chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-') {
            clean.push(c);
        } else if !clean.ends_with('-') {
            clean.push('-');
        }
    }
    let clean = clean.trim_start_matches('/');
    if clean.is_empty() || clean.ends_with(['/', '-']) { clean.into() } else { format!("{clean}/") }
}

/// "kode/fix-login-claude-opus-k3f9".
pub fn branch_name(prefix: &str, prompt: &str, model: &str, suffix: &str) -> String {
    let or = |text: String, other: &str| if text.is_empty() { other.to_string() } else { text };
    format!("{prefix}{}-{}-{suffix}", or(slug(prompt, 24), "task"), or(slug(model, 20), "model"))
}

fn norm(text: &str) -> String {
    text.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Match what was asked for ("claude opus", "codex", an exact id). Returns the
/// models, and the names nothing matched.
pub fn resolve(requested: &[String], available: &[Model]) -> (Vec<Model>, Vec<String>) {
    let (mut found, mut unknown) = (Vec::<Model>::new(), Vec::new());
    for raw in requested {
        let want = norm(raw);
        if want.is_empty() {
            continue;
        }
        let by = |test: &dyn Fn(&Model) -> bool| available.iter().find(|model| test(model));
        let model = by(&|m| m.id == *raw)
            .or_else(|| by(&|m| norm(&m.name) == want))
            .or_else(|| by(&|m| norm(&m.name).contains(&want) || norm(&m.id).contains(&want)))
            .or_else(|| by(&|m| !norm(&m.name).is_empty() && want.contains(&norm(&m.name))));
        match model {
            Some(model) if !found.contains(model) => found.push(model.clone()),
            Some(_) => {}
            None => unknown.push(raw.clone()),
        }
    }
    (found, unknown)
}

pub fn mode_or_default(mode: Option<&str>) -> String {
    MODES.into_iter().find(|known| Some(*known) == mode).unwrap_or("auto_edits").into()
}

/// Every run's outcome, for the agent that started them to compare.
fn outcomes(runs: &[Run]) -> String {
    let one = |run: &Run| {
        let status = match run.status {
            Status::Queued => "queued",
            Status::Starting => "starting",
            Status::Running => "running",
            Status::Done => "done",
            Status::Error => "error",
            Status::Stopped => "stopped",
        };
        let mut lines = vec![format!("### {}: {status}", run.model_name)];
        match &run.worktree {
            None => lines.push("Read-only, in the project folder".into()),
            Some(path) => {
                lines.push(format!("Branch {}, worktree {path}", run.branch));
                lines.push(match run.files {
                    Some(files) => format!("{files} file(s) changed, +{} -{}", run.additions, run.deletions),
                    None => "No change summary".into(),
                });
            }
        }
        lines.extend(run.error.as_ref().map(|error| format!("Error: {error}")));
        if !run.reply.is_empty() {
            lines.push(format!("Reply:\n{}", run.reply));
        }
        lines.join("\n")
    };
    runs.iter().map(one).collect::<Vec<_>>().join("\n\n")
}

/// The whole answer: what ran, what was left out, every result.
pub fn report(runs: &[Run], unknown: &[String], over: &[Model]) -> String {
    let skipped: Vec<String> = unknown
        .iter()
        .map(|name| format!("{name} (not available)"))
        .chain(over.iter().map(|model| format!("{} (over {MAX_RUNS} in one request)", model.name)))
        .collect();
    let mut parts = vec![format!("Ran {} sub-agent(s). Each has its own chat in Kontinue under its worktree folder.", runs.len())];
    if !skipped.is_empty() {
        parts.push(format!("Skipped: {}.", skipped.join(", ")));
    }
    parts.push(outcomes(runs));
    parts.push("Compare the results for the user. To use one, they can open its chat, or merge its branch.".into());
    parts.join("\n\n")
}

pub fn names(models: &[Model]) -> String {
    models.iter().map(|model| format!("{} ({})", model.name, model.id)).collect::<Vec<_>>().join("; ")
}

pub fn describe(args: &Args) -> String {
    match args.get("models").and_then(Value::as_array).map_or(0, Vec::len) {
        0 => "Run several sub-agents".into(),
        1 => "Run 1 sub-agent".into(),
        n => format!("Run {n} sub-agents"),
    }
}

pub fn definition(models: &[Model]) -> Value {
    json!({ "type": "function", "function": {
        "name": TOOL,
        "description": format!("Send one task to several models at once, each working in its own git branch and worktree with its own chat, then get every result back to compare. Use it when the user asks for sub-agents, several models, or to compare models on a task. Each sub-agent starts fresh, so write a complete, self-contained task. Available models: {}.", names(models)),
        "parameters": {
            "type": "object",
            "properties": {
                "task": { "type": "string", "description": "The full task each sub-agent should do." },
                "models": { "type": "array", "items": { "type": "string" }, "description": format!("Model names or ids from the available list, as many as the user asked for (up to {MAX_RUNS}).") },
                "mode": { "type": "string", "enum": MODES, "description": "auto_edits (default): edits applied, risky commands skipped. full_access: commands run too. plan: read-only proposals." },
            },
            "required": ["task", "models"],
        },
    } })
}

pub struct Asked {
    pub started: Started,
    pub unknown: Vec<String>,
    pub over: Vec<Model>,
}

/// Start what an agent asked for. Err tells it what to change.
pub fn begin(handle: &AppHandle, root: &str, args: &Args, available: &[Model], parent_chat_id: Option<String>) -> Result<Asked, String> {
    let prompt = args.get("task").and_then(Value::as_str).unwrap_or_default().trim().to_string();
    if prompt.is_empty() {
        return Err("Give the sub-agents a task.".into());
    }
    let requested: Vec<String> =
        args.get("models").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
    let (mut models, unknown) = resolve(&requested, available);
    if models.is_empty() {
        let names = if available.is_empty() { "none yet (open a chat in Kontinue first)".into() } else { names(available) };
        return Err(format!("None of those models are available. Choose from: {names}."));
    }
    let over = models.split_off(models.len().min(MAX_RUNS));
    let mode = mode_or_default(args.get("mode").and_then(Value::as_str));
    let started = start(app(handle), Start { root: root.into(), prompt, models, mode, parent_chat_id });
    Ok(Asked { started, unknown, over })
}

/// The `run_subagents` tool: start them, wait for all, report. Stopping the
/// agent that asked stops them too.
pub fn run_tool<'a>(
    handle: &'a AppHandle,
    root: &'a str,
    args: &'a Args,
    available: &'a [Model],
    parent_chat_id: Option<String>,
    stopped: impl Future<Output = ()> + Send + 'a,
) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
    Box::pin(async move {
        let Asked { mut started, unknown, over } = begin(handle, root, args, available, parent_chat_id)?;
        let runs = tokio::select! {
            runs = started.finished() => Some(runs),
            () = stopped => None,
        };
        let runs = match runs {
            Some(runs) => runs,
            None => {
                started.stop();
                started.finished().await
            }
        };
        Ok(report(&runs, &unknown, &over))
    })
}
