// Plugin hooks, Claude Code style: commands that run on events while Kode
// works, only for plugins whose hooks you allowed (Settings → Customize →
// Plugins). Exit code 2, or a "block"/"deny" decision, stops the action;
// stdout or `additionalContext` is passed to the model.

use std::process::Stdio;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::io::AsyncWriteExt;

use crate::plugins;

const OUTPUT_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Event {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    Stop,
}

#[derive(Debug, Default, Deserialize)]
struct Group {
    #[serde(default)]
    matcher: Option<String>,
    #[serde(default)]
    hooks: Vec<Hook>,
}

#[derive(Debug, Deserialize)]
struct Hook {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    command: String,
    timeout: Option<f64>,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Outcome {
    pub blocked: Option<String>,
    pub context: Vec<String>,
}

/// Kode's tools under the names Claude Code's matchers are written for.
fn claude_name(tool: &str) -> &str {
    match tool {
        "read_file" | "read_skill_file" => "Read",
        "write_file" => "Write",
        "edit_file" => "Edit",
        "delete_file" | "run_command" | "start_background_command" => "Bash",
        "list_dir" => "LS",
        "load_skill" => "Skill",
        "web_search" | "deep_search" => "WebSearch",
        "fetch_url" => "WebFetch",
        "update_todos" => "TodoWrite",
        "ask_options" => "AskUserQuestion",
        other => other,
    }
}

/// Empty or "*" match everything; otherwise a pattern like "Edit|Write".
fn matches(matcher: Option<&str>, target: &str) -> bool {
    match matcher {
        None | Some("" | "*") => true,
        Some(matcher) => Regex::new(&format!("^(?:{matcher})$")).map_or(matcher == target, |pattern| pattern.is_match(target)),
    }
}

/// One hook's result, read the way Claude Code does.
fn read(event: Event, plugin: &str, code: i32, stdout: &str, stderr: &str) -> Outcome {
    let block = |reason: Option<&str>, otherwise: &str| Outcome {
        blocked: Some(reason.map(str::trim).filter(|text| !text.is_empty()).map_or_else(|| format!("{otherwise} by the {plugin} plugin."), str::to_string)),
        context: Vec::new(),
    };
    let add = |text: Option<&str>| Outcome { blocked: None, context: text.filter(|text| !text.is_empty()).map(str::to_string).into_iter().collect() };
    match code {
        0 => {}
        2 => return block(Some(stderr), "Blocked"),
        // It failed, which doesn't stop Kode.
        _ => return Outcome::default(),
    }
    let text = stdout.trim();
    let Ok(Value::Object(said)) = serde_json::from_str::<Value>(text) else {
        // Plain text is context for prompt and session events only.
        return add(Some(text).filter(|_| matches!(event, Event::SessionStart | Event::UserPromptSubmit)));
    };
    let specific = said.get("hookSpecificOutput").cloned().unwrap_or_default();
    let word = |key: &str| said.get(key).and_then(Value::as_str);
    if said.get("continue") == Some(&Value::Bool(false)) {
        return block(word("stopReason"), "Stopped");
    }
    if word("decision") == Some("block") || specific["permissionDecision"] == "deny" {
        return block(specific["permissionDecisionReason"].as_str().or(word("reason")), "Blocked");
    }
    add(specific["additionalContext"].as_str())
}

/// Runs one with `input` on its stdin; its exit code, stdout and stderr.
async fn execute(command: &str, plugin_dir: &str, cwd: &str, input: &Value, limit: Duration) -> Result<(i32, String, String), String> {
    let mut child = crate::system::hook_line(command)
        .current_dir(if std::path::Path::new(cwd).is_dir() { cwd } else { plugin_dir })
        .env("PATH", crate::cli_agents::login_path())
        .env("CLAUDE_PLUGIN_ROOT", plugin_dir)
        .env("CLAUDE_PROJECT_DIR", cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Couldn't run the hook: {error}"))?;
    let stdin = child.stdin.take();
    let input = input.to_string();
    // Written while its output is read, so neither side waits for the other.
    let write = async move {
        if let Some(mut stdin) = stdin {
            let _ = stdin.write_all(input.as_bytes()).await;
        }
    };
    let both = async { tokio::join!(write, child.wait_with_output()).1 };
    let output = tokio::time::timeout(limit, both).await.map_err(|_| "The hook took too long.")?.map_err(|error| error.to_string())?;
    let clip = |bytes: &[u8]| String::from_utf8_lossy(bytes).chars().take(OUTPUT_CHARS).collect::<String>();
    Ok((output.status.code().unwrap_or(-1), clip(&output.stdout), clip(&output.stderr)))
}

/// Runs what your plugins have for an event, until one blocks it. `about`
/// holds the event's own fields, as Claude Code names them.
pub async fn run(event: Event, cwd: &str, session: &str, about: Map<String, Value>) -> Outcome {
    let mut input = json!({ "session_id": session, "transcript_path": "", "cwd": cwd, "hook_event_name": event });
    input.as_object_mut().unwrap().extend(about);
    let target = match event {
        Event::SessionStart => Some("startup"),
        _ => input["tool_name"].as_str(),
    };
    let mut outcome = Outcome::default();
    for (plugin, dir, hooks) in plugins::allowed_hooks() {
        let groups: Vec<Group> = serde_json::from_value(hooks[json!(event).as_str().unwrap_or_default()].clone()).unwrap_or_default();
        for group in groups.iter().filter(|group| target.is_none_or(|target| matches(group.matcher.as_deref(), target))) {
            for hook in group.hooks.iter().filter(|hook| hook.kind == "command" && !hook.command.is_empty()) {
                let limit = Duration::from_secs_f64(hook.timeout.unwrap_or(60.0).clamp(1.0, 600.0));
                let result = match execute(&hook.command, &dir, cwd, &input, limit).await {
                    Ok((code, stdout, stderr)) => read(event, &plugin, code, &stdout, &stderr),
                    Err(error) => {
                        eprintln!("A hook of {plugin} didn't run: {error}");
                        continue;
                    }
                };
                outcome.context.extend(result.context);
                if result.blocked.is_some() {
                    outcome.blocked = result.blocked;
                    return outcome;
                }
            }
        }
    }
    outcome
}

/// Around one of Kode's tool calls; `result` once it has run.
pub async fn around_tool(cwd: &str, session: &str, tool: &str, args: &Map<String, Value>, result: Option<&str>) -> Outcome {
    let mut about = Map::from_iter([("tool_name".into(), claude_name(tool).into()), ("tool_input".into(), args.clone().into())]);
    if let Some(result) = result {
        about.insert("tool_response".into(), result.into());
    }
    run(if result.is_some() { Event::PostToolUse } else { Event::PreToolUse }, cwd, session, about).await
}

/// The start and end of a turn, which the window drives.
#[tauri::command]
pub async fn plugin_hooks_run(event: Event, cwd: String, session_id: String, prompt: Option<String>) -> Outcome {
    let mut about = Map::new();
    if event == Event::SessionStart {
        about.insert("source".into(), "startup".into());
    }
    if let Some(prompt) = prompt {
        about.insert("prompt".into(), prompt.into());
    }
    run(event, &cwd, &session_id, about).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matchers_follow_claude_codes_rules() {
        assert!(matches(None, "Bash") && matches(Some("*"), "Edit") && matches(Some("startup|resume"), "startup"));
        assert!(matches(Some("Edit|Write"), claude_name("write_file")));
        assert!(!matches(Some("Edit|Write"), claude_name("run_command")));
        // The whole name, not a part of it.
        assert!(!matches(Some("Edit"), "NotebookEdit"));
        assert!(matches(Some("("), "("));
    }

    #[test]
    fn output_blocks_denies_or_adds_context() {
        let blocked = |outcome: Outcome| outcome.blocked.unwrap();
        assert_eq!(blocked(read(Event::PreToolUse, "p", 2, "", "no rm -rf\n")), "no rm -rf");
        assert_eq!(blocked(read(Event::PreToolUse, "p", 2, "", "")), "Blocked by the p plugin.");
        let deny = r#"{"hookSpecificOutput":{"permissionDecision":"deny","permissionDecisionReason":"nope"}}"#;
        assert_eq!(blocked(read(Event::PreToolUse, "p", 0, deny, "")), "nope");
        assert_eq!(blocked(read(Event::Stop, "p", 0, r#"{"continue":false}"#, "")), "Stopped by the p plugin.");
        assert_eq!(read(Event::SessionStart, "p", 0, "Use bun.", "").context, ["Use bun."]);
        assert_eq!(read(Event::PostToolUse, "p", 0, r#"{"hookSpecificOutput":{"additionalContext":"hi"}}"#, "").context, ["hi"]);
        assert_eq!(read(Event::PostToolUse, "p", 0, "noise", ""), Outcome::default());
        assert_eq!(read(Event::Stop, "p", 1, "", "crash"), Outcome::default());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_hook_gets_the_event_and_a_stuck_one_is_ended() {
        let dir = std::env::temp_dir().to_string_lossy().to_string();
        // More than a pipe holds, both ways.
        let input = json!({ "tool_name": "Bash", "filler": "x".repeat(300_000) });
        let (code, stdout, _) = execute("cat", &dir, &dir, &input, Duration::from_secs(20)).await.unwrap();
        assert!(code == 0 && stdout.contains("filler"));
        assert!(execute("sleep 30", &dir, &dir, &input, Duration::from_millis(200)).await.is_err());
    }
}
