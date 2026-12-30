// Turning a live transcript into text in the message box.
//
// The service sends the sentence being spoken again and again, corrected as it
// hears more, and closes it at a pause. The words sit in one stretch of the
// message (`Spot`) that is rewritten each time, so the rest of the message can
// still be edited while you talk. Places are bytes, like the text field's.

use serde_json::Value;

#[derive(Default)]
struct Segment { id: String, said: String, whole: Option<String>, done: bool }

#[derive(Default)]
pub struct Transcript(Vec<Segment>);

impl Transcript {
    /// Takes a part in; true when the text may have changed.
    pub fn add(&mut self, part: &Value) -> bool {
        let kind = part["type"].as_str().unwrap_or_default();
        if !matches!(kind, "transcript-delta" | "transcript-partial" | "transcript-final") { return false }
        let id = part["id"].as_str().unwrap_or("0");
        let at = self.0.iter().position(|one| one.id == id).unwrap_or_else(|| { self.0.push(Segment { id: id.into(), ..Segment::default() }); self.0.len() - 1 });
        let segment = &mut self.0[at];
        match kind {
            "transcript-delta" => segment.said.push_str(part["delta"].as_str().unwrap_or_default()),
            // A late guess doesn't undo the finished sentence.
            _ if kind == "transcript-final" || !segment.done => segment.whole = Some(part["text"].as_str().unwrap_or_default().into()),
            _ => {}
        }
        segment.done |= kind == "transcript-final";
        true
    }

    /// Every sentence heard so far has been closed.
    pub fn settled(&self) -> bool { !self.0.is_empty() && self.0.iter().all(|one| one.done) }

    pub fn text(&self) -> String {
        self.0.iter().map(|one| one.whole.as_ref().unwrap_or(&one.said).trim()).filter(|text| !text.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

/// Where the spoken words sit in the message, and what was said before you took over.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spot { pub start: usize, pub end: usize, pub settled: String }

fn letters(text: &str) -> Vec<char> { text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect() }

/// What was said after the settled part. Settled words can be heard again a
/// little differently ("use effect", "useEffect"), so the cut is found by
/// letters: the word boundary nearest in length, best one with the same ending.
fn unsettled(spoken: &str, settled: &str) -> String {
    let past = letters(settled);
    if past.is_empty() { return spoken.into() }
    let words: Vec<&str> = spoken.split_whitespace().collect();
    let ending = &past[past.len().saturating_sub(6)..];
    let (mut cut, mut best) = (0, usize::MAX);
    let mut so_far = Vec::new();
    for at in 0..=words.len() {
        let off = so_far.len().abs_diff(past.len()) + if so_far.ends_with(ending) { 0 } else { 12 };
        if off < best { (best, cut) = (off, at); }
        if let Some(word) = words.get(at) { so_far.extend(letters(word)); }
    }
    words[cut..].join(" ")
}

/// The message with what has been said so far in its spot, the spot now, and
/// where the caret goes.
pub fn place(value: &str, spot: &Spot, spoken: &str) -> (String, Spot, usize) {
    let text = unsettled(spoken, &spot.settled);
    let (before, after) = (&value[..spot.start], &value[spot.end..]);
    let lead = if !text.is_empty() && before.chars().last().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let trail = if !text.is_empty() && after.chars().next().is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
    let end = spot.start + lead.len() + text.len() + trail.len();
    (format!("{before}{lead}{text}{trail}{after}"), Spot { end, ..spot.clone() }, spot.start + lead.len() + text.len())
}

/// Where the spot is after you edit the message yourself. Editing the spoken
/// words, or typing on from them, settles them: what is said next goes after,
/// and your correction is never overwritten.
pub fn follow(old: &str, next: &str, spot: Spot, spoken: &str) -> Spot {
    if old == next { return spot }
    let head: usize = old.chars().zip(next.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let tail: usize = old[head..].chars().rev().zip(next[head..].chars().rev()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let moved = |at: usize| (at + next.len()).saturating_sub(old.len());
    if old.len() - tail <= spot.start { return Spot { start: moved(spot.start), end: moved(spot.end), ..spot } }
    if head > spot.end { return spot }
    let end = moved(spot.end).max(next.len() - tail);
    Spot { start: end, end, settled: spoken.into() }
}

/// A caret or an edge of the selection, moved along when the spot's text changes length.
pub fn move_caret(at: usize, was: &Spot, now: &Spot, caret: usize) -> usize {
    if at < was.start || (at == was.start && was.end > was.start) { return at }
    if at <= was.end { caret } else { at + now.end - was.end }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(start: usize, end: usize) -> Spot { Spot { start, end, settled: String::new() } }

    #[test]
    fn a_sentence_is_rewritten_as_it_is_heard_then_closed() {
        let mut said = Transcript::default();
        said.add(&json!({ "type": "transcript-partial", "id": "a", "text": "rename the use effect" }));
        assert_eq!(said.text(), "rename the use effect");
        said.add(&json!({ "type": "transcript-delta", "id": "a", "delta": "Rename the useEffect hook." }));
        said.add(&json!({ "type": "transcript-final", "id": "a", "text": "Rename the useEffect hook." }));
        said.add(&json!({ "type": "transcript-partial", "id": "a", "text": "rename the use" }));
        assert!(said.settled());
        said.add(&json!({ "type": "transcript-partial", "id": "b", "text": " Then" }));
        assert!(!said.settled());
        assert_eq!(said.text(), "Rename the useEffect hook. Then");
        let mut said = Transcript::default();
        said.add(&json!({ "type": "transcript-delta", "delta": "Run" }));
        said.add(&json!({ "type": "transcript-delta", "delta": " the tests" }));
        assert_eq!(said.text(), "Run the tests");
        assert!(!said.add(&json!({ "type": "finish" })));
    }

    #[test]
    fn words_go_at_the_caret_with_spaces_where_needed() {
        let (value, spot, caret) = place("Hello world", &at(5, 5), "there");
        assert_eq!((value.as_str(), caret), ("Hello there world", 11));
        assert_eq!(place(&value, &spot, "there, my dear").0, "Hello there, my dear world");
        assert_eq!(place("Fixthis", &at(3, 3), "now").0, "Fix now this");
        assert_eq!(place("", &at(0, 0), "Hi").0, "Hi");
    }

    #[test]
    fn your_own_edits_are_kept() {
        let then = |value: &str, caret: usize, said: &str, next: &str, more: &str| {
            let (shown, spot, _) = place(value, &at(caret, caret), said);
            place(next, &follow(&shown, next, spot, said), more).0
        };
        assert_eq!(then("ab ", 3, "one two", "Xab one two", "one two three"), "Xab one two three");
        assert_eq!(then("", 0, "open the cider bar", "open the sidebar", "open the cider bar component"), "open the sidebar component");
        assert_eq!(then("", 0, "fix the login", "fix the login page", "fix the login and logout"), "fix the login page and logout");
        assert!(then("", 0, "rename the use effect", "rename the use effect,", "Rename the useEffect hook now").contains("hook now"));
        assert_eq!(then("", 0, "rename the use effect", "rename the use effect,", "rename the old use effect hook"), "rename the use effect, hook");
        assert_eq!(then("", 0, "one two", "", "one two three"), "three");
        assert_eq!(then("é ", 3, "où", "ê où", "où ça"), "ê où ça");
    }

    #[test]
    fn the_caret_stays_with_the_words_unless_it_was_moved_away() {
        let (was, now) = (at(4, 9), at(4, 14));
        assert_eq!([9, 2, 12].map(|caret| move_caret(caret, &was, &now, 14)), [14, 2, 17]);
    }
}
