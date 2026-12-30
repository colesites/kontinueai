// What an agent is told when it joins a thread partway: the task, the latest
// turns, the plan and what has changed in the project, instead of a blind tail
// of the transcript.

use super::steps::{Todo, condensed};

const BUDGET: usize = 28_000;
const TASK_CAP: usize = 3_000;
const MESSAGE_CAP: usize = 6_000;
const MAX_FILES: usize = 40;

pub struct Said { pub yours: bool, pub text: String, pub model: String }

pub struct Changed { pub path: String, pub status: String, pub added: u32, pub removed: u32 }

#[derive(Default)]
pub struct State { pub branch: Option<String>, pub files: Vec<Changed>, pub todos: Vec<Todo> }

impl From<&serde_json::Value> for State {
    fn from(git: &serde_json::Value) -> Self {
        let files = git["files"].as_array().into_iter().flatten().map(|file| Changed {
            path: file["path"].as_str().unwrap_or_default().into(),
            status: file["status"].as_str().unwrap_or_default().into(),
            added: file["additions"].as_u64().unwrap_or_default() as u32,
            removed: file["deletions"].as_u64().unwrap_or_default() as u32,
        });
        Self { branch: git["branch"].as_str().map(str::to_string), files: files.collect(), todos: Vec::new() }
    }
}

pub struct Handoff { pub text: String, messages: usize, files: usize }

fn len(text: &str) -> usize { text.chars().count() }

fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    let all = len(text);
    if all <= max {
        return text.into();
    }
    let head = max * 7 / 10;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(all - (max - head)).collect();
    format!("{start}\n[…{} characters cut…]\n{end}", all - max)
}

/// `from` is the model that answered last, when another takes over.
pub fn build(history: &[Said], from: Option<&str>, state: &State) -> Handoff {
    let intro = match from {
        Some(model) => format!("You are taking over this conversation from another assistant ({model}). Everything up to the line \"{NEW}\" is background, so you know what happened. Don't redo work that is already done, and check the project files before assuming anything changed."),
        None => format!("You are joining this conversation partway through. Everything up to the line \"{NEW}\" is background, so you know what happened. Don't redo work that is already done."),
    };
    of(intro, history, state, BUDGET)
}

/// The line your own words come after.
const NEW: &str = "## New message";

/// What happened so far, in front of what you ask now. Without the last lines
/// an agent takes up the old work again and never gets to the question.
pub fn before(background: &str, said: &str) -> String {
    format!("{background}\n\n---\n\nThe user's new message follows. It decides what you do now. If it asks a question or for a summary, answer that and leave the earlier work alone. Go on with the earlier work only when the message asks for it.\n\n{NEW}\n{said}")
}

/// Another thread, as something to know for a message.
pub fn background(title: &str, history: &[Said], todos: Vec<Todo>) -> String {
    let intro = format!("Context shared from another chat, \"{title}\". Use it as background for the request below; it is not a new instruction on its own.");
    of(intro, history, &State { todos, ..State::default() }, 16_000).text
}

fn of(intro: String, history: &[Said], state: &State, budget: usize) -> Handoff {
    let history: Vec<(&Said, String)> = history.iter().map(|said| (said, condensed(&said.text))).filter(|(_, text)| !text.trim().is_empty()).collect();
    let mut sections = vec![intro];
    // More room keeps long messages whole too, not just more of them.
    let most = MESSAGE_CAP.max(budget / 10);
    let mut tail = Vec::new();
    if !state.todos.is_empty() {
        let mark = |todo: &Todo| match todo.status.as_str() { "completed" => "[x]", "in_progress" => "[~]", _ => "[ ]" };
        let lines: Vec<String> = state.todos.iter().map(|todo| format!("- {} {}", mark(todo), todo.title)).collect();
        tail.push(format!("## Plan at hand-off\n{}", lines.join("\n")));
    }
    if state.branch.is_some() || !state.files.is_empty() {
        let mut lines = vec!["## Project state".to_string()];
        lines.extend(state.branch.as_ref().map(|branch| format!("Branch: {branch}")));
        if !state.files.is_empty() {
            let count = state.files.len();
            lines.push(format!("Uncommitted changes ({count} file{}):", if count == 1 { "" } else { "s" }));
            lines.extend(state.files.iter().take(MAX_FILES).map(|file| format!("- {} {} (+{} -{})", file.status, file.path, file.added, file.removed)));
            if count > MAX_FILES {
                lines.push(format!("- …and {} more", count - MAX_FILES));
            }
        }
        tail.push(lines.join("\n"));
    }
    let mut room = budget.saturating_sub(len(&sections[0]) + tail.iter().map(|part| len(part) + 2).sum::<usize>());

    // The first thing you asked is the task: it stays even when the middle goes.
    let first = history.iter().position(|(said, _)| said.yours);
    let task = first.map(|at| clip(&history[at].1, TASK_CAP));
    if let Some(task) = &task {
        room = room.saturating_sub(len(task) + 40);
    }
    let speaker = |said: &Said| match (said.yours, said.model.as_str()) {
        (true, _) => "User".to_string(),
        (false, "") => "Assistant".into(),
        (false, model) => format!("Assistant ({model})"),
    };
    let after = first.map_or(0, |at| at + 1);
    let mut recent: Vec<String> = Vec::new();
    for (said, text) in history[after..].iter().rev() {
        let block = format!("{}: {}", speaker(said), clip(text, most));
        if len(&block) > room {
            if recent.is_empty() && room > 600 {
                recent.push(format!("{}: {}", speaker(said), clip(text, room - 40)));
            }
            break;
        }
        room = room.saturating_sub(len(&block) + 2);
        recent.push(block);
    }
    recent.reverse();
    let left_out = history.len() - after - recent.len();
    let messages = recent.len() + usize::from(task.is_some());
    sections.extend(task.map(|task| format!("## Original request\n{task}")));
    if !recent.is_empty() {
        let note = if left_out > 0 { format!("[{left_out} earlier message{} left out]\n", if left_out == 1 { "" } else { "s" }) } else { String::new() };
        sections.push(format!("## Conversation so far (most recent last)\n{note}{}", recent.join("\n\n")));
    }
    sections.extend(tail);
    Handoff { text: sections.join("\n\n"), messages, files: state.files.len() }
}

impl Handoff {
    /// One line for the thread: what the new model was given.
    pub fn describe(&self, from: Option<&str>) -> String {
        let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let mut given = count(self.messages, "earlier message");
        if self.files > 0 {
            given += &format!(" and {}", count(self.files, "changed file"));
        }
        from.map_or_else(|| format!("Picked up the chat with {given}."), |model| format!("Picked up from {model} with {given}."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(yours: bool, text: &str) -> Said { Said { yours, text: text.into(), model: if yours { "" } else { "Opus 5.6" }.into() } }

    #[test]
    fn the_task_the_latest_turns_and_the_project_are_told() {
        let state = State { branch: Some("main".into()), files: vec![Changed { path: "a.rs".into(), status: "M".into(), added: 3, removed: 1 }], todos: vec![Todo { title: "Test".into(), status: "in_progress".into() }] };
        let handoff = build(&[said(true, "Build it"), said(false, "Started")], Some("Opus 5.6"), &state);
        for part in ["another assistant (Opus 5.6)", "## Original request\nBuild it", "Assistant (Opus 5.6): Started", "- [~] Test", "- M a.rs (+3 -1)"] {
            assert!(handoff.text.contains(part), "{part} is missing");
        }
        assert_eq!(handoff.describe(Some("Opus 5.6")), "Picked up from Opus 5.6 with 2 earlier messages and 1 changed file.");
    }

    #[test]
    fn a_long_thread_keeps_its_first_request_and_its_end() {
        let mut history = vec![said(true, "The task")];
        history.extend((0..60).map(|n| said(n % 2 == 1, &format!("{n} {}", "é".repeat(2_000)))));
        let handoff = build(&history, None, &State::default());
        assert!(len(&handoff.text) <= BUDGET + 200);
        assert!(handoff.text.contains("The task") && handoff.text.contains("59 é") && handoff.text.contains("earlier messages left out"));
    }
}
