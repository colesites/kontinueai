// The changes tab: one changed file with its neighbours a step away, or every
// change in one scroll. Reads git in the background and colours what it shows.

use std::collections::{HashMap, HashSet};

use kontinue_ui::{DiffKind, DiffLine, FileKind, FileView};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;
use std::sync::Arc;

use super::files::{tell, with_changes};
use super::{MainWindow, styled};
use crate::highlight::{self, Spans};
use crate::side::review::Finding;
use crate::side::tree;
use crate::work::{self, notes::{Note, Place}};

/// More lines than this show when you ask for them.
const MOST: usize = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side { Same, Added, Removed }

#[derive(Clone, Debug, PartialEq)]
pub enum Line { Hunk(String, usize), Code { side: Side, text: String, old: Option<usize>, new: Option<usize> } }

/// Reads a unified diff of one file. None when it isn't text.
pub fn parse(diff: &str) -> Option<Vec<Line>> {
    let (mut out, mut old, mut new, mut inside) = (Vec::new(), 0, 0, false);
    for raw in diff.split('\n') {
        if !inside && raw.starts_with("Binary files") { return None }
        if let Some(rest) = raw.strip_prefix("@@ -") {
            if let Some((places, about)) = rest.split_once(" @@") {
                let start = |part: Option<&str>| part.and_then(|part| part.split(',').next()).and_then(|part| part.parse().ok()).unwrap_or(0);
                let mut parts = places.split(" +");
                (old, new, inside) = (start(parts.next()), start(parts.next()), true);
                out.push(Line::Hunk(about.trim().into(), new));
                continue;
            }
        }
        if !inside || raw.starts_with('\\') { continue }
        let mut line = |side, text: &str| {
            let (was, is) = (side != Side::Added, side != Side::Removed);
            out.push(Line::Code { side, text: text.trim_end_matches('\r').into(), old: was.then_some(old), new: is.then_some(new) });
            old += usize::from(was);
            new += usize::from(is);
        };
        match raw.as_bytes().first() {
            Some(b'+') => line(Side::Added, &raw[1..]),
            Some(b'-') => line(Side::Removed, &raw[1..]),
            Some(b' ') => line(Side::Same, &raw[1..]),
            _ => {}
        }
    }
    Some(out)
}

/// Side by side: removed lines on the left, added on the right, paired up.
pub fn pairs(lines: &[Line]) -> Vec<(Option<usize>, Option<usize>)> {
    let (mut out, mut gone, mut come) = (Vec::new(), Vec::new(), Vec::new());
    let flush = |gone: &mut Vec<usize>, come: &mut Vec<usize>, out: &mut Vec<_>| {
        for n in 0..gone.len().max(come.len()) { out.push((gone.get(n).copied(), come.get(n).copied())); }
        gone.clear();
        come.clear();
    };
    for (n, line) in lines.iter().enumerate() {
        match line {
            Line::Code { side: Side::Removed, .. } => gone.push(n),
            Line::Code { side: Side::Added, .. } => come.push(n),
            _ => { flush(&mut gone, &mut come, &mut out); out.push((Some(n), Some(n))); }
        }
    }
    flush(&mut gone, &mut come, &mut out);
    out
}

/// What git said about one file, with its colours.
#[derive(Clone)]
enum Read { Text(Vec<Line>, Vec<Option<Spans>>), Binary, Problem(String) }

fn read(root: &str, path: &str, untracked: bool, hide_space: bool) -> Read {
    let diff = match engine::panel::panel_git_diff(root.into(), path.into(), untracked, Some(hide_space)) { Ok(diff) => diff, Err(error) => return Read::Problem(error) };
    let Some(lines) = parse(&diff) else { return Read::Binary };
    // The old and the new version are coloured apart, so each reads as real code.
    let language = highlight::language(path, "");
    let mut spans = vec![None; lines.len()];
    for skip in [Side::Added, Side::Removed] {
        let part: Vec<(usize, &str)> = lines.iter().enumerate().filter_map(|(n, line)| match line { Line::Code { side, text, .. } if *side != skip => Some((n, text.as_str())), _ => None }).collect();
        let source: Vec<&str> = part.iter().map(|(_, text)| *text).collect();
        for ((n, _), look) in part.iter().zip(highlight::lines(&source, language)) { spans[*n] = Some(look); }
    }
    Read::Text(lines, spans)
}

/// What a row on screen is about.
#[derive(Clone, Default)]
struct About { path: String, line: usize, removed: bool, text: String, id: String }

pub struct Changes {
    root: String,
    git: Arc<Value>,
    path: Option<String>,
    read: HashMap<String, Read>,
    /// Asked for, with the counts git gave then.
    asked: HashMap<String, (i64, i64, String)>,
    folded: HashSet<String>,
    starts_shut: bool,
    all: HashSet<String>,
    writing: Option<About>,
    notes: Vec<Note>,
    findings: Vec<Finding>,
    columns: usize,
    rows: Rc<VecModel<DiffLine>>,
    about: Vec<About>,
    widest: usize,
    fresh: bool,
    split: bool,
    hide: bool,
    dark: bool,
}

impl Changes {
    pub fn new(root: &str) -> Self {
        Self { root: root.into(), git: Arc::default(), path: None, read: HashMap::new(), asked: HashMap::new(), folded: HashSet::new(), starts_shut: engine::device::settings::read().flag("diffDefaultCollapsed"), all: HashSet::new(), writing: None, notes: Vec::new(), findings: Vec::new(), columns: 80, rows: Rc::default(), about: Vec::new(), widest: 0, fresh: false, split: false, hide: false, dark: true }
    }

    fn files(&self) -> impl Iterator<Item = &Value> { self.git["files"].as_array().into_iter().flatten() }
    fn order(&self) -> Vec<String> { self.files().filter_map(|file| file["path"].as_str().map(str::to_string)).collect() }
    fn at(&self) -> Option<usize> { let path = self.path.as_ref()?; self.order().iter().position(|one| one == path) }

    pub fn stale(&mut self) { self.fresh = false; }

    /// These files (or any) were written: a line can change and the counts stay.
    pub fn written(&mut self, window: &MainWindow, pane: &str, paths: &[&str], all: bool) {
        self.asked.retain(|path, _| !all && !paths.contains(&path.as_str()));
        self.ask(window, pane);
    }
    pub fn wide(&mut self, columns: usize) { if self.columns != columns { self.columns = columns; if self.split { self.fresh = false; } } }

    pub fn show(&mut self, window: &MainWindow, pane: &str, path: Option<String>) {
        if self.path == path && !self.git.is_null() { return }
        if self.path != path { (self.path, self.writing) = (path, None); }
        if self.git.is_null() {
            self.git = super::work::DESK.with(|desk| desk.try_borrow().ok().map(|desk| desk.front.git.clone())).unwrap_or_default();
        }
        self.fresh = false;
        self.ask(window, pane);
    }

    pub fn git(&mut self, window: &MainWindow, pane: &str, git: Arc<Value>) {
        let (files, dark) = (window.global::<super::Files>(), window.global::<super::Theme>().get_dark());
        if Arc::ptr_eq(&self.git, &git) && self.split == files.get_split() && self.hide == files.get_hide_space() && self.dark == dark { return }
        self.git = git;
        self.fresh = false;
        self.ask(window, pane);
    }

    pub fn notes(&mut self, notes: &[Note]) { if self.notes != notes { (self.notes, self.fresh) = (notes.to_vec(), false); } }
    pub fn findings(&mut self, found: &[Finding]) { if self.findings != found { (self.findings, self.fresh) = (found.to_vec(), false); } }

    /// Reads what is shown and has changed since.
    fn ask(&mut self, window: &MainWindow, pane: &str) {
        let hide = window.global::<super::Files>().get_hide_space();
        self.hide = hide;
        self.split = window.global::<super::Files>().get_split();
        self.dark = window.global::<super::Theme>().get_dark();
        let order = self.order();
        self.read.retain(|path, _| order.contains(path));
        self.asked.retain(|path, _| order.contains(path));
        let wanted: Vec<(String, bool)> = self.files().filter_map(|file| {
            let path = file["path"].as_str()?.to_string();
            let shown = self.path.as_ref().is_none_or(|one| *one == path) && !self.shut(&path);
            let state = (file["additions"].as_i64().unwrap_or_default(), file["deletions"].as_i64().unwrap_or_default(), format!("{}{hide}", file["status"]));
            (shown && self.asked.get(&path) != Some(&state)).then_some((path, file["status"] == "untracked", state))
        }).collect::<Vec<_>>().into_iter().map(|(path, untracked, state)| { self.asked.insert(path.clone(), state); (path, untracked) }).collect();
        if wanted.is_empty() { return }
        let (root, pane, weak) = (self.root.clone(), pane.to_string(), window.as_weak());
        std::thread::spawn(move || for (path, untracked) in wanted {
            let found = read(&root, &path, untracked, hide);
            let pane = pane.clone();
            let _ = weak.upgrade_in_event_loop(move |window| with_changes(&window, &pane, |changes, _| { changes.read.insert(path, found); changes.fresh = false; }));
        });
    }

    /// `folded` holds the files that aren't as Settings says they start.
    fn shut(&self, path: &str) -> bool { self.folded.contains(path) != (self.path.is_none() && self.starts_shut) }

    pub fn fold(&mut self, window: &MainWindow, pane: &str, path: &str) {
        if !self.folded.remove(path) { self.folded.insert(path.into()); }
        self.fresh = false;
        self.ask(window, pane);
    }

    pub fn more(&mut self) { self.all.extend(self.order()); self.fresh = false; }

    pub fn step(&mut self, what: &str) {
        let (order, at) = (self.order(), self.at());
        match (what, at) {
            ("open-file", _) => if let Some(path) = &self.path { tell(work::Do::OpenFile { root: self.root.clone(), path: path.clone(), keep: true, beside: false }) },
            (_, Some(at)) => {
                let next = if what == "next-file" { at + 1 } else { at.wrapping_sub(1) };
                if let Some(path) = order.get(next) { tell(work::Do::OpenDiff(Some(path.clone()))); }
            }
            _ => {}
        }
    }

    pub fn write(&mut self, row: i32) { self.writing = usize::try_from(row).ok().and_then(|row| self.about.get(row).cloned()); self.fresh = false; }

    pub fn save_note(&mut self, id: &str, words: &str) {
        let Some(about) = self.writing.take() else { return };
        self.fresh = false;
        if !id.is_empty() { tell(work::Do::DropNote(id.into())); }
        tell(work::Do::Note(Note::on_line(Place { path: about.path, line: about.line, removed: about.removed }, about.text, words.trim().into())));
    }

    fn push(&mut self, line: DiffLine, about: About) { self.about.push(about); LINES.with_borrow_mut(|lines| lines.push(line)); }

    /// Notes, findings and the field you write in, under the line they are about.
    fn below(&mut self, about: &About) {
        if !about.removed {
            let found: Vec<Finding> = self.findings.iter().filter(|one| one.open() && one.file == about.path && one.line == Some(about.line as _)).cloned().collect();
            for one in found {
                let words = format!("**{}**\n{}", one.title, one.body);
                self.push(DiffLine { kind: DiffKind::Finding, id: one.id.as_str().into(), text: styled(&words), rank: one.rank() as i32, ..DiffLine::default() }, About::default());
            }
        }
        let on = |note: &Note| note.at.as_ref().is_some_and(|at| at.path == about.path && at.line == about.line && at.removed == about.removed) && note.quote == about.text;
        let writing = self.writing.clone().filter(|one| (one.path.as_str(), one.line, one.removed) == (about.path.as_str(), about.line, about.removed));
        for note in self.notes.clone().into_iter().filter(on) {
            if writing.as_ref().is_some_and(|one| one.id == note.id) { continue }
            self.push(DiffLine { kind: DiffKind::Note, id: note.id.as_str().into(), name: note.note.as_str().into(), ..DiffLine::default() }, About { id: note.id, ..about.clone() });
        }
        if let Some(one) = writing {
            let words = self.notes.iter().find(|note| note.id == one.id).map(|note| note.note.clone()).unwrap_or_default();
            self.push(DiffLine { kind: DiffKind::Writing, id: one.id.as_str().into(), name: words.into(), ..DiffLine::default() }, About::default());
        }
    }

    fn body(&mut self, path: &str) {
        let say = |text: &str| DiffLine { kind: DiffKind::Say, name: text.into(), ..DiffLine::default() };
        let (lines, spans) = match self.read.get(path).cloned() {
            None => return self.push(DiffLine { kind: DiffKind::Loading, ..DiffLine::default() }, About::default()),
            Some(Read::Binary) => return self.push(say("Binary file."), About::default()),
            Some(Read::Problem(error)) => return self.push(say(&error), About::default()),
            Some(Read::Text(lines, _)) if lines.is_empty() => return self.push(say("No text changed."), About::default()),
            Some(Read::Text(lines, spans)) => (lines, spans),
        };
        let most = if self.all.contains(path) { usize::MAX } else { MOST };
        let dark = self.dark;
        let number = |n: Option<usize>| n.map(|n| n.to_string()).unwrap_or_default().into();
        let hunk = |text: &str, start: usize| DiffLine { kind: DiffKind::Hunk, name: if text.is_empty() { format!("Line {start}") } else { text.into() }.into(), ..DiffLine::default() };
        let about = |text: &str, old: Option<usize>, new: Option<usize>| About { path: path.into(), line: new.or(old).unwrap_or(0), removed: new.is_none(), text: text.into(), id: String::new() };
        let total;
        if self.split {
            let pairs = pairs(&lines);
            total = pairs.len();
            let columns = self.columns.max(8);
            for (left, right) in pairs.into_iter().take(most) {
                if let Some(Line::Hunk(text, start)) = left.map(|n| &lines[n]) { self.push(hunk(text, *start), About::default()); continue }
                let cell = |n: Option<usize>, left: bool| match n.map(|n| (&lines[n], spans[n].as_ref())) {
                    Some((Line::Code { side, text, old, new }, look)) => (number(if left { *old } else { *new }), pieces(text, columns).into_iter().map(|part| styled(&highlight::part(text, part, look, dark, 4, false))).collect::<Vec<_>>(), match side { Side::Same => 0, Side::Added => 1, Side::Removed => 2 }),
                    _ => (SharedString::default(), Vec::new(), 3),
                };
                let ((old, a, side), (new, b, other)) = (cell(left, true), cell(right, false));
                let of = |n: Option<usize>| n.and_then(|n| if let Line::Code { text, old, new, .. } = &lines[n] { Some(about(text, *old, *new)) } else { None });
                let (gone, here) = (of(left).filter(|_| side == 2), of(right));
                for n in 0..a.len().max(b.len()) {
                    let first = n == 0;
                    let blank = SharedString::default();
                    self.push(DiffLine { kind: DiffKind::Pair, old: if first { old.clone() } else { blank.clone() }, new: if first { new.clone() } else { blank }, text: a.get(n).cloned().unwrap_or_default(), side, text2: b.get(n).cloned().unwrap_or_default(), other, ..DiffLine::default() }, here.clone().or(gone.clone()).unwrap_or_default());
                }
                for one in [gone, here].into_iter().flatten() { self.below(&one); }
            }
        } else {
            total = lines.len();
            for (n, line) in lines.iter().enumerate().take(most) {
                match line {
                    Line::Hunk(text, start) => self.push(hunk(text, *start), About::default()),
                    Line::Code { side, text, old, new } => {
                        self.widest = self.widest.max(crate::edit::column(text, 4).min(2_000));
                        let end = text.char_indices().nth(2_000).map_or(text.len(), |(at, _)| at);
                        let words = styled(&highlight::part(text, 0..end, spans[n].as_ref(), dark, 4, false));
                        let one = about(text, *old, *new);
                        self.push(DiffLine { kind: DiffKind::Line, old: number(*old), new: number(*new), text: words, side: match side { Side::Same => 0, Side::Added => 1, Side::Removed => 2 }, ..DiffLine::default() }, one.clone());
                        self.below(&one);
                    }
                }
            }
        }
        if total > most { self.push(DiffLine { kind: DiffKind::More, name: format!("Show {} more lines", total - most).into(), ..DiffLine::default() }, About::default()); }
    }

    pub fn view(&mut self, pane: &str) -> FileView {
        let order = self.order();
        let count = |file: &Value, key: &str| file[key].as_i64().unwrap_or_default() as i32;
        if !self.fresh {
            self.fresh = true;
            self.about.clear();
            self.widest = 0;
            match self.path.clone() {
                Some(path) if order.contains(&path) => self.body(&path),
                Some(_) => {}
                None => for file in self.files().cloned().collect::<Vec<_>>() {
                    let path = file["path"].as_str().unwrap_or_default().to_string();
                    let shut = self.shut(&path);
                    self.push(DiffLine { kind: DiffKind::File, path: path.as_str().into(), name: tree::name(&path).into(), folder: tree::parent(&path).into(), added: count(&file, "additions"), removed: count(&file, "deletions"), shut, ..DiffLine::default() }, About::default());
                    if !shut { self.body(&path); }
                },
            }
            // Only rows that differ are set, so the scroll stays where it is.
            let made = LINES.with_borrow_mut(std::mem::take);
            let long = made.len();
            for (n, line) in made.into_iter().enumerate() {
                if n < self.rows.row_count() { if self.rows.row_data(n).as_ref() != Some(&line) { self.rows.set_row_data(n, line); } } else { self.rows.push(line); }
            }
            while self.rows.row_count() > long { self.rows.remove(self.rows.row_count() - 1); }
        }
        let known = !self.git.is_null();
        let file = self.at().and_then(|at| self.files().nth(at));
        let problem = match (&self.path, file) {
            _ if !known => "Loading",
            (Some(_), None) => "This file no longer has changes.",
            (None, _) if order.is_empty() => "No changes.",
            _ => "",
        };
        let sum = |key: &str| self.files().map(|file| count(file, key)).sum::<i32>();
        let path = self.path.as_deref().unwrap_or_default();
        FileView {
            pane: pane.into(), path: path.into(), kind: FileKind::Diff, problem: problem.into(), lines: ModelRc::from(self.rows.clone()), widest: self.widest as i32,
            name: tree::name(path).into(), folder: tree::parent(path).into(), single: self.path.is_some(),
            added: match (&self.path, file) { (Some(_), Some(file)) => count(file, "additions"), (Some(_), None) => 0, _ => sum("additions") },
            removed: match (&self.path, file) { (Some(_), Some(file)) => count(file, "deletions"), (Some(_), None) => 0, _ => sum("deletions") },
            before: self.at().is_some_and(|at| at > 0), after: self.at().is_some_and(|at| at + 1 < order.len()), whole_file: file.is_some_and(|file| file["status"] != "deleted"),
            ..FileView::default()
        }
    }
}

thread_local!(static LINES: std::cell::RefCell<Vec<DiffLine>> = std::cell::RefCell::default());

/// A long line cut into parts that fit.
fn pieces(text: &str, columns: usize) -> Vec<std::ops::Range<usize>> {
    let (mut out, mut from) = (Vec::new(), 0);
    loop {
        let to = from + crate::edit::at_column(&text[from..], columns, 4);
        let to = if to <= from { text.len() } else { to };
        out.push(from..to);
        if to >= text.len() { return out }
        from = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -3,3 +3,3 @@ fn main\n a\n-b\n+c\n+d\n e\n\\ No newline at end of file\n";

    #[test]
    fn a_diff_is_read_with_its_numbers() {
        let lines = parse(DIFF).unwrap();
        let code = |side, text: &str, old, new| Line::Code { side, text: text.into(), old, new };
        assert_eq!(lines, [Line::Hunk("fn main".into(), 3), code(Side::Same, "a", Some(3), Some(3)), code(Side::Removed, "b", Some(4), None), code(Side::Added, "c", None, Some(4)), code(Side::Added, "d", None, Some(5)), code(Side::Same, "e", Some(5), Some(6))]);
        assert_eq!(pairs(&lines), [(Some(0), Some(0)), (Some(1), Some(1)), (Some(2), Some(3)), (None, Some(4)), (Some(5), Some(5))]);
        assert!(parse("Binary files a/x and b/x differ").is_none());
    }

    #[test]
    fn long_lines_are_cut_to_fit() {
        assert_eq!((pieces("abcdefg", 3), pieces("", 3)), (vec![0..3, 3..6, 6..7], vec![0..0]));
    }
}
