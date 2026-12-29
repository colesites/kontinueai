// The shells: in tabs, and along the bottom of the window. Each runs in the
// engine; what it prints is read off the window's thread and drawn when there
// is something new.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use alacritty_terminal::term::TermMode;
use kontinue_ui::{TermBox, TermRow, TermRun, TermTab, TermView, Terminals, Work};
use tauri::Manager as _;
use slint::{Color, ComponentHandle, Model as _, ModelRc, SharedString, VecModel, Weak};
use tokio::sync::mpsc::UnboundedSender;

use super::{MainWindow, kept, model};
use crate::term::keys::{self, Held};
use crate::term::{Look, Picture, Run, Screen};
use crate::work::view::{PaneView, TabKind};
use crate::work::{self, Do, environment};

const HEIGHT: &str = "kontinue.terminal.height";
const OPEN: &str = "kontinue.terminal.open";
/// Output that comes fast is drawn once for all of it.
const DRAW: Duration = Duration::from_millis(8);

/// What the thread that reads a shell needs.
#[derive(Clone)]
struct Line { id: String, screen: Arc<Mutex<Screen>>, pty: Arc<AtomicU32>, waiting: Arc<AtomicBool>, app: tauri::AppHandle, weak: Weak<MainWindow> }

struct Shell {
    line: Line,
    root: Option<String>,
    /// The name you gave it, or what a script is called.
    name: Option<String>,
    title: Option<String>,
    number: usize,
    /// An agent's own terminal keeps the agent's name.
    keeps_name: bool,
    command: Option<String>,
    started: bool,
    problem: String,
    shown: Picture,
    rows: Rc<VecModel<TermRow>>,
    click: Option<(Instant, (i32, i32), u8)>,
    picking: bool,
    wheel: f32,
    at: (i32, i32),
}

/// The shells of one project along the bottom.
#[derive(Default)]
struct Bottom { shells: Vec<String>, active: Option<String> }

#[derive(Default)]
struct Shelf {
    shells: Vec<Shell>,
    views: Rc<VecModel<TermView>>,
    bottoms: HashMap<Option<String>, Bottom>,
    root: Option<String>,
    /// False until it is known which project is in front.
    known: bool,
    open: bool,
    made: usize,
    app: Option<tauri::AppHandle>,
    work: Option<UnboundedSender<work::Event>>,
}

thread_local!(static SHELF: RefCell<Shelf> = RefCell::default());

fn tell(what: Do) { SHELF.with_borrow(|shelf| if let Some(work) = &shelf.work { let _ = work.send(work::Event::Do(what)); }) }

fn look(window: &MainWindow) -> Look {
    let settings = engine::device::settings::read();
    Look { size: settings.number("terminalFontSize"), cursor: settings.text("terminalCursor").into(), scrollback: settings.number("terminalScrollback") as usize, copies: settings.flag("terminalCopyOnSelect"), dark: window.global::<super::Theme>().get_dark() }
}

impl Line {
    fn write(&self, text: &str) {
        let id = self.pty.load(Ordering::Acquire);
        if id == 0 || text.is_empty() { return }
        if let Err(error) = engine::panel::pty_write(self.app.state(), id, text.into()) { tracing::debug!(%error, "the shell didn't take it"); }
    }

    /// Draws soon, once for everything that came until then.
    fn draw_soon(&self) {
        if self.waiting.swap(true, Ordering::AcqRel) { return }
        let line = self.clone();
        let _ = self.weak.upgrade_in_event_loop(move |window| {
            let weak = window.as_weak();
            slint::Timer::single_shot(DRAW, move || {
                line.waiting.store(false, Ordering::Release);
                if weak.upgrade().is_some() { SHELF.with_borrow_mut(|shelf| shelf.draw(&line.id)); }
            });
        });
    }

    fn start(self, root: Option<String>, mut command: Option<String>, columns: u16, rows: u16) {
        std::thread::spawn(move || {
            let variables = root.as_deref().map(|root| environment::of(root).variables());
            let (line, heard) = (self.clone(), AtomicBool::new(false));
            let gone = AtomicBool::new(false);
            let ready = Arc::new(AtomicBool::new(false));
            let printed = ready.clone();
            let channel = tauri::ipc::Channel::json(move |event| {
                if event["kind"] == "exit" {
                    // It says so twice: when the output ends and when the shell does.
                    if gone.swap(true, Ordering::AcqRel) { return }
                    let id = line.id.clone();
                    let _ = line.weak.upgrade_in_event_loop(move |window| ended(&window, &id));
                    return;
                }
                let Some(data) = event["data"].as_str() else { return };
                let heard_now = line.screen.lock().map(|mut screen| screen.hear(data)).unwrap_or_default();
                line.write(&heard_now.answers);
                if let Some(title) = heard_now.title {
                    let id = line.id.clone();
                    let _ = line.weak.upgrade_in_event_loop(move |window| titled(&window, &id, title));
                }
                line.draw_soon();
                if !heard.swap(true, Ordering::AcqRel) { printed.store(true, Ordering::Release); }
            });
            match engine::panel::pty_spawn(self.app.state(), root, variables, columns, rows, channel) {
                Ok(id) => {
                    self.pty.store(id, Ordering::Release);
                    // The size may have changed while it started.
                    let now = self.screen.lock().map(|screen| screen.size()).unwrap_or((columns as usize, rows as usize));
                    if now != (columns as usize, rows as usize) { let _ = engine::panel::pty_resize(self.app.state(), id, now.0 as u16, now.1 as u16); }
                    let Some(command) = command.take() else { return };
                    // The shell prints its prompt when it can be typed into.
                    for _ in 0..200 { if ready.load(Ordering::Acquire) { break } std::thread::sleep(Duration::from_millis(50)); }
                    std::thread::sleep(Duration::from_millis(120));
                    self.write(&format!("{command}\r"));
                }
                Err(error) => {
                    let id = self.id.clone();
                    let _ = self.weak.upgrade_in_event_loop(move |_| SHELF.with_borrow_mut(|shelf| {
                        if let Some(shell) = shelf.shells.iter_mut().find(|shell| shell.line.id == id) { shell.problem = error; }
                        shelf.draw(&id);
                    }));
                }
            }
        });
    }
}

fn paint(colour: u32) -> Color { Color::from_rgb_u8((colour >> 16) as u8, (colour >> 8) as u8, colour as u8) }

fn run(from: &Run) -> TermRun {
    TermRun { x: from.x as i32, wide: from.wide as i32, text: from.text.as_str().into(), ink: paint(from.ink), paper: from.paper.map_or(Color::from_argb_u8(0, 0, 0, 0), paint), bold: from.bold, italic: from.italic, under: from.under, through: from.through, dim: from.dim }
}

impl Shelf {
    fn at(&self, id: &str) -> Option<usize> { self.shells.iter().position(|shell| shell.line.id == id) }
    fn get(&mut self, id: &str) -> Option<&mut Shell> { self.shells.iter_mut().find(|shell| shell.line.id == id) }

    fn add(&mut self, window: &MainWindow, id: String, root: Option<String>, name: Option<String>, command: Option<String>, keeps_name: bool, number: usize) {
        let Some(app) = self.app.clone() else { return };
        let screen = Arc::new(Mutex::new(Screen::new(80, 24, look(window))));
        let line = Line { id: id.clone(), screen, pty: Arc::default(), waiting: Arc::default(), app, weak: window.as_weak() };
        let rows: Rc<VecModel<TermRow>> = Rc::default();
        self.views.push(TermView { id: id.as_str().into(), rows: ModelRc::from(rows.clone()), ..TermView::default() });
        self.shells.push(Shell { line, root, name, title: None, number, keeps_name, command, started: false, problem: String::new(), shown: Picture::default(), rows, click: None, picking: false, wheel: 0.0, at: (-1, -1) });
    }

    fn drop(&mut self, id: &str) {
        let Some(at) = self.at(id) else { return };
        let shell = self.shells.remove(at);
        self.views.remove(at);
        let pty = shell.line.pty.clone();
        let app = shell.line.app.clone();
        // One that is still starting is stopped as soon as it has.
        std::thread::spawn(move || for _ in 0..100 {
            let id = pty.load(Ordering::Acquire);
            if id != 0 { let _ = engine::panel::pty_kill(app.state(), id); return }
            std::thread::sleep(Duration::from_millis(50));
        });
    }

    fn draw(&mut self, id: &str) {
        let Some(at) = self.at(id) else { return };
        let shell = &mut self.shells[at];
        let Ok((now, shown)) = shell.line.screen.lock().map(|screen| (screen.picture(), screen.size().1)) else { return };
        for (y, runs) in now.rows.iter().enumerate() {
            if shell.shown.rows.get(y) == Some(runs) { continue }
            let row = TermRow { runs: model(runs.iter().map(run)) };
            if y < shell.rows.row_count() { shell.rows.set_row_data(y, row); } else { shell.rows.push(row); }
        }
        while shell.rows.row_count() > now.rows.len() { shell.rows.remove(shell.rows.row_count() - 1); }
        let old = self.views.row_data(at).unwrap_or_default();
        let cursor = now.cursor;
        let picked = if shell.shown.picked == now.picked { old.picked.clone() } else { model(now.picked.iter().map(|(y, x, wide)| TermBox { x: *x as i32, y: *y as i32, wide: *wide as i32 })) };
        let view = TermView {
            id: id.into(), rows: old.rows.clone(), picked, shape: cursor.shape, blinks: cursor.blinks, cx: cursor.x as i32, cy: cursor.y as i32, cw: cursor.wide as i32, under: now.under.as_str().into(),
            kept: now.kept as i32, up: now.up as i32, shown: shown as i32, problem: shell.problem.as_str().into(),
        };
        shell.shown = now;
        if view != old { self.views.set_row_data(at, view); }
    }

    /// The tabs along the bottom, for the project in front.
    fn show(&mut self, window: &MainWindow) {
        let terminals = window.global::<Terminals>();
        let title = |shell: &Shell| shell.name.clone().or(shell.title.clone()).unwrap_or_else(|| format!("Terminal {}", shell.number));
        let bottom = self.bottoms.get(&self.root);
        let active = bottom.and_then(|bottom| bottom.active.clone());
        let tabs: Vec<TermTab> = bottom.into_iter().flat_map(|bottom| &bottom.shells).filter_map(|id| self.shells.iter().find(|shell| shell.line.id == *id)).map(|shell| TermTab { id: shell.line.id.as_str().into(), title: title(shell).into(), active: Some(&shell.line.id) == active.as_ref() }).collect();
        terminals.set_tabs(kept(terminals.get_tabs(), tabs));
        terminals.set_bottom(if self.open { active.and_then(|id| self.at(&id)).map_or(-1, |at| at as i32) } else { -1 });
    }

    fn add_bottom(&mut self, window: &MainWindow, name: Option<String>, command: Option<String>) -> String {
        self.made += 1;
        let id = format!("bottom-{}", self.made);
        let root = self.root.clone();
        let shells = self.bottoms.get(&root).map(|bottom| bottom.shells.clone()).unwrap_or_default();
        // The lowest free number, so closing Terminal 2 frees "2".
        let number = (1..).find(|n| !self.shells.iter().any(|shell| shell.number == *n && shells.contains(&shell.line.id))).unwrap_or(1);
        self.add(window, id.clone(), root.clone(), name, command, false, number);
        let bottom = self.bottoms.entry(root).or_default();
        bottom.shells.push(id.clone());
        bottom.active = Some(id.clone());
        id
    }
}

fn focus(window: &MainWindow, id: &str) {
    let terminals = window.global::<Terminals>();
    terminals.set_front(id.into());
    terminals.set_focus(terminals.get_focus() + 1);
}

/// Shows or hides the ones along the bottom. Never empty while it is shown.
pub fn toggle(window: &MainWindow, open: bool) {
    let front = SHELF.with_borrow_mut(|shelf| {
        shelf.open = open;
        if open && shelf.bottoms.get(&shelf.root).is_none_or(|bottom| bottom.shells.is_empty()) { shelf.add_bottom(window, None, None); }
        shelf.show(window);
        shelf.bottoms.get(&shelf.root).and_then(|bottom| bottom.active.clone()).filter(|_| open)
    });
    engine::device::store().set(OPEN, if open { "1" } else { "0" }.into());
    window.global::<Work>().set_terminal(open);
    if let Some(id) = front { focus(window, &id); }
}

/// Opens another shell along the bottom that runs this.
pub fn run_here(window: &MainWindow, name: String, command: String) {
    let id = SHELF.with_borrow_mut(|shelf| { shelf.open = true; shelf.add_bottom(window, Some(name), Some(command)) });
    toggle(window, true);
    focus(window, &id);
}

/// Another project is in front: it has its own shells.
pub fn front(window: &MainWindow, root: &str) {
    let root = (!root.is_empty()).then(|| root.to_string());
    let (changed, open) = SHELF.with_borrow_mut(|shelf| { let changed = shelf.root != root || !shelf.known; (shelf.root, shelf.known) = (root, true); (changed, shelf.open) });
    if !changed { return }
    SHELF.with_borrow_mut(|shelf| {
        if open && shelf.bottoms.get(&shelf.root).is_none_or(|bottom| bottom.shells.is_empty()) { shelf.add_bottom(window, None, None); }
        shelf.show(window);
    });
}

/// Tabs that are terminals: starts new ones, stops those that are gone.
pub fn panes(window: &MainWindow, panes: &[PaneView]) {
    let front = SHELF.with_borrow_mut(|shelf| {
        let live: Vec<_> = panes.iter().flat_map(|pane| &pane.tabs).filter(|tab| tab.kind == TabKind::Terminal).collect();
        let gone: Vec<String> = shelf.shells.iter().map(|shell| shell.line.id.clone()).filter(|id| !id.starts_with("bottom-") && !live.iter().any(|tab| tab.id == *id)).collect();
        for id in &gone { shelf.drop(id); }
        let mut new = None;
        for tab in live {
            if shelf.at(&tab.id).is_some() { continue }
            let shell = tab.shell.clone().unwrap_or_default();
            shelf.add(window, tab.id.clone(), shell.root, None, shell.command, !tab.logo.is_empty(), 0);
            new = Some(tab.id.clone());
        }
        if new.is_some() || !gone.is_empty() { shelf.show(window); }
        // A terminal that comes to the front takes the keyboard.
        let now = panes.iter().find(|pane| pane.focused).and_then(|pane| pane.tabs.iter().find(|tab| tab.active && tab.kind == TabKind::Terminal)).map(|tab| tab.id.clone());
        now.filter(|id| Some(id) == new.as_ref() || window.global::<Terminals>().get_front() != id.as_str())
    });
    match front {
        Some(id) => focus(window, &id),
        None => if !panes.iter().any(|pane| pane.focused && pane.kind == TabKind::Terminal) && !window.global::<Terminals>().get_front().starts_with("bottom-") { window.global::<Terminals>().set_front(SharedString::default()); },
    }
}

/// The place of this tab's terminal among the views.
pub fn view_of(tab: Option<&str>) -> i32 { SHELF.with_borrow(|shelf| tab.and_then(|tab| shelf.at(tab)).map_or(-1, |at| at as i32)) }

/// The size, the colours or a setting changed.
pub fn redraw(window: &MainWindow) {
    let look = look(window);
    window.global::<Terminals>().set_size(look.size as f32);
    SHELF.with_borrow_mut(|shelf| {
        let ids: Vec<String> = shelf.shells.iter().map(|shell| shell.line.id.clone()).collect();
        for shell in &shelf.shells { if let Ok(mut screen) = shell.line.screen.lock() { screen.look(look.clone()); } }
        for id in ids { shelf.draw(&id); }
    });
}

fn titled(window: &MainWindow, id: &str, title: Option<String>) {
    let title = title.map(|title| title.chars().take(32).collect::<String>()).filter(|title| !title.is_empty());
    let named = SHELF.with_borrow_mut(|shelf| {
        let shell = shelf.get(id)?;
        if title.is_none() { return None }
        shell.title = title.clone();
        let named = !shell.keeps_name && !id.starts_with("bottom-");
        shelf.show(window);
        named.then_some(title).flatten()
    });
    if let Some(name) = named { tell(Do::NameTab { tab: id.into(), name }); }
}

/// The shell is done, so its tab goes.
fn ended(window: &MainWindow, id: &str) { if id.starts_with("bottom-") { close(window, id) } else { tell(Do::CloseTab(id.into())) } }

fn close(window: &MainWindow, id: &str) {
    let (empty, next) = SHELF.with_borrow_mut(|shelf| {
        shelf.drop(id);
        let root = shelf.root.clone();
        let mut here = (false, None);
        for (of, bottom) in &mut shelf.bottoms {
            let Some(at) = bottom.shells.iter().position(|one| one == id) else { continue };
            bottom.shells.remove(at);
            if bottom.active.as_deref() == Some(id) { bottom.active = bottom.shells.get(at).or(at.checked_sub(1).and_then(|at| bottom.shells.get(at))).cloned(); }
            if *of == root { here = (bottom.shells.is_empty(), bottom.active.clone()); }
        }
        shelf.show(window);
        here
    });
    // Panes point at places in the list of views.
    super::work::redraw(window);
    if empty { toggle(window, false); } else if let Some(id) = next { focus(window, &id); }
}

// ── Keys and the mouse ──────────────────────────────────────────────────────

const MAC: bool = cfg!(target_os = "macos");

fn held(main: bool, shift: bool, alt: bool, other: bool) -> Held { Held { shift, alt, control: if MAC { other } else { main } } }

/// Something for the shell: what you had scrolled to and selected goes.
fn send(id: &str, text: &str) {
    SHELF.with_borrow_mut(|shelf| {
        let Some(shell) = shelf.get(id) else { return };
        if let Ok(mut screen) = shell.line.screen.lock() { screen.to_end(); screen.drop_picked(); }
        shell.line.write(text);
        shelf.draw(id);
    });
}

fn paste(id: &str) {
    let Ok(text) = super::clipboard(|board| board.get_text()) else { return };
    let text = SHELF.with_borrow_mut(|shelf| shelf.get(id).and_then(|shell| shell.line.screen.lock().ok().map(|screen| screen.paste(&text))));
    if let Some(text) = text { send(id, &text); }
}

fn copy(id: &str) -> bool {
    let picked = SHELF.with_borrow_mut(|shelf| shelf.get(id).and_then(|shell| shell.line.screen.lock().ok().and_then(|screen| screen.picked())));
    picked.is_some_and(|text| super::copy(&text).is_ok())
}

fn key(id: &str, text: &str, main: bool, shift: bool, alt: bool, other: bool) -> bool {
    use slint::platform::Key;
    let letter = text.to_lowercase();
    let is = |key: Key| text.starts_with(char::from(key));
    if MAC && main {
        return match letter.as_str() {
            "c" if !shift => { copy(id); true }
            "v" if !shift => { paste(id); true }
            "a" if !shift => { SHELF.with_borrow_mut(|shelf| { if let Some(mut screen) = shelf.get(id).and_then(|shell| shell.line.screen.lock().ok()) { screen.pick_all(); } shelf.draw(id); }); true }
            _ => false,
        };
    }
    if !MAC && main && shift && (letter == "c" || letter == "v") { if letter == "c" { copy(id); } else { paste(id); } return true }
    if shift && (is(Key::PageUp) || is(Key::PageDown)) {
        SHELF.with_borrow_mut(|shelf| { if let Some(mut screen) = shelf.get(id).and_then(|shell| shell.line.screen.lock().ok()) { screen.page(is(Key::PageUp)); } shelf.draw(id); });
        return true;
    }
    let held = held(main, shift, alt, other);
    // The app's own: these show and open terminals, and move between tabs.
    if held.control && ["`", "~"].contains(&text) || held.control && (is(Key::Tab) || is(Key::Backtab)) { return false }
    let mode = SHELF.with_borrow_mut(|shelf| shelf.get(id).and_then(|shell| shell.line.screen.lock().ok().map(|screen| screen.mode())));
    match mode.and_then(|mode| keys::encode(text, held, mode)) { Some(code) => { send(id, &code); true } None => false }
}

#[allow(clippy::too_many_arguments)]
fn mouse(window: &MainWindow, id: &str, what: i32, button: i32, x: f32, y: f32, shift: bool, alt: bool, main: bool, other: bool) {
    let mut copies = false;
    let mut link = None;
    SHELF.with_borrow_mut(|shelf| {
        let Some(shell) = shelf.get(id) else { return };
        let Ok(mut screen) = shell.line.screen.lock() else { return };
        let (mode, held, (columns, rows)) = (screen.mode(), held(main, shift, alt, other), screen.size());
        let cell = ((x.max(0.0) as i32).min(columns as i32 - 1), (y.max(0.0) as i32).min(rows as i32 - 1));
        // A program that asked for the mouse gets it; Shift (Option on a Mac) selects anyway.
        let forced = if MAC { alt } else { shift };
        if mode.intersects(TermMode::MOUSE_MODE) && !forced && !shell.picking {
            if what == 1 && shell.at == cell { return }
            shell.at = cell;
            let said = keys::mouse(button as u8, what == 0, what == 1, cell.0 as usize, cell.1 as usize, held, mode);
            drop(screen);
            if let Some(said) = said { shell.line.write(&said); }
            return;
        }
        match (what, button) {
            (0, 0) => {
                let times = shell.click.filter(|(when, last, _)| when.elapsed() < Duration::from_millis(400) && *last == cell).map_or(1, |(.., times)| times % 3 + 1);
                shell.click = Some((Instant::now(), cell, times));
                if shift && screen.picked().is_some() { screen.stretch(x as f64, y as f64); } else { screen.pick(x as f64, y as f64, times); }
                shell.picking = true;
            }
            (1, 0) if shell.picking => screen.stretch(x as f64, y as f64),
            (2, 0) if shell.picking => {
                shell.picking = false;
                copies = screen.copies() && screen.picked().is_some();
                if screen.picked().is_none() { link = screen.link(x as f64, y as f64); screen.drop_picked(); }
            }
            _ => return,
        }
        drop(screen);
        shelf.draw(id);
    });
    if copies { copy(id); }
    // Only when you mean it, and only to the web.
    if let Some(link) = link.filter(|_| main) { super::web::follow(window, &link); }
}

fn wheel(id: &str, lines: f32, x: f32, y: f32) {
    SHELF.with_borrow_mut(|shelf| {
        let Some(shell) = shelf.get(id) else { return };
        shell.wheel += lines;
        let whole = shell.wheel.trunc() as i32;
        if whole == 0 { return }
        shell.wheel -= whole as f32;
        let Ok(mut screen) = shell.line.screen.lock() else { return };
        let mode = screen.mode();
        let said = if mode.intersects(TermMode::MOUSE_MODE) {
            keys::mouse(if whole > 0 { 64 } else { 65 }, true, false, x.max(0.0) as usize, y.max(0.0) as usize, Held::default(), mode)
        } else if mode.contains(TermMode::ALT_SCREEN) {
            // A full-screen program has nothing above it: it gets arrow keys.
            Some(match (whole > 0, mode.contains(TermMode::APP_CURSOR)) { (true, true) => "\x1bOA", (true, false) => "\x1b[A", (false, true) => "\x1bOB", (false, false) => "\x1b[B" }.into())
        } else { screen.scroll(whole); None };
        drop(screen);
        if let Some(said) = said { shell.line.write(&said.repeat(whole.unsigned_abs().min(20) as usize)); }
        shelf.draw(id);
    });
}

pub fn wire(window: &MainWindow, work: UnboundedSender<work::Event>, app: tauri::AppHandle) {
    let terminals = window.global::<Terminals>();
    let store = engine::device::store();
    SHELF.with_borrow_mut(|shelf| {
        (shelf.app, shelf.work) = (Some(app), Some(work));
        terminals.set_views(ModelRc::from(shelf.views.clone()));
        shelf.open = store.get(OPEN).as_deref() == Some("1");
        window.global::<Work>().set_terminal(shelf.open);
    });
    if let Some(height) = store.get(HEIGHT).and_then(|height| height.parse::<f32>().ok()).filter(|height| *height >= 120.0) { terminals.set_height(height); }
    terminals.set_size(look(window).size as f32);
    macro_rules! on {
        ($callback:ident, |$window:ident, $($given:ident),*| $body:expr) => {{
            let weak = window.as_weak();
            terminals.$callback(move |$($given),*| { let Some($window) = weak.upgrade() else { return Default::default() }; $body });
        }};
    }
    on!(on_fit, |_window, id, columns, rows, letter, tall| {
        // Told while it is being drawn, so it answers right after.
        slint::Timer::single_shot(Duration::ZERO, move || SHELF.with_borrow_mut(|shelf| {
            let Some(shell) = shelf.get(&id) else { return };
            let (columns, rows) = (columns.clamp(10, 1000) as usize, rows.clamp(2, 500) as usize);
            let changed = shell.line.screen.lock().is_ok_and(|mut screen| screen.resize(columns, rows, (letter as u16, tall as u16)));
            if !shell.started {
                shell.started = true;
                shell.line.clone().start(shell.root.clone(), shell.command.take(), columns as u16, rows as u16);
            } else if changed {
                let pty = shell.line.pty.load(Ordering::Acquire);
                if pty != 0 { let _ = engine::panel::pty_resize(shell.line.app.state(), pty, columns as u16, rows as u16); }
            }
            shelf.draw(&id);
        }));
    });
    on!(on_typed, |_window, id, text| send(&id, &text));
    on!(on_key, |_window, id, text, main, shift, alt, other| key(&id, &text, main, shift, alt, super::shortcuts::other(other)));
    on!(on_mouse, |window, id, what, button, x, y, shift, alt, main, other| mouse(&window, &id, what, button, x, y, shift, alt, main, other));
    on!(on_wheel, |_window, id, lines, x, y| wheel(&id, lines, x, y));
    on!(on_scroll_to, |_window, id, share| SHELF.with_borrow_mut(|shelf| {
        let Some(shell) = shelf.get(&id) else { return };
        let up = ((1.0 - share) * shell.shown.kept as f32).round() as usize;
        if let Ok(mut screen) = shell.line.screen.lock() { screen.scroll_to(up); }
        shelf.draw(&id);
    }));
    on!(on_focused, |window, id, on| {
        window.global::<Terminals>().set_typing(on);
        if on { window.global::<Terminals>().set_front(id.clone()); }
        // Told from inside a change; the shell hears it a moment later.
        slint::Timer::single_shot(Duration::ZERO, move || SHELF.with_borrow_mut(|shelf| if let Some(shell) = shelf.get(&id) {
            if shell.line.screen.lock().is_ok_and(|screen| screen.mode().contains(TermMode::FOCUS_IN_OUT)) { shell.line.write(if on { "\x1b[I" } else { "\x1b[O" }); }
        }));
    });
    on!(on_toggle, |window, open| toggle(&window, open));
    on!(on_add, |window,| {
        let id = SHELF.with_borrow_mut(|shelf| { let id = shelf.add_bottom(&window, None, None); shelf.show(&window); id });
        focus(&window, &id);
    });
    on!(on_pick, |window, id| {
        SHELF.with_borrow_mut(|shelf| { let root = shelf.root.clone(); if let Some(bottom) = shelf.bottoms.get_mut(&root) { bottom.active = Some(id.to_string()); } shelf.show(&window); });
        focus(&window, &id);
    });
    on!(on_close, |window, id| close(&window, &id));
    on!(on_rename, |window, id, name| SHELF.with_borrow_mut(|shelf| {
        // An empty name goes back to the shell's own.
        if let Some(shell) = shelf.get(&id) { shell.name = Some(name.trim().to_string()).filter(|name| !name.is_empty()); }
        shelf.show(&window);
    }));
    on!(on_save_height, |window,| { let height = window.global::<Terminals>().get_height(); engine::device::store().set(HEIGHT, format!("{}", height.round())); });
}
