// Open files and changes. A file is one document however many panes show it;
// each pane has its own view of it. Only the rows on screen are ever drawn.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kontinue_ui::{Caret, CodeBox, CodeRow, FileKind, FileView, Offer};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel, Weak};
use tokio::sync::mpsc::UnboundedSender;

use super::diff::Changes;
use super::menus::{List, Mark, chosen, item, off, plain, rule};
use super::{App, Files, MainWindow, MenuLineItem, copy, model, styled};
use crate::edit::find::Find;
use crate::edit::{Act, Buffer, Layout, Pos, Sel, at_column, column, fold_end, pos};
use crate::highlight::{self, Language, Painter, Role};
use crate::work::view::{Open, PaneView};
use crate::work::{self, notes::Editing, panes::file_tab};

const MAC: bool = cfg!(target_os = "macos");
const PREFS: &str = "kontinue.editor.prefs";
const LARGEST: f64 = 40.0 * 1024.0 * 1024.0;
/// A bigger file is shown without colours.
const COLOURED: usize = 8 * 1024 * 1024;
/// Rows drawn above and below what you see, so scrolling never shows a gap.
const SPARE: usize = 24;
/// Longer lines are cut on screen; the file keeps them.
const WIDEST: usize = 2_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs { font_size: f32, word_wrap: bool, minimap: bool, whitespace: bool, problems: bool, format_on_save: bool, auto_close_tags: bool, preview: bool }

impl Default for Prefs {
    fn default() -> Self { Self { font_size: 12.5, word_wrap: false, minimap: true, whitespace: false, problems: false, format_on_save: false, auto_close_tags: true, preview: false } }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Stamp { mtime_ms: f64, size: f64 }
#[derive(Serialize, Deserialize)]
struct Draft { text: String, base: Option<Stamp> }

type Key = (String, String);

#[derive(Default)]
enum Body { #[default] Loading, Problem(String), Text(Box<Text>), Picture(Image, String), Media(String) }

struct Text { buffer: Buffer, painter: Painter, language: &'static Language, plain: bool }

#[derive(Default)]
struct Doc {
    body: Body,
    stamp: Option<Stamp>,
    saving: bool,
    saved: bool,
    moved: bool,
    conflict: bool,
    gone: bool,
    problem: String,
    /// Counts edits, so only the last one of a burst writes the draft.
    burst: u64,
}

impl Doc {
    fn text(&mut self) -> Option<&mut Text> { if let Body::Text(text) = &mut self.body { Some(text) } else { None } }
    fn dirty(&self) -> bool { matches!(&self.body, Body::Text(text) if text.buffer.dirty() || self.gone) || self.conflict }
}

#[derive(Default)]
struct View {
    open: Open,
    changes: Option<Changes>,
    x: f32, y: f32, columns: f32, rows: f32, map_rows: usize,
    layout: Option<Rc<Layout>>,
    folded: BTreeSet<usize>,
    /// What each row drew last, so only rows that differ are made again.
    drawn: Vec<(String, String, bool, i32, i32)>,
    lines: Rc<VecModel<CodeRow>>,
    above: Vec<usize>,
    find: Option<Finding>,
    kept: Find,
    offers: Vec<Suggestion>,
    offer: usize,
    click: Option<(Instant, Pos, u8)>,
    drag: Option<(Range<Pos>, u8)>,
    go: i32,
    focus: i32,
    to: (f32, f32),
}

#[derive(Default)]
struct Finding { find: Find, all: Vec<Range<Pos>>, state: Option<u64>, now: usize, replace: bool, opened: i32 }

#[derive(Clone)]
struct Suggestion { label: String, detail: String, text: String, kind: i32 }

#[derive(Default)]
struct Shelf {
    docs: HashMap<Key, Doc>,
    views: HashMap<String, View>,
    order: Vec<String>,
    list: Rc<VecModel<FileView>>,
    prefs: Prefs,
    /// Of the review of the thread in front.
    findings: Vec<crate::side::review::Finding>,
    /// Whole lines were copied here, and what they were.
    lines: Option<String>,
}

thread_local! {
    static SHELF: RefCell<Shelf> = RefCell::default();
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

pub(super) fn tell(what: work::Do) { WORK.with_borrow(|send| if let Some(send) = send { drop(send.send(work::Event::Do(what))) }) }

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico"];
const MEDIA: &[(&str, &str)] = &[("avif", "picture"), ("heic", "picture"), ("pdf", "PDF"), ("mp4", "video"), ("m4v", "video"), ("mov", "video"), ("webm", "video"), ("mp3", "sound"), ("m4a", "sound"), ("wav", "sound"), ("ogg", "sound"), ("flac", "sound")];

fn ending(path: &str) -> String { path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map(|(_, end)| end.to_lowercase()).unwrap_or_default() }
fn looks(path: &str) -> bool { ["md", "markdown", "svg"].contains(&ending(path).as_str()) }
fn draft_key(key: &Key) -> String { format!("kontinue.editor.draft:{}/{}", key.0, key.1) }

pub(super) fn size(bytes: usize) -> String {
    if bytes < 1024 { format!("{bytes} B") } else if bytes < 1 << 20 { format!("{:.0} KB", bytes as f64 / 1024.0) } else { format!("{:.1} MB", bytes as f64 / f64::from(1 << 20)) }
}

// ── Reading and writing, never on the window's thread ───────────────────────

enum Read { Text(String, Option<Stamp>), Picture(SharedPixelBuffer<Rgba8Pixel>, String, Option<Stamp>), Media(String, Option<Stamp>), Gone, Problem(String) }

fn stamp(key: &Key) -> Result<Option<Stamp>, String> {
    engine::editor::editor_file_stat(key.0.clone(), key.1.clone()).map(|stamp| serde_json::to_value(stamp).ok().and_then(|stamp| serde_json::from_value(stamp).ok()))
}

fn read(key: &Key) -> Read {
    let now = match stamp(key) { Ok(Some(stamp)) => stamp, Ok(None) => return Read::Gone, Err(error) => return Read::Problem(error) };
    let end = ending(&key.1);
    if let Some((_, what)) = MEDIA.iter().find(|(media, _)| *media == end) {
        return Read::Media(format!("A {what} opens in the app you use for it."), Some(now));
    }
    if PICTURES.contains(&end.as_str()) {
        let picture = engine::editor::kode_read_media(key.0.clone(), key.1.clone()).and_then(|bytes| {
            let picture = image::load_from_memory(&bytes.0).map_err(|_| "This picture can't be shown.".to_string())?.to_rgba8();
            let about = format!("{} × {}, {}", picture.width(), picture.height(), size(bytes.0.len()));
            Ok((SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()), about))
        });
        return match picture { Ok((picture, about)) => Read::Picture(picture, about, Some(now)), Err(error) => Read::Problem(error) };
    }
    if now.size > LARGEST { return Read::Problem(format!("This file is {:.0} MB, too large to edit here.", now.size / 1024.0 / 1024.0)) }
    match engine::api::read_file(key.0.clone(), key.1.clone()) {
        Ok(text) => Read::Text(text, Some(now)),
        Err(error) if ["utf-8", "utf8", "invalid data"].iter().any(|sign| error.to_lowercase().contains(sign)) => Read::Problem("This file isn't text, so it can't be edited here.".into()),
        Err(error) => Read::Problem(error),
    }
}

fn load(weak: Weak<MainWindow>, key: Key) {
    std::thread::spawn(move || {
        let found = read(&key);
        let draft = engine::device::store().get(&draft_key(&key)).and_then(|draft| serde_json::from_str::<Draft>(&draft).ok());
        let _ = weak.upgrade_in_event_loop(move |window| { change(&window, |shelf| { shelf.loaded(&key, found, draft); vec![key] }); arrive(&window) });
    });
}

/// Runs a change, draws every view of the files it names, and tells the tabs.
fn change(window: &MainWindow, act: impl FnOnce(&mut Shelf) -> Vec<Key>) {
    let changed = SHELF.with_borrow_mut(|shelf| {
        let before = shelf.dirty();
        let keys = act(shelf);
        let panes: Vec<String> = shelf.views.iter().filter(|(_, view)| matches!(&view.open, Open::File { root, path } if keys.iter().any(|key| key.0 == *root && key.1 == *path))).map(|(pane, _)| pane.clone()).collect();
        for pane in panes { shelf.draw(window, &pane); }
        shelf.dirty() != before
    });
    if changed { super::work::redraw(window); }
}

/// Is there anything in this tab that isn't saved?
pub fn unsaved(tab: &str) -> bool { SHELF.with_borrow(|shelf| shelf.docs.iter().any(|(key, doc)| doc.dirty() && file_tab(&key.0, &key.1) == tab)) }

/// Is there anything unsaved at this path, or under it?
pub fn unsaved_in(root: &str, path: &str) -> bool {
    SHELF.with_borrow(|shelf| shelf.docs.iter().any(|((at, file), doc)| doc.dirty() && at == root && (file == path || file.strip_prefix(path).is_some_and(|rest| rest.starts_with('/')))))
}

/// Tabs that are about to close. False when you'd rather keep them.
pub fn may_close(window: &MainWindow, tabs: &[String], then: impl FnOnce() + 'static) {
    let files: Vec<Key> = SHELF.with_borrow(|shelf| shelf.docs.iter().filter(|(key, doc)| doc.dirty() && tabs.contains(&file_tab(&key.0, &key.1))).map(|(key, _)| key.clone()).collect());
    if files.is_empty() { return then() }
    let names: Vec<&str> = files.iter().map(|key| key.1.rsplit('/').next().unwrap_or(&key.1)).collect();
    let (title, about, all) = match names[..] {
        [one] => (format!("Save your changes to {one}?"), "They are lost if you don't.".to_string(), "Save"),
        _ => (format!("Save your changes to {} files?", names.len()), format!("{}. They are lost if you don't.", names.join(", ")), "Save all"),
    };
    let weak = window.as_weak();
    super::confirm(window, super::Question { title, about, action: "Don't save".into(), first: all.into(), danger: false }, move |answer| {
        let Some(window) = weak.upgrade() else { return };
        if answer == super::Answer::First {
            save(&window, files, move |window, fine| if fine { then(); change(window, |_| Vec::new()) });
        } else {
            for key in &files { engine::device::store().apply([(draft_key(key), None)]); }
            SHELF.with_borrow_mut(|shelf| files.iter().for_each(|key| { shelf.docs.remove(key); }));
            then();
        }
    });
}

fn save(window: &MainWindow, keys: Vec<Key>, then: impl FnOnce(&MainWindow, bool) + 'static) {
    let mut work = Vec::new();
    change(window, |shelf| {
        for key in &keys {
            let Some(doc) = shelf.docs.get_mut(key).filter(|doc| !doc.saving && doc.dirty()) else { continue };
            let Some(text) = doc.text() else { continue };
            let (state, content) = (text.buffer.state(), text.buffer.text());
            (doc.saving, doc.problem) = (true, String::new());
            work.push((key.clone(), state, content));
        }
        keys.clone()
    });
    if work.is_empty() { return then(window, true) }
    let weak = window.as_weak();
    // `then` stays on this thread; only its number travels.
    let id = LATER.with_borrow_mut(|later| { later.push(Box::new(then)); later.len() - 1 });
    std::thread::spawn(move || {
        let done: Vec<_> = work.into_iter().map(|(key, state, content)| {
            let result = engine::api::write_file(key.0.clone(), key.1.clone(), content).map(|()| stamp(&key).ok().flatten());
            (key, state, result)
        }).collect();
        let _ = weak.upgrade_in_event_loop(move |window| {
            let fine = done.iter().all(|one| one.2.is_ok());
            change(&window, |shelf| {
                for (key, state, result) in &done { shelf.written(&window, key, *state, result.clone()); }
                keys
            });
            let then = LATER.with_borrow_mut(|later| std::mem::replace(&mut later[id], Box::new(|_, _| {})));
            then(&window, fine);
        });
    });
}

type Then = Box<dyn FnOnce(&MainWindow, bool)>;
thread_local!(static LATER: RefCell<Vec<Then>> = RefCell::default());

fn format(window: &MainWindow, key: Key, then: impl FnOnce(&MainWindow, bool) + 'static) {
    let Some((state, content)) = SHELF.with_borrow_mut(|shelf| shelf.docs.get_mut(&key)?.text().map(|text| (text.buffer.state(), text.buffer.text()))) else { return then(window, false) };
    let weak = window.as_weak();
    let id = LATER.with_borrow_mut(|later| { later.push(Box::new(then)); later.len() - 1 });
    tauri::async_runtime::spawn(async move {
        let done = engine::editor_format::editor_format(key.0.clone(), key.1.clone(), content.clone()).await;
        let done = done.map(|done| serde_json::to_value(done).ok().and_then(|done| done["text"].as_str().map(str::to_string)));
        let _ = weak.upgrade_in_event_loop(move |window| {
            let mut fine = false;
            match done {
                // An empty answer for real text means the tool leaves this file alone.
                Ok(Some(text)) if text.is_empty() && !content.trim().is_empty() => {}
                Ok(Some(text)) => change(&window, |shelf| {
                    if let Some(body) = shelf.docs.get_mut(&key).and_then(Doc::text).filter(|body| body.buffer.state() == state) { body.buffer.become_text(&text); fine = true; }
                    shelf.edited(&window, &key);
                    vec![key]
                }),
                Ok(None) => window.global::<App>().set_notice("This project has no formatter for this file. Add Prettier or Biome to it, or install the language's own.".into()),
                Err(error) => window.global::<App>().set_notice(error.into()),
            }
            let then = LATER.with_borrow_mut(|later| std::mem::replace(&mut later[id], Box::new(|_, _| {})));
            then(&window, fine);
        });
    });
}

/// Something changed on disk: an agent, a terminal, another app.
pub fn disk(window: &MainWindow, change_of: &serde_json::Value) {
    let root = change_of["root"].as_str().unwrap_or_default().to_string();
    let all = change_of["overflow"] == true;
    let paths: Vec<&str> = change_of["paths"].as_array().into_iter().flatten().filter_map(|path| path.as_str()).collect();
    let keys: Vec<Key> = SHELF.with_borrow(|shelf| shelf.docs.iter().filter(|(key, doc)| key.0 == root && !doc.saving && (all || paths.contains(&key.1.as_str()))).map(|(key, _)| key.clone()).collect());
    for key in keys {
        let weak = window.as_weak();
        let before = SHELF.with_borrow(|shelf| shelf.docs.get(&key).and_then(|doc| doc.stamp));
        std::thread::spawn(move || {
            if stamp(&key).is_ok_and(|now| now.is_some() && now == before) { return }
            let found = read(&key);
            let _ = weak.upgrade_in_event_loop(move |window| change(&window, |shelf| { shelf.on_disk(&window, &key, found); vec![key] }));
        });
    }
    let stale: Vec<String> = SHELF.with_borrow(|shelf| shelf.views.iter().filter(|(_, view)| matches!(&view.open, Open::Diff { root: place, .. } if *place == root)).map(|(pane, _)| pane.clone()).collect());
    for pane in stale { with_changes(window, &pane, |changes, window| changes.written(window, &pane, &paths, all)); }
}

fn flash(window: &MainWindow, key: Key, long: u64, off: fn(&mut Doc)) {
    let weak = window.as_weak();
    slint::Timer::single_shot(Duration::from_millis(long), move || if let Some(window) = weak.upgrade() {
        change(&window, |shelf| { if let Some(doc) = shelf.docs.get_mut(&key) { off(doc); } vec![key] });
    });
}

impl Shelf {
    fn dirty(&self) -> Vec<Key> {
        let mut all: Vec<Key> = self.docs.iter().filter(|(_, doc)| doc.dirty()).map(|(key, _)| key.clone()).collect();
        all.sort();
        all
    }

    fn key(&self, pane: &str) -> Option<Key> { match &self.views.get(pane)?.open { Open::File { root, path } => Some((root.clone(), path.clone())), _ => None } }

    fn loaded(&mut self, key: &Key, found: Read, draft: Option<Draft>) {
        let Some(doc) = self.docs.get_mut(key) else { return };
        match found {
            Read::Text(text, stamp) => {
                let language = highlight::language(&key.1, text.lines().next().unwrap_or_default());
                let mut buffer = Buffer::new(&text);
                buffer.comment = (language.line, language.block);
                doc.stamp = stamp;
                // Edits from before the app closed. Undo goes back to the file on disk.
                if let Some(draft) = draft.filter(|draft| draft.text != text) {
                    buffer.become_text(&draft.text);
                    doc.conflict = draft.base.is_some() && draft.base != stamp;
                }
                doc.body = Body::Text(Box::new(Text { painter: Painter::for_editor(language), plain: text.len() > COLOURED, buffer, language }));
            }
            Read::Picture(picture, about, stamp) => (doc.body, doc.stamp) = (Body::Picture(Image::from_rgba8(picture), about), stamp),
            Read::Media(said, stamp) => (doc.body, doc.stamp) = (Body::Media(said), stamp),
            Read::Gone => doc.body = Body::Problem("This file no longer exists.".into()),
            Read::Problem(said) => doc.body = Body::Problem(said),
        }
        for view in self.views.values_mut().filter(|view| matches!(&view.open, Open::File { root, path } if *root == key.0 && *path == key.1)) { view.layout = None; view.follow_soon(); }
    }

    fn on_disk(&mut self, window: &MainWindow, key: &Key, found: Read) {
        let Some(doc) = self.docs.get_mut(key) else { return };
        let Body::Text(text) = &mut doc.body else { return self.loaded(key, found, None) };
        let Read::Text(next, stamp) = found else {
            if matches!(found, Read::Gone) { (doc.stamp, doc.gone) = (None, true); }
            return;
        };
        (doc.stamp, doc.gone) = (stamp, false);
        if next == text.buffer.text() {
            // Same as what is here: nothing left to save.
            let state = text.buffer.state();
            text.buffer.saved(state);
            doc.conflict = false;
        } else if text.buffer.dirty() {
            doc.conflict = true;
        } else {
            text.buffer.become_text(&next);
            let state = text.buffer.state();
            text.buffer.saved(state);
            (doc.conflict, doc.moved) = (false, true);
            flash(window, key.clone(), 2200, |doc| doc.moved = false);
        }
        self.edited(window, key);
    }

    fn written(&mut self, window: &MainWindow, key: &Key, state: u64, result: Result<Option<Stamp>, String>) {
        let Some(doc) = self.docs.get_mut(key) else { return };
        doc.saving = false;
        match result {
            Ok(stamp) => {
                if let Some(text) = doc.text() { text.buffer.saved(state); }
                (doc.stamp, doc.conflict, doc.gone, doc.saved) = (stamp, false, false, true);
                flash(window, key.clone(), 1400, |doc| doc.saved = false);
                self.edited(window, key);
            }
            Err(error) => doc.problem = error,
        }
    }

    /// After every edit: forget what is stale, keep the edit safe, go on colouring.
    fn edited(&mut self, window: &MainWindow, key: &Key) {
        let Some(doc) = self.docs.get_mut(key) else { return };
        let dirty = doc.dirty();
        doc.burst += 1;
        let burst = doc.burst;
        let Some(text) = doc.text() else { return };
        if let Some(line) = text.buffer.take_changed() { text.painter.cut(line); }
        for view in self.views.values_mut().filter(|view| matches!(&view.open, Open::File { root, path } if *root == key.0 && *path == key.1)) { view.layout = None; }
        if dirty { tell(work::Do::KeepTab(file_tab(&key.0, &key.1))); }
        let (key, weak) = (key.clone(), window.as_weak());
        slint::Timer::single_shot(Duration::from_millis(300), move || {
            let kept = SHELF.with_borrow_mut(|shelf| {
                let doc = shelf.docs.get_mut(&key).filter(|doc| doc.burst == burst)?;
                let (dirty, base) = (doc.dirty(), doc.stamp);
                doc.text().map(|text| (dirty && text.buffer.dirty()).then(|| Draft { text: text.buffer.text(), base }))
            });
            let name = draft_key(&key);
            match kept {
                Some(Some(draft)) => if let Ok(draft) = serde_json::to_string(&draft) { engine::device::store().set(&name, draft); },
                Some(None) => engine::device::store().apply([(name.clone(), None)]),
                None => {}
            }
            let _ = &weak;
        });
    }

    fn row_of(&self, pane: &str) -> Option<usize> { self.order.iter().position(|one| one == pane) }

    fn draw(&mut self, window: &MainWindow, pane: &str) {
        let dark = window.global::<super::Theme>().get_dark();
        let Some(at) = self.row_of(pane) else { return };
        let Some(view) = self.views.get_mut(pane) else { return };
        let row = match &view.open {
            Open::Diff { .. } => view.changes.as_mut().map(|changes| changes.view(pane)).unwrap_or_default(),
            Open::File { root, path } => {
                let key = (root.clone(), path.clone());
                let Some(doc) = self.docs.get_mut(&key) else { return };
                view.file(window, pane, &key, doc, &self.prefs, dark)
            }
            Open::None => FileView::default(),
        };
        if self.list.row_data(at).as_ref() != Some(&row) { self.list.set_row_data(at, row); }
    }

    fn set_prefs(&mut self, window: &MainWindow, set: impl FnOnce(&mut Prefs)) {
        set(&mut self.prefs);
        if let Ok(prefs) = serde_json::to_string(&self.prefs) { engine::device::store().set(PREFS, prefs); }
        self.show_prefs(window);
        for view in self.views.values_mut() { view.layout = None; view.drawn.clear(); }
        for pane in self.order.clone() { self.draw(window, &pane); }
    }

    fn show_prefs(&self, window: &MainWindow) {
        let files = window.global::<Files>();
        files.set_size(self.prefs.font_size);
        files.set_wrap(self.prefs.word_wrap);
        files.set_map(self.prefs.minimap);
        files.set_problems(self.prefs.problems);
        files.set_preview(self.prefs.preview);
    }
}

impl View {
    /// The screen goes to the cursor the next time this is drawn.
    fn follow_soon(&mut self) { self.go = -self.go.abs() - 1; }

    /// Scrolls just enough to show the cursor, or puts it in the middle when it is far away.
    fn follow(&mut self, layout: &Layout, buffer: &Buffer, wrap: bool) {
        // Before it is on screen there is no knowing what shows; it is asked again then.
        if self.columns <= 0.0 || self.rows <= 0.0 { return }
        let head = buffer.head();
        let row = layout.index_of(head);
        let at = row as f32;
        let (top, rows) = (self.y, self.rows.max(1.0));
        // Under the blocks that stay at the top, there is nothing to see.
        let over = self.above.len() as f32;
        let mut y = top;
        if at < top + over { y = if top - at > rows { at - rows / 2.0 } else { at - over } }
        if at + 1.8 > top + rows { y = if at - top > rows * 2.0 { at - rows / 2.0 } else { at + 1.8 - rows } }
        let mut x = self.x;
        if !wrap {
            let place = column(&buffer.line(head.line)[..head.at], buffer.tab) as f32;
            if place < x + 2.0 { x = (place - 8.0).max(0.0); }
            if place > x + self.columns - 4.0 { x = place - self.columns + 12.0; }
        } else { x = 0.0; }
        self.go = self.go.abs();
        if (x, y.max(0.0)) != (self.x, self.y) { self.to = (x, y.max(0.0)); (self.x, self.y) = self.to; self.go += 1; }
    }

    fn file(&mut self, window: &MainWindow, pane: &str, key: &Key, doc: &mut Doc, prefs: &Prefs, dark: bool) -> FileView {
        let mut out = FileView {
            pane: pane.into(), path: key.1.as_str().into(), dirty: doc.dirty(), saving: doc.saving, saved: doc.saved, moved: doc.moved, conflict: doc.conflict, gone: doc.gone, unsaveable: doc.problem.as_str().into(),
            rows: self.lines.clone().into(), focus: self.focus, ..FileView::default()
        };
        let text = match &mut doc.body {
            Body::Loading => return FileView { kind: FileKind::Loading, ..out },
            Body::Problem(said) => return FileView { kind: FileKind::Problem, problem: said.as_str().into(), ..out },
            Body::Media(said) => return FileView { kind: FileKind::Media, problem: said.as_str().into(), ..out },
            Body::Picture(picture, about) => return FileView { kind: FileKind::Picture, picture: picture.clone(), about: about.as_str().into(), ..out },
            Body::Text(text) => text,
        };
        let Text { buffer, painter, language, plain } = &mut **text;
        out.kind = FileKind::Code;
        out.label = language.label.into();
        out.previews = looks(&key.1);
        if out.previews && prefs.preview {
            let source = buffer.text();
            if ending(&key.1) == "svg" {
                if let Ok(picture) = Image::load_from_svg_data(source.as_bytes()) { out.about = size(source.len()).into(); out.picture = picture; }
            } else {
                let beside = std::path::Path::new(&key.1).parent().map(std::path::Path::to_path_buf).unwrap_or_default();
                out.blocks = model(crate::markdown::blocks(&source).into_iter().map(|mut block| {
                    // A document points at pictures from where it is itself.
                    if block.kind == crate::markdown::Kind::Picture { block.text = beside.join(&block.text).to_string_lossy().into_owned(); }
                    super::block(&block, dark, &key.0)
                }));
            }
        }
        let wrap = prefs.word_wrap.then_some(self.columns.max(10.0) as usize - 1);
        if self.layout.is_none() { self.layout = Some(Rc::new(Layout::new(buffer, wrap, &self.folded))); }
        let layout = self.layout.clone().unwrap_or_default();
        if self.go < 0 { self.follow(&layout, buffer, wrap.is_some()); }

        let first = (self.y.max(0.0) as usize).saturating_sub(SPARE).min(layout.len().saturating_sub(1));
        let last = ((self.y.max(0.0) + self.rows.max(1.0)) as usize + SPARE).min(layout.len());
        // Colours for what is on screen; more of a long file when there is time.
        if !*plain {
            let upto = layout.row(last.saturating_sub(1)).line + 1;
            if !painter.work(|at| buffer.line(at), upto, Duration::from_millis(if painter.done() == 0 { 40 } else { 8 })) {
                let (weak, key) = (window.as_weak(), key.clone());
                slint::Timer::single_shot(Duration::from_millis(1), move || if let Some(window) = weak.upgrade() { change(&window, |_| vec![key]) });
            }
        }
        let sels = buffer.sels().to_vec();
        let current: BTreeSet<usize> = sels.iter().map(|sel| sel.head.line).collect();
        let deep = |line: usize| { let text = buffer.line(line); column(&text[..text.len() - text.trim_start().len()], buffer.tab) };
        let mut depth = 0;
        let mut drawn = Vec::with_capacity(last - first);
        for at in first..last {
            let row = layout.row(at);
            let source = buffer.line(row.line);
            // An empty line shows the guides of the block it is in.
            if !source.trim().is_empty() { depth = deep(row.line).div_ceil(buffer.tab.max(1)); }
            let fold = if row.from > 0 { 0 } else if self.folded.contains(&row.line) { 2 } else { i32::from(fold_end(buffer, row.line).is_some()) };
            let words = highlight::part(source, row.from..row.to.min(row.from + WIDEST), painter.line(row.line), dark, buffer.tab, prefs.whitespace);
            let words = if fold == 2 { format!("{words}<font color=\"#808080\">&nbsp;…</font>") } else { words };
            drawn.push((if row.from == 0 { (row.line + 1).to_string() } else { String::new() }, words, current.contains(&row.line) && sels.iter().all(|sel| sel.empty()), fold, depth as i32));
        }
        for (n, row) in drawn.iter().enumerate() {
            if self.drawn.get(n) == Some(row) && n < self.lines.row_count() { continue }
            let same = self.drawn.get(n).filter(|old| old.1 == row.1).and_then(|_| self.lines.row_data(n)).map(|old| old.text);
            let made = CodeRow { number: row.0.as_str().into(), text: same.unwrap_or_else(|| styled(&row.1)), on: row.2, fold: row.3, guides: row.4 };
            if n < self.lines.row_count() { self.lines.set_row_data(n, made) } else { self.lines.push(made) }
        }
        while self.lines.row_count() > drawn.len() { self.lines.remove(self.lines.row_count() - 1); }
        self.drawn = drawn;

        // ── Behind the letters ──
        let mut boxes = Vec::new();
        let mut mark = |range: &Range<Pos>, kind: i32| {
            for at in layout.index_of(range.start).max(first)..=layout.index_of(range.end).min(last.saturating_sub(1)) {
                let row = layout.row(at);
                if row.line < range.start.line || row.line > range.end.line { continue }
                let source = buffer.line(row.line);
                let from = if row.line == range.start.line { range.start.at.clamp(row.from, row.to) } else { row.from };
                let to = if row.line == range.end.line { range.end.at.clamp(row.from, row.to) } else { row.to };
                let x = column(&source[row.from..from], buffer.tab);
                // A selected line break shows as half a letter.
                let more = if kind == 0 && row.line < range.end.line && row.to == source.len() { 0.5 } else { 0.0 };
                let w = (column(&source[row.from..to], buffer.tab) - x) as f32 + more;
                if w > 0.0 { boxes.push(CodeBox { x: x as f32, y: at as i32, w, kind }); }
            }
        };
        let head = buffer.head();
        let seen = layout.row(first).line..layout.row(last.saturating_sub(1)).line + 1;
        if let Some(finding) = &mut self.find {
            if finding.state != Some(buffer.state()) { finding.all = finding.find.all(buffer); finding.state = Some(buffer.state()); }
            let now = buffer.sel().range();
            finding.now = finding.all.iter().position(|range| *range == now).map_or(0, |at| at + 1);
            let start = finding.all.partition_point(|range| range.end.line < seen.start);
            for range in finding.all[start..].iter().take_while(|range| range.start.line < seen.end) { mark(range, if *range == now { 3 } else { 2 }); }
            (out.find, out.replace, out.find_at) = (true, finding.replace, finding.opened);
            (out.exact, out.whole, out.pattern) = (finding.find.exact, finding.find.whole, finding.find.pattern);
            out.words = finding.find.words.as_str().into();
            out.bad = !finding.find.words.is_empty() && finding.all.is_empty();
            out.found = if finding.find.words.is_empty() { String::new() } else if finding.find.regex().is_err() { "Not a pattern".into() } else if finding.all.is_empty() { "No results".into() } else if finding.now > 0 { format!("{} of {}", finding.now, finding.all.len()) } else { format!("{} found", finding.all.len()) }.into();
        } else if let [sel] = sels[..] {
            // The same word, wherever it is on screen.
            let word = if sel.empty() { buffer.word(head) } else { sel.range() };
            let words = buffer.slice(word.clone());
            if word.start.line == word.end.line && !words.is_empty() && words.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
                let find = Find { words, exact: true, whole: sel.empty(), pattern: false };
                for range in find.within(buffer, seen.clone()) { if range != sel.range() { mark(&range, 1); } }
            }
        }
        for sel in &sels { if !sel.empty() { mark(&sel.range(), 0); } }
        if sels.len() == 1 && buffer.sel().empty() {
            if let Some(other) = buffer.partner(head) {
                let own = buffer.partner(other).unwrap_or(head);
                for at in [own, other] { mark(&(at..pos(at.line, at.at + 1)), 4); }
            }
        }
        let caret = |at: Pos| {
            let row = layout.index_of(at);
            let part = layout.row(row);
            Caret { x: column(&buffer.line(at.line)[part.from.min(at.at)..at.at.min(part.to.max(part.from))], buffer.tab) as f32, y: row as i32 }
        };
        out.carets = model(sels.iter().filter(|sel| (first..last).contains(&layout.index_of(sel.head)) || sel.head == head).map(|sel| caret(sel.head)));
        out.boxes = model(boxes);

        // ── The blocks around the first line you see ──
        let mut above = Vec::new();
        if wrap.is_none() && self.y >= 1.0 {
            let top = layout.row(self.y as usize + self.above.len().min(1)).line;
            let mut limit = usize::MAX;
            for line in (top.saturating_sub(4_000)..top).rev() {
                if buffer.line(line).trim().is_empty() { continue }
                let depth = deep(line);
                if limit == usize::MAX { limit = if deep(top) > 0 || buffer.line(top).trim().is_empty() { deep(top).max(depth.min(deep(top) + 1)) } else { 0 }; }
                if depth < limit { above.push(line); limit = depth; }
                if limit == 0 { break }
            }
            above.reverse();
            above.truncate(4);
        }
        out.above = model(above.iter().map(|line| CodeRow { number: (line + 1).to_string().into(), text: styled(&highlight::part(buffer.line(*line), 0..buffer.line(*line).len().min(WIDEST), painter.line(*line), dark, buffer.tab, false)), on: false, fold: 0, guides: *line as i32 + 1 }));
        self.above = above;

        if prefs.minimap && self.map_rows > 0 {
            let most = self.map_rows.max(1);
            // A long file slides along while you go through it.
            let share = self.y.max(0.0) / (layout.len() as f32 - self.rows).max(1.0);
            let from = if layout.len() > most { ((layout.len() - most) as f32 * share.min(1.0)) as usize } else { 0 };
            out.map = chart(buffer, painter, &layout, from..(from + most).min(layout.len()), dark);
            out.map_from = from as i32;
        }
        out.first = first as i32;
        out.total = layout.len() as i32;
        out.widest = layout.widest.min(WIDEST) as i32;
        out.digits = buffer.len().to_string().len() as i32;
        out.tab = buffer.tab as i32;
        out.offers = model(self.offers.iter().map(|one| Offer { label: one.label.as_str().into(), detail: one.detail.as_str().into(), kind: one.kind }));
        out.offer = self.offer as i32;
        (out.go, out.go_x, out.go_y) = (self.go, self.to.0, self.to.1);
        out
    }
}

/// The whole file, tiny: one dot across and two down for every letter, a dot between the lines.
fn chart(buffer: &Buffer, painter: &Painter, layout: &Layout, rows: Range<usize>, dark: bool) -> Image {
    const WIDE: usize = 100;
    let colours: Vec<[u8; 3]> = highlight::ROLES.iter().map(|role| {
        let hex = u32::from_str_radix(&role.colour(dark)[1..], 16).unwrap_or_default();
        [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
    }).collect();
    let (wide, tall) = (WIDE * 2, rows.len() * 6);
    let mut out = SharedPixelBuffer::<Rgba8Pixel>::new(wide as u32, tall.max(1) as u32);
    let dots = out.make_mut_slice();
    for (n, at) in rows.enumerate() {
        let row = layout.row(at);
        let source = buffer.line(row.line);
        let spans = painter.line(row.line);
        let (mut x, mut part) = (0, 0);
        for (at, letter) in source[row.from..row.to].char_indices() {
            if x >= WIDE { break }
            if letter == '\t' { x += buffer.tab; continue }
            if !letter.is_whitespace() {
                let at = row.from + at;
                while spans.is_some_and(|spans| spans.get(part).is_some_and(|span| span.end <= at)) { part += 1; }
                let role = spans.and_then(|spans| spans.get(part)).map_or(Role::Text, |span| span.role);
                let [r, g, b] = colours[role as usize];
                // Capitals and signs that fill their box look heavier than dots.
                let a = if letter.is_ascii_punctuation() { 95 } else { 128 };
                for dy in 0..4 { for dx in 0..2 { dots[(n * 6 + dy) * wide + x * 2 + dx] = Rgba8Pixel { r, g, b, a }; } }
            }
            x += 1;
        }
    }
    Image::from_rgba8(out)
}

// ── What you do ─────────────────────────────────────────────────────────────

/// Works on the text in this pane, then shows it.
fn act(window: &MainWindow, pane: &str, follow: bool, act: impl FnOnce(&mut Buffer, &mut View)) {
    change(window, |shelf| {
        let Some(key) = shelf.key(pane) else { return Vec::new() };
        let Some(text) = shelf.docs.get_mut(&key).and_then(Doc::text) else { return Vec::new() };
        let Some(view) = shelf.views.get_mut(pane) else { return Vec::new() };
        let state = text.buffer.state();
        act(&mut text.buffer, view);
        if follow {
            // A cursor inside a folded block opens it.
            let head = text.buffer.head().line;
            let hides = |line: &usize| *line < head && fold_end(&text.buffer, *line).is_some_and(|end| head <= end);
            if view.folded.iter().any(hides) { view.folded.retain(|line| !hides(line)); view.layout = None; }
            view.follow_soon();
        }
        if text.buffer.state() != state { shelf.edited(window, &key); }
        vec![key]
    });
    tell_editing(pane);
}

thread_local!(static EDITING: RefCell<Editing> = RefCell::default());

/// What the agent hears about the file you are in: where you are, what is selected.
fn tell_editing(pane: &str) {
    let now = SHELF.with_borrow_mut(|shelf| {
        let key = shelf.key(pane)?;
        let doc = shelf.docs.get_mut(&key)?;
        let dirty = doc.dirty();
        let text = doc.text()?;
        let range = text.buffer.sel().range();
        let selected = (range.start != range.end).then(|| (range.start.line + 1, range.end.line + 1, text.buffer.slice(range.clone())));
        Some(Editing { root: key.0, path: key.1, language: text.language.id.into(), line: text.buffer.head().line + 1, selected, dirty, at: 0.0 })
    });
    let Some(mut now) = now else { return };
    EDITING.with_borrow_mut(|told| {
        now.at = told.at;
        let time = crate::when::now();
        if *told == now && time - told.at < 60_000.0 { return }
        now.at = time;
        *told = now.clone();
        tell(work::Do::Editing(now));
    });
}

/// What a review found, for the lines it is about.
pub fn findings(window: &MainWindow, found: &[crate::side::review::Finding]) {
    SHELF.with_borrow_mut(|shelf| {
        shelf.findings = found.to_vec();
        let panes: Vec<String> = shelf.views.iter().filter(|(_, view)| view.changes.is_some()).map(|(pane, _)| pane.clone()).collect();
        for pane in panes {
            if let Some(changes) = shelf.views.get_mut(&pane).and_then(|view| view.changes.as_mut()) { changes.findings(found); }
            shelf.draw(window, &pane);
        }
    });
}

fn words(buffer: &Buffer, language: &str) -> Vec<Suggestion> {
    let head = buffer.head();
    let line = &buffer.line(head.line)[..head.at];
    let start = line.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '$').len();
    let typed = &line[start..];
    if typed.is_empty() || typed.starts_with(|c: char| c.is_ascii_digit()) { return Vec::new() }
    let lower = typed.to_lowercase();
    let mut out: Vec<Suggestion> = super::snippets::of(language).filter(|(prefix, ..)| prefix.starts_with(&lower)).map(|(prefix, label, body)| Suggestion { label: prefix.into(), detail: label.into(), text: body.into(), kind: 1 }).collect();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for line in head.line.saturating_sub(5_000)..buffer.len().min(head.line + 5_000) {
        for word in buffer.line(line).split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')) {
            if word.len() > typed.len() && word.to_lowercase().starts_with(&lower) && !word.starts_with(|c: char| c.is_ascii_digit()) {
                let near = seen.entry(word).or_insert(usize::MAX);
                *near = (*near).min(line.abs_diff(head.line));
            }
        }
    }
    let mut found: Vec<(&str, usize)> = seen.into_iter().collect();
    found.sort_by_key(|(word, near)| (!word.starts_with(typed), *near, *word));
    out.extend(found.into_iter().take(40).map(|(word, _)| Suggestion { label: word.into(), detail: String::new(), text: word.into(), kind: 0 }));
    out
}

fn take(window: &MainWindow, pane: &str, at: usize) {
    let path = SHELF.with_borrow(|shelf| shelf.key(pane)).map(|key| key.1).unwrap_or_default();
    act(window, pane, true, |buffer, view| {
        let Some(offer) = view.offers.get(at).cloned() else { return };
        view.offers.clear();
        let head = buffer.head();
        let line = buffer.line(head.line).to_string();
        let start = line[..head.at].trim_end_matches(|c: char| c.is_alphanumeric() || c == '_' || c == '$').len();
        let mut text = offer.text;
        let mut stop = None;
        if offer.kind == 1 {
            let lead = &line[..line.len() - line.trim_start().len()];
            let unit = if buffer.spaces { " ".repeat(buffer.tab) } else { "\t".into() };
            (text, stop) = super::snippets::fill(&text, &path, lead, &unit);
        }
        let from = pos(head.line, start);
        buffer.replace_all(vec![(from..head, text.clone())]);
        let place = |at: usize| { let before = &text[..at]; match before.rsplit_once('\n') { Some((lines, last)) => pos(from.line + lines.matches('\n').count() + 1, last.len()), None => pos(from.line, from.at + at) } };
        buffer.select(vec![match stop { Some((a, b)) => Sel { from: place(a), head: place(b) }, None => Sel::at(place(text.len())) }]);
    });
}

fn find_step(window: &MainWindow, pane: &str, back: bool) {
    act(window, pane, true, |buffer, view| {
        let Some(finding) = &mut view.find else { return };
        if finding.state != Some(buffer.state()) { finding.all = finding.find.all(buffer); finding.state = Some(buffer.state()); }
        let here = buffer.sel().range();
        let next = if back { finding.all.iter().rev().find(|range| range.start < here.start).or(finding.all.last()) } else { finding.all.iter().find(|range| range.start >= here.end && **range != here).or(finding.all.first()) };
        if let Some(range) = next.cloned() { buffer.select(vec![Sel { from: range.start, head: range.end }]); }
    });
}

fn open_find(window: &MainWindow, pane: &str, replace: bool) {
    act(window, pane, false, |buffer, view| {
        let picked = Some(buffer.slice(buffer.sel().range())).filter(|words| !words.is_empty() && !words.contains('\n'));
        let mut find = view.find.take().map_or(view.kept.clone(), |finding| finding.find);
        if let Some(words) = picked { find.words = words; }
        view.go = view.go.abs();
        let opened = view.go + buffer.state() as i32 + find.words.len() as i32 + 1;
        view.find = Some(Finding { find, replace, opened, ..Finding::default() });
    });
}

/// A command of the editor, from a key, a menu or a button. False when it isn't one.
pub fn run(window: &MainWindow, pane: &str, what: &str) -> bool {
    let key = SHELF.with_borrow(|shelf| shelf.key(pane));
    let app = window.global::<App>();
    let act = |change: &mut dyn FnMut(&mut Buffer)| act(window, pane, true, |buffer, view| { view.offers.clear(); change(buffer) });
    let pref = |set: fn(&mut Prefs)| SHELF.with_borrow_mut(|shelf| shelf.set_prefs(window, set));
    match what {
        "save" => {
            // Not a file: the menu has the key, and here it puts a draft aside.
            let Some(key) = key else {
                let pick = window.global::<super::Pick>();
                pick.set_put_aside(pick.get_put_aside().wrapping_add(1));
                return true;
            };
            let first = SHELF.with_borrow(|shelf| shelf.prefs.format_on_save && shelf.docs.get(&key).is_some_and(Doc::dirty));
            if first { format(window, key.clone(), move |window, _| save(window, vec![key], |_, _| {})) } else { save(window, vec![key], |_, _| {}) }
        }
        "save-all" => { let all = SHELF.with_borrow(Shelf::dirty); save(window, all, |_, _| {}) }
        "load" => if let Some(key) = key {
            let weak = window.as_weak();
            std::thread::spawn(move || {
                let found = read(&key);
                let _ = weak.upgrade_in_event_loop(move |window| change(&window, |shelf| {
                    if let (Read::Text(next, stamp), Some(doc)) = (found, shelf.docs.get_mut(&key)) {
                        if let Some(text) = doc.text() { text.buffer.become_text(&next); let state = text.buffer.state(); text.buffer.saved(state); }
                        (doc.stamp, doc.conflict, doc.gone) = (stamp, false, false);
                        shelf.edited(&window, &key);
                    }
                    vec![key]
                }));
            });
        },
        "keep" => if let Some(key) = key { change(window, |shelf| { if let Some(doc) = shelf.docs.get_mut(&key) { doc.conflict = false; } vec![key] }) },
        "outside" => if let Some(key) = key {
            if let Err(error) = engine::api::open_path(tauri::AppHandle::default(), key.0, key.1) { app.set_notice(error.into()); }
        },
        "format" => if let Some(key) = key { format(window, key, |_, _| {}) },
        "wrap" => pref(|prefs| prefs.word_wrap = !prefs.word_wrap),
        "map" => pref(|prefs| prefs.minimap = !prefs.minimap),
        "whitespace" => pref(|prefs| prefs.whitespace = !prefs.whitespace),
        "problems" => pref(|prefs| prefs.problems = !prefs.problems),
        "format-on-save" => pref(|prefs| prefs.format_on_save = !prefs.format_on_save),
        "tags" => pref(|prefs| prefs.auto_close_tags = !prefs.auto_close_tags),
        "preview" => pref(|prefs| prefs.preview = !prefs.preview),
        "find" => open_find(window, pane, false),
        "replace" => open_find(window, pane, true),
        "replace-too" => self::act(window, pane, false, |_, view| if let Some(finding) = &mut view.find { finding.replace = !finding.replace }),
        "find-exact" | "find-whole" | "find-pattern" => self::act(window, pane, false, |_, view| if let Some(finding) = &mut view.find {
            let on = match what { "find-exact" => &mut finding.find.exact, "find-whole" => &mut finding.find.whole, _ => &mut finding.find.pattern };
            *on = !*on;
            finding.state = None;
        }),
        "find-next" => find_step(window, pane, false),
        "find-previous" => find_step(window, pane, true),
        "find-close" => self::act(window, pane, false, |_, view| if let Some(finding) = view.find.take() { view.kept = finding.find }),
        "undo" => act(&mut Buffer::undo),
        "redo" => act(&mut Buffer::redo),
        "copy" | "cut" => {
            let mut taken = None;
            act(&mut |buffer| {
                let (text, lines) = buffer.copied();
                if what == "cut" { if lines { buffer.delete_lines() } else { buffer.insert("") } }
                taken = Some((text, lines));
            });
            if let Some((text, lines)) = taken {
                if let Err(error) = copy(&text) { app.set_notice(format!("That couldn't be copied. {error}").into()); }
                SHELF.with_borrow_mut(|shelf| shelf.lines = lines.then_some(text));
            }
        }
        "paste" => if let Ok(text) = super::clipboard(|board| board.get_text()) {
            let lines = SHELF.with_borrow(|shelf| shelf.lines.as_deref() == Some(text.as_str()));
            act(&mut |buffer| buffer.paste(&text, lines));
        },
        "select-all" => self::act(window, pane, false, |buffer, _| buffer.select_all()),
        "comment" => act(&mut Buffer::toggle_comment),
        "block-comment" => act(&mut |buffer| { let line = std::mem::take(&mut buffer.comment.0); buffer.toggle_comment(); buffer.comment.0 = line; }),
        "delete-line" => act(&mut Buffer::delete_lines),
        "line-up" => act(&mut |buffer| buffer.move_lines(false)),
        "line-down" => act(&mut |buffer| buffer.move_lines(true)),
        "copy-up" => act(&mut |buffer| buffer.copy_lines(false)),
        "copy-down" => act(&mut |buffer| buffer.copy_lines(true)),
        "below" => act(&mut |buffer| buffer.open_line(true)),
        "above" => act(&mut |buffer| buffer.open_line(false)),
        "deeper" => act(&mut |buffer| buffer.shift(true)),
        "shallower" => act(&mut |buffer| buffer.shift(false)),
        "select-line" => act(&mut Buffer::select_lines),
        "next-same" => act(&mut |buffer| buffer.add_next(false)),
        "all-same" => act(&mut |buffer| buffer.add_next(true)),
        "bracket" => act(&mut |buffer| buffer.go(Act::Partner, false, None)),
        "trim" => act(&mut |buffer| {
            let ends = (0..buffer.len()).filter_map(|line| { let text = buffer.line(line); let end = text.trim_end().len(); (end < text.len()).then(|| (pos(line, end)..pos(line, text.len()), String::new())) }).collect();
            buffer.replace_all(ends);
        }),
        "fold" | "unfold" | "fold-all" | "unfold-all" => self::act(window, pane, false, |buffer, view| {
            let head = buffer.head().line;
            match what {
                "fold" => { let own = fold_end(buffer, head).map(|_| head).or_else(|| (0..head).rev().take(5_000).find(|line| fold_end(buffer, *line).is_some_and(|end| end >= head))); view.folded.extend(own); if let Some(line) = own { buffer.select(vec![Sel::at(pos(line, buffer.line(line).len()))]); } }
                "unfold" => { view.folded.remove(&head); }
                "fold-all" => view.folded = (0..buffer.len()).filter(|line| buffer.line(*line).starts_with(|c: char| !c.is_whitespace()) && fold_end(buffer, *line).is_some()).collect(),
                _ => view.folded.clear(),
            }
            view.layout = None;
        }),
        "add-to-chat" => if let Some(key) = key {
            let picked = SHELF.with_borrow_mut(|shelf| shelf.docs.get_mut(&key).and_then(Doc::text).map(|text| { let range = text.buffer.sel().range(); (text.buffer.slice(range.clone()), range) }));
            if let Some((quote, range)) = picked.filter(|(quote, _)| !quote.is_empty()) {
                let lines = if range.start.line == range.end.line { format!("line {}", range.start.line + 1) } else { format!("lines {}-{}", range.start.line + 1, range.end.line + 1) };
                tell(work::Do::Note(work::notes::Note::on_text(format!("File {} ({lines})", key.1), quote.chars().take(4000).collect(), String::new())));
            }
        },
        "goto" => { window.global::<super::Work>().invoke_list_menu("goto-line".into(), pane.into()); app.set_over(super::Over::Work); }
        "commands" => { window.global::<super::Work>().invoke_list_menu("editor-commands".into(), pane.into()); app.set_over(super::Over::Work); }
        "hide-space" => tell(work::Do::Set("diffHideWhitespace".into(), (!window.global::<Files>().get_hide_space()).into())),
        "split" => tell(work::Do::Set("diffLayout".into(), if window.global::<Files>().get_split() { "stacked" } else { "split" }.into())),
        "previous-file" | "next-file" | "open-file" => with_changes(window, pane, |changes, _| changes.step(what)),
        _ => return false,
    }
    true
}

/// The pane whose editor has the keyboard.
pub fn typing_in(window: &MainWindow) -> Option<String> {
    let pane = window.global::<Files>().get_typing().to_string();
    (window.global::<App>().get_page() == super::Page::Work && SHELF.with_borrow(|shelf| shelf.key(&pane)).is_some()).then_some(pane)
}

/// Keys with ⌘ that the menu bar got before the editor.
pub fn pass(window: &MainWindow, pane: &str, key: &str, shift: bool, alt: bool) { pressed(window, pane, key, true, shift, alt, false); }

/// A key pressed in the editor. False when it is only text.
fn pressed(window: &MainWindow, pane: &str, text: &str, main: bool, shift: bool, alt: bool, other: bool) -> bool {
    use slint::platform::Key;
    let is = |key: Key| text == SharedString::from(key).as_str();
    let letter = text.to_lowercase();
    let offered = SHELF.with_borrow(|shelf| shelf.views.get(pane).map_or(0, |view| view.offers.len()));
    let run = |what: &str| run(window, pane, what);
    if offered > 0 && !main && !alt && !other {
        let step = |by: isize| act(window, pane, false, |_, view| view.offer = (view.offer as isize + by).rem_euclid(view.offers.len().max(1) as isize) as usize);
        if is(Key::DownArrow) { step(1); return true }
        if is(Key::UpArrow) { step(-1); return true }
        if is(Key::Tab) || is(Key::Return) {
            let at = SHELF.with_borrow(|shelf| shelf.views.get(pane).map_or(0, |view| view.offer));
            take(window, pane, at);
            return true;
        }
        if is(Key::Escape) { act(window, pane, false, |_, view| view.offers.clear()); return true }
    }
    let rows = SHELF.with_borrow(|shelf| shelf.views.get(pane).map_or(20.0, |view| view.rows)) as isize - 2;
    let word = if MAC { alt } else { main };
    let go = |to: Act, keep: bool| {
        let layout = SHELF.with_borrow(|shelf| shelf.views.get(pane).and_then(|view| view.layout.clone()));
        act(window, pane, true, |buffer, view| { view.offers.clear(); buffer.go(to, keep, layout.as_deref()) });
        true
    };
    let edit = |change: &dyn Fn(&mut Buffer)| { act(window, pane, true, |buffer, view| { view.offers.clear(); change(buffer) }); true };
    if is(Key::LeftArrow) { return go(if main && MAC { Act::Home } else if word { Act::WordLeft } else { Act::Left }, shift) }
    if is(Key::RightArrow) { return go(if main && MAC { Act::End } else if word { Act::WordRight } else { Act::Right }, shift) }
    for (key, by, near, far) in [(Key::UpArrow, -1, "line-up", "copy-up"), (Key::DownArrow, 1, "line-down", "copy-down")] {
        if !is(key) { continue }
        let layout = SHELF.with_borrow(|shelf| shelf.views.get(pane).and_then(|view| view.layout.clone()));
        if alt && main { return edit(&|buffer| buffer.add_row(by, layout.as_deref())) }
        if alt { return run(if shift { far } else { near }) }
        return go(if main && MAC { if by < 0 { Act::Top } else { Act::Bottom } } else { Act::Rows(by) }, shift);
    }
    if is(Key::Home) { return go(if main { Act::Top } else { Act::Home }, shift) }
    if is(Key::End) { return go(if main { Act::Bottom } else { Act::End }, shift) }
    if is(Key::PageUp) { return go(Act::Rows(-rows.max(1)), shift) }
    if is(Key::PageDown) { return go(Act::Rows(rows.max(1)), shift) }
    if is(Key::Backspace) {
        let to = if main && MAC { Act::Home } else if word { Act::WordLeft } else { Act::Left };
        edit(&|buffer| buffer.remove(to));
        if to == Act::Left { suggest(window, pane, false); }
        return true;
    }
    if is(Key::Delete) { return edit(&|buffer| buffer.remove(if main && MAC { Act::End } else if word { Act::WordRight } else { Act::Right })) }
    if is(Key::Return) { return if main && shift { run("above") } else if main { run("below") } else { edit(&Buffer::newline) } }
    if is(Key::Tab) || is(Key::Backtab) { return if shift || is(Key::Backtab) { run("shallower") } else { edit(&Buffer::tab) } }
    if is(Key::Escape) {
        if SHELF.with_borrow(|shelf| shelf.views.get(pane).is_some_and(|view| view.find.is_some())) { return run("find-close") }
        return edit(&Buffer::one);
    }
    if is(Key::F3) { return run(if shift { "find-previous" } else { "find-next" }) }
    if other && !main && letter == "g" { return run("goto") }
    if !MAC && main && letter == "g" { return run("goto") }
    if alt && !main {
        // Option writes other signs on a Mac, so these go by what they write too.
        if shift && ["f", "ï"].contains(&letter.as_str()) { return run("format") }
        if shift && ["a", "å"].contains(&letter.as_str()) { return run("block-comment") }
        if !shift && ["z", "ω"].contains(&letter.as_str()) { return run("wrap") }
        return false;
    }
    if !main { return false }
    let what = match (letter.as_str(), shift, alt) {
        ("s", false, false) => "save",
        ("s" | "ß", false, true) => "save-all",
        ("z", false, false) => "undo",
        ("z", true, false) | ("y", false, false) => "redo",
        ("x", false, false) => "cut",
        ("c", false, false) => "copy",
        ("v", false, false) => "paste",
        ("v", true, false) => { if SHELF.with_borrow(|shelf| shelf.key(pane)).is_some_and(|key| looks(&key.1)) { "preview" } else { return false } }
        ("a", false, false) => "select-all",
        ("f", false, false) => "find",
        ("f" | "ƒ", false, true) => "replace",
        ("h", false, false) if !MAC => "replace",
        ("g", _, false) => if shift { "find-previous" } else { "find-next" },
        ("/", _, false) => "comment",
        ("d", false, false) => "next-same",
        ("l", true, false) => "all-same",
        ("l", false, false) => "select-line",
        ("k", true, false) => "delete-line",
        ("]", false, false) => "deeper",
        ("[", false, false) => "shallower",
        ("[" | "“", false, true) => "fold",
        ("]" | "‘", false, true) => "unfold",
        ("\\" | "|", true, false) => "bracket",
        ("p", true, false) => "commands",
        ("m", true, false) => "problems",
        _ => return false,
    };
    run(what)
}

fn suggest(window: &MainWindow, pane: &str, fresh: bool) {
    act(window, pane, false, |buffer, view| {
        // Deleting only narrows a list that is already open.
        if !fresh && view.offers.is_empty() { return }
        let path = if let Open::File { path, .. } = &view.open { path.clone() } else { String::new() };
        let line = buffer.line(buffer.head().line);
        view.offers = if buffer.sels().len() == 1 { words(buffer, highlight::language(&path, "").id) } else { Vec::new() };
        // Nothing left to add.
        if view.offers.len() == 1 && line[..buffer.head().at].ends_with(&view.offers[0].label) && view.offers[0].kind != 1 { view.offers.clear(); }
        view.offer = 0;
    });
}

fn typed(window: &MainWindow, pane: &str, text: &str) {
    let tags = SHELF.with_borrow(|shelf| shelf.prefs.auto_close_tags && shelf.key(pane).is_some_and(|key| ["typescriptreact", "javascript", "html", "vue", "svelte", "astro", "xml", "php"].contains(&highlight::language(&key.1, "").id)));
    act(window, pane, true, |buffer, _| {
        buffer.typed(text);
        if tags && text == ">" && buffer.sels().len() == 1 { close_tag(buffer); }
    });
    let word = text.chars().count() == 1 && text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    if word { suggest(window, pane, true) } else { act(window, pane, false, |_, view| view.offers.clear()) }
}

/// "<div>" gets its "</div>".
fn close_tag(buffer: &mut Buffer) {
    let head = buffer.head();
    let line = &buffer.line(head.line)[..head.at];
    let Some(open) = line.rfind('<') else { return };
    let tag = &line[open + 1..line.len() - 1];
    let name: String = tag.chars().take_while(|c| c.is_alphanumeric() || ['-', '.', ':', '_'].contains(c)).collect();
    const ALONE: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr"];
    if tag.ends_with('/') || tag.starts_with('/') || tag.contains(" => ") || tag.ends_with('=') || ALONE.contains(&name.as_str()) || (name.is_empty() && !tag.is_empty()) { return }
    // "a < b>" and "Array<string>" are code, not tags.
    if line[..open].ends_with(|c: char| c.is_alphanumeric() || c == '_') || name.starts_with(|c: char| c.is_ascii_digit()) { return }
    buffer.insert(&format!("</{name}>"));
    buffer.select(vec![Sel::at(head)]);
}

fn mouse(window: &MainWindow, pane: &str, what: i32, row: f32, at: f32, shift: bool, alt: bool, _main: bool) {
    act(window, pane, false, |buffer, view| {
        view.offers.clear();
        let Some(layout) = view.layout.clone() else { return };
        let part = layout.row((row.max(0.0) as usize).min(layout.len().saturating_sub(1)));
        let place = pos(part.line, part.from + at_column(&buffer.line(part.line)[part.from..part.to], at.max(0.0).round() as usize, buffer.tab));
        let unit = |buffer: &Buffer, times: u8| match times { 1 => place..place, 2 => buffer.word(place), _ => pos(place.line, 0)..if place.line + 1 < buffer.len() { pos(place.line + 1, 0) } else { buffer.end() } };
        match what {
            0 => {
                let again = view.click.filter(|(when, last, _)| when.elapsed() < Duration::from_millis(400) && *last == place).map_or(1, |(.., times)| times % 3 + 1);
                view.click = Some((Instant::now(), place, again));
                if shift { let from = buffer.sel().from; buffer.select(vec![Sel { from, head: place }]); view.drag = Some((from..from, 1)); return }
                let range = unit(buffer, again);
                let sel = Sel { from: range.start, head: range.end };
                let mut sels = if alt { buffer.sels().to_vec() } else { Vec::new() };
                sels.push(sel);
                buffer.select(sels);
                view.drag = Some((range, again));
            }
            1 => if let Some((first, times)) = view.drag.clone() {
                let to = unit(buffer, times);
                let sel = if to.start < first.start { Sel { from: first.end, head: to.start } } else { Sel { from: first.start, head: to.end.max(first.end) } };
                let mut sels = buffer.sels().to_vec();
                if let Some(last) = sels.last_mut() { *last = sel; }
                buffer.select(sels);
                // Going past an edge scrolls on.
                if row < view.y || row > view.y + view.rows - 1.0 { view.follow_soon(); }
            },
            3 => if !buffer.sels().iter().any(|sel| sel.range().start <= place && place <= sel.range().end) { buffer.select(vec![Sel::at(place)]) },
            _ => view.drag = None,
        }
    });
}

pub(super) fn with_changes(window: &MainWindow, pane: &str, act: impl FnOnce(&mut Changes, &MainWindow)) {
    SHELF.with_borrow_mut(|shelf| {
        if let Some(changes) = shelf.views.get_mut(pane).and_then(|view| view.changes.as_mut()) { act(changes, window); }
        shelf.draw(window, pane);
    });
}

/// Every pane with a file or a change in it: opens what is new, lets go of the rest.
pub fn panes(window: &MainWindow, panes: &[PaneView]) {
    let mut wanted = Vec::new();
    SHELF.with_borrow_mut(|shelf| {
        let live: Vec<(&str, &Open)> = panes.iter().filter(|pane| pane.open != Open::None).map(|pane| (pane.id.as_str(), &pane.open)).collect();
        let notes: Vec<_> = panes.iter().flat_map(|pane| &pane.composer.notes).fold(Vec::new(), |mut all, note| { if !all.contains(note) { all.push(note.clone()); } all });
        shelf.views.retain(|pane, _| live.iter().any(|(id, _)| id == pane));
        shelf.order = live.iter().map(|(id, _)| id.to_string()).collect();
        while shelf.list.row_count() > live.len() { shelf.list.remove(shelf.list.row_count() - 1); }
        while shelf.list.row_count() < live.len() { shelf.list.push(FileView::default()); }
        for (pane, open) in live {
            let same = shelf.views.get(pane).is_some_and(|view| match (&view.open, open) { (Open::Diff { root: a, .. }, Open::Diff { root: b, .. }) => a == b, (a, b) => a == b });
            if !same {
                let (go, focus) = shelf.views.get(pane).map_or((0, 0), |view| (view.go.abs(), view.focus));
                let old = shelf.views.remove(pane).unwrap_or_default();
                let mut view = View { open: open.clone(), go, focus: focus + 1, columns: old.columns, rows: old.rows, map_rows: old.map_rows, ..View::default() };
                view.follow_soon();
                if let Open::Diff { root, .. } = open { view.changes = Some(Changes::new(root)); }
                shelf.views.insert(pane.into(), view);
            }
            match open {
                Open::File { root, path } => {
                    let key = (root.clone(), path.clone());
                    if !shelf.docs.contains_key(&key) { shelf.docs.insert(key.clone(), Doc::default()); wanted.push(key); }
                }
                Open::Diff { path, .. } => if let Some(changes) = shelf.views.get_mut(pane).and_then(|view| { view.open = open.clone(); view.changes.as_mut() }) { changes.notes(&notes); changes.findings(&shelf.findings); changes.show(window, pane, path.clone()); },
                Open::None => {}
            }
            shelf.draw(window, pane);
        }
        // A closed file goes, unless it still has something to save.
        let open: Vec<Key> = panes.iter().flat_map(|pane| &pane.tabs).filter_map(|tab| tab.file.clone()).collect();
        shelf.docs.retain(|key, doc| open.contains(key) || doc.dirty());
    });
    for key in wanted { load(window.as_weak(), key); }
    arrive(window);
}

/// Which row of Files.views a pane has.
pub fn view_of(pane: &str) -> i32 { SHELF.with_borrow(|shelf| shelf.row_of(pane).map_or(-1, |at| at as i32)) }

/// The file in front, and its cursor, for the agent.
pub fn redraw(window: &MainWindow) {
    SHELF.with_borrow_mut(|shelf| {
        for view in shelf.views.values_mut() { view.drawn.clear(); if let Some(changes) = &mut view.changes { changes.stale(); } }
        for pane in shelf.order.clone() { shelf.draw(window, &pane); }
    });
}

/// Git says something else, or a setting of changes did.
pub fn changes(window: &MainWindow, git: &Arc<serde_json::Value>) {
    let settings = engine::device::settings::read();
    let files = window.global::<Files>();
    files.set_split(settings.text("diffLayout") == "split");
    files.set_hide_space(settings.flag("diffHideWhitespace"));
    let panes: Vec<String> = SHELF.with_borrow(|shelf| shelf.views.iter().filter(|(_, view)| view.changes.is_some()).map(|(pane, _)| pane.clone()).collect());
    for pane in panes { let git = git.clone(); with_changes(window, &pane, |changes, window| changes.git(window, &pane, git)); }
}

// ── Menus ───────────────────────────────────────────────────────────────────

const COMMANDS: &[(&str, &str, &str, &str)] = &[
    ("save", "Save", "⌘S", "Ctrl+S"), ("save-all", "Save All", "⌥⌘S", "Ctrl+Alt+S"), ("format", "Format Document", "⇧⌥F", "Shift+Alt+F"),
    ("find", "Find", "⌘F", "Ctrl+F"), ("replace", "Replace", "⌥⌘F", "Ctrl+H"), ("goto", "Go to Line…", "⌃G", "Ctrl+G"), ("bracket", "Go to Bracket", "⇧⌘\\", "Ctrl+Shift+\\"),
    ("comment", "Toggle Line Comment", "⌘/", "Ctrl+/"), ("block-comment", "Toggle Block Comment", "⇧⌥A", "Shift+Alt+A"),
    ("line-up", "Move Line Up", "⌥↑", "Alt+Up"), ("line-down", "Move Line Down", "⌥↓", "Alt+Down"), ("copy-up", "Copy Line Up", "⇧⌥↑", "Shift+Alt+Up"), ("copy-down", "Copy Line Down", "⇧⌥↓", "Shift+Alt+Down"),
    ("delete-line", "Delete Line", "⇧⌘K", "Ctrl+Shift+K"), ("below", "Insert Line Below", "⌘⏎", "Ctrl+Enter"), ("above", "Insert Line Above", "⇧⌘⏎", "Ctrl+Shift+Enter"), ("trim", "Trim Trailing Whitespace", "", ""),
    ("next-same", "Add Next Occurrence", "⌘D", "Ctrl+D"), ("all-same", "Select All Occurrences", "⇧⌘L", "Ctrl+Shift+L"), ("select-line", "Select Line", "⌘L", "Ctrl+L"),
    ("fold", "Fold", "⌥⌘[", "Ctrl+Alt+["), ("unfold", "Unfold", "⌥⌘]", "Ctrl+Alt+]"), ("fold-all", "Fold All", "", ""), ("unfold-all", "Unfold All", "", ""),
    ("wrap", "Toggle Word Wrap", "⌥Z", "Alt+Z"), ("map", "Toggle Minimap", "", ""), ("whitespace", "Toggle Whitespace", "", ""), ("problems", "Toggle Problems", "⇧⌘M", "Ctrl+Shift+M"),
    ("undo", "Undo", "⌘Z", "Ctrl+Z"), ("redo", "Redo", "⇧⌘Z", "Ctrl+Y"),
];

fn command(id: &str) -> MenuLineItem {
    let (_, label, mac, rest) = COMMANDS.iter().find(|one| one.0 == id).copied().unwrap_or_default();
    MenuLineItem { id: id.into(), label: label.into(), note: if MAC { mac } else { rest }.into(), ..plain() }
}

pub fn list(name: &str, subject: &str, words: &str) -> Option<List> {
    SHELF.with_borrow(|shelf| {
        let prefs = &shelf.prefs;
        let named = |id: &str, label: &str| MenuLineItem { label: label.into(), ..command(id) };
        match name {
            "editor-options" => Some(List { wide: 240.0, items: vec![
                chosen(named("wrap", "Word wrap"), prefs.word_wrap), chosen(named("map", "Minimap"), prefs.minimap), chosen(named("whitespace", "Show whitespace"), prefs.whitespace), chosen(named("problems", "Problems panel"), prefs.problems),
                chosen(named("format-on-save", "Format on save"), prefs.format_on_save), chosen(named("tags", "Close tags as you type"), prefs.auto_close_tags), rule(),
                named("format", "Format document"), named("find", "Find"), named("replace", "Replace"), named("goto", "Go to line"), MenuLineItem { id: "commands".into(), label: "All editor commands".into(), note: if MAC { "⇧⌘P" } else { "Ctrl+Shift+P" }.into(), ..plain() },
            ], ..List::default() }),
            "editor" => {
                let empty = shelf.key(subject).and_then(|key| shelf.docs.get(&key)).is_none_or(|doc| !matches!(&doc.body, Body::Text(text) if !text.buffer.sel().empty()));
                Some(List { wide: 232.0, items: vec![
                    off(MenuLineItem { id: "add-to-chat".into(), label: "Add Selection to Chat".into(), ..plain() }, empty), rule(),
                    MenuLineItem { id: "cut".into(), label: "Cut".into(), note: if MAC { "⌘X" } else { "Ctrl+X" }.into(), ..plain() }, MenuLineItem { id: "copy".into(), label: "Copy".into(), note: if MAC { "⌘C" } else { "Ctrl+C" }.into(), ..plain() }, MenuLineItem { id: "paste".into(), label: "Paste".into(), note: if MAC { "⌘V" } else { "Ctrl+V" }.into(), ..plain() }, rule(),
                    command("format"), command("comment"), command("next-same"), command("all-same"), rule(), MenuLineItem { id: "commands".into(), label: "Command Palette".into(), note: if MAC { "⇧⌘P" } else { "Ctrl+Shift+P" }.into(), ..plain() },
                ], ..List::default() })
            }
            "editor-commands" => Some(List { wide: 420.0, search: "Search commands".into(), items: COMMANDS.iter().filter(|one| words.to_lowercase().split_whitespace().all(|word| one.1.to_lowercase().contains(word))).map(|one| command(one.0)).collect(), ..List::default() }),
            "goto-line" => {
                let lines = shelf.key(subject).and_then(|key| shelf.docs.get(&key)).map_or(0, |doc| if let Body::Text(text) = &doc.body { text.buffer.len() } else { 0 });
                let to: usize = words.trim().parse().unwrap_or(0);
                Some(List { wide: 300.0, search: "Line number".into(), items: vec![off(item(&format!("line:{to}"), &if to > 0 { format!("Go to line {to}") } else { format!("Type a line from 1 to {lines}") }, Mark::Right), to == 0)], ..List::default() })
            }
            _ => None,
        }
    })
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    if !["editor", "editor-options", "editor-commands", "goto-line"].contains(&menu) { return false }
    match id.strip_prefix("line:").and_then(|line| line.parse().ok()) { Some(line) => go_to(window, subject, line), None => { run(window, subject, id); } }
    act(window, subject, false, |_, view| view.focus += 1);
    true
}

thread_local!(static ARRIVE: RefCell<Option<(Key, usize)>> = RefCell::default());

/// Opens a file with the cursor on a line; 0 for wherever it was.
pub fn open_at(window: &MainWindow, root: String, path: String, line: usize, beside: bool) {
    ARRIVE.set((line > 0).then(|| ((root.clone(), path.clone()), line)));
    tell(work::Do::OpenFile { root, path, keep: true, beside });
    arrive(window);
}

/// Goes to the line you asked for once its file is on screen and read.
fn arrive(window: &MainWindow) {
    let Some((key, line)) = ARRIVE.with_borrow(Clone::clone) else { return };
    let pane = SHELF.with_borrow_mut(|shelf| {
        shelf.docs.get_mut(&key).and_then(Doc::text)?;
        shelf.order.iter().find(|pane| shelf.key(pane).as_ref() == Some(&key)).cloned()
    });
    let Some(pane) = pane else { return };
    ARRIVE.set(None);
    go_to(window, &pane, line);
}

fn go_to(window: &MainWindow, pane: &str, line: usize) { act(window, pane, true, |buffer, _| buffer.select(vec![Sel::at(pos(line.saturating_sub(1), 0))])); }

/// The editor's own settings, for the Terminal and editor page.
pub fn prefs() -> serde_json::Value { SHELF.with_borrow(|shelf| serde_json::to_value(&shelf.prefs).unwrap_or_default()) }

pub fn flip(window: &MainWindow, key: &str) {
    SHELF.with_borrow_mut(|shelf| shelf.set_prefs(window, |prefs| {
        let one = match key {
            "wordWrap" => &mut prefs.word_wrap, "minimap" => &mut prefs.minimap, "whitespace" => &mut prefs.whitespace, "problems" => &mut prefs.problems, "formatOnSave" => &mut prefs.format_on_save,
            "autoCloseTags" => &mut prefs.auto_close_tags, _ => return,
        };
        *one = !*one;
    }));
    super::settings::refresh(window);
}

pub fn set_size(window: &MainWindow, size: f32) { SHELF.with_borrow_mut(|shelf| shelf.set_prefs(window, |prefs| prefs.font_size = size)) }

pub fn wire(window: &MainWindow, to_work: UnboundedSender<work::Event>) {
    WORK.with_borrow_mut(|kept| *kept = Some(to_work));
    std::thread::spawn(highlight::warm);
    super::pictures::wire(window);
    super::drawn::wire(window);
    let files = window.global::<Files>();
    SHELF.with_borrow_mut(|shelf| {
        shelf.prefs = engine::device::store().get(PREFS).and_then(|prefs| serde_json::from_str(&prefs).ok()).unwrap_or_default();
        shelf.show_prefs(window);
        files.set_views(ModelRc::from(shelf.list.clone()));
    });
    macro_rules! on {
        ($callback:ident, |$window:ident, $($given:ident),*| $body:expr) => {{
            let weak = window.as_weak();
            files.$callback(move |$($given),*| { let Some($window) = weak.upgrade() else { return Default::default() }; $body });
        }};
    }
    on!(on_seen, |window, pane, x, y, columns, rows, map_rows| {
        // Told while it is being drawn, so it answers right after.
        let weak = window.as_weak();
        slint::Timer::single_shot(Duration::ZERO, move || if let Some(window) = weak.upgrade() {
            SHELF.with_borrow_mut(|shelf| {
                let Some(view) = shelf.views.get_mut(pane.as_str()) else { return };
                let wrapped = shelf.prefs.word_wrap && (view.columns as i32) != (columns as i32);
                (view.x, view.y, view.columns, view.rows, view.map_rows) = (x, y, columns, rows, map_rows.max(0) as usize);
                if wrapped { view.layout = None; }
                if let Some(changes) = &mut view.changes { changes.wide(columns as usize); }
                shelf.draw(&window, &pane);
            });
        });
    });
    on!(on_typed, |window, pane, text| typed(&window, &pane, &text));
    on!(on_key, |window, pane, text, main, shift, alt, other| pressed(&window, &pane, &text, main, shift, alt, super::shortcuts::other(other)));
    on!(on_mouse, |window, pane, what, row, column, shift, alt, main| mouse(&window, &pane, what, row, column, shift, alt, main));
    on!(on_line_mouse, |window, pane, row, down| act(&window, &pane, false, |buffer, view| {
        let Some(layout) = &view.layout else { return };
        let line = layout.row(row.max(0) as usize).line;
        let end = |line: usize| if line + 1 < buffer.len() { pos(line + 1, 0) } else { buffer.end() };
        if down { view.drag = Some((pos(line, 0)..end(line), 3)); }
        let Some((first, _)) = view.drag.clone() else { return };
        let sel = if pos(line, 0) < first.start { Sel { from: first.end, head: pos(line, 0) } } else { Sel { from: first.start, head: end(line) } };
        buffer.select(vec![sel]);
    }));
    on!(on_fold, |window, pane, row| act(&window, &pane, false, |buffer, view| {
        let Some(line) = view.layout.as_ref().map(|layout| layout.row(row.max(0) as usize).line) else { return };
        if !view.folded.remove(&line) && fold_end(buffer, line).is_some() { view.folded.insert(line); }
        view.layout = None;
    }));
    on!(on_do, |window, pane, what| { run(&window, &pane, &what); });
    on!(on_find_typed, |window, pane, words| {
        act(&window, &pane, false, |buffer, view| if let Some(finding) = &mut view.find {
            finding.find.words = words.into();
            finding.state = None;
            // The first one from here on is shown while you type.
            let from = buffer.sel().range().start;
            let all = finding.find.all(buffer);
            if let Some(range) = all.iter().find(|range| range.start >= from).or(all.first()) { buffer.select(vec![Sel { from: range.start, head: range.end }]); view.follow_soon(); }
        });
    });
    on!(on_replace_with, |window, pane, words, all| {
        act(&window, &pane, true, |buffer, view| if let Some(finding) = &mut view.find {
            let places = finding.find.all(buffer);
            let here = buffer.sel().range();
            let chosen: Vec<_> = places.into_iter().filter(|range| all || *range == here).map(|range| { let new = finding.find.with(buffer, &range, &words); (range, new) }).collect();
            buffer.replace_all(chosen);
        });
        if !all { find_step(&window, &pane, false); }
    });
    on!(on_take_offer, |window, pane, at| take(&window, &pane, at.max(0) as usize));
    on!(on_go_to, |window, pane, line| go_to(&window, &pane, line.max(1) as usize));
    on!(on_diff_open, |window, pane, path| match path.as_str() {
        "more" => with_changes(&window, &pane, |changes, _| changes.more()),
        path => { let _ = &pane; let _ = &window; tell(work::Do::OpenDiff((!path.is_empty()).then(|| path.into()))) }
    });
    on!(on_diff_fold, |window, pane, path| with_changes(&window, &pane, |changes, window| changes.fold(window, &pane, &path)));
    on!(on_diff_note, |window, pane, row| with_changes(&window, &pane, |changes, _| changes.write(row)));
    on!(on_diff_save_note, |window, pane, id, words| with_changes(&window, &pane, |changes, _| changes.save_note(&id, &words)));
    on!(on_diff_drop_note, |window, pane, id| { let _ = (&window, &pane); tell(work::Do::DropNote(id.into())) });
}
