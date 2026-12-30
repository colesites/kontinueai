// Bringing in a session you began in another app: its words, what its agent
// did, and where it worked, as a thread here. The agent it ran on can go on
// with its own session; any other is told what happened.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use base64::Engine as _;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::steps::{Step, with_steps};
use crate::backend::{args, text, to_convex};

/// The store the app before this one kept its imports in; both read it.
const KEPT: &str = "kontinue:kode-import-context:v1";
/// A message the server takes, with room to spare.
const MOST: usize = 48_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Said { pub role: String, pub content: String, pub timestamp: Option<f64>, #[serde(skip_serializing_if = "Vec::is_empty")] pub images: Vec<Picture> }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Picture { pub media_type: String, pub data: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Did { pub name: String, pub summary: String, pub timestamp: Option<f64>, pub id: Option<String>, pub detail: Option<String>, pub output: Option<String>, pub is_error: bool, pub has_result: bool }

/// A session as the engine reads it (kode_import.rs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    pub provider: String,
    pub session_id: String,
    pub title: String,
    pub project_path: Option<String>,
    pub project_root: Option<String>,
    pub git_branch: Option<String>,
    pub model: Option<String>,
    pub last_activity: Option<f64>,
    pub source_path: String,
    pub messages: Vec<Said>,
    pub tool_events: Vec<Did>,
    pub files_changed: Vec<String>,
    pub messages_dropped: u32,
    pub redactions: u32,
}

/// The agent here that can go on with a session of this app.
pub fn agent_of(provider: &str) -> Option<&'static str> {
    match provider { "claude_code" => Some("claude"), "codex" => Some("codex"), _ => None }
}

impl Did {
    /// As a step of ours, so it shows and counts like any other.
    fn step(&self) -> Step {
        let detail = self.detail.clone().unwrap_or_default();
        let mut given = Map::new();
        let kind = super::steps::kind_of(&self.name);
        use super::steps::Kind;
        match kind {
            Kind::Command if !detail.is_empty() => drop(given.insert("command".into(), detail.into())),
            Kind::Edit | Kind::Read | Kind::Delete => {
                let path = self.summary.trim().trim_matches('`');
                if !path.is_empty() && !path.contains('\n') { given.insert("path".into(), path.into()); }
                if !detail.is_empty() && kind == Kind::Edit { given.insert("patch".into(), detail.into()); }
            }
            _ if !detail.is_empty() => drop(given.insert("input".into(), detail.into())),
            _ => {}
        }
        Step {
            id: self.id.clone().unwrap_or_default(), name: self.name.clone(), description: self.summary.clone(),
            state: if self.is_error { "error" } else { "done" }.into(), args: given,
            result: self.output.clone().or_else(|| (self.id.is_some() && !self.has_result).then(|| "It stopped before this came back.".into())), ..Step::default()
        }
    }
}

/// The messages to save: each reply with what was done for it.
pub fn messages(session: &Session, mut picture: impl FnMut(&Picture) -> Option<Value>) -> Vec<Said> {
    let mut done: HashMap<usize, Vec<Step>> = HashMap::new();
    let last_reply = session.messages.iter().rposition(|one| one.role == "assistant");
    for one in session.tool_events.iter().filter(|one| one.name != "tool error" && (one.detail.is_some() || !one.summary.is_empty())) {
        // It belongs to the reply that came next, or to the last one.
        let next = one.timestamp.and_then(|at| {
            let from = session.messages.iter().rposition(|said| said.timestamp.is_some_and(|said| said <= at)).map_or(0, |from| from);
            let here = session.messages.get(from).filter(|said| said.role == "assistant").map(|_| from);
            session.messages.iter().enumerate().skip(from + 1).take_while(|(_, said)| said.role != "user").find(|(_, said)| said.role == "assistant").map(|(at, _)| at).or(here)
        });
        if let Some(at) = next.or(last_reply) { done.entry(at).or_default().push(one.step()); }
    }
    session.messages.iter().enumerate().map(|(at, said)| {
        let mut content = said.content.clone();
        for one in &said.images {
            if let Some(shown) = picture(one) { content.push_str(&format!("\n\n```kode-image\n{shown}\n```")); }
        }
        if let Some(steps) = done.get(&at) {
            let whole = with_steps(&content, steps);
            if whole.len() < MOST { content = whole; }
        }
        if content.len() > MOST { content = content.chars().take(MOST / 4).collect(); }
        Said { role: said.role.clone(), content, timestamp: said.timestamp, images: Vec::new() }
    }).collect()
}

/// Same as the app before: how the last message is known again.
fn mark(words: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in words.encode_utf16() { hash = (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193); }
    format!("{hash:x}")
}

pub fn kept() -> Value { engine::device::store().json(KEPT) }

fn keep(chat: &str, about: Value) {
    let mut all = kept();
    if !all.is_object() { all = json!({}); }
    all[chat] = about;
    engine::device::store().apply([(KEPT.to_string(), Some(all.to_string()))]);
}

/// Saves it as a thread and answers with its id.
pub async fn save(data: std::sync::Arc<dyn crate::backend::Data>, session: Session, root: Option<String>) -> Result<String> {
    if session.messages.is_empty() { return Err(anyhow!("Nothing was said in “{}”.", session.title)) }
    let place = root.clone();
    let (said, session) = tokio::task::spawn_blocking(move || {
        let mut number = 0;
        let said = messages(&session, |one| {
            let root = place.clone()?;
            number += 1;
            base64::engine::general_purpose::STANDARD.decode(&one.data).ok()?;
            let ending = one.media_type.rsplit('/').next().unwrap_or("png").replace("jpeg", "jpg");
            let path = engine::api::save_attachment(root.clone(), format!("imported-{number}.{ending}"), one.data.clone()).ok()?;
            Some(json!({ "path": path, "mediaType": one.media_type, "root": root }))
        });
        (said, session)
    }).await?;
    let lines: Vec<Value> = said.iter().map(|one| {
        let mut line = json!({ "role": one.role, "content": one.content });
        if let Some(at) = one.timestamp { line["timestamp"] = at.into(); }
        line
    }).collect();
    let title: String = session.title.trim().chars().take(120).collect();
    let mut fields = args([("title", text(if title.is_empty() { "Imported session" } else { &title })), ("provider", text(&session.provider)), ("sessionId", text(&session.session_id)), ("messages", to_convex(lines.into()))]);
    if let Some(root) = &root { fields.insert("projectPath".into(), text(root)); }
    if let Some(at) = session.last_activity { fields.insert("lastActivity".into(), at.into()); }
    if let Some(model) = &session.model { fields.insert("model".into(), text(model)); }
    let chat = data.change("kode:importSession", fields).await?.as_str().map(str::to_string).ok_or_else(|| anyhow!("Kontinue didn't say which thread it made."))?;
    let now = crate::when::now();
    let syncs = session.provider != "file";
    keep(&chat, json!({
        "chatId": chat, "provider": session.provider, "sessionId": session.session_id, "sourcePath": syncs.then_some(&session.source_path), "projectPath": root,
        "sessionCwd": session.project_path, "importedAt": now, "syncedAt": now, "syncedMessageCount": session.messages.len(), "chatMessageCount": session.messages.len(),
        "lastMessageHash": session.messages.last().map(|one| mark(&one.content)), "autoSync": syncs, "autoContinue": true, "model": session.model, "lastActivity": session.last_activity,
        "filesChanged": session.files_changed, "messageCount": session.messages.len(), "redactions": session.redactions, "contextPrompt": "", "version": 3,
    }));
    Ok(chat)
}

/// Adds what was said in the other app since it was brought in. A thread that
/// went on here is left alone: the server counts its messages.
pub async fn follow(data: std::sync::Arc<dyn crate::backend::Data>, chat: String, about: Value, session: Session) -> Result<usize> {
    let new = news(&about, &session).unwrap_or_default();
    if new.is_empty() { return Ok(0) }
    let all = messages(&session, |_| None);
    let lines: Vec<Value> = new.iter().take(400).map(|at| {
        let mut line = json!({ "role": all[*at].role, "content": all[*at].content });
        if let Some(when) = all[*at].timestamp { line["timestamp"] = when.into(); }
        line
    }).collect();
    let many = lines.len();
    let count = about["syncedMessageCount"].as_f64().unwrap_or_default();
    data.change("kode:appendImportedMessages", args([("chatId", text(&chat)), ("expectedMessageCount", count.into()), ("messages", to_convex(lines.into()))])).await?;
    let mut about = about;
    about["syncedMessageCount"] = (count as usize + many).into();
    about["chatMessageCount"] = about["syncedMessageCount"].clone();
    about["lastMessageHash"] = new.get(many - 1).map(|at| mark(&session.messages[*at].content)).into();
    about["syncedAt"] = crate::when::now().into();
    keep(&chat, about);
    Ok(many)
}

/// What was said in the other app since, when the two still line up.
pub fn news(about: &Value, session: &Session) -> Option<Vec<usize>> {
    let (count, last) = (about["syncedMessageCount"].as_u64()? as usize, about["lastMessageHash"].as_str()?);
    let same = |at: usize| session.messages.get(at).is_some_and(|one| mark(&one.content) == last);
    let from = if count > 0 && same(count - 1) { count } else { (0..session.messages.len()).rev().find(|at| same(*at))? + 1 };
    Some((from..session.messages.len()).collect())
}

// ── From a file ─────────────────────────────────────────────────────────────

fn role(word: &str) -> Option<&'static str> {
    match word.trim().to_lowercase().as_str() {
        "user" | "human" | "you" | "me" => Some("user"),
        "assistant" | "ai" | "model" | "gemini" | "claude" | "codex" | "bot" | "cascade" | "agent" => Some("assistant"),
        "system" | "notice" | "tool" => Some("system"),
        _ => None,
    }
}

fn words_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts.iter().filter_map(|part| part.as_str().or(part["text"].as_str())).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n"),
        other => other["text"].as_str().unwrap_or_default().into(),
    }
}

/// An export: ours, a JSON list of messages, or Markdown with a heading for each speaker.
pub fn from_file(source: &str, name: &str) -> Result<Session> {
    let source = source.trim();
    let found = if source.starts_with(['[', '{']) { from_json(source) } else { from_markdown(source) };
    let mut session = found.filter(|session| !session.messages.is_empty()).ok_or_else(|| anyhow!("No conversation was found in this file. Use a JSON export, or Markdown with User and Assistant headings."))?;
    let mut removed = 0;
    for one in &mut session.messages {
        let (safe, count) = engine::kode_import::redact_text(&one.content);
        (one.content, removed) = (safe, removed + count);
    }
    session.redactions += removed;
    if session.title.trim().is_empty() {
        let first = session.messages.iter().find(|one| one.role == "user").map_or(name, |one| one.content.as_str());
        session.title = first.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(90).collect();
    }
    if session.provider.is_empty() { session.provider = "file".into(); }
    if session.session_id.is_empty() { session.session_id = format!("file-{}", mark(source)); }
    session.source_path = name.into();
    session.last_activity = session.last_activity.or_else(|| session.messages.iter().rev().find_map(|one| one.timestamp));
    Ok(session)
}

fn from_json(source: &str) -> Option<Session> {
    let data: Value = serde_json::from_str(source).ok()?;
    if data["format"] == "kontinue-session" { return serde_json::from_value(data["session"].clone()).ok() }
    let list = data.as_array().or_else(|| data["messages"].as_array()).or_else(|| data["conversation"].as_array())?;
    let first = |one: &Value, names: [&str; 4]| names.iter().map(|name| &one[*name]).find(|value| !value.is_null()).cloned().unwrap_or_default();
    let messages = list.iter().filter_map(|one| {
        let content = words_of(&first(one, ["content", "text", "message", "body"])).trim().to_string();
        let at = first(one, ["timestamp", "createdAt", "created_at", "time"]);
        let at = at.as_f64().map(|at| if at < 1e12 { at * 1000.0 } else { at }).or_else(|| chrono::DateTime::parse_from_rfc3339(at.as_str()?).ok().map(|at| at.timestamp_millis() as f64));
        Some(Said { role: role(first(one, ["role", "type", "author", "sender"]).as_str()?)?.into(), content, timestamp: at, images: Vec::new() }).filter(|one| !one.content.is_empty())
    }).collect();
    Some(Session { title: data["title"].as_str().unwrap_or_default().chars().take(90).collect(), messages, ..Session::default() })
}

fn from_markdown(source: &str) -> Option<Session> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^#{1,4}\s*(?:\*\*)?(user|human|you|assistant|ai|claude|codex|cascade|model|agent|system)(?:\*\*)?\s*:?\s*$").unwrap());
    static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:>\s*)?(?:\*\*)?(user|human|you|assistant|ai|claude|cascade|model)(?:\*\*)?\s*:(?:\*\*)?\s?(.*)$").unwrap());
    let (mut session, mut who, mut lines, mut code) = (Session::default(), None::<&str>, Vec::<String>::new(), false);
    let end = |who: Option<&str>, lines: &mut Vec<String>, session: &mut Session| {
        let content = std::mem::take(lines).join("\n").trim().to_string();
        if let (Some(who), false) = (who, content.is_empty()) { session.messages.push(Said { role: who.into(), content, ..Said::default() }); }
    };
    for line in source.replace('\r', "").split('\n') {
        if line.trim_start().starts_with("```") { code = !code; }
        if !code {
            if let Some(next) = HEADING.captures(line).and_then(|found| role(&found[1])) { end(who, &mut lines, &mut session); who = Some(next); continue }
            if let Some(found) = PREFIX.captures(line).filter(|_| lines.last().is_none_or(|last| last.trim().is_empty())) {
                end(who, &mut lines, &mut session);
                who = role(&found[1]);
                lines.push(found[2].to_string());
                continue;
            }
            if let (Some(title), None, true) = (line.strip_prefix("# "), who, session.title.is_empty()) { session.title = title.trim().chars().take(90).collect(); continue }
        }
        if who.is_some() { lines.push(line.into()); }
    }
    end(who, &mut lines, &mut session);
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(role: &str, content: &str, at: f64) -> Said { Said { role: role.into(), content: content.into(), timestamp: Some(at), images: Vec::new() } }

    #[test]
    fn what_was_done_goes_with_the_reply_it_was_for() {
        let did = |name: &str, summary: &str, at: f64| Did { name: name.into(), summary: summary.into(), timestamp: Some(at), detail: Some("ls".into()), ..Did::default() };
        let session = Session { messages: vec![said("user", "Fix it", 1.0), said("assistant", "Fixed.", 5.0), said("user", "Thanks", 7.0), said("assistant", "Sure.", 9.0)], tool_events: vec![did("Bash", "ls", 2.0), did("Edit", "src/a.ts", 3.0), did("Bash", "ls", 8.0)], ..Session::default() };
        let all = messages(&session, |_| None);
        assert_eq!(all[0].content, "Fix it");
        assert_eq!(all[1].content.matches("\"name\"").count(), 2, "{}", all[1].content);
        assert!(all[1].content.contains("src/a.ts") && all[1].content.ends_with("Fixed."));
        assert_eq!(all[3].content.matches("\"name\"").count(), 1);
    }

    #[test]
    fn exports_are_read_whatever_they_look_like() {
        let markdown = from_file("# A trip\n\n## User\nWhere to?\n\n## Assistant\n```\n## User\n```\nLisbon.", "a.md").unwrap();
        assert_eq!((markdown.title.as_str(), markdown.messages.len(), markdown.messages[1].role.as_str()), ("A trip", 2, "assistant"));
        let json = from_file(r#"[{"role":"human","content":[{"type":"text","text":"Hi"}],"created_at":1700000000},{"sender":"assistant","text":"Hello"}]"#, "a.json").unwrap();
        assert_eq!((json.messages[0].content.as_str(), json.messages[0].timestamp, json.title.as_str()), ("Hi", Some(1.7e12), "Hi"));
        assert!(from_file("just words", "a.txt").is_err());
    }

    #[test]
    fn finds_what_is_new_when_old_messages_fell_away() {
        let about = json!({ "syncedMessageCount": 2, "lastMessageHash": mark("b") });
        let session = |all: &[&str]| Session { messages: all.iter().map(|one| said("user", one, 0.0)).collect(), ..Session::default() };
        assert_eq!(news(&about, &session(&["a", "b", "c"])), Some(vec![2]));
        assert_eq!(news(&about, &session(&["b", "c", "d"])), Some(vec![1, 2]));
        assert_eq!(news(&about, &session(&["x", "y"])), None);
    }
}
