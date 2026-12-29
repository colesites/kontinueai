// Keyboard shortcuts you can change (Settings → Keyboard shortcuts), and the
// menu bar, whose items run the same commands.

use std::cell::RefCell;
use std::collections::BTreeMap;

use kontinue_ui::{KeyGroup, KeyLine, MenuKeys, Terminals};
use slint::winit_030::winit::event::{ElementState, KeyEvent};
use slint::winit_030::winit::keyboard::{Key as Logical, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use slint::{ComponentHandle, Keys};
use tokio::sync::mpsc::UnboundedSender;

use super::{App, MainWindow, Over, Page, PanelTab, Work, files};
use crate::work::{self, Do};

const STORE: &str = "kode.keybindings";
const MAC: bool = cfg!(target_os = "macos");

/// Who gets the key when the code editor or a terminal has the keyboard.
#[derive(Clone, Copy, PartialEq)]
enum Yields { Never, /** To both, always. */ Both, /** To the editor, while the keys are the usual ones. */ Editor }

pub struct Command { pub id: &'static str, pub label: &'static str, pub group: &'static str, mac: &'static str, rest: &'static str, pub when: &'static str, yields: Yields }

const fn same(id: &'static str, label: &'static str, group: &'static str, keys: &'static str, when: &'static str) -> Command { Command { id, label, group, mac: keys, rest: keys, when, yields: Yields::Never } }
const fn each(id: &'static str, label: &'static str, group: &'static str, mac: &'static str, rest: &'static str, when: &'static str) -> Command { Command { id, label, group, mac, rest, when, yields: Yields::Never } }
const fn editors(id: &'static str, label: &'static str, group: &'static str, keys: &'static str, when: &'static str) -> Command { Command { id, label, group, mac: keys, rest: keys, when, yields: Yields::Editor } }
const fn both(id: &'static str, label: &'static str, group: &'static str, keys: &'static str, when: &'static str) -> Command { Command { id, label, group, mac: keys, rest: keys, when, yields: Yields::Both } }

/// The original's table (kode-keybindings.ts).
pub const COMMANDS: &[Command] = &[
    editors("app.commandPalette", "Command palette", "App", "mod+k", "Not in the editor"),
    same("file.goTo", "Go to file", "App", "mod+p", "In a project"),
    same("app.settings", "Open or close settings", "App", "mod+,", "Always"),
    same("app.sidebar", "Toggle the sidebar", "App", "mod+b", "Always"),
    same("app.panel", "Toggle the workspace panel", "App", "mod+j", "In Kode"),
    each("app.terminal", "Toggle the terminal", "App", "ctrl+`", "mod+`", "In Kode"),
    same("pane.splitRight", "Split right", "Panes", "mod+\\", "In Kode"),
    same("pane.splitDown", "Split down", "Panes", "mod+shift+\\", "In Kode"),
    each("tab.next", "Next tab", "Panes", "ctrl+tab", "mod+tab", "In Kode"),
    each("tab.previous", "Previous tab", "Panes", "ctrl+shift+tab", "mod+shift+tab", "In Kode"),
    Command { yields: Yields::Both, ..each("tab.back", "Back to where you were", "Panes", "ctrl+-", "alt+left", "In Kode") },
    Command { yields: Yields::Both, ..each("tab.forward", "Forward again", "Panes", "ctrl+shift+-", "alt+right", "In Kode") },
    same("pane.next", "Focus the next pane", "Panes", "mod+alt+right", "More than one pane"),
    same("pane.previous", "Focus the previous pane", "Panes", "mod+alt+left", "More than one pane"),
    each("pane.terminal", "New terminal tab", "Panes", "ctrl+shift+`", "mod+shift+`", "In Kode"),
    same("pane.browser", "New browser tab", "Panes", "mod+shift+b", "In Kode"),
    editors("kode.newChat", "New thread", "Kode", "mod+shift+o", "In Kode, not in the editor"),
    same("kode.importSession", "Import a session or chat", "Kode", "mod+shift+i", "Always"),
    same("kode.snapshot", "Snapshot the screen into a new thread", "Kode", "mod+shift+2", "In Kode, with Snapshots on"),
    same("kode.reopenTab", "Reopen closed tab", "Kode", "mod+shift+t", "In Kode"),
    same("kode.closeTab", "Close file or tab", "Kode", "mod+w", "A file or tab is open"),
    both("nav.back", "Back", "Navigation", "mod+[", "Not in the editor or terminal"),
    both("nav.forward", "Forward", "Navigation", "mod+]", "Not in the editor or terminal"),
    editors("thread.next", "Next thread", "Threads", "mod+shift+]", "Not in the editor"),
    editors("thread.previous", "Previous thread", "Threads", "mod+shift+[", "Not in the editor"),
    editors("thread.pin", "Pin or unpin thread", "Threads", "mod+shift+p", "A thread is open, not in the editor"),
    same("thread.jump1", "Jump to thread 1", "Threads", "mod+1", "Always"),
    same("thread.jump2", "Jump to thread 2", "Threads", "mod+2", "Always"),
    same("thread.jump3", "Jump to thread 3", "Threads", "mod+3", "Always"),
    same("thread.jump4", "Jump to thread 4", "Threads", "mod+4", "Always"),
    same("thread.jump5", "Jump to thread 5", "Threads", "mod+5", "Always"),
    same("thread.jump6", "Jump to thread 6", "Threads", "mod+6", "Always"),
    same("thread.jump7", "Jump to thread 7", "Threads", "mod+7", "Always"),
    same("thread.jump8", "Jump to thread 8", "Threads", "mod+8", "Always"),
    same("thread.jump9", "Jump to thread 9", "Threads", "mod+9", "Always"),
    editors("composer.modelPicker", "Open the model picker", "Composer", "mod+shift+m", "Composer visible, not in the editor"),
    editors("composer.dictate", "Dictate a message", "Composer", "mod+shift+d", "Composer visible, not in the editor"),
    editors("usage.open", "Open usage", "Usage", "mod+u", "Not in the editor"),
    same("appearance.cycle", "Cycle theme (System, Light, Dark)", "Appearance", "mod+alt+shift+a", "Always"),
];

impl Command {
    pub fn usual(&self) -> &'static str { if MAC { self.mac } else { self.rest } }
}

thread_local! {
    static OWN: RefCell<BTreeMap<String, String>> = RefCell::default();
    static HELD: RefCell<ModifiersState> = RefCell::default();
    /// A key from the Edit menu is on its way to what has the keyboard.
    static HANDED_ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// While new keys are being recorded, none of them do anything.
    static PAUSED: RefCell<bool> = const { RefCell::new(false) };
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

fn tell(what: Do) { WORK.with_borrow(|work| if let Some(work) = work { let _ = work.send(work::Event::Do(what)); }) }

/// The keys of a command now; empty when it has none.
pub fn keys_of(command: &Command) -> String { OWN.with_borrow(|own| own.get(command.id).cloned()).unwrap_or_else(|| command.usual().into()) }

/// "mod+shift+k" → "⌘", "⇧", "K" (or Ctrl and Shift on other systems).
fn signs(keys: &str) -> Vec<String> {
    let part = |part: &str| match part {
        "mod" => if MAC { "⌘" } else { "Ctrl" }.to_string(),
        "ctrl" => if MAC { "⌃" } else { "Ctrl" }.into(),
        "alt" => if MAC { "⌥" } else { "Alt" }.into(),
        "shift" => if MAC { "⇧" } else { "Shift" }.into(),
        "left" => "←".into(), "right" => "→".into(), "up" => "↑".into(), "down" => "↓".into(),
        other => { let mut letters = other.chars(); letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default() }
    };
    keys.split('+').filter(|one| !one.is_empty()).map(part).collect()
}

/// The same in one piece: "⌘⇧K", or "Ctrl+Shift+K".
pub fn label(keys: &str) -> String { signs(keys).join(if MAC { "" } else { "+" }) }

/// For a menu: the keys of the command with this id, as you'd read them.
pub fn hint(id: &str) -> String { COMMANDS.iter().find(|one| one.id == id).map(|one| label(&keys_of(one))).unwrap_or_default() }

fn set(window: &MainWindow, id: &str, keys: Option<String>) {
    OWN.with_borrow_mut(|own| {
        let usual = COMMANDS.iter().find(|one| one.id == id).map(Command::usual);
        match keys.filter(|keys| Some(keys.as_str()) != usual) { Some(keys) => { own.insert(id.into(), keys); } None => { own.remove(id); } }
        if let Ok(text) = serde_json::to_string(own) { engine::device::store().set(STORE, text); }
    });
    show(window);
}

fn reset(window: &MainWindow) {
    OWN.with_borrow_mut(BTreeMap::clear);
    engine::device::store().set(STORE, "{}".into());
    show(window);
}

fn pause(window: &MainWindow, on: bool) { PAUSED.set(on); show(window); }

fn slint_keys(keys: &str) -> Keys {
    let parts = keys.split('+').map(|part| match part {
        // On a Mac, Slint calls ⌘ Control and ⌃ Meta.
        "mod" => "Control", "ctrl" => if MAC { "Meta" } else { "Control" }, "alt" => "Alt", "shift" => "Shift",
        "left" => "LeftArrow", "right" => "RightArrow", "up" => "UpArrow", "down" => "DownArrow",
        "tab" => "Tab", "enter" => "Return", "space" => " ", "escape" => "Escape", "backspace" => "Backspace", "delete" => "Delete",
        other => other,
    });
    Keys::from_parts(parts).unwrap_or_default()
}

/// The menu bar shows your keys.
fn show(window: &MainWindow) {
    let menu = window.global::<MenuKeys>();
    let paused = PAUSED.with_borrow(|paused| *paused);
    let of = |id: &str| if paused { Keys::default() } else { COMMANDS.iter().find(|one| one.id == id).map(|one| slint_keys(&keys_of(one))).unwrap_or_default() };
    menu.set_new_thread(of("kode.newChat"));
    menu.set_new_terminal(of("pane.terminal"));
    menu.set_new_browser(of("pane.browser"));
    menu.set_import_session(of("kode.importSession"));
    menu.set_reopen(of("kode.reopenTab"));
    menu.set_close_tab(of("kode.closeTab"));
    menu.set_settings(of("app.settings"));
    menu.set_palette(of("app.commandPalette"));
    menu.set_sidebar(of("app.sidebar"));
    menu.set_panel(of("app.panel"));
    menu.set_terminal(of("app.terminal"));
    menu.set_split_right(of("pane.splitRight"));
    menu.set_split_down(of("pane.splitDown"));
    menu.set_cycle_theme(of("appearance.cycle"));
    menu.set_go_to_file(of("file.goTo"));
    menu.set_next_thread(of("thread.next"));
    menu.set_previous_thread(of("thread.previous"));
    menu.set_pin_thread(of("thread.pin"));
    menu.set_choose_model(of("composer.modelPicker"));
    menu.set_dictate(of("composer.dictate"));
    menu.set_usage(of("usage.open"));
    menu.set_version(menu.get_version() + 1);
    list(window);
}

/// Keys that belong to what you type in. They can't be changed.
const FIXED: &[(&str, &[(&[&str], &str, &str)])] = &[
    ("Composer", &[
        (&["Enter"], "Send (or new line, if ⌘ Enter sends)", ""),
        (&["⌘", "Enter"], "Send, or save an edited message", ""),
        (&["⇧", "Enter"], "New line", ""),
    ]),
    ("Editor", &[
        (&["⌘", "S"], "Save", ""), (&["⌥", "⌘", "S"], "Save all", ""), (&["⌘", "Z"], "Undo (⇧⌘Z to redo)", ""), (&["⌘", "F"], "Find", ""),
        (if MAC { &["⌥", "⌘", "F"] } else { &["⌘", "H"] }, "Replace", ""), (&["⌘", "/"], "Comment lines", ""), (&["⌘", "D"], "Select the next match", ""), (&["⇧", "⌘", "L"], "Select every match", ""),
        (&["⌥", "↑"], "Move line up (⌥↓ down, add ⇧ to copy)", ""), (&["⇧", "⌘", "K"], "Delete line", ""), (&["⇧", "⌥", "F"], "Format document", ""), (&["⇧", "⌘", "P"], "All editor commands", ""), (&["⇧", "⌘", "M"], "Problems", ""),
    ]),
    ("Settings", &[(&["Esc"], "Close settings, menus and dialogs", "Always")]),
];

const HELD_NAMES: [(&str, &str); 4] = [("⌘", "Ctrl"), ("⌃", "Ctrl"), ("⌥", "Alt"), ("⇧", "Shift")];

/// Keys written the Mac way, as this system names them.
fn named(keys: &[&str]) -> Vec<String> {
    if MAC { return keys.iter().map(|key| key.to_string()).collect() }
    let mut all: Vec<String> = Vec::new();
    for (sign, name) in HELD_NAMES { if keys.contains(&sign) && !all.iter().any(|one| one == name) { all.push(name.into()); } }
    all.extend(keys.iter().filter(|key| !HELD_NAMES.iter().any(|(sign, _)| sign == *key)).map(|key| key.to_string()));
    all
}

/// Key signs inside a sentence: "Undo (⌘Z)" → "Undo (Ctrl+Z)".
fn worded(text: &str) -> String {
    if MAC { return text.into() }
    let (mut out, mut held) = (String::new(), Vec::new());
    for letter in text.chars() {
        match HELD_NAMES.iter().find(|(sign, _)| sign.starts_with(letter)) {
            Some((_, name)) => held.push(*name),
            None => {
                if !held.is_empty() {
                    // In the order they are said, whatever order they were written in.
                    let all: Vec<&str> = ["Ctrl", "Alt", "Shift"].into_iter().filter(|name| held.contains(name)).collect();
                    out += &all.join("+");
                    if !letter.is_whitespace() { out.push('+'); }
                    held.clear();
                }
                out.push(letter);
            }
        }
    }
    out
}

thread_local!(static WORDS: RefCell<String> = RefCell::default());

/// The list in Settings → Keyboard shortcuts.
fn list(window: &MainWindow) {
    let menu = window.global::<MenuKeys>();
    let words = WORDS.with_borrow(|words| words.trim().to_lowercase());
    let fits = |text: String| words.is_empty() || text.to_lowercase().contains(&words);
    let strings = |keys: Vec<String>| super::model(keys.into_iter().map(slint::SharedString::from));
    let fixed: Vec<String> = FIXED.iter().flat_map(|(_, all)| all.iter()).map(|(keys, ..)| { let mut keys = named(keys); keys.sort(); keys.join("+") }).collect();
    let mut groups: Vec<(String, Vec<KeyLine>)> = Vec::new();
    for command in COMMANDS {
        let keys = keys_of(command);
        let signs = signs(&keys);
        if !fits(format!("{} {} {} {}", command.group, command.label, command.when, signs.join(" "))) { continue }
        let clash = { let mut sorted = signs.clone(); sorted.sort(); fixed.contains(&sorted.join("+")) };
        let line = KeyLine { id: command.id.into(), label: command.label.into(), when: if command.when == "Always" { "" } else { command.when }.into(), changed: keys != command.usual(), clash, fixed: false, keys: strings(signs) };
        match groups.iter_mut().find(|(title, _)| title == command.group) { Some((_, lines)) => lines.push(line), None => groups.push((command.group.into(), vec![line])) }
    }
    for (title, all) in FIXED {
        let lines: Vec<KeyLine> = all.iter().filter(|(keys, label, when)| fits(format!("{title} {} {when} {}", worded(label), named(keys).join(" "))))
            .map(|(keys, label, _)| KeyLine { label: worded(label).into(), keys: strings(named(keys)), fixed: true, ..KeyLine::default() }).collect();
        if !lines.is_empty() { groups.push((title.to_string(), lines)); }
    }
    menu.set_groups(super::model(groups.into_iter().map(|(title, lines)| KeyGroup { title: title.into(), lines: super::model(lines) })));
    menu.set_any_changed(COMMANDS.iter().any(|one| keys_of(one) != one.usual()));
}

/// Keys were pressed for the command being changed.
fn recorded(window: &MainWindow, keys: &str) {
    let menu = window.global::<MenuKeys>();
    let id = menu.get_recording().to_string();
    if keys == "escape" { menu.invoke_record("".into()); return }
    if !keys.contains('+') {
        menu.set_warning(if MAC { "Use at least one modifier (⌘, ⌃, ⌥ or ⇧) so typing isn't affected." } else { "Use at least one of Ctrl, Alt and Shift so typing isn't affected." }.into());
        return;
    }
    let others: Vec<&Command> = COMMANDS.iter().filter(|one| one.id != id && keys_of(one) == keys).collect();
    for other in &others { set(window, other.id, Some(String::new())); }
    let warning = others.first().map(|one| format!("Moved from \"{}\", which now has none.", one.label)).unwrap_or_default();
    set(window, &id, Some(keys.into()));
    menu.invoke_record("".into());
    menu.set_warning(warning.into());
}

/// Where you were: a screen, and the thread or chat on it.
#[derive(Clone, PartialEq)]
struct Place { page: Page, chat: String }

#[derive(Default)]
struct Trail { back: Vec<Place>, forward: Vec<Place>, now: Option<Place>, going: bool }

thread_local!(static TRAIL: RefCell<Trail> = RefCell::default());

fn moved(window: &MainWindow) {
    let app = window.global::<App>();
    let page = app.get_page();
    super::speech::chat(window, if page == Page::Chat { app.get_chat() } else { "-".into() }.as_str());
    let place = Place { page, chat: match page { Page::Work => window.global::<Work>().get_chat(), Page::Chat => app.get_chat(), _ => Default::default() }.into() };
    TRAIL.with_borrow_mut(|trail| {
        if trail.now.as_ref() == Some(&place) { return }
        if !trail.going && let Some(before) = trail.now.take() {
            trail.back.push(before);
            let extra = trail.back.len().saturating_sub(50);
            trail.back.drain(..extra);
            trail.forward.clear();
        }
        // Going somewhere can take a moment: the screen first, then its thread.
        trail.now = Some(place);
    });
    arrows(window);
}

fn arrows(window: &MainWindow) {
    let app = window.global::<App>();
    TRAIL.with_borrow(|trail| { app.set_back(!trail.back.is_empty()); app.set_forward(!trail.forward.is_empty()); });
}

fn go(window: &MainWindow, back: bool) {
    let app = window.global::<App>();
    let Some(to) = TRAIL.with_borrow_mut(|trail| {
        // One that was deleted since is skipped.
        let usable = |place: &Place| place.chat.is_empty() || match place.page { Page::Work => super::work::pin_of(&place.chat).is_some(), _ => super::knows(&place.chat) };
        let to = loop { let to = if back { trail.back.pop() } else { trail.forward.pop() }?; if usable(&to) { break to } };
        if let Some(now) = trail.now.replace(to.clone()) { if back { trail.forward.push(now) } else { trail.back.push(now) } }
        trail.going = true;
        Some(to)
    }) else { return };
    app.set_over(Over::None);
    app.set_page(to.page);
    if !to.chat.is_empty() {
        match to.page { Page::Work => tell(Do::Open(to.chat)), Page::Chat => app.invoke_open(to.chat.into()), _ => {} }
    }
    // What changes on the way there is not a place of its own.
    slint::Timer::single_shot(std::time::Duration::from_millis(400), || TRAIL.with_borrow_mut(|trail| trail.going = false));
    arrows(window);
}

const ZOOM: [f32; 9] = [0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75];
/// Settings → Appearance → Text size: small, default, large.
const TEXT: [f32; 3] = [0.92, 1.0, 1.08];
thread_local!(static SCALE: RefCell<(f32, usize)> = const { RefCell::new((1.0, 1)) });

/// How much bigger than its usual size everything is.
fn bigger() -> f32 { SCALE.with_borrow(|(zoom, text)| zoom * TEXT[*text]) }

/// Draws everything bigger or smaller, by telling the window its screen is that much finer.
pub fn rescale(window: &MainWindow) {
    use slint::platform::WindowEvent;
    use slint::winit_030::WinitWindowAccessor;
    let Some((screen, size)) = window.window().with_winit_window(|window| (window.scale_factor() as f32, window.inner_size())) else { return };
    let scale = screen * bigger();
    if (window.window().scale_factor() - scale).abs() < 0.001 { return }
    window.window().dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: scale });
    window.window().dispatch_event(WindowEvent::Resized { size: slint::LogicalSize::new(size.width as f32 / scale, size.height as f32 / scale) });
}

pub fn text_size(window: &MainWindow, size: i32) {
    SCALE.with_borrow_mut(|scale| scale.1 = size.clamp(0, 2) as usize);
    rescale(window);
}

fn zoom(window: &MainWindow, way: i32) {
    SCALE.with_borrow_mut(|(zoom, _)| *zoom = match way {
        1 => ZOOM.into_iter().find(|step| *step > *zoom + 0.001).unwrap_or(*zoom),
        -1 => ZOOM.into_iter().rev().find(|step| *step < *zoom - 0.001).unwrap_or(*zoom),
        _ => 1.0,
    });
    rescale(window);
}

/// The docs once there are some.
fn help() -> &'static str { Some(crate::links::to("docs")).filter(|docs| !docs.is_empty()).unwrap_or(crate::links::to("website")) }

/// What only the menu bar does.
fn chosen(window: &MainWindow, id: &str) {
    let (app, work) = (window.global::<App>(), window.global::<Work>());
    let settings = |page| super::settings::open(window, page);
    match id {
        "new-chat" => { app.set_over(Over::None); if app.get_page() == Page::Work { tell(Do::Start(String::new())) } else { app.set_page(Page::Chat); app.invoke_new_chat("".into()); } }
        "open-project" => { app.set_over(Over::None); app.set_page(Page::Work); work.invoke_add_project(); }
        "close-window" => window.window().dispatch_event(slint::platform::WindowEvent::CloseRequested),
        "quit" => super::tray::leave(window),
        "agents" => settings("providers"),
        "about" => app.set_over(Over::About),
        "update" => app.invoke_look_for_update(),
        "restart" => app.invoke_restart(),
        "onboarding" => super::welcome::ask(window),
        "shortcuts" => settings("shortcuts"),
        "zoom-in" => zoom(window, 1),
        "zoom-out" => zoom(window, -1),
        "zoom-reset" => zoom(window, 0),
        "fullscreen" => window.window().set_fullscreen(!window.window().is_fullscreen()),
        "minimize" => window.window().set_minimized(true),
        "maximize" => window.window().set_maximized(!window.window().is_maximized()),
        "changes" | "review" => { app.set_over(Over::None); app.set_page(Page::Work); work.set_panel(true); work.invoke_open_panel(if id == "review" { PanelTab::Review } else { PanelTab::Changes }); }
        "help" => app.invoke_open_link(help().into()),
        "whats-new" => app.invoke_open_link(crate::links::to("changelog").into()),
        "report" => app.invoke_open_link(crate::links::to("feedback").into()),
        _ => {}
    }
}

/// The pane with the code editor that has the keyboard.
fn editor(window: &MainWindow) -> Option<String> { files::typing_in(window) }
fn in_terminal(window: &MainWindow) -> bool { window.global::<Terminals>().get_typing() }

/// False when there was nothing to do.
pub fn run(window: &MainWindow, id: &str) -> bool {
    let (app, work) = (window.global::<App>(), window.global::<Work>());
    if app.get_gate() != kontinue_ui::Gate::In { return false }
    let on_screen = app.get_page() == Page::Work;
    let pane = super::work::front_pane();
    match id {
        "app.commandPalette" => app.set_over(if app.get_over() == Over::Palette { Over::None } else { Over::Palette }),
        "file.goTo" if on_screen && !work.get_root().is_empty() => super::quick::open(window),
        "app.settings" => { app.set_over(Over::None); app.set_page(if app.get_page() == Page::Settings { Page::Work } else { Page::Settings }); }
        "app.sidebar" => app.set_sidebar(!app.get_sidebar()),
        "app.panel" if on_screen => work.set_panel(!work.get_panel()),
        "app.terminal" if on_screen => super::terminals::toggle(window, !work.get_terminal()),
        "pane.splitRight" | "pane.splitDown" if on_screen => tell(Do::Split { pane, down: id == "pane.splitDown" }),
        "tab.next" | "tab.previous" if on_screen => tell(Do::Cycle(if id == "tab.next" { 1 } else { -1 })),
        "tab.back" | "tab.forward" if on_screen => tell(Do::Revisit(if id == "tab.back" { -1 } else { 1 })),
        "pane.next" | "pane.previous" if on_screen => tell(Do::StepPane(if id == "pane.next" { 1 } else { -1 })),
        "pane.terminal" if on_screen => tell(Do::Terminal { pane, name: "Terminal".into(), command: None, logo: None }),
        "pane.browser" if on_screen => super::web::new_page(window, &pane),
        "kode.newChat" if on_screen => tell(Do::Start(String::new())),
        "kode.importSession" => app.set_over(Over::Import),
        "kode.snapshot" => super::snapshot::open(window),
        "kode.reopenTab" if on_screen => tell(Do::Reopen),
        "kode.closeTab" if on_screen => {
            let Some(tab) = super::work::closable(&pane) else { return false };
            super::menus::close(window, vec![tab.clone()], Do::CloseTab(tab), &tell);
        }
        "nav.back" if app.get_back() => app.invoke_go(true),
        "nav.forward" if app.get_forward() => app.invoke_go(false),
        "thread.next" | "thread.previous" => { app.set_page(Page::Work); tell(Do::StepThread(if id == "thread.next" { 1 } else { -1 })) }
        "thread.pin" if on_screen => {
            let Some((chat, pinned)) = super::work::pin_of(&work.get_chat()) else { return false };
            if pinned && app.get_ask_unpin() {
                super::confirm(window, super::Question { title: "Unpin this thread?".into(), action: "Unpin".into(), ..Default::default() }, move |_| tell(Do::Pin { chat, pinned: false }));
            } else { tell(Do::Pin { chat, pinned: !pinned }); }
        }
        // In the model picker, the numbers pick a model.
        id if id.starts_with("thread.jump") && app.get_over() == Over::None => {
            app.set_page(Page::Work);
            tell(Do::JumpThread(id[11..].parse().unwrap_or(1)));
        }
        "composer.modelPicker" if on_screen => work.set_ask_model(work.get_ask_model() + 1),
        "composer.modelPicker" if app.get_page() == Page::Chat => app.set_ask_model(app.get_ask_model() + 1),
        "composer.dictate" if on_screen || app.get_page() == Page::Chat => { let speech = window.global::<super::Speech>(); speech.set_asked(speech.get_asked() + 1); }
        "usage.open" => super::settings::open(window, "usage"),
        "appearance.cycle" => app.invoke_set_theme((window.global::<super::Theme>().get_mode() + 1) % 3),
        _ => return false,
    }
    true
}

/// "mod+shift+k" for a key press; None for a lone modifier.
fn name(event: &KeyEvent, held: ModifiersState) -> Option<String> {
    let by_place = match event.physical_key {
        PhysicalKey::Code(code) => {
            let text = format!("{code:?}");
            match code {
                KeyCode::BracketLeft => Some("[".into()), KeyCode::BracketRight => Some("]".into()), KeyCode::Comma => Some(",".into()), KeyCode::Period => Some(".".into()), KeyCode::Slash => Some("/".into()),
                KeyCode::Minus => Some("-".into()), KeyCode::Equal => Some("=".into()), KeyCode::Semicolon => Some(";".into()), KeyCode::Quote => Some("'".into()), KeyCode::Backquote => Some("`".into()), KeyCode::Backslash => Some("\\".into()),
                _ => text.strip_prefix("Digit").or(text.strip_prefix("Key")).map(str::to_lowercase),
            }
        }
        _ => None,
    };
    let key = by_place.or_else(|| match &event.logical_key {
        Logical::Named(NamedKey::Super | NamedKey::Control | NamedKey::Alt | NamedKey::Shift | NamedKey::Meta | NamedKey::Fn | NamedKey::CapsLock) => None,
        Logical::Named(NamedKey::Space) => Some("space".into()),
        Logical::Named(named) => { let name = format!("{named:?}").to_lowercase(); Some(name.strip_prefix("arrow").map(str::to_string).unwrap_or(name)) }
        Logical::Character(text) => Some(text.to_lowercase()),
        _ => None,
    })?;
    let mut parts = Vec::new();
    if if MAC { held.super_key() } else { held.control_key() } { parts.push("mod"); }
    if MAC && held.control_key() { parts.push("ctrl"); }
    if held.alt_key() { parts.push("alt"); }
    if held.shift_key() { parts.push("shift"); }
    parts.push(&key);
    Some(parts.join("+"))
}

pub fn held(now: ModifiersState) { HELD.set(now); }

/// Whether the extra key of [`HANDED_ON`] is really held, for what looks at it.
pub fn other(held: bool) -> bool { held && !HANDED_ON.get() }

/// A key press, before anything in the window gets it. True when it was a shortcut.
pub fn pressed(window: &MainWindow, event: &KeyEvent) -> bool {
    if event.state != ElementState::Pressed { return false }
    let Some(keys) = name(event, HELD.with_borrow(|held| *held)) else { return false };
    if PAUSED.with_borrow(|paused| *paused) {
        window.global::<MenuKeys>().invoke_recorded(keys.into());
        return true;
    }
    // Single keys stay with what you type in.
    if !keys.contains('+') { return false }
    let (editor, terminal) = (editor(window).is_some(), in_terminal(window));
    for command in COMMANDS.iter().filter(|one| keys_of(one) == keys) {
        if command.yields == Yields::Both && (editor || terminal) { return false }
        if command.yields == Yields::Editor && editor && keys == command.usual() { return false }
        if run(window, command.id) { return true }
    }
    false
}

/// Picked in the menu bar, or its keys pressed: on a Mac those get here first.
fn picked(window: &MainWindow, id: &str) {
    let app = window.global::<App>();
    if let Some(command) = COMMANDS.iter().find(|one| one.id == id && one.yields == Yields::Editor && keys_of(one) == one.usual()) {
        let held = HELD.with_borrow(|held| *held);
        // The editor has a use of its own for these keys.
        if let Some(pane) = editor(window).filter(|_| held.super_key() || held.control_key()) {
            let last = command.usual().rsplit('+').next().unwrap_or_default();
            files::pass(window, &pane, last, held.shift_key(), held.alt_key());
            return;
        }
    }
    if id == "kode.closeTab" { if !run(window, id) { let _ = window.hide(); } return }
    if id == "app.settings" { app.set_over(Over::None); app.set_page(Page::Settings); return }
    const IN_KODE: [&str; 9] = ["kode.newChat", "kode.reopenTab", "file.goTo", "pane.terminal", "pane.browser", "pane.splitRight", "pane.splitDown", "app.terminal", "app.panel"];
    if IN_KODE.contains(&id) && app.get_page() != Page::Work { app.set_over(Over::None); app.set_page(Page::Work); }
    run(window, id);
}

pub fn wire(window: &MainWindow, work: UnboundedSender<work::Event>) {
    WORK.set(Some(work));
    OWN.set(engine::device::store().json(STORE));
    show(window);
    let menu = window.global::<MenuKeys>();
    let weak = window.as_weak();
    menu.on_hint(|id, _| hint(&id).into());
    menu.on_run(move |id| if let Some(window) = weak.upgrade() { picked(&window, &id) });
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            menu.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_menu, |window, id| chosen(&window, &id));
    on!(on_moved, |window| moved(&window));
    on!(on_search, |window, words| { WORDS.set(words.into()); list(&window) });
    on!(on_recorded, |window, keys| recorded(&window, &keys));
    on!(on_reset, |window, id| set(&window, &id, None));
    on!(on_reset_all, |window| reset(&window));
    on!(on_record, |window, id| {
        let menu = window.global::<MenuKeys>();
        if !id.is_empty() { menu.set_warning("".into()); }
        pause(&window, !id.is_empty());
        menu.set_recording(id);
    });
    let weak = window.as_weak();
    window.global::<App>().on_go(move |back| if let Some(window) = weak.upgrade() { go(&window, back) });
    let weak = window.as_weak();
    // The editor's own commands, for the file in front.
    menu.on_edit(move |what| if let Some(window) = weak.upgrade().filter(|window| window.global::<App>().get_page() == Page::Work) {
        files::run(&window, &super::work::front_pane(), &what);
    });
    presses(window);
}

/// The Edit menu does what its keys do.
fn presses(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<MenuKeys>().on_press(move |key, shift| if let Some(window) = weak.upgrade() {
        use slint::platform::{Key, WindowEvent};
        // A web page that has the keyboard does it itself.
        if crate::web::edit(match (key.to_lowercase().as_str(), shift) { ("z", false) => "undo", ("z", true) => "redo", ("x", _) => "cut", ("c", _) => "copy", ("v", _) => "paste", ("a", _) => "all", _ => "other" }) { return }
        let press = |text: slint::SharedString| window.window().dispatch_event(WindowEvent::KeyPressed { text });
        let release = |text: slint::SharedString| window.window().dispatch_event(WindowEvent::KeyReleased { text });
        // The menu looks at every key before what has the keyboard does, and would
        // take this one again: ⌘C, ⌘V and ⌘A then do nothing anywhere. With one
        // more key held it is no longer the menu's; text fields don't mind.
        HANDED_ON.set(true);
        press(Key::Meta.into());
        press(Key::Control.into());
        if shift { press(Key::Shift.into()); }
        press(key.clone());
        release(key);
        HANDED_ON.set(false);
        // They may still be held, from the keys that got us here.
        let held = HELD.with_borrow(|held| *held);
        if !held.control_key() { release(Key::Meta.into()); }
        let (main, up) = (if MAC { held.super_key() } else { held.control_key() }, held.shift_key());
        if shift && !up { release(Key::Shift.into()); }
        if !main { release(Key::Control.into()); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu bar takes these keys before anything in the window does, and has to
    /// hand them on. Once it took them back itself, and nobody could copy or paste.
    #[test]
    fn the_edit_menus_keys_reach_what_you_type_in() {
        use slint::{LogicalPosition, LogicalSize, platform::{Key, PointerEventButton, WindowEvent}};
        // A window without a screen, with a clipboard of its own.
        i_slint_backend_testing::init_no_event_loop();
        let window = MainWindow::new().unwrap();
        window.global::<kontinue_ui::Theme>().set_overlay(true);
        presses(&window);
        let app = window.global::<App>();
        app.set_gate(kontinue_ui::Gate::In);
        app.set_page(Page::Chat);
        window.show().unwrap();
        window.window().dispatch_event(WindowEvent::Resized { size: LogicalSize::new(1360.0, 860.0) });
        let on = |event| window.window().dispatch_event(event);
        let field = i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Message").next().expect("a message box");
        let (corner, size) = (field.absolute_position(), field.size());
        let (position, button) = (LogicalPosition::new(corner.x + size.width / 2.0, corner.y + size.height / 2.0), PointerEventButton::Left);
        on(WindowEvent::PointerPressed { position, button });
        on(WindowEvent::PointerReleased { position, button });
        let stroke = |text: slint::SharedString| { on(WindowEvent::KeyPressed { text: text.clone() }); on(WindowEvent::KeyReleased { text }); };
        // Through the window, as on Windows and Linux; and from the Mac's own menu bar.
        let by_key = |key: &str| { on(WindowEvent::KeyPressed { text: Key::Control.into() }); stroke(key.into()); on(WindowEvent::KeyReleased { text: Key::Control.into() }); };
        let by_menu = |key: &str| window.global::<MenuKeys>().invoke_press(key.into(), false);
        for press in [&by_key as &dyn Fn(&str), &by_menu] {
            app.set_draft("".into());
            for letter in "one".chars() { stroke(letter.into()); }
            assert_eq!(app.get_draft(), "one");
            press("a");
            press("x");
            assert_eq!(app.get_draft(), "", "select all, then cut");
            press("v");
            press("v");
            assert_eq!(app.get_draft(), "oneone", "paste, twice");
            press("a");
            press("c");
            stroke("z".into());
            assert_eq!(app.get_draft(), "z", "typing over what is selected, with no key left held");
            press("v");
            assert_eq!(app.get_draft(), "zoneone", "copy, then paste");
            press("z");
            // Slint takes back typing and a paste right after it as one step.
            assert_ne!(app.get_draft(), "zoneone", "undo");
        }
    }

    #[test]
    fn every_command_has_keys_the_menu_can_show() {
        for command in COMMANDS {
            for keys in [command.mac, command.rest] { assert_ne!(slint_keys(keys), Keys::default(), "{} {keys}", command.id); }
        }
        let ids: std::collections::HashSet<_> = COMMANDS.iter().map(|one| one.id).collect();
        assert_eq!(ids.len(), COMMANDS.len());
        assert_eq!(label("mod+shift+k"), if MAC { "⌘⇧K" } else { "Ctrl+Shift+K" });
    }
}
