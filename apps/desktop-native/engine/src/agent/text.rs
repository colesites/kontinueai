// Text on its way in and out of the model: raw tool markup kept off the
// screen, old tool output cut down, web pages turned into text.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

/// The first `max` characters.
pub fn head(text: &str, max: usize) -> &str {
    text.char_indices().nth(max).map_or(text, |(at, _)| &text[..at])
}

pub fn cut(text: String, max: usize) -> String {
    let kept = head(&text, max);
    if kept.len() == text.len() { text } else { format!("{kept}\n…(truncated)") }
}

// Some open models write a tool call as text (`<|tool_call>call:…`). It can't
// be run, but it must not be shown either. DeepSeek's `<｜DSML｜…>` is parsed in
// text_tool_markup.rs; this catches what is left.
static TOOL_CALL_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<\|tool_call|<\|tool|<\|call|<\|function|<\s*[｜|]\s*DSML|\bcall:(?:ask_options|update_todos|kode_[a-z_]+)\b")
        .expect("valid pattern")
});
static CONTROL_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\|[^|>]*\|?>").expect("valid pattern"));

pub fn strip_artifacts(text: &str) -> String {
    let end = TOOL_CALL_START.find(text).map_or(text.len(), |found| found.start());
    CONTROL_TOKEN.replace_all(&text[..end], "").trim_end().to_string()
}

/// Lets clean prose through as it streams. Holds back a short tail, so half a
/// marker never shows, and drops everything from a tool call on.
#[derive(Default)]
pub struct ContentFilter {
    raw: String,
    emitted: usize,
    suppressed: bool,
}

impl ContentFilter {
    const HOLDBACK: usize = 16;

    /// Add text; returns what is safe to show now.
    pub fn push(&mut self, delta: &str) -> String {
        if self.suppressed {
            return String::new();
        }
        self.raw.push_str(delta);
        if let Some(found) = TOOL_CALL_START.find(&self.raw) {
            self.suppressed = true;
            return self.take(found.start(), 0);
        }
        self.take(self.raw.len(), Self::HOLDBACK)
    }

    /// The rest, once the reply ended.
    pub fn flush(&mut self) -> String {
        if self.suppressed { String::new() } else { self.take(self.raw.len(), 0) }
    }

    fn take(&mut self, end: usize, hold: usize) -> String {
        let clean = CONTROL_TOKEN.replace_all(&self.raw[..end], "");
        let mut upto = clean.len().saturating_sub(hold);
        while !clean.is_char_boundary(upto) {
            upto -= 1;
        }
        let ready = clean.get(self.emitted..upto).unwrap_or_default().to_string();
        self.emitted = self.emitted.max(upto);
        ready
    }
}

// ─── Keeping a long turn small ──────────────────────────────────────────────

const KEEP_RECENT: usize = 8;
const SAVER_KEEP_RECENT: usize = 4;
const SAVER_BATCH: usize = 6;
const TRIMMED_HEAD: usize = 400;
const TRIM_NOTE: &str = "\n…[earlier tool output trimmed to keep the conversation within its context budget. Run the tool again if you need it.]";

fn trimmable(message: &Value) -> bool {
    message["content"].as_str().is_some_and(|text| text.len() > TRIMMED_HEAD + TRIM_NOTE.len() && !text.ends_with(TRIM_NOTE))
}

fn trim(message: &mut Value) {
    let short = message["content"].as_str().map(|text| format!("{}{TRIM_NOTE}", head(text, TRIMMED_HEAD)));
    if let Some(short) = short {
        message["content"] = short.into();
    }
}

fn estimated_tokens(messages: &[Value]) -> usize {
    let chars: usize = messages
        .iter()
        .map(|message| match &message["content"] {
            Value::String(text) => text.chars().count(),
            other => other.to_string().len(),
        })
        .sum();
    chars.div_ceil(4)
}

/// Cut old tool results to their first lines, oldest first, once the turn
/// passes 70% of the budget, until it is under 60%. With the token saver, older
/// results also go in batches: every change to earlier messages throws away
/// the provider's prompt cache, so it shouldn't happen on each step.
pub fn trim_tool_results(messages: &mut [Value], budget: usize, saver: bool) -> usize {
    let tools: Vec<usize> = (0..messages.len()).filter(|&i| messages[i]["role"] == "tool").collect();
    let mut trimmed = 0;
    if saver {
        let older = &tools[..tools.len().saturating_sub(SAVER_KEEP_RECENT)];
        let pending: Vec<usize> = older.iter().copied().filter(|&i| trimmable(&messages[i])).collect();
        if pending.len() >= SAVER_BATCH {
            trimmed = pending.len();
            pending.into_iter().for_each(|i| trim(&mut messages[i]));
        }
    }
    if budget == 0 || estimated_tokens(messages) * 10 < budget * 7 {
        return trimmed;
    }
    for &i in &tools[..tools.len().saturating_sub(KEEP_RECENT)] {
        if !trimmable(&messages[i]) {
            continue;
        }
        trim(&mut messages[i]);
        trimmed += 1;
        if estimated_tokens(messages) * 10 < budget * 6 {
            break;
        }
    }
    trimmed
}

const SAVER_MAX_TOOL_CHARS: usize = 24_000;

/// Token saver: one huge result keeps its beginning and end.
pub fn cap_tool_result(text: String) -> String {
    let total = text.chars().count();
    if total <= SAVER_MAX_TOOL_CHARS {
        return text;
    }
    let first = SAVER_MAX_TOOL_CHARS * 7 / 10;
    let last = SAVER_MAX_TOOL_CHARS - first;
    let tail: String = text.chars().skip(total - last).collect();
    format!(
        "{}\n…[{} characters left out to save tokens. Read a narrower range or search if you need them.]…\n{tail}",
        head(&text, first),
        total - first - last,
    )
}

/// A web page as plain text; anything without tags is returned as it is.
pub fn html_to_text(html: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)</?[a-z].*?>").expect("valid pattern"));
    static HIDDEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<script.*?</script>|<style.*?</style>").expect("valid pattern"));
    static ANY_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").expect("valid pattern"));
    if !TAG.is_match(html) {
        return html.to_string();
    }
    let visible = HIDDEN.replace_all(html, " ");
    let text = ANY_TAG.replace_all(&visible, " ");
    let text = text.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tool_markup_never_reaches_the_chat() {
        assert_eq!(strip_artifacts("Now the store.\n<｜DSML｜function_calls>\n<｜DSML｜invoke name=\"write_file\">"), "Now the store.");
        assert_eq!(strip_artifacts("Done < | DSML | calls>"), "Done");
        assert_eq!(strip_artifacts("a < b is fine"), "a < b is fine");
    }

    #[test]
    fn streaming_shows_all_the_prose_and_none_of_the_markup() {
        let stream = |text: &str| {
            let mut filter = ContentFilter::default();
            let mut shown: String = text.chars().map(|c| filter.push(&c.to_string())).collect();
            shown.push_str(&filter.flush());
            shown
        };
        assert_eq!(stream("Ünïcode → prose, and a < b."), "Ünïcode → prose, and a < b.");
        assert_eq!(stream("Let me ask. <|tool_call>call:ask_options{options:[1]}"), "Let me ask. ");
    }

    fn result(n: usize) -> Value {
        json!({ "role": "tool", "content": format!("result {n} ").repeat(400) })
    }

    #[test]
    fn a_turn_inside_its_budget_is_left_alone() {
        let mut messages = vec![json!({ "role": "user", "content": "hi" }), result(1)];
        assert_eq!(trim_tool_results(&mut messages, 1_000_000, false), 0);
    }

    #[test]
    fn the_oldest_output_goes_first_and_only_once() {
        let mut messages = vec![json!({ "role": "user", "content": "build it" })];
        messages.extend((0..20).map(result));
        assert!(trim_tool_results(&mut messages, 20_000, false) > 0);
        assert!(messages[1]["content"].as_str().unwrap().ends_with(TRIM_NOTE));
        assert!(messages[13..].iter().all(|m| !m["content"].as_str().unwrap().contains("trimmed")));
        let first = messages[1].clone();
        trim_tool_results(&mut messages, 20_000, false);
        assert_eq!(messages[1], first);
    }

    #[test]
    fn the_saver_waits_for_a_batch() {
        let mut messages: Vec<Value> = (0..9).map(result).collect();
        assert_eq!(trim_tool_results(&mut messages, 0, true), 0);
        messages.push(result(9));
        assert_eq!(trim_tool_results(&mut messages, 0, true), 6);
    }

    #[test]
    fn huge_results_keep_both_ends() {
        let text = format!("start{}end", "é".repeat(30_000));
        let capped = cap_tool_result(text);
        assert!(capped.starts_with("start") && capped.ends_with("end") && capped.contains("characters left out"));
        assert_eq!(cap_tool_result("short".into()), "short");
    }

    #[test]
    fn pages_become_text() {
        assert_eq!(html_to_text("<style>x{}</style><p>Tom &amp; <b>Ann</b></p><script>1</script>"), "Tom & Ann");
        assert_eq!(html_to_text("if a < b:\n  go"), "if a < b:\n  go");
    }
}
