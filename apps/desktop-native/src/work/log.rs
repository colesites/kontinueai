// A reply as it happened: what the agent said, thought and did, in that order.
// It is shown this way while it is written, and saved this way too.

use super::steps::{Piece, Step, written};

/// A step may still seem to run after this long though later ones came and
/// went: its agent never said that it ended.
const FORGOTTEN: f64 = 15_000.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Log {
    pieces: Vec<Piece>,
    /// The next words start a stretch of their own.
    apart: bool,
}

impl Log {
    pub fn pieces(&self) -> &[Piece] { &self.pieces }

    pub fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        self.pieces.iter().flat_map(|piece| if let Piece::Steps(steps) = piece { steps.as_slice() } else { &[] })
    }

    fn steps_mut(&mut self) -> impl Iterator<Item = &mut Step> {
        self.pieces.iter_mut().flat_map(|piece| if let Piece::Steps(steps) = piece { steps.as_mut_slice() } else { &mut [] })
    }

    /// Its words without the work, for copying and reading aloud.
    pub fn words(&self) -> String {
        let said = self.pieces.iter().filter_map(|piece| if let Piece::Words(text) = piece { Some(text.trim()) } else { None });
        said.filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    /// The start of what it said last, for a card about the thread.
    pub fn last_words(&self) -> String {
        let last = self.pieces.iter().rev().find_map(|piece| match piece { Piece::Words(text) if !text.trim().is_empty() && !is_note(text) => Some(text), _ => None });
        let first = last.and_then(|text| text.split("\n\n").map(str::trim).find(|part| !part.is_empty())).unwrap_or_default();
        let text = crate::markdown::bare(first).split_whitespace().collect::<Vec<_>>().join(" ");
        // Cut between two words.
        match text.char_indices().nth(130) { Some((end, _)) => format!("{}…", text[..end].rsplit_once(' ').map_or(&text[..end], |cut| cut.0)), None => text }
    }

    /// Nothing said yet; a line of the app's own doesn't count.
    pub fn silent(&self) -> bool { !self.pieces.iter().any(|piece| matches!(piece, Piece::Words(text) if !text.trim().is_empty() && !is_note(text))) }

    pub fn say(&mut self, more: &str) {
        let blank = more.trim().is_empty();
        if !blank { self.settle() }
        match self.pieces.last_mut() {
            Some(Piece::Words(text)) if !self.apart => text.push_str(more),
            // Blank lines between two steps aren't something it said.
            _ if blank => {}
            _ => self.pieces.push(Piece::Words(more.trim_start().into())),
        }
        if !blank { self.apart = false }
    }

    /// A line of the app's own, which the agent's words don't run into.
    pub fn note(&mut self, line: &str) {
        self.apart = true;
        self.say(line);
        self.apart = true;
    }

    pub fn think(&mut self, more: &str) {
        match self.pieces.last_mut() {
            Some(Piece::Thought(text)) => text.push_str(more),
            _ if more.trim().is_empty() => {}
            _ => {
                self.settle();
                self.pieces.push(Piece::Thought(more.trim_start().into()));
            }
        }
    }

    /// Takes a step in, or what became of one that is known.
    pub fn step(&mut self, mut step: Step, now: f64) {
        if let Some(known) = self.steps_mut().find(|known| known.id == step.id) {
            step.since = known.since;
            *known = step;
            return;
        }
        step.since = now;
        self.forget(now);
        // What a sub-agent does belongs with the step that started it.
        let home = step.owner().map(str::to_string).and_then(|owner| {
            self.pieces.iter().rposition(|piece| matches!(piece, Piece::Steps(steps) if steps.iter().any(|one| one.id == owner || one.owner() == Some(&owner))))
        });
        let at = home.or_else(|| matches!(self.pieces.last(), Some(Piece::Steps(_))).then(|| self.pieces.len() - 1));
        match at.and_then(|at| self.pieces.get_mut(at)) {
            Some(Piece::Steps(steps)) => steps.push(step),
            _ => self.pieces.push(Piece::Steps(vec![step])),
        }
    }

    /// An agent can't go on talking while it waits for a tool, so what still
    /// seems to run by then has ended without a word. If it does report back
    /// later, that is what counts.
    fn settle(&mut self) {
        self.steps_mut().filter(|step| step.running() && !step.is_long()).for_each(|step| step.state = "done".into());
    }

    /// The same between steps, where only time and what came after can tell.
    fn forget(&mut self, now: f64) {
        let ended: Vec<f64> = self.steps().filter(|step| !step.running() && !step.waits()).map(|step| step.since).collect();
        for step in self.steps_mut().filter(|step| step.running() && !step.is_long() && now - step.since > FORGOTTEN) {
            if ended.iter().filter(|since| **since > step.since).count() >= 2 { step.state = "done".into() }
        }
    }

    /// The turn is over: nothing runs any more.
    pub fn close(&mut self, well: bool) {
        let state = if well { "done" } else { "error" };
        self.steps_mut().filter(|step| step.running() || step.waits()).for_each(|step| step.state = state.into());
    }

    /// The agent's own copy of its reply is cleaner than the pieces it came in.
    /// With work in between there are several stretches, and those stay.
    pub fn finish(&mut self, whole: &str) {
        let whole = whole.trim();
        let mut said = self.pieces.iter_mut().filter_map(|piece| if let Piece::Words(text) = piece { Some(text) } else { None }).filter(|text| !is_note(text));
        match (said.next(), said.next()) {
            _ if whole.is_empty() => {}
            (None, _) => { self.apart = true; self.say(whole) }
            (Some(only), None) => *only = whole.into(),
            _ => {}
        }
    }

    /// The way it is saved.
    pub fn written(&self) -> String { written(&self.pieces) }
}

/// "_Picked up from Codex with 3 earlier messages._"
pub fn is_note(text: &str) -> bool {
    let text = text.trim();
    text.len() > 2 && text.starts_with(['_']) && text.ends_with("._") && !text.contains('\n') && ["_Picked up", "_Removed "].iter().any(|start| text.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::super::steps::pieces;
    use super::*;
    use serde_json::json;

    fn step(id: &str, state: &str) -> Step { serde_json::from_value(json!({ "id": id, "name": "bash", "description": format!("Ran {id}"), "state": state })).unwrap() }

    fn shape(log: &Log) -> String {
        log.pieces().iter().map(|piece| match piece { Piece::Words(text) => format!("“{text}”"), Piece::Thought(text) => format!("({text})"), Piece::Steps(steps) => format!("{}", steps.len()) }).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn everything_stays_in_the_order_it_happened() {
        let mut log = Log::default();
        log.note("_Picked up from Codex with 3 earlier messages._");
        log.say("I'll look ");
        log.say("first.");
        log.step(step("a", "running"), 0.0);
        log.step(step("a", "done"), 1.0);
        log.step(step("b", "done"), 2.0);
        log.say("\n\n");
        log.think("Two files");
        log.think(" matter.");
        log.step(step("c", "done"), 3.0);
        log.say("\n\nDone.");
        assert_eq!(shape(&log), "“_Picked up from Codex with 3 earlier messages._” “I'll look first.” 2 (Two files matter.) 1 “Done.”");
        assert_eq!(log.words(), "_Picked up from Codex with 3 earlier messages._\n\nI'll look first.\n\nDone.");
        // And comes back the same way.
        let back = Log { pieces: pieces(&log.written()), apart: false };
        assert_eq!(shape(&back), "“_Picked up from Codex with 3 earlier messages._\n\nI'll look first.” 2 (Two files matter.) 1 “Done.”");
    }

    #[test]
    fn a_step_that_never_reports_back_doesnt_run_for_ever() {
        let mut log = Log::default();
        log.step(step("a", "running"), 0.0);
        log.say("Found it.");
        assert!(log.steps().all(|step| step.state == "done"));
        // It did report after all.
        log.step(step("a", "error"), 5.0);
        assert!(log.steps().all(|step| step.state == "error"));

        let mut log = Log::default();
        log.step(step("a", "running"), 0.0);
        for (at, id) in ["b", "c"].iter().enumerate() { log.step(step(id, "done"), 1_000.0 + at as f64) }
        log.step(step("d", "running"), 5_000.0);
        assert_eq!(log.steps().filter(|step| step.running()).count(), 2);
        log.step(step("e", "running"), 16_000.0);
        assert_eq!(log.steps().filter(|step| step.running()).map(|step| step.id.as_str()).collect::<Vec<_>>(), ["d", "e"]);
        log.close(true);
        assert!(log.steps().all(|step| step.state == "done"));
    }

    #[test]
    fn a_sub_agents_steps_stay_with_the_one_that_started_it() {
        let mut log = Log::default();
        log.step(step("toolu_1", "running"), 0.0);
        log.think("Meanwhile");
        log.step(step("toolu_1:x", "running"), 1.0);
        log.step(step("other", "running"), 2.0);
        assert_eq!(shape(&log), "2 (Meanwhile) 1");
    }

    #[test]
    fn the_whole_reply_replaces_only_a_reply_in_one_piece() {
        let mut log = Log::default();
        log.finish("Hi.");
        assert_eq!(shape(&log), "“Hi.”");
        log.finish("Hi!");
        assert_eq!(shape(&log), "“Hi!”");
        log.step(step("a", "done"), 0.0);
        log.say("Bye.");
        log.finish("Hi! Bye.");
        assert_eq!(shape(&log), "“Hi!” 1 “Bye.”");
    }
}
