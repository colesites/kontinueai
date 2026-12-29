// The editor's own half: text, cursors, undo and find. Nothing here draws; the
// screen half is src/ui/files.rs.

mod keys;
mod layout;
pub mod find;

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

pub use keys::Act;
pub use layout::{Layout, column, at_column, fold_end};

/// A place between two letters; `at` counts bytes from the start of the line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos { pub line: usize, pub at: usize }

pub const fn pos(line: usize, at: usize) -> Pos { Pos { line, at } }

/// A cursor and where its selection began.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sel { pub from: Pos, pub head: Pos }

impl Sel {
    pub fn at(at: Pos) -> Self { Self { from: at, head: at } }
    pub fn range(self) -> Range<Pos> { self.from.min(self.head)..self.from.max(self.head) }
    pub fn empty(self) -> bool { self.from == self.head }
}

struct Edit { at: Pos, removed: String, added: String }

#[derive(Default)]
struct Step { edits: Vec<Edit>, before: Vec<Sel>, after: Vec<Sel>, typing: bool, states: (u64, u64) }

pub struct Buffer {
    lines: Vec<String>,
    crlf: bool,
    /// The last one is where the screen follows.
    sels: Vec<Sel>,
    /// The column that Up and Down keep.
    goals: Vec<usize>,
    done: Vec<Step>,
    undone: Vec<Step>,
    open: Option<Step>,
    /// Which text this is, so undoing back to the saved one counts as saved.
    state: u64,
    next: u64,
    saved: u64,
    /// The first line that changed since someone asked.
    changed: Option<usize>,
    pub tab: usize,
    pub spaces: bool,
    pub comment: (&'static str, (&'static str, &'static str)),
}

/// The place after `text` written at `at`.
fn after(at: Pos, text: &str) -> Pos {
    match text.rsplit_once('\n') {
        Some((head, last)) => pos(at.line + head.matches('\n').count() + 1, last.len()),
        None => pos(at.line, at.at + text.len()),
    }
}

/// Where `at` is once `range` has become something that ends at `end`.
fn moved(at: Pos, range: &Range<Pos>, end: Pos) -> Pos {
    if at < range.start { at }
    else if at < range.end { end }
    else if at.line == range.end.line { pos(end.line, end.at + at.at - range.end.at) }
    else { pos(at.line - range.end.line + end.line, at.at) }
}

fn indent(line: &str) -> &str { &line[..line.len() - line.trim_start_matches([' ', '\t']).len()] }

impl Buffer {
    pub fn new(text: &str) -> Self {
        let lines = split(text);
        let (tab, spaces) = indentation(&lines);
        Self { crlf: text.contains("\r\n"), lines, sels: vec![Sel::default()], goals: Vec::new(), done: Vec::new(), undone: Vec::new(), open: None, state: 0, next: 1, saved: 0, changed: None, tab, spaces, comment: ("", ("", "")) }
    }

    pub fn text(&self) -> String { self.lines.join(if self.crlf { "\r\n" } else { "\n" }) }
    pub fn len(&self) -> usize { self.lines.len() }
    pub fn line(&self, at: usize) -> &str { self.lines.get(at).map_or("", String::as_str) }
    pub fn sels(&self) -> &[Sel] { &self.sels }
    pub fn head(&self) -> Pos { self.sel().head }
    pub fn sel(&self) -> Sel { self.sels.last().copied().unwrap_or_default() }
    pub fn dirty(&self) -> bool { self.state != self.saved }
    pub fn state(&self) -> u64 { self.state }
    /// The text with this state is the one on disk.
    pub fn saved(&mut self, state: u64) { self.saved = state; }
    pub fn take_changed(&mut self) -> Option<usize> { self.changed.take() }
    pub fn end(&self) -> Pos { pos(self.lines.len() - 1, self.line(self.lines.len() - 1).len()) }

    pub fn select(&mut self, sels: Vec<Sel>) {
        self.sels = sels.into_iter().map(|sel| Sel { from: self.inside(sel.from), head: self.inside(sel.head) }).collect();
        if self.sels.is_empty() { self.sels.push(Sel::default()); }
        self.goals.clear();
        self.merge();
    }

    /// The nearest real place: inside the text and never within a letter.
    pub fn inside(&self, at: Pos) -> Pos {
        if at.line >= self.lines.len() { return self.end() }
        let line = self.line(at.line);
        let mut place = at.at.min(line.len());
        while !line.is_char_boundary(place) { place -= 1; }
        pos(at.line, place)
    }

    pub fn slice(&self, range: Range<Pos>) -> String {
        if range.start.line == range.end.line { return self.line(range.start.line)[range.start.at..range.end.at].to_string() }
        let mut out = self.line(range.start.line)[range.start.at..].to_string();
        for line in range.start.line + 1..range.end.line { out.push('\n'); out.push_str(self.line(line)); }
        out.push('\n');
        out.push_str(&self.line(range.end.line)[..range.end.at]);
        out
    }

    /// What Copy takes: the selections, or the whole line when nothing is selected.
    pub fn copied(&self) -> (String, bool) {
        if self.sels.iter().all(|sel| sel.empty()) {
            let mut lines: Vec<usize> = self.sels.iter().map(|sel| sel.head.line).collect();
            lines.sort_unstable();
            lines.dedup();
            return (lines.iter().map(|line| format!("{}\n", self.line(*line))).collect(), true);
        }
        let mut ranges: Vec<_> = self.sels.iter().map(|sel| sel.range()).collect();
        ranges.sort_by_key(|range| range.start);
        (ranges.into_iter().map(|range| self.slice(range)).collect::<Vec<_>>().join("\n"), false)
    }

    /// Overlapping cursors become one; the last stays the last.
    fn merge(&mut self) {
        if self.sels.len() < 2 { return }
        let main = self.sel();
        let mut all = self.sels.clone();
        all.sort_by_key(|sel| (sel.range().start, sel.range().end));
        let mut out: Vec<Sel> = Vec::new();
        for sel in all {
            let range = sel.range();
            match out.last_mut() {
                Some(last) if range.start < last.range().end || (range.start == last.range().end && (sel.empty() || last.empty())) => {
                    let (start, end) = (last.range().start, last.range().end.max(range.end));
                    let backwards = sel.head < sel.from || last.head < last.from;
                    *last = if backwards { Sel { from: end, head: start } } else { Sel { from: start, head: end } };
                }
                _ => out.push(sel),
            }
        }
        let at = out.iter().position(|sel| sel.range().start <= main.head && main.head <= sel.range().end).unwrap_or(out.len() - 1);
        let main = out.remove(at);
        out.push(main);
        self.sels = out;
    }

    // ── Changing the text ───────────────────────────────────────────────────

    fn splice(&mut self, range: Range<Pos>, text: &str) {
        self.changed = Some(self.changed.map_or(range.start.line, |line| line.min(range.start.line)));
        let tail = self.lines[range.end.line][range.end.at..].to_string();
        let first = &mut self.lines[range.start.line];
        first.truncate(range.start.at);
        let mut pieces = text.split('\n');
        first.push_str(pieces.next().unwrap_or_default());
        let mut rest: Vec<String> = pieces.map(str::to_string).collect();
        match rest.last_mut() {
            Some(last) => last.push_str(&tail),
            None => first.push_str(&tail),
        }
        self.lines.splice(range.start.line + 1..=range.end.line, rest);
    }

    fn replace(&mut self, range: Range<Pos>, text: &str) {
        let removed = self.slice(range.clone());
        if removed.is_empty() && text.is_empty() { return }
        self.splice(range.clone(), text);
        let end = after(range.start, text);
        for sel in &mut self.sels {
            sel.from = moved(sel.from, &range, end);
            sel.head = moved(sel.head, &range, end);
        }
        if let Some(step) = &mut self.open { step.edits.push(Edit { at: range.start, removed, added: text.into() }); }
    }

    /// Everything `change` does is one step of Undo. Typing letter by letter joins into one.
    fn step(&mut self, typing: bool, change: impl FnOnce(&mut Self)) {
        let before = self.state;
        self.open = Some(Step { before: self.sels.clone(), typing, ..Step::default() });
        change(self);
        self.merge();
        self.goals.clear();
        let Some(mut step) = self.open.take() else { return };
        if step.edits.is_empty() { return }
        self.state = self.next;
        self.next += 1;
        self.undone.clear();
        step.after = self.sels.clone();
        step.states = (before, self.state);
        match self.done.last_mut() {
            Some(last) if typing && last.typing && last.after == step.before && last.states.1 != self.saved => {
                last.edits.extend(step.edits);
                last.after = step.after;
                last.states.1 = self.state;
            }
            _ => self.done.push(step),
        }
    }

    pub fn undo(&mut self) {
        let Some(step) = self.done.pop() else { return };
        for edit in step.edits.iter().rev() { self.splice(edit.at..after(edit.at, &edit.added), &edit.removed); }
        self.sels = step.before.clone();
        self.goals.clear();
        self.state = step.states.0;
        self.undone.push(step);
    }

    pub fn redo(&mut self) {
        let Some(mut step) = self.undone.pop() else { return };
        for edit in &step.edits { self.splice(edit.at..after(edit.at, &edit.removed), &edit.added); }
        self.sels = step.after.clone();
        self.goals.clear();
        self.state = step.states.1;
        step.typing = false;
        self.done.push(step);
    }

    /// The text is this from now on; cursors stay where they were.
    pub fn become_text(&mut self, text: &str) {
        let next = split(text);
        self.crlf = text.contains("\r\n");
        let same = self.lines.iter().zip(&next).take_while(|(a, b)| a == b).count();
        let most = self.lines.len().min(next.len()) - same;
        let tail = self.lines.iter().rev().zip(next.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
        if same == self.lines.len() && same == next.len() { return }
        self.step(false, |this| {
            let (old, new) = (this.lines.len() - tail, next.len() - tail);
            let added = next[same..new].join("\n");
            // Whole lines go with the break before or after them.
            if old == same {
                if same == 0 { this.replace(pos(0, 0)..pos(0, 0), &format!("{added}\n")) } else { let end = pos(same - 1, this.line(same - 1).len()); this.replace(end..end, &format!("\n{added}")) }
            } else if new == same {
                if same == 0 { this.replace(pos(0, 0)..pos(old, 0), "") } else { this.replace(pos(same - 1, this.line(same - 1).len())..pos(old - 1, this.line(old - 1).len()), "") }
            } else {
                this.replace(pos(same, 0)..pos(old - 1, this.line(old - 1).len()), &added);
            }
        });
    }

    /// Replaces places that don't overlap, as one step.
    pub fn replace_all(&mut self, mut changes: Vec<(Range<Pos>, String)>) {
        changes.sort_by_key(|(range, _)| range.start);
        self.step(false, |this| changes.into_iter().rev().for_each(|(range, text)| this.replace(this.inside(range.start)..this.inside(range.end), &text)));
    }

    /// Every selection becomes its own text, and the cursor goes after it.
    fn each(&mut self, typing: bool, make: impl Fn(&Self, Sel) -> (Range<Pos>, String, usize)) {
        self.step(typing, |this| {
            let mut order: Vec<usize> = (0..this.sels.len()).collect();
            order.sort_by_key(|n| std::cmp::Reverse(this.sels[*n].range().start));
            for n in order {
                // `back` letters of what was written stay after the cursor.
                let (range, text, back) = make(this, this.sels[n]);
                let start = range.start;
                this.replace(range, &text);
                this.sels[n] = Sel::at(after(start, &text[..text.len() - back]));
            }
        });
    }

    fn near(&self, at: Pos) -> (Option<char>, Option<char>) {
        let line = self.line(at.line);
        (line[..at.at].chars().next_back(), line[at.at..].chars().next())
    }

    /// Typed on the keyboard: brackets and quotes close themselves.
    pub fn typed(&mut self, text: &str) {
        let mut letters = text.chars();
        let (Some(c), None) = (letters.next(), letters.next()) else { return self.insert(text) };
        let close = match c { '(' => ')', '[' => ']', '{' => '}', '"' | '\'' | '`' => c, _ => '\0' };
        // What was closed for you is typed over.
        if [')', ']', '}', '"', '\'', '`'].contains(&c) && self.sels.iter().all(|sel| sel.empty() && self.near(sel.head).1 == Some(c)) && (close == '\0' || self.closed_before(c)) {
            return self.go(Act::Right, false, None);
        }
        if close == '\0' || c == '\n' {
            self.each(true, |_, sel| (sel.range(), text.into(), 0));
            if ['}', ']', ')'].contains(&c) { self.level(); }
            return;
        }
        if self.sels.iter().all(|sel| !sel.empty()) {
            // Around what is selected.
            return self.step(false, |this| for n in 0..this.sels.len() {
                let (sel, range) = (this.sels[n], this.sels[n].range());
                this.replace(range.end..range.end, &close.to_string());
                this.replace(range.start..range.start, &c.to_string());
                let (start, end) = (after(range.start, "("), moved(range.end, &(range.start..range.start), after(range.start, "(")));
                this.sels[n] = if sel.head < sel.from { Sel { from: end, head: start } } else { Sel { from: start, head: end } };
            });
        }
        let quote = c == close;
        self.each(true, |this, sel| {
            let (before, next) = this.near(sel.range().end);
            let room = next.is_none_or(|next| next.is_whitespace() || ")]}>,;:.\"'`".contains(next));
            let word = quote && before.is_some_and(|before| before.is_alphanumeric() || before == c || before == '\\');
            if room && !word { (sel.range(), format!("{c}{close}"), close.len_utf8()) } else { (sel.range(), c.to_string(), 0) }
        });
    }

    /// A quote before the cursor on this line is still open.
    fn closed_before(&self, quote: char) -> bool {
        self.sels.iter().all(|sel| self.line(sel.head.line)[..sel.head.at].matches(quote).count() % 2 == 1)
    }

    /// A closing bracket alone on its line goes back one step.
    fn level(&mut self) {
        if self.sels.len() != 1 { return }
        let head = self.head();
        let line = self.line(head.line);
        let lead = indent(line).len();
        if lead + 1 != head.at || lead == 0 { return }
        let Some(open) = self.partner(pos(head.line, lead)) else { return };
        let wanted = indent(self.line(open.line)).to_string();
        if wanted.len() < lead { self.step(true, |this| this.replace(pos(head.line, 0)..pos(head.line, lead), &wanted)); }
    }

    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        self.each(false, |_, sel| (sel.range(), text.clone(), 0));
    }

    /// Whole lines that were copied go above the line, not into it.
    pub fn paste(&mut self, text: &str, lines: bool) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if lines && self.sels.iter().all(|sel| sel.empty()) {
            return self.step(false, |this| {
                let mut at: Vec<usize> = this.sels.iter().map(|sel| sel.head.line).collect();
                at.sort_unstable();
                at.dedup();
                for line in at.into_iter().rev() { this.replace(pos(line, 0)..pos(line, 0), &text); }
            });
        }
        // As many lines as cursors: one each.
        let each: Vec<String> = text.trim_end_matches('\n').split('\n').map(str::to_string).collect();
        if self.sels.len() > 1 && each.len() == self.sels.len() {
            let mut order: Vec<Pos> = self.sels.iter().map(|sel| sel.range().start).collect();
            order.sort();
            return self.each(false, |_, sel| (sel.range(), order.iter().position(|start| *start == sel.range().start).and_then(|n| each.get(n).cloned()).unwrap_or_default(), 0));
        }
        self.each(false, |_, sel| (sel.range(), text.clone(), 0));
    }

    fn unit(&self) -> String { if self.spaces { " ".repeat(self.tab) } else { "\t".into() } }

    pub fn newline(&mut self) {
        self.each(false, |this, sel| {
            let range = sel.range();
            let (before, after) = (&this.line(range.start.line)[..range.start.at], &this.line(range.end.line)[range.end.at..]);
            let lead = indent(before).to_string();
            let opens = before.trim_end().ends_with(['{', '[', '(', ':']) && !before.trim_end().ends_with("::");
            let bracket = before.trim_end().chars().next_back();
            let closes = matches!((bracket, after.trim_start().chars().next()), (Some('{'), Some('}')) | (Some('['), Some(']')) | (Some('('), Some(')'))) || (before.ends_with('>') && after.starts_with("</"));
            // "a: b" in code isn't a block; only a colon in a language that uses it is.
            let opens = opens && (bracket != Some(':') || this.comment.0 == "#") || closes;
            if closes { let tail = format!("\n{lead}"); return (range, format!("\n{lead}{}{tail}", this.unit()), tail.len()) }
            (range, format!("\n{lead}{}", if opens { this.unit() } else { String::new() }), 0)
        });
    }

    /// Takes away each selection, or from the cursor to where `go` would take it.
    pub fn remove(&mut self, act: Act) {
        self.each(act == Act::Left, |this, sel| {
            if !sel.empty() { return (sel.range(), String::new(), 0) }
            let mut to = this.target(sel.head, act, None, 0).0;
            if act == Act::Left {
                let line = this.line(sel.head.line);
                let before = &line[..sel.head.at];
                // Spaces of an indent go together, and an empty pair goes as one.
                if this.spaces && !before.is_empty() && before.chars().all(|c| c == ' ') { to = pos(sel.head.line, (before.len() - 1) / this.tab * this.tab); }
                if let (Some(open), Some(close)) = this.near(sel.head) {
                    if ["()", "[]", "{}", "\"\"", "''", "``"].contains(&format!("{open}{close}").as_str()) { return (to..after(sel.head, ")"), String::new(), 0) }
                }
            }
            (to.min(sel.head)..to.max(sel.head), String::new(), 0)
        });
    }

    /// The lines that selections touch, in blocks, top to bottom.
    fn blocks(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = self.sels.iter().map(|sel| {
            let range = sel.range();
            // A selection that ends at the start of a line leaves that line out.
            let end = if !sel.empty() && range.end.at == 0 && range.end.line > range.start.line { range.end.line } else { range.end.line + 1 };
            range.start.line..end
        }).collect();
        out.sort_by_key(|range| range.start);
        let mut joined: Vec<Range<usize>> = Vec::new();
        for range in out {
            match joined.last_mut() { Some(last) if range.start <= last.end => last.end = last.end.max(range.end), _ => joined.push(range) }
        }
        joined
    }

    pub fn tab(&mut self) {
        if self.sels.iter().any(|sel| sel.from.line != sel.head.line) { return self.shift(true) }
        self.each(false, |this, sel| {
            let text = if this.spaces { let used = column(&this.line(sel.range().start.line)[..sel.range().start.at], this.tab); " ".repeat(this.tab - used % this.tab) } else { "\t".into() };
            (sel.range(), text, 0)
        });
    }

    /// Moves lines one step in or out.
    pub fn shift(&mut self, deeper: bool) {
        let (blocks, unit) = (self.blocks(), self.unit());
        self.step(false, |this| for line in blocks.into_iter().flatten() {
            if deeper { if !this.line(line).is_empty() { this.edge(line, 0, &unit); } continue }
            let text = this.line(line);
            let gone = if text.starts_with('\t') { 1 } else { text.len() - text.trim_start_matches(' ').len() }.min(if text.starts_with('\t') { 1 } else { this.tab });
            this.replace(pos(line, 0)..pos(line, gone), "");
        });
    }

    /// Writes at the start of a line without moving a selection that begins there.
    fn edge(&mut self, line: usize, at: usize, text: &str) {
        let place = pos(line, at);
        let starts: Vec<bool> = self.sels.iter().map(|sel| !sel.empty() && sel.range().start == place).collect();
        self.replace(place..place, text);
        for (sel, start) in self.sels.iter_mut().zip(starts) {
            if start { if sel.from < sel.head { sel.from = place } else { sel.head = place } }
        }
    }

    pub fn toggle_comment(&mut self) {
        let (mark, (open, close)) = self.comment;
        let blocks = self.blocks();
        let full = |this: &Self, line: &usize| !this.line(*line).trim().is_empty();
        let lines: Vec<usize> = blocks.into_iter().flatten().collect();
        let some: Vec<usize> = lines.iter().copied().filter(|line| full(self, line)).collect();
        let lines = if some.is_empty() { lines } else { some };
        let lead = lines.iter().map(|line| indent(self.line(*line)).len()).min().unwrap_or(0);
        if !mark.is_empty() {
            let on = lines.iter().all(|line| self.line(*line).trim_start().starts_with(mark));
            return self.step(false, |this| for line in lines {
                if on {
                    let at = indent(this.line(line)).len();
                    let space = usize::from(this.line(line)[at + mark.len()..].starts_with(' '));
                    this.replace(pos(line, at)..pos(line, at + mark.len() + space), "");
                } else { this.edge(line, lead, &format!("{mark} ")); }
            });
        }
        if open.is_empty() { return }
        let on = lines.iter().all(|line| { let text = self.line(*line).trim(); text.starts_with(open) && text.ends_with(close) && text.len() >= open.len() + close.len() });
        self.step(false, |this| for line in lines {
            let (text, at) = (this.line(line).to_string(), indent(this.line(line)).len());
            let end = text.trim_end().len();
            let new = if on { text[at + open.len()..end - close.len()].trim().to_string() } else { format!("{open} {} {close}", &text[at..end]) };
            this.replace(pos(line, at)..pos(line, end), &new);
        });
    }

    pub fn delete_lines(&mut self) {
        let blocks = self.blocks();
        self.step(false, |this| for block in blocks.into_iter().rev() {
            let at = this.sels.iter().map(|sel| sel.head).find(|head| block.contains(&head.line)).map_or(0, |head| head.at);
            let last = block.end >= this.len();
            let range = if !last { pos(block.start, 0)..pos(block.end, 0) } else if block.start > 0 { pos(block.start - 1, this.line(block.start - 1).len())..this.end() } else { pos(0, 0)..this.end() };
            this.replace(range, "");
            let line = block.start.min(this.len() - 1);
            let place = this.inside(pos(line, at));
            let edge = if last && block.start > 0 { pos(block.start - 1, this.line(block.start - 1).len()) } else { pos(block.start, 0) };
            for sel in &mut this.sels { if sel.head == edge { *sel = Sel::at(place); } }
        });
    }

    pub fn move_lines(&mut self, down: bool) {
        let blocks = self.blocks();
        if blocks.first().is_none_or(|first| !down && first.start == 0) || blocks.last().is_none_or(|last| down && last.end >= self.len()) { return }
        let sels = self.sels.clone();
        self.step(false, |this| {
            for block in blocks {
                let (first, last) = if down { (block.start, block.end) } else { (block.start - 1, block.end - 1) };
                let mut lines: Vec<String> = this.lines[first..=last].to_vec();
                if down { lines.rotate_right(1) } else { lines.rotate_left(1) }
                this.replace(pos(first, 0)..pos(last, this.line(last).len()), &lines.join("\n"));
            }
            let go = |at: Pos| pos(if down { at.line + 1 } else { at.line - usize::from(at.line > 0) }, at.at);
            this.sels = sels.iter().map(|sel| Sel { from: this.inside(go(sel.from)), head: this.inside(go(sel.head)) }).collect();
        });
    }

    pub fn copy_lines(&mut self, down: bool) {
        let blocks = self.blocks();
        self.step(false, |this| for block in blocks.into_iter().rev() {
            let text = this.lines[block.clone()].join("\n");
            let sels = this.sels.clone();
            this.replace(pos(block.start, 0)..pos(block.start, 0), &format!("{text}\n"));
            // The new copy is the one below for "down"; the cursor is in it.
            if !down { this.sels = sels.into_iter().zip(this.sels.clone()).map(|(old, new)| if block.contains(&old.head.line) { old } else { new }).collect(); }
        });
    }

    pub fn open_line(&mut self, below: bool) {
        self.step(false, |this| for n in 0..this.sels.len() {
            let line = this.sels[n].head.line;
            let lead = indent(this.line(line)).to_string();
            if below {
                let end = pos(line, this.line(line).len());
                this.replace(end..end, &format!("\n{lead}"));
                this.sels[n] = Sel::at(pos(line + 1, lead.len()));
            } else {
                this.replace(pos(line, 0)..pos(line, 0), &format!("{lead}\n"));
                this.sels[n] = Sel::at(pos(line, lead.len()));
            }
        });
    }

    // ── Moving ──────────────────────────────────────────────────────────────

    /// Where `act` leads from here, and the column to keep. `rows` knows lines that wrap.
    fn target(&self, from: Pos, act: Act, rows: Option<&Layout>, goal: usize) -> (Pos, Option<usize>) {
        let line = self.line(from.line);
        let start = if from.line == 0 { from } else { pos(from.line - 1, self.line(from.line - 1).len()) };
        let next = if from.line + 1 >= self.len() { self.end() } else { pos(from.line + 1, 0) };
        let here = |at| pos(from.line, at);
        let kind = |c: char| if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 };
        let to = match act {
            Act::Left => line[..from.at].grapheme_indices(true).next_back().map_or(start, |(at, _)| here(at)),
            Act::Right => line[from.at..].graphemes(true).next().map_or(next, |letter| here(from.at + letter.len())),
            Act::WordLeft => {
                if from.at == 0 { return (start, None) }
                let cut = line[..from.at].trim_end();
                let last = cut.chars().next_back().map(kind);
                here(cut.trim_end_matches(|c| Some(kind(c)) == last).len())
            }
            Act::WordRight => {
                if from.at == line.len() { return (next, None) }
                let rest = &line[from.at..];
                let word = rest.trim_start();
                let first = word.chars().next().map(kind);
                here(line.len() - word.trim_start_matches(|c| Some(kind(c)) == first).len())
            }
            Act::Home => {
                let row = rows.and_then(|rows| rows.row_of(from)).map_or(0, |row| row.from);
                let lead = if row == 0 { indent(line).len() } else { row };
                here(if from.at == lead { row } else { lead })
            }
            Act::End => here(rows.and_then(|rows| rows.row_of(from)).map_or(line.len(), |row| row.to)),
            Act::Top => Pos::default(),
            Act::Bottom => self.end(),
            Act::Rows(by) => {
                let Some(rows) = rows else {
                    let to = from.line.saturating_add_signed(by).min(self.len() - 1);
                    return (pos(to, at_column(self.line(to), goal, self.tab)), Some(goal));
                };
                let at = rows.index_of(from);
                if by < 0 && at == 0 { return (Pos::default(), Some(goal)) }
                if by > 0 && at + 1 >= rows.len() { return (self.end(), Some(goal)) }
                let row = rows.row(at.saturating_add_signed(by).min(rows.len() - 1));
                let text = &self.line(row.line)[row.from..row.to];
                let mut place = row.from + at_column(text, goal, self.tab);
                // The end of a wrapped row belongs to the next one.
                if place == row.to && row.to < self.line(row.line).len() { place = self.target(pos(row.line, place), Act::Left, None, 0).0.at; }
                return (pos(row.line, place), Some(goal));
            }
            Act::Partner => self.partner(from).unwrap_or(from),
        };
        (to, None)
    }

    pub fn go(&mut self, act: Act, keep: bool, rows: Option<&Layout>) {
        let goal_of = |this: &Self, head: Pos| {
            let start = rows.and_then(|rows| rows.row_of(head)).map_or(0, |row| row.from);
            column(&this.line(head.line)[start..head.at], this.tab)
        };
        let goals: Vec<usize> = if self.goals.len() == self.sels.len() { self.goals.clone() } else { self.sels.iter().map(|sel| goal_of(self, sel.head)).collect() };
        let mut keeps = Vec::new();
        let sels: Vec<Sel> = self.sels.iter().zip(goals).map(|(sel, goal)| {
            // Without Shift a selection collapses to the side you go to.
            if !keep && !sel.empty() && matches!(act, Act::Left | Act::Right) {
                return Sel::at(if act == Act::Left { sel.range().start } else { sel.range().end });
            }
            let (head, goal) = self.target(sel.head, act, rows, goal);
            keeps.extend(goal);
            Sel { from: if keep { sel.from } else { head }, head }
        }).collect();
        self.sels = sels;
        self.merge();
        self.goals = if keeps.len() == self.sels.len() { keeps } else { Vec::new() };
    }

    pub fn select_all(&mut self) { self.sels = vec![Sel { from: Pos::default(), head: self.end() }]; self.goals.clear(); }

    pub fn select_lines(&mut self) {
        let sels = self.sels.iter().map(|sel| {
            let range = sel.range();
            Sel { from: pos(range.start.line, 0), head: if range.end.line + 1 < self.len() { pos(range.end.line + 1, 0) } else { self.end() } }
        }).collect();
        self.select(sels);
    }

    /// The word around a place; a run of spaces or signs is one too.
    pub fn word(&self, at: Pos) -> Range<Pos> {
        let line = self.line(at.line);
        let kind = |c: char| if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 };
        let (before, after) = self.near(at);
        let Some(what) = [after, before].into_iter().flatten().map(kind).max_by_key(|kind| (*kind == 1, *kind == 2)) else { return at..at };
        let start = line[..at.at].trim_end_matches(|c| kind(c) == what).len();
        let end = line.len() - line[at.at..].trim_start_matches(|c| kind(c) == what).len();
        pos(at.line, start)..pos(at.line, end)
    }

    /// Selects the word, then the next place it is, then the next.
    pub fn add_next(&mut self, all: bool) {
        if self.sel().empty() {
            let word = self.word(self.head());
            if let Some(last) = self.sels.last_mut() { *last = Sel { from: word.start, head: word.end }; }
            if !all { return }
        }
        let text = self.slice(self.sel().range());
        if text.is_empty() || text.contains('\n') { return }
        let found = find::Find { words: text, exact: true, ..Default::default() }.all(self);
        let new = |range: &Range<Pos>| !self.sels.iter().any(|sel| sel.range() == *range);
        let sel = |range: Range<Pos>| Sel { from: range.start, head: range.end };
        if all {
            let mut sels: Vec<Sel> = found.into_iter().map(sel).collect();
            sels.sort_by_key(|one| one.range() == self.sel().range());
            self.sels = sels;
        } else {
            let end = self.sel().range().end;
            let next = found.iter().find(|range| range.start >= end && new(range)).or_else(|| found.iter().find(|range| new(range))).cloned();
            self.sels.extend(next.map(sel));
        }
        self.goals.clear();
    }

    pub fn add_row(&mut self, by: isize, rows: Option<&Layout>) {
        let edge = if by < 0 { self.sels.iter().map(|sel| sel.head).min() } else { self.sels.iter().map(|sel| sel.head).max() };
        let Some(edge) = edge else { return };
        let goal = column(&self.line(edge.line)[..edge.at], self.tab);
        let to = self.target(edge, Act::Rows(by), rows, goal).0;
        if to != edge { self.sels.push(Sel::at(to)); self.merge(); }
    }

    pub fn one(&mut self) { let last = self.sel(); self.sels = vec![if self.sels.len() > 1 { last } else { Sel::at(last.head) }]; }

    /// The bracket that belongs to the one at or before this place.
    pub fn partner(&self, at: Pos) -> Option<Pos> {
        const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
        let line = self.line(at.line);
        let here = |place: usize| line[place..].chars().next().filter(|c| "()[]{}".contains(*c)).map(|c| (place, c));
        let (place, c) = here(at.at).or_else(|| at.at.checked_sub(1).filter(|place| line.is_char_boundary(*place)).and_then(here))?;
        let (open, close) = PAIRS.into_iter().find(|(open, close)| *open == c || *close == c)?;
        let mut depth = 0i32;
        // Far enough for any block you can see, near enough to be instant.
        const FAR: usize = 5_000;
        if c == open {
            for n in at.line..self.len().min(at.line + FAR) {
                let skip = if n == at.line { place } else { 0 };
                for (at, c) in self.line(n)[skip..].char_indices() {
                    depth += i32::from(c == open) - i32::from(c == close);
                    if depth == 0 { return Some(pos(n, skip + at)) }
                }
            }
        } else {
            for n in (at.line.saturating_sub(FAR)..=at.line).rev() {
                let end = if n == at.line { place + 1 } else { self.line(n).len() };
                for (at, c) in self.line(n)[..end].char_indices().rev() {
                    depth += i32::from(c == close) - i32::from(c == open);
                    if depth == 0 { return Some(pos(n, at)) }
                }
            }
        }
        None
    }
}

fn split(text: &str) -> Vec<String> { text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line).to_string()).collect() }

/// How wide a step is in this file, and whether it is made of spaces.
fn indentation(lines: &[String]) -> (usize, bool) {
    let (mut tabs, mut steps, mut last) = (0, [0usize; 9], 0usize);
    for line in lines.iter().take(2_000).filter(|line| !line.trim().is_empty()) {
        if line.starts_with('\t') { tabs += 1; continue }
        let lead = line.len() - line.trim_start_matches(' ').len();
        if let Some(step) = steps.get_mut(lead.abs_diff(last)).filter(|_| lead > last) { *step += 1; }
        last = lead;
    }
    let best = [2, 4, 3, 8, 6].into_iter().max_by_key(|n| (steps[*n], usize::from(*n == 2))).unwrap_or(2);
    if tabs > steps[best] { (4, false) } else if steps[best] == 0 { (2, true) } else { (best, true) }
}

#[cfg(test)]
mod tests;
