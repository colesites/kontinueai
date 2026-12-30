// What an agent did: how it reads on screen, and how it is saved in front of
// the reply so it stays visible afterwards and the next model knows of it.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const FENCE: &str = "```kode-steps\n";
const ARG_CAP: usize = 1_500;
const RESULT_CAP: usize = 600;
const TOTAL_CAP: usize = 16_000;
/// A thought among saved steps: any reader shows it as a line of the work.
const THOUGHT: &str = "thought";
const THOUGHT_CAP: usize = 400;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// running, pending-approval, pending-options, done, error or rejected
    #[serde(default)]
    pub state: String,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub args: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// While it waits for you: what "Always allow" would let through.
    #[serde(default, skip_serializing)]
    pub remember: Option<String>,
    /// When it was first heard of, in ms.
    #[serde(skip)]
    pub since: f64,
    /// How long it has run, for the screen.
    #[serde(skip)]
    pub clock: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Todo {
    pub title: String,
    #[serde(default)]
    pub status: String,
}

impl Todo {
    pub fn state(&self) -> i32 {
        match self.status.as_str() {
            "in_progress" => 1,
            "completed" => 2,
            "cancelled" => 3,
            _ => 0,
        }
    }
}

/// In the order of the icons in thread.slint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind { Command, Edit, Delete, Read, List, Search, Web, Skill, Agent, Other, Thread, Check, Phone }

pub fn kind_of(name: &str) -> Kind {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    match name.as_str() {
        "task" | "agent" | "subagent" => Kind::Agent,
        _ if has(&["run_subagents"]) => Kind::Agent,
        _ if has(&["start_thread"]) => Kind::Thread,
        _ if has(&["design_check"]) => Kind::Check,
        _ if name.ends_with("__browser") || name == "browser" => Kind::Web,
        _ if name.ends_with("__phone") || name == "phone" => Kind::Phone,
        "worktree" => Kind::Command,
        _ if name.starts_with("mcp__") => Kind::Other,
        _ if has(&["fetch", "web", "url", "browse"]) => Kind::Web,
        _ if has(&["skill"]) => Kind::Skill,
        _ if has(&["delete", "remove"]) => Kind::Delete,
        _ if has(&["edit", "patch", "str_replace", "write", "create"]) => Kind::Edit,
        _ if has(&["search", "grep", "find"]) => Kind::Search,
        "ls" => Kind::List,
        _ if has(&["list", "dir", "glob"]) => Kind::List,
        _ if has(&["read", "view"]) => Kind::Read,
        _ if has(&["command", "bash", "shell", "exec", "terminal"]) => Kind::Command,
        _ => Kind::Other,
    }
}

fn some(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn did(kind: Kind, n: usize) -> String {
    match kind {
        Kind::Command => format!("ran {}", some(n, "command")),
        Kind::Edit => format!("edited {}", some(n, "file")),
        Kind::Delete => format!("deleted {}", some(n, "file")),
        Kind::Read => format!("read {}", some(n, "file")),
        Kind::List => format!("listed {}", some(n, "folder")),
        Kind::Search if n == 1 => "searched once".into(),
        Kind::Search => format!("searched {n} times"),
        Kind::Web => format!("opened {}", some(n, "page")),
        Kind::Check if n == 1 => "checked the design".into(),
        Kind::Check => format!("checked the design {n} times"),
        Kind::Phone if n == 1 => "used the phone once".into(),
        Kind::Phone => format!("used the phone {n} times"),
        Kind::Skill => format!("used {}", some(n, "skill")),
        Kind::Agent => format!("started {}", some(n, "sub-agent")),
        Kind::Thread => format!("started {}", some(n, "thread")),
        Kind::Other => format!("used {}", some(n, "tool")),
    }
}

/// "Ran 2 commands and read 1 file", in the order they first happened.
pub fn what_they_did<'a>(steps: impl IntoIterator<Item = &'a Step>) -> String {
    let mut counts: Vec<(Kind, HashSet<String>)> = Vec::new();
    for (at, step) in steps.into_iter().enumerate() {
        let kind = kind_of(&step.name);
        // One file edited five times is one file.
        let path = matches!(kind, Kind::Edit | Kind::Read | Kind::Delete).then(|| step.path()).flatten();
        let what = path.map_or_else(|| at.to_string(), str::to_string);
        // One call can start several.
        let many = if step.is_fan_out() { step.args.get("models").and_then(Value::as_array).map_or(1, Vec::len) } else { 1 };
        let what = (0..many).map(|n| if n == 0 { what.clone() } else { format!("{what}-{n}") });
        match counts.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, seen)) => seen.extend(what),
            None => counts.push((kind, what.collect())),
        }
    }
    let mut parts: Vec<String> = counts.iter().map(|(kind, seen)| did(*kind, seen.len())).collect();
    let Some(last) = parts.pop() else { return String::new() };
    let sentence = if parts.is_empty() { last } else { format!("{} and {last}", parts.join(", ")) };
    sentence[..1].to_uppercase() + &sentence[1..]
}

impl Step {
    pub fn path(&self) -> Option<&str> {
        self.args.get("path").or(self.args.get("file_path"))?.as_str()
    }

    pub fn command(&self) -> Option<&str> {
        let given = self.args.get("command").and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty());
        given.or_else(|| self.description.strip_prefix("Run:").map(str::trim))
    }

    /// It only keeps the to-do list, which is shown by itself.
    pub fn keeps_list(&self) -> bool {
        let name = self.tool();
        name.ends_with("update_todos") || matches!(name, "TodoWrite" | "update_plan" | "todo_write")
    }

    pub fn waits(&self) -> bool {
        self.state.starts_with("pending")
    }

    pub fn running(&self) -> bool {
        self.state == "running"
    }

    fn finished(&self) -> bool {
        matches!(self.state.as_str(), "done" | "error") && self.name != "ask_options" && !self.is_fan_out()
    }

    /// Sub-agents and questions can outlast what comes after them.
    pub fn is_long(&self) -> bool { self.is_fan_out() || self.owner().is_some() || kind_of(&self.name) == Kind::Agent || self.name == "ask_options" }

    /// What it says while it still runs: "Running npm test", not "Ran".
    pub fn says(&self) -> String {
        if !self.running() {
            // How close a built page came, without opening the step.
            let score = self.result.as_deref().filter(|_| kind_of(self.tool()) == Kind::Check).and_then(|said| said.split_once(" of 100")).and_then(|(before, _)| before.rsplit(' ').next());
            return score.map_or_else(|| self.description.clone(), |score| format!("{}, {} of 100", self.description, score.trim_end_matches(".0")));
        }
        const NOW: [(&str, &str); 13] = [("Checked ", "Checking "), ("Made ", "Making "), ("Started ", "Starting "), ("Waited ", "Waiting "), ("Ran ", "Running "), ("Read ", "Reading "), ("Edited ", "Editing "), ("Wrote ", "Writing "), ("Deleted ", "Deleting "), ("Searched ", "Searching "), ("Fetched ", "Fetching "), ("Listed ", "Listing "), ("Used ", "Using ")];
        let now = NOW.iter().find_map(|(was, is)| self.description.strip_prefix(was).map(|rest| format!("{is}{rest}")));
        now.unwrap_or_else(|| self.description.clone())
    }

    /// The tool it calls; Codex names it among what it gives.
    fn tool(&self) -> &str {
        if self.name == "mcp_tool_call" { self.args.get("tool").and_then(Value::as_str).unwrap_or_default() } else { &self.name }
    }

    /// Kontinue's own sub-agents, also through its MCP server.
    pub fn is_fan_out(&self) -> bool { self.tool().ends_with("run_subagents") }

    /// The thread it reads or writes to.
    pub fn other_thread(&self) -> Option<&str> {
        ["read_thread", "message_thread"].iter().any(|tool| self.tool().ends_with(tool)).then(|| self.args.get("thread_id")?.as_str())?
    }

    /// It starts a thread of its own.
    pub fn starts_thread(&self) -> bool { self.tool().ends_with("start_thread") }

    /// The sub-agent inside a CLI agent's turn this belongs to. Only these two
    /// shapes count: others use ":" in ordinary ids.
    pub fn owner(&self) -> Option<&str> {
        let (owner, rest) = self.id.split_once(':')?;
        let plain = owner.strip_prefix("ses_").or_else(|| owner.strip_prefix("toolu_"))?;
        (!rest.is_empty() && !plain.is_empty() && plain.chars().all(|c| c.is_ascii_alphanumeric())).then_some(owner)
    }
}

/// Finished steps in a row become one line; what is running stays on its own.
pub fn grouped(steps: &[Step]) -> Vec<&[Step]> {
    steps.chunk_by(|a, b| a.finished() && b.finished()).collect()
}

pub fn clip(text: &str, cap: usize) -> String {
    match text.char_indices().nth(cap) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

fn small(args: &Map<String, Value>) -> Map<String, Value> {
    let fits = |value: &Value| match value {
        Value::Null => None,
        Value::String(text) => Some(clip(text, ARG_CAP).into()),
        Value::Bool(_) | Value::Number(_) => Some(value.clone()),
        other => (other.to_string().len() <= ARG_CAP).then(|| other.clone()),
    };
    args.iter().filter_map(|(key, value)| Some((key.clone(), fits(value)?))).collect()
}

/// A step as it is saved: without what is too long to keep.
fn kept(step: &Step) -> Step {
    Step {
        // One still running when the turn ended never reported back.
        state: if step.running() || step.waits() { "error".into() } else { step.state.clone() },
        args: small(&step.args),
        result: step.result.as_deref().filter(|text| !text.is_empty()).map(|text| clip(text, RESULT_CAP)),
        ..step.clone()
    }
}

/// A reply as one text: what it did in blocks between its words, in order.
pub fn written(all: &[Piece]) -> String {
    let mut chunks: Vec<Result<&str, Vec<Step>>> = Vec::new();
    let work = |step: Step, chunks: &mut Vec<Result<&str, Vec<Step>>>| match chunks.last_mut() {
        Some(Err(steps)) => steps.push(step),
        _ => chunks.push(Err(vec![step])),
    };
    for piece in all {
        match piece {
            Piece::Words(text) if text.trim().is_empty() => {}
            Piece::Words(text) => chunks.push(Ok(text.trim())),
            Piece::Thought(text) if text.trim().is_empty() => {}
            Piece::Thought(text) => work(Step { id: format!("thought-{}", chunks.len()), name: THOUGHT.into(), description: clip(text.trim(), THOUGHT_CAP), state: "done".into(), ..Step::default() }, &mut chunks),
            // The plan is shown on its own.
            Piece::Steps(steps) => steps.iter().filter(|step| !step.keeps_list()).for_each(|step| work(kept(step), &mut chunks)),
        }
    }
    // Too big: the oldest steps lose their details first.
    let size = |step: &Step| serde_json::to_string(step).map_or(0, |json| json.len() + 1);
    let mut steps: Vec<&mut Step> = chunks.iter_mut().filter_map(|chunk| chunk.as_mut().err()).flatten().collect();
    let mut total: usize = steps.iter().map(|step| size(step)).sum();
    for step in &mut steps {
        if total <= TOTAL_CAP { break }
        let before = size(step);
        step.args.clear();
        step.result = None;
        total -= before - size(step);
    }
    let blocks = chunks.iter().map(|chunk| match chunk {
        Ok(words) => words.to_string(),
        Err(steps) => format!("{FENCE}{}\n```", serde_json::to_string(steps).unwrap_or_default()),
    });
    blocks.collect::<Vec<_>>().join("\n\n")
}

/// A reply with everything it did in front of its words.
pub fn with_steps(content: &str, steps: &[Step]) -> String { written(&[Piece::Steps(steps.to_vec()), Piece::Words(content.into())]) }

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Words(String),
    /// What it thought, or a note on how it is getting on.
    Thought(String),
    Steps(Vec<Step>),
}

/// A saved message as what was done and what was said, in order.
pub fn pieces(content: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = content;
    let say = |words: &str, out: &mut Vec<Piece>| if !words.trim().is_empty() { out.push(Piece::Words(words.trim().into())) };
    while let Some(start) = rest.find(FENCE) {
        let body = &rest[start + FENCE.len()..];
        let Some(end) = body.find("\n```") else { break };
        say(&rest[..start], &mut out);
        if let Ok(mut steps) = serde_json::from_str::<Vec<Step>>(&body[..end]) {
            for (at, step) in steps.iter_mut().enumerate() {
                if step.id.is_empty() { step.id = format!("saved-{at}") }
                if step.description.is_empty() { step.description = step.name.clone() }
                if step.state.is_empty() { step.state = "done".into() }
            }
            let mut done = Vec::new();
            for step in steps {
                if step.name != THOUGHT { done.push(step); continue }
                if !done.is_empty() { out.push(Piece::Steps(std::mem::take(&mut done))) }
                out.push(Piece::Thought(step.description));
            }
            if !done.is_empty() { out.push(Piece::Steps(done)) }
        }
        rest = &body[end + 4..];
    }
    say(rest, &mut out);
    out
}

/// For the next model: each step as one short line.
pub fn condensed(content: &str) -> String {
    let told = pieces(content).into_iter().filter_map(|piece| match piece {
        Piece::Words(words) => Some(words),
        // Its own thoughts are no use to another model.
        Piece::Thought(_) => None,
        Piece::Steps(steps) if steps.is_empty() => None,
        Piece::Steps(steps) => {
            let lines: Vec<String> = steps.iter().map(|step| {
                let outcome = match step.state.as_str() { "done" => "done", "rejected" => "denied", _ => "failed / no result" };
                let answer = step.result.as_ref().filter(|_| step.name == "ask_options").map(|said| format!(" → {}", said.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect::<String>()));
                format!("- {} ({outcome}){}", step.description, answer.unwrap_or_default())
            }).collect();
            Some(format!("[What I did this turn:\n{}]", lines.join("\n")))
        }
    });
    told.collect::<Vec<_>>().join("\n\n")
}

/// "8s", "2m 16s", "1h 04m"
pub fn elapsed(ms: f64) -> String {
    let seconds = (ms / 1000.0).max(0.0) as u64;
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s:02}s"),
        (h, m, _) => format!("{h}h {m:02}m"),
    }
}

/// What a turn that didn't finish really did, for the one that goes on: what
/// it said last may describe work that already happened, or never did.
pub fn ledger(reason: &str, model: &str, steps: &[Step]) -> String {
    let group = |states: &[&str]| -> Vec<&Step> { steps.iter().filter(|step| states.contains(&step.state.as_str())).collect() };
    let (done, failed, unknown) = (group(&["done"]), group(&["error"]), group(&["running"]));
    if done.is_empty() && failed.is_empty() && unknown.is_empty() {
        return String::new();
    }
    let mut lines = vec![
        "## The previous turn did not finish".to_string(),
        format!("It stopped ({reason}) while {model} was working. Its last message may describe work as about to happen that already happened, or never did. Here is what its tool calls actually did:"),
    ];
    let unsure = !unknown.is_empty();
    for (title, items) in [("Completed (don't repeat these):", done), ("Failed:", failed), ("Outcome unknown (started, no result came back; it may have changed files or still be running):", unknown)] {
        if items.is_empty() {
            continue;
        }
        lines.extend([String::new(), title.into()]);
        lines.extend(items.iter().map(|step| {
            let result: String = step.result.as_deref().unwrap_or_default().chars().take(600).collect();
            let result = result.split_whitespace().collect::<Vec<_>>().join(" ");
            let result = if result.is_empty() { result } else { format!("\n  Result: {result}") };
            format!("- {}: {}{result}", step.name, if step.description.is_empty() { &step.name } else { &step.description })
        }));
    }
    if unsure {
        lines.extend([String::new(), "Before re-running anything with an unknown outcome, check its effects (git status and diffs, generated files, running processes). Only re-run it if it clearly didn't happen.".into()]);
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(id: &str, name: &str, args: Value, state: &str) -> Step {
        serde_json::from_value(json!({ "id": id, "name": name, "description": name, "args": args, "state": state, "result": "ok" })).unwrap()
    }

    #[test]
    fn work_reads_as_one_sentence() {
        let steps = [
            step("1", "bash", json!({ "command": "ls" }), "done"),
            step("2", "read_file", json!({ "path": "a" }), "done"),
            step("3", "Bash", json!({ "command": "pwd" }), "done"),
            step("4", "Read", json!({ "file_path": "a" }), "done"),
        ];
        assert_eq!(what_they_did(&steps), "Ran 2 commands and read 1 file");
        assert_eq!(what_they_did(&[]), "");
        let check = Step { description: "Checked Orders against the design".into(), result: Some("Orders at 390px: 98.7 of 100 (layout and styles 100.0, picture 97.0).".into()), ..step("5", "mcp__kontinue__design_check", json!({}), "done") };
        assert_eq!((what_they_did([&check, &check]).as_str(), check.says().as_str()), ("Checked the design 2 times", "Checked Orders against the design, 98.7 of 100"));
        assert_eq!(Step { state: "running".into(), result: None, ..check }.says(), "Checking Orders against the design");
        assert_eq!((kind_of("mcp__github__create_issue"), kind_of("Glob"), kind_of("WebSearch")), (Kind::Other, Kind::List, Kind::Web));
    }

    #[test]
    fn steps_come_back_as_they_were_saved() {
        let steps = [step("1", "bash", json!({ "command": "x".repeat(2000), "n": null }), "running"), step("2", "update_todos", json!({}), "done")];
        let saved = with_steps("Done.", &steps);
        let read = pieces(&saved);
        let Piece::Steps(back) = &read[0] else { panic!("{read:?}") };
        assert_eq!((back.len(), back[0].state.as_str(), back[0].command().unwrap().chars().count()), (1, "error", 1501));
        assert_eq!(read[1], Piece::Words("Done.".into()));
        assert_eq!(condensed(&saved), "[What I did this turn:\n- bash (failed / no result)]\n\nDone.");
        assert_eq!(with_steps("Hi", &[]), "Hi");
        let many: Vec<Step> = (0..40).map(|n| step(&n.to_string(), "bash", json!({ "command": "y".repeat(1400) }), "done")).collect();
        assert!(with_steps("", &many).len() < TOTAL_CAP + 100);
    }

    #[test]
    fn a_reply_that_mentions_the_format_isnt_cut() {
        assert_eq!(pieces("Use ```kode-steps\nunfinished"), [Piece::Words("Use ```kode-steps\nunfinished".into())]);
    }

    #[test]
    fn finished_steps_in_a_row_group_and_sub_agents_are_known() {
        let steps = [step("1", "bash", json!({}), "done"), step("2", "bash", json!({}), "error"), step("3", "bash", json!({}), "running")];
        assert_eq!(grouped(&steps).iter().map(|group| group.len()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(step("toolu_01A:x", "read", json!({}), "done").owner(), Some("toolu_01A"));
        assert_eq!(step("functions.read_file:0", "read", json!({}), "done").owner(), None);
    }

    #[test]
    fn times_read_short() {
        assert_eq!([400.0, 8_900.0, 136_000.0, 3_840_000.0].map(elapsed), ["0s", "8s", "2m 16s", "1h 04m"]);
    }
}
