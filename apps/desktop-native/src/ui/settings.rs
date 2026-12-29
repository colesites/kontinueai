// Settings: draws the pages of src/prefs and does what you touch on them.
// Rows change in place, so a field you type in keeps its text and its caret.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use engine::device::settings;
use kontinue_ui::{SetButton, SetCard, SetGroup, SetKind, SetNav, SetPart, SetRow, SetSwitch, Sets};
use serde_json::{Map, Value, json};
use slint::{Color, ComponentHandle, Image, Model as _, ModelRc, VecModel, Weak};
use tokio::sync::mpsc::UnboundedSender;
use tokio::task::JoinHandle;

use super::menus::{self, List, chosen as marked, item, plain, rule};
use super::work::{DESK, Desk};
use super::{App, Icons, MainWindow, MenuLineItem, Over, Page, Question, Theme, Work, confirm, model, open_link};
use crate::backend::Data;
use crate::core::Command;
use crate::personal::{Memory, Personal};
use crate::work::view::Composer;
use crate::prefs::facts::{self, Job, MEASURED};
use crate::prefs::{self, Ask, Card, Fact, Facts, Kind, Row, Toggle, Tone, agents};
use crate::work::{self, Do};
use crate::{side, when};

/// The model picker opened for a setting: "set:defaultKodeModel".
pub const PICKS: &str = "set:";
/// Colours to tell accounts apart.
const COLORS: [(&str, &str); 8] = [("Blue", "#62aeff"), ("Green", "#4fc587"), ("Yellow", "#f2b84b"), ("Orange", "#e07a5f"), ("Red", "#f26d6d"), ("Pink", "#ec7fb5"), ("Purple", "#a78bfa"), ("Teal", "#3fb6a8")];

struct Drawn { card: Card, rows: Rc<VecModel<SetRow>> }

#[derive(Default)]
struct Open {
    facts: Facts,
    page: &'static str,
    cards: Rc<VecModel<SetCard>>,
    drawn: Vec<Drawn>,
    follow: Vec<JoinHandle<()>>,
    data: Option<Arc<dyn Data>>,
    /// A new model's name, typed beside its id.
    model_name: String,
    next_draft: u32,
}

/// Ways to the rest of the app.
struct Ways { app: tauri::AppHandle, work: UnboundedSender<work::Event>, side: UnboundedSender<side::Event>, core: Box<dyn Fn(Command)> }

thread_local! {
    static OPEN: RefCell<Open> = RefCell::default();
    static WAYS: RefCell<Option<Ways>> = const { RefCell::new(None) };
    static DUE: Cell<bool> = const { Cell::new(false) };
    static TICK: slint::Timer = slint::Timer::default();
}

fn ways<T>(with: impl FnOnce(&Ways) -> T) -> Option<T> { WAYS.with_borrow(|ways| ways.as_ref().map(with)) }

// ── Drawing ─────────────────────────────────────────────────────────────────

fn ink(rgb: u32) -> Color { Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8) }

fn tone(tone: Tone) -> i32 { match tone { Tone::Plain => 0, Tone::Careful => 1, Tone::Good => 2, Tone::Bad => 3, Tone::Faint => 4 } }

/// Icons by the name the pages give them.
pub fn icon(icons: &Icons, name: &str) -> Image {
    match name {
        "home" => icons.get_home(), "bot" => icons.get_bot(), "personal" => icons.get_personal(), "research" => icons.get_research(), "puzzle" => icons.get_puzzle(), "due" => icons.get_due(),
        "devices" => icons.get_devices(), "plug" => icons.get_plug(), "branch" => icons.get_branch(), "terminal" => icons.get_terminal(), "hard-drive" => icons.get_hard_drive(),
        "snapshot" => icons.get_snapshot(), "looks" => icons.get_looks(), "bell" => icons.get_bell(), "keyboard" => icons.get_keyboard(), "archive" => icons.get_archive(),
        "usage" => icons.get_usage(), "account" => icons.get_account(), "outside" => icons.get_outside(), "speak" => icons.get_speak(), "trash" => icons.get_delete(), "reload" => icons.get_again(),
        "add" => icons.get_add(), "close" => icons.get_close(), "copy" => icons.get_copy(), "check" => icons.get_check(), "leave" => icons.get_leave(), "warning" => icons.get_warning(),
        "code-xml" => icons.get_code(), "megaphone" => icons.get_megaphone(), "calendar-check" => icons.get_calendar_check(), "pull" => icons.get_pull(), "folder-open" => icons.get_folder_open(),
        "laptop" => icons.get_system(), "monitor" => icons.get_monitor(), "steps" => icons.get_steps(), "edit" => icons.get_edit(), "fast" => icons.get_bolt(), "locked" => icons.get_locked(),
        "reset" => icons.get_reset(),
        _ => Image::default(),
    }
}

fn button(icons: &Icons, from: &prefs::Button) -> SetButton {
    SetButton {
        id: from.id.as_str().into(), text: from.text.as_str().into(), icon: icon(icons, from.icon), has_icon: !from.icon.is_empty(), outside: from.icon == "outside" && !from.text.is_empty(), danger: from.danger, primary: from.primary, off: from.off,
        hint: from.hint.as_str().into(),
    }
}

fn row(icons: &Icons, from: &Row) -> SetRow {
    let words = |text: &str| slint::SharedString::from(text);
    let scan = matches!(from.kind, Kind::Scan);
    // A picker says what it is with a logo, or with an icon.
    let sign = if from.quiet { from.extra.strip_prefix("icon:") } else { None };
    SetRow {
        id: words(&from.id),
        kind: match from.kind {
            Kind::Row => SetKind::Row, Kind::Words => SetKind::Words, Kind::Area => SetKind::Area, Kind::Group => SetKind::Group, Kind::Add => SetKind::Add, Kind::Meter => SetKind::Meter,
            Kind::Part => SetKind::Part, Kind::Shares => SetKind::Shares, Kind::Memory => SetKind::Memory, Kind::Variable => SetKind::Variable, Kind::Key => SetKind::Key, Kind::Task => SetKind::Task,
            Kind::Scan => SetKind::Scan, Kind::Week => SetKind::Week, Kind::Bar => SetKind::Bar, Kind::Person => SetKind::Person, Kind::Themes => SetKind::Themes, Kind::Opens => SetKind::Opens,
            Kind::Head => SetKind::Head, Kind::History => SetKind::History, Kind::Spent => SetKind::Spent, Kind::Update => SetKind::Update, Kind::Plugins => SetKind::Plugins, Kind::Servers => SetKind::Servers,
        },
        label: words(&from.label), note: words(&from.note), mono_label: from.mono_label, mono_note: from.mono_note,
        tag: words(&from.tag), tag_tone: tone(from.tag_tone), tag2: words(&from.tag2),
        about: words(&from.about), about_tone: tone(from.about_tone), mono_about: from.mono_about, short: from.short,
        icon: icon(icons, sign.unwrap_or(from.icon)), has_icon: !from.icon.is_empty(),
        logo: words(&from.logo), bare: from.bare, framed: from.framed,
        accent: from.accent.map(ink).unwrap_or_default(), has_accent: from.accent.is_some(),
        dot: if from.kind == Kind::Week { from.ink as i32 } else { from.dot.map_or(0, tone) }, has_dot: from.dot.is_some(),
        folds: from.folds, open: from.open, opens: from.opens, busy: from.busy,
        said: words(&from.said), said_tone: tone(from.said_tone), mono_said: from.mono_said,
        select: words(&from.select), select_wide: from.select_wide, quiet: from.quiet,
        options: model(from.options.iter().map(|one| words(one))), at: if from.quiet && sign.is_none() { 1 } else { from.at as i32 },
        field: from.field, value: words(if from.quiet && sign.is_none() { &from.extra } else { &from.value }), extra: words(&from.extra), hint: words(&from.hint), wide: from.wide, mono: from.mono, secret: from.secret,
        toggle: match from.toggle { Toggle::None => SetSwitch::None, Toggle::Off => SetSwitch::Off, Toggle::On => SetSwitch::On, Toggle::StuckOff => SetSwitch::StuckOff, Toggle::StuckOn => SetSwitch::StuckOn },
        toggle_label: words(&from.toggle_label),
        buttons: model(from.buttons.iter().map(|one| button(icons, one))),
        share: from.share, ink: ink(from.ink),
        parts: model(from.parts.iter().map(|one| SetPart { name: words(&one.name), said: words(&one.said), from: one.from, share: one.share, ink: ink(one.ink) })),
        numbers: model(from.numbers.iter().copied()), top: from.top,
        picture: if scan { scannable(&from.picture) } else if from.kind == Kind::Person { super::pictures::face(&from.picture) } else { Image::default() },
    }
}

/// A code a phone's camera reads, one pixel per square.
fn scannable(text: &str) -> Image {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M) else { return Image::default() };
    let wide = code.width() as u32;
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(wide, wide);
    for (pixel, dark) in pixels.make_mut_slice().iter_mut().zip(code.to_colors()) {
        let shade = if dark == qrcode::Color::Dark { 0 } else { 255 };
        *pixel = slint::Rgba8Pixel { r: shade, g: shade, b: shade, a: 255 };
    }
    Image::from_rgba8(pixels)
}

fn heading(icons: &Icons, card: &Card, rows: &Rc<VecModel<SetRow>>) -> SetCard {
    SetCard {
        title: card.title.as_str().into(), count: card.count.as_str().into(), actions: model(card.actions.iter().map(|one| button(icons, one))),
        rows: ModelRc::from(rows.clone()), plain: card.plain, wide_gap: card.wide_gap,
    }
}

/// Makes `rows` show `now`. A row that is new, gone or another one is put in or
/// taken out; one that only changed stays the same row.
fn settle(icons: &Icons, rows: &VecModel<SetRow>, was: &mut Vec<Row>, now: &[Row]) {
    let same = |a: &Row, b: &Row| a.id == b.id && a.kind == b.kind;
    for (at, one) in now.iter().enumerate() {
        while was.get(at).is_some_and(|old| !same(old, one)) {
            // Is it further down? Then what is in between has gone.
            if !was[at..].iter().any(|old| same(old, one)) { break }
            was.remove(at);
            rows.remove(at);
        }
        match was.get(at) {
            Some(old) if same(old, one) => if old != one { rows.set_row_data(at, row(icons, one)); was[at] = one.clone(); },
            _ => { rows.insert(at, row(icons, one)); was.insert(at, one.clone()); }
        }
    }
    was.truncate(now.len());
    while rows.row_count() > now.len() { rows.remove(rows.row_count() - 1); }
}

fn draw(window: &MainWindow, open: &mut Open) {
    let sets = window.global::<Sets>();
    let icons = window.global::<Icons>();
    let all = settings::read();
    open.facts.now = when::now();
    let agent = all.providers().into_iter().find(|one| open.page == "providers" && one.id == open.facts.open);
    sets.set_title(agent.as_ref().map_or(prefs::title(open.page), |one| one.label.as_str()).into());
    sets.set_parent(if agent.is_some() { prefs::title(open.page) } else { "" }.into());
    sets.set_restores(open.page == "general");
    sets.set_broad(matches!(open.page, "providers" | "shortcuts"));
    let cards = prefs::page(open.page, &all, &open.facts);
    let same = |a: &Card, b: &Card| a.plain == b.plain && a.rows.first().map(|row| &row.id) == b.rows.first().map(|row| &row.id);
    for (at, card) in cards.iter().enumerate() {
        while open.drawn.get(at).is_some_and(|old| !same(&old.card, card)) {
            if !open.drawn[at..].iter().any(|old| same(&old.card, card)) { break }
            open.drawn.remove(at);
            open.cards.remove(at);
        }
        if open.drawn.get(at).is_some_and(|old| same(&old.card, card)) {
            let old = &mut open.drawn[at];
            settle(&icons, &old.rows, &mut old.card.rows, &card.rows);
            let head = |card: &Card| (card.title.clone(), card.count.clone(), card.actions.clone(), card.wide_gap);
            if head(&old.card) != head(card) { open.cards.set_row_data(at, heading(&icons, card, &old.rows)); }
            old.card = card.clone();
        } else {
            let rows: Rc<VecModel<SetRow>> = Rc::new(card.rows.iter().map(|one| row(&icons, one)).collect::<VecModel<_>>());
            open.cards.insert(at, heading(&icons, card, &rows));
            open.drawn.insert(at, Drawn { card: card.clone(), rows });
        }
    }
    open.drawn.truncate(cards.len());
    while open.cards.row_count() > cards.len() { open.cards.remove(open.cards.row_count() - 1); }
}

/// Draws the page again, once however much changed.
pub fn refresh(window: &MainWindow) {
    if window.global::<App>().get_page() != Page::Settings || DUE.replace(true) { return }
    let weak = window.as_weak();
    slint::Timer::single_shot(Duration::ZERO, move || {
        DUE.set(false);
        if let Some(window) = weak.upgrade() { gather(&window); OPEN.with_borrow_mut(|open| draw(&window, open)); }
    });
}

/// What other screens know that a page here shows.
fn gather(window: &MainWindow) {
    let app = window.global::<App>();
    let archived: Vec<(String, String, String, bool)> = app.get_archived().iter().map(|one| (one.id.to_string(), one.title.to_string(), one.when.to_string(), false)).collect();
    let style = crate::personal::STYLES.get(app.get_you_style() as usize).map_or("default", |(id, ..)| id);
    let personal = Personal { name: app.get_you_name().into(), about: app.get_you_about().into(), instructions: app.get_you_instructions().into(), style: style.into() };
    OPEN.with_borrow_mut(|open| {
        let facts = &mut open.facts;
        (facts.archived, facts.personal, facts.plan) = (archived, personal, app.get_plan().into());
        (facts.name, facts.email) = (app.get_name().into(), app.get_email().into());
        facts.snapshot_keys = super::shortcuts::hint("kode.snapshot");
        facts.editor = super::files::prefs();
        let _ = DESK.try_with(|desk| if let Ok(desk) = desk.try_borrow() {
            facts.models = desk.lists.models.clone();
            facts.agents = (*desk.lists.agents).clone();
            facts.automations = desk.lists.automations.clone();
            let used = |chat: &str| desk.lists.recent.iter().find(|one| one.0 == chat).map(|one| when::date(one.1)).unwrap_or_default();
            facts.archived.extend(desk.lists.chats.iter().filter(|one| one.4).map(|one| (one.0.clone(), one.1.clone(), used(&one.0), true)));
        });
        let links: std::collections::HashMap<String, Value> = engine::device::store().json("kode.pr-threads");
        let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
        facts.pull_threads = links.into_iter().map(|(url, one)| (url, (text(&one, "chatId"), text(&one, "chatTitle")))).collect();
    });
}

fn nav(window: &MainWindow) {
    let (sets, icons) = (window.global::<Sets>(), window.global::<Icons>());
    let one = |page: &prefs::Page| SetNav { id: page.id.into(), label: page.label.into(), icon: icon(&icons, page.icon) };
    let groups = prefs::found(&sets.get_words());
    sets.set_groups(model(groups.into_iter().map(|(label, pages)| SetGroup { label: label.into(), items: model(pages.iter().map(one).collect::<Vec<_>>()) }).collect::<Vec<_>>()));
    sets.set_foot(model(prefs::FOOT.iter().map(one).collect::<Vec<_>>()));
}

// ── Finding out ─────────────────────────────────────────────────────────────

/// Does something away from the window, then goes on with what came of it.
pub fn later<T: Send + 'static>(window: &MainWindow, work: impl Future<Output = T> + Send + 'static, then: impl FnOnce(&MainWindow, T) + Send + 'static) {
    let weak = window.as_weak();
    drop(tauri::async_runtime::spawn(async move {
        let came = work.await;
        let _ = weak.upgrade_in_event_loop(move |window| then(&window, came));
    }));
}

fn took(window: &MainWindow, fact: Fact) {
    OPEN.with_borrow_mut(|open| open.facts.take(fact));
    refresh(window);
}

fn ask(window: &MainWindow, asks: Vec<Ask>) {
    for one in asks {
        OPEN.with_borrow_mut(|open| open.facts.asked(&one));
        later(window, facts::find(one), took);
    }
}

fn ask_disk(window: &MainWindow) { ask(window, std::iter::once(Ask::Disk).chain(MEASURED.map(Ask::DiskOf)).collect()) }

fn ask_limits(window: &MainWindow) {
    let asks = OPEN.with_borrow(|open| prefs::usage::asks(&settings::read(), &open.facts));
    ask(window, asks);
}

fn ask_secrets(window: &MainWindow) {
    let id = OPEN.with_borrow(|open| open.facts.open.clone());
    let names: Vec<String> = settings::read().providers().into_iter().find(|one| one.id == id).map(|one| one.variables.iter().filter(|one| one.secret).map(|one| one.name.clone()).collect()).unwrap_or_default();
    if !names.is_empty() { ask(window, vec![Ask::Secrets(id, names)]) }
}

/// Another page: what it needs is asked for, what the last one needed is let go.
fn shown(window: &MainWindow, page: &str) {
    let page = prefs::page_id(page);
    let sets = window.global::<Sets>();
    nav(window);
    sets.set_turned(sets.get_turned() + 1);
    let data = OPEN.with_borrow_mut(|open| {
        open.follow.drain(..).for_each(|one| one.abort());
        if open.page != page { open.facts.open.clear() }
        open.page = page;
        let facts = &mut open.facts;
        (facts.sure, facts.key_open, facts.key_error, facts.copied) = Default::default();
        (facts.cleared, facts.adding_model) = (false, false);
        facts.filter.clear();
        facts.drafts.clear();
        open.cards.set_vec(Vec::new());
        open.drawn.clear();
        open.data.clone()
    });
    if let Some(data) = data {
        let weak = window.as_weak();
        let follow = facts::follow(&data, page, Arc::new(move |fact| drop(weak.upgrade_in_event_loop(move |window| took(&window, fact)))));
        OPEN.with_borrow_mut(|open| open.follow = follow);
    }
    gather(window);
    match page {
        "providers" => ask(window, vec![Ask::Newer, Ask::Keys]),
        "source-control" => ask(window, vec![Ask::Tools]),
        "storage" => { ask(window, vec![Ask::Worktrees]); ask_disk(window) }
        "notifications" => ask(window, vec![Ask::Sounds]),
        "remote" => ask(window, vec![Ask::Computer]),
        "usage" => ask_limits(window),
        "skills" => { super::plugins::shown(window, 0); super::plugins::shown(window, 1) }
        "mcp" => super::plugins::shown(window, 2),
        _ => {}
    }
    OPEN.with_borrow_mut(|open| draw(window, open));
    // "Online", "3m ago", the pace of the week.
    let weak = window.as_weak();
    TICK.with(|tick| tick.start(slint::TimerMode::Repeated, Duration::from_secs(15), move || {
        let Some(window) = weak.upgrade() else { return };
        if window.global::<App>().get_page() == Page::Settings { refresh(&window) } else { closed() }
    }));
}

fn closed() {
    TICK.with(slint::Timer::stop);
    OPEN.with_borrow_mut(|open| open.follow.drain(..).for_each(|one| one.abort()));
}

/// Goes to a settings page from anywhere.
pub fn open(window: &MainWindow, page: &str) {
    let app = window.global::<App>();
    app.set_over(Over::None);
    app.set_section(prefs::page_id(page).into());
    app.set_page(Page::Settings);
}

fn go(window: &MainWindow, id: &str) {
    let app = window.global::<App>();
    if app.get_section() == id { OPEN.with_borrow_mut(|open| open.facts.open.clear()); return shown(window, id) }
    app.set_section(id.into());
}

// ── Changing settings ───────────────────────────────────────────────────────

/// Saves settings and tells everyone who uses them.
pub fn change(window: &MainWindow, patch: Map<String, Value>) {
    let now = settings::settings_update(patch);
    ways(|ways| {
        let _ = ways.work.send(work::Event::Engine("settings-changed".into(), now.clone()));
        let _ = ways.side.send(side::Event::Engine("settings-changed".into(), now));
    });
    apply(window);
    refresh(window);
}

fn set(window: &MainWindow, key: &str, value: Value) { change(window, Map::from_iter([(key.to_string(), value)])) }

/// What the window itself takes from the settings.
pub fn apply(window: &MainWindow) {
    let all = settings::read();
    let (app, theme) = (window.global::<App>(), window.global::<Theme>());
    app.set_enter_sends(all.flag("sendOnEnter"));
    window.global::<super::Work>().set_navigator(all.flag("showTurnNavigator"));
    app.set_ask_unpin(all.flag("confirmUnpin"));
    app.set_ask_delete(all.flag("confirmDelete"));
    theme.set_still(all.flag("reduceMotion"));
    super::tray::apply();
    let size = match all.text("textSize") { "small" => 0, "large" => 2, _ => 1 };
    if theme.get_text_size() != size { theme.set_text_size(size); super::shortcuts::text_size(window, size) }
    crate::fonts::choose(&theme, all.text("interfaceFont") == "figtree");
}

fn change_agent(window: &MainWindow, id: &str, with: impl FnOnce(&mut settings::Provider)) { let patch = agents::with(&settings::read(), id, with); change(window, patch) }

/// Looks at every agent again.
fn look(window: &MainWindow) {
    if let Some(app) = ways(|ways| ways.app.clone()) { later(window, engine::providers::providers_refresh(app), |window, ()| refresh(window)) }
}

fn load_models(window: &MainWindow, id: &str) {
    let Some(agent) = settings::read().providers().into_iter().find(|one| one.id == id) else { return };
    if let Some(app) = ways(|ways| ways.app.clone()) { later(window, engine::providers::providers_load_models(app, agent), |window, ()| refresh(window)) }
}

fn enable(window: &MainWindow, id: &str) {
    let mut starts = false;
    change_agent(window, id, |one| { one.enabled = !one.enabled; starts = one.enabled && one.kind == engine::cli_agents::CliProvider::Acp });
    // These list their models from a session; that starts here.
    if starts { load_models(window, id) }
}

/// Runs an agent's own command; what it prints shows under its row.
fn run(window: &MainWindow, id: &str, what: Job) {
    let Some(agent) = settings::read().providers().into_iter().find(|one| one.id == id) else { return };
    let Some((app, number)) = ways(|ways| (ways.app.clone(), facts::new_run(&ways.app))) else { return };
    let label = match &what {
        Job::Update => format!("Updating {}", agent.label), Job::SignIn => format!("Signing in to {}", agent.label),
        Job::SignOut => format!("Signing out of {}", agent.label), Job::Install(_) => format!("Installing {}", agents::kind_name(&agent)),
    };
    let started = OPEN.with_borrow_mut(|open| {
        if open.facts.tasks.get(id).is_some_and(|task| task.running) { return false }
        open.facts.tasks.insert(id.into(), prefs::Task { label, running: true, open: true, run: number, ..Default::default() });
        true
    });
    if !started { return }
    refresh(window);
    let (weak, heard) = (window.as_weak(), id.to_string());
    let line = move |said: String| {
        let heard = heard.clone();
        let _ = weak.upgrade_in_event_loop(move |window| {
            OPEN.with_borrow_mut(|open| if let Some(task) = open.facts.tasks.get_mut(&heard).filter(|task| task.run == number) { task.heard(said) });
            refresh(&window);
        });
    };
    let id = id.to_string();
    later(window, facts::job(app, number, agent, what, line), move |window, (ok, said)| {
        OPEN.with_borrow_mut(|open| if let Some(task) = open.facts.tasks.get_mut(&id).filter(|task| task.run == number) { (task.running, task.ok, task.said, task.open) = (false, ok, said, !ok) });
        refresh(window);
        if !ok { return }
        // One that worked tidies itself away.
        let weak = window.as_weak();
        slint::Timer::single_shot(Duration::from_secs(4), move || {
            OPEN.with_borrow_mut(|open| if open.facts.tasks.get(&id).is_some_and(|task| task.run == number) { open.facts.tasks.remove(&id); });
            if let Some(window) = weak.upgrade() { refresh(&window) }
        });
    });
}

/// What is known about a newer version of the app.
pub fn news(window: &MainWindow, state: crate::update::State) { note(window, |facts| facts.update = state) }

fn note(window: &MainWindow, with: impl FnOnce(&mut Facts)) { OPEN.with_borrow_mut(|open| with(&mut open.facts)); refresh(window) }

/// Says "Copied" on a button for a moment.
fn copied(window: &MainWindow, what: &'static str, text: &str) {
    window.global::<App>().invoke_copy(text.into());
    note(window, |facts| facts.copied = what.into());
    let weak = window.as_weak();
    slint::Timer::single_shot(Duration::from_millis(1600), move || if let Some(window) = weak.upgrade() { note(&window, |facts| facts.copied.clear()) });
}

fn command(what: Command) { ways(|ways| (ways.core)(what)); }
fn tell(what: Do) { ways(|ways| drop(ways.work.send(work::Event::Do(what)))); }

/// Saves a change to the account and says so when it fails.
fn save(window: &MainWindow, mutation: &'static str, fields: Value) {
    let Some(data) = OPEN.with_borrow(|open| open.data.clone()) else { return };
    let fields = fields.as_object().cloned().unwrap_or_default().into_iter().map(|(key, value)| (key, crate::backend::to_convex(value))).collect();
    later(window, data.change(mutation, fields), |window, done| if let Err(error) = done { window.global::<App>().set_notice(format!("That wasn't saved. {error}").into()) });
}

fn after<'a>(text: &'a str, start: &str) -> Option<&'a str> { text.strip_prefix(start) }

fn act(window: &MainWindow, row: &str, what: &str, value: &str) {
    match what {
        "press" => press(window, row, value),
        "flip" => flip(window, row),
        "choose" => choose(window, row, value.parse().unwrap_or_default()),
        "left" => left(window, row, value),
        "typed" => typed(window, row, value),
        "name" => if let Some(key) = after(row, "draft:").and_then(|key| key.parse::<u32>().ok()) {
            // Not drawn again: the field already shows what you typed.
            OPEN.with_borrow_mut(|open| if let Some(one) = open.facts.drafts.iter_mut().find(|one| one.key == key) {
                (one.name, one.error) = (agents::variable_name(value), String::new());
                one.secret |= agents::looks_secret(value);
            });
        },
        "fold" => note(window, |facts| if !facts.unfolded.remove(row) { facts.unfolded.insert(row.into()); }),
        "open" => if let Some(id) = after(row, "agent:") { open_agent(window, id) },
        "extra" => OPEN.with_borrow_mut(|open| open.model_name = value.into()),
        "add" if row == "memory" => command(Command::AddMemory(value.into())),
        "add" => add_model(window, value),
        "save" => save_key(window, row, value),
        _ => {}
    }
}

fn open_agent(window: &MainWindow, id: &str) {
    OPEN.with_borrow_mut(|open| {
        let facts = &mut open.facts;
        (facts.open, facts.filter, facts.adding_model, facts.sure) = (id.into(), String::new(), false, String::new());
        facts.drafts.clear();
        open.cards.set_vec(Vec::new());
        open.drawn.clear();
    });
    let sets = window.global::<Sets>();
    sets.set_turned(sets.get_turned() + 1);
    ask_secrets(window);
    refresh(window);
}

fn current() -> String { OPEN.with_borrow(|open| open.facts.open.clone()) }

fn add_model(window: &MainWindow, id: &str) {
    let id = id.trim().to_string();
    if id.is_empty() { return }
    let name = OPEN.with_borrow_mut(|open| { open.facts.adding_model = false; std::mem::take(&mut open.model_name) });
    let name = Some(name.trim().to_string()).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone());
    change_agent(window, &current(), |one| {
        one.models.custom.retain(|model| model.id != id);
        one.models.disabled.retain(|model| *model != id);
        one.models.custom.push(settings::CustomModel { id, name });
    });
}

fn save_key(window: &MainWindow, row: &str, typed: &str) {
    let Some((provider, ..)) = after(row, "key:").and_then(|id| agents::KEYS.iter().find(|one| one.0 == id)) else { return };
    let mut parts = typed.splitn(3, '\n').map(|part| part.trim().to_string());
    let (address, system, key) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let had = OPEN.with_borrow_mut(|open| { open.facts.busy = row.into(); open.facts.key_error.clear(); open.facts.keys.contains(*provider) });
    refresh(window);
    later(window, facts::save_key(provider, key, address, system, had), |window, done| {
        note(window, |facts| {
            facts.busy.clear();
            match done { Ok(()) => facts.key_open.clear(), Err(error) => facts.key_error = error }
        });
        ask(window, vec![Ask::Keys]);
    });
}

fn typed(window: &MainWindow, row: &str, words: &str) {
    let app = window.global::<App>();
    match row {
        "you:name" => app.set_you_name(words.into()),
        "you:about" => app.set_you_about(words.into()),
        "you:instructions" => app.set_you_instructions(words.into()),
        "filter" => return note(window, |facts| facts.filter = words.into()),
        _ => {
            if let Some(key) = after(row, "draft:").and_then(|key| key.parse::<u32>().ok()) {
                OPEN.with_borrow_mut(|open| if let Some(one) = open.facts.drafts.iter_mut().find(|one| one.key == key) { (one.value, one.error) = (words.into(), String::new()) });
            }
            return;
        }
    }
    app.invoke_personal_typed();
}

/// A field was left with something else in it.
fn left(window: &MainWindow, row: &str, words: &str) {
    if let Some(id) = after(row, "memory:") { return command(Command::ChangeMemory { id: id.into(), content: words.into() }) }
    if let Some(name) = after(row, "variable:") { return keep_variable(window, name, words) }
    if let Some(key) = after(row, "draft:") { return keep_draft(window, key.parse().unwrap_or_default()) }
    if let Some(part) = after(row, "one:") {
        let (part, words) = (part.to_string(), words.trim().to_string());
        let looks = matches!(part.as_str(), "command" | "binaryPath" | "homeDir");
        change_agent(window, &current(), |one| match part.as_str() {
            "label" => one.label = if words.is_empty() { agents::kind_name(one) } else { words },
            "command" => one.config.command = words,
            "binaryPath" => one.config.binary_path = words,
            "homeDir" => one.config.home_dir = words,
            _ => one.config.launch_args = words,
        });
        return if looks { look(window) };
    }
    match row {
        "you:name" => {}
        "addProjectDir" | "worktreeLocation" | "branchPrefix" | "remoteDeviceName" => {
            set(window, row, json!(words.trim()));
            if row == "worktreeLocation" { ask(window, vec![Ask::Worktrees]); ask_disk(window) }
        }
        _ => {}
    }
}

fn keep_variable(window: &MainWindow, name: &str, value: &str) {
    let id = current();
    let Some(one) = settings::read().providers().into_iter().find(|one| one.id == id).and_then(|one| one.variables.into_iter().find(|one| one.name == name)) else { return };
    if !one.secret { if one.value != value { put_variable(window, settings::Variable { value: value.into(), ..one }) } return }
    // Left empty, the saved one stays.
    if value.is_empty() { return }
    later(window, facts::save_secret(id, name.into(), value.into()), |window, done| match done {
        Ok(()) => ask_secrets(window),
        Err(error) => window.global::<App>().set_notice(error.into()),
    });
}

fn put_variable(window: &MainWindow, variable: settings::Variable) {
    let id = current();
    let mut acp = false;
    change_agent(window, &id, |one| { acp = one.enabled && one.kind == engine::cli_agents::CliProvider::Acp; agents::put_variable(one, variable) });
    if acp { load_models(window, &id) }
    ask_secrets(window);
}

fn keep_draft(window: &MainWindow, key: u32) {
    let Some(draft) = OPEN.with_borrow(|open| open.facts.drafts.iter().find(|one| one.key == key).cloned()) else { return };
    let name = draft.name.trim().to_string();
    if name.is_empty() || draft.value.is_empty() { return refresh(window) }
    let wrong = move |window: &MainWindow, error: String| note(window, |facts| if let Some(one) = facts.drafts.iter_mut().find(|one| one.key == key) { one.error = error });
    if !agents::good_name(&name) { return wrong(window, "Use letters, digits and _, and don't start with a digit.".into()) }
    let keep = move |window: &MainWindow| {
        OPEN.with_borrow_mut(|open| open.facts.drafts.retain(|one| one.key != key));
        put_variable(window, settings::Variable { value: if draft.secret { String::new() } else { draft.value }, name: draft.name.trim().into(), secret: draft.secret });
    };
    let id = current();
    let Some(value) = OPEN.with_borrow(|open| open.facts.drafts.iter().find(|one| one.key == key && one.secret).map(|one| one.value.clone())) else { return keep(window) };
    later(window, facts::save_secret(id, name, value), move |window, done| match done { Ok(()) => keep(window), Err(error) => wrong(window, error) });
}

/// Keeps a variable in the keychain, or out of it.
fn lock(window: &MainWindow, name: &str) {
    let id = current();
    let Some(one) = settings::read().providers().into_iter().find(|one| one.id == id).and_then(|one| one.variables.into_iter().find(|one| one.name == name)) else { return };
    let after = settings::Variable { name: one.name.clone(), value: String::new(), secret: !one.secret };
    let work = async move {
        if one.secret { facts::drop_secret(id, one.name).await; return Ok(()) }
        if one.value.is_empty() { return Ok(()) }
        facts::save_secret(id, one.name, one.value).await
    };
    later(window, work, move |window, done: Result<(), String>| match done { Ok(()) => put_variable(window, after), Err(error) => window.global::<App>().set_notice(error.into()) });
}

fn flip(window: &MainWindow, row: &str) {
    if let Some(id) = after(row, "agent:") { return enable(window, id) }
    if let Some(key) = after(row, "editor.") { return super::files::flip(window, key) }
    if let Some(id) = after(row, "automation:") {
        let on = OPEN.with_borrow(|open| open.facts.automations.iter().any(|one| one.id == id && one.enabled));
        return tell(Do::Automate(json!({ "op": "enable", "id": id, "enabled": !on })));
    }
    if let Some(url) = after(row, "pull:") {
        let on = OPEN.with_borrow(|open| open.drawn.iter().flat_map(|one| &one.card.rows).any(|one| one.id == row && one.toggle == Toggle::On));
        let watches: Value = engine::device::store().json("kode.pr-watch");
        let chat = watches["watches"][url]["chatId"].clone();
        let change = serde_json::from_value(json!({ "op": "patch", "url": url, "chatId": chat, "patch": { "autoFix": !on } }));
        if let (Ok(change), Some(app)) = (change, ways(|ways| ways.app.clone())) { engine::prs::watch::pr_watch_change(app, change) }
        return refresh(window);
    }
    if let Some(id) = after(row, "model:") {
        let id = id.to_string();
        return change_agent(window, &current(), |one| if one.models.disabled.contains(&id) { one.models.disabled.retain(|one| *one != id) } else { one.models.disabled.push(id) });
    }
    match row {
        "one:head" => enable(window, &current()),
        "keepAwake" => drop(ways(|ways| ways.side.send(side::Event::Do(side::Do::Awake)))),
        "credits" => {
            let on = OPEN.with_borrow(|open| open.facts.usage.as_ref().is_some_and(|usage| usage["credits"]["autoUse"] == true));
            save(window, "kodeUsage:setCreditSettings", json!({ "autoUse": !on }));
        }
        key => {
            let on = !settings::read().flag(key);
            if key == "kodeMemory" { command(Command::UseMemory(on)) }
            set(window, key, json!(on));
        }
    }
}

fn choose(window: &MainWindow, row: &str, at: usize) {
    let way = |at: usize| Some(if at == 1 { "terminal" } else { "chat" }.to_string());
    if row == "by-hour" { return note(window, |facts| facts.by_hour = at == 1) }
    if let Some(id) = after(row, "agent:") { return change_agent(window, id, |one| one.open_as = way(at)) }
    if row == "one:openAs" { return change_agent(window, &current(), |one| one.open_as = way(at)) }
    if let Some(one) = prefs::choices(row).into_iter().nth(at) { set(window, row, one.value) }
}

fn press(window: &MainWindow, row: &str, id: &str) {
    let app = window.global::<App>();
    if let Some(url) = after(id, "web:") { return if url.starts_with('/') { app.invoke_open_web(url.into()) } else { open_link(url) } }
    if row == "card" { return press_card(window, id) }
    if let Some(agent) = after(row, "agent:") { return press_agent(window, agent, id) }
    if let Some(agent) = after(row, "task:") {
        return note(window, |facts| match id {
            "stop" => if let Some(task) = facts.tasks.get(agent) { let run = task.run; ways(|ways| facts::stop(&ways.app, run)); },
            "output" => if let Some(task) = facts.tasks.get_mut(agent) { task.open = !task.open },
            _ => drop(facts.tasks.remove(agent)),
        });
    }
    if let Some(memory) = after(row, "memory:") { return command(Command::ChangeMemory { id: memory.into(), content: String::new() }) }
    if let Some(scope) = after(row, "scope:") { return command(Command::ForgetMemoriesOf(scope.into())) }
    if let Some(at) = after(row, "rule:") {
        let mut rules = settings::read().value("kodeAllowRules").as_array().cloned().unwrap_or_default();
        if let Some(at) = at.parse::<usize>().ok().filter(|at| *at < rules.len()) { rules.remove(at); }
        return set(window, "kodeAllowRules", json!(rules));
    }
    if let Some(who) = after(row, "specialist:") {
        if let Some((_, name, ..)) = prefs::specialist(who) { app.set_page(Page::Chat); command(Command::StartChat((*name).into())) }
        return;
    }
    if let Some(chat) = after(row, "archived:") { return archived(window, chat, id == "restore") }
    if let Some(path) = after(row, "tree:") { return if id == "reveal" { reveal(window, path) } else { remove_tree(window, path) } }
    if let Some(path) = after(row, "path:") { return reveal(window, path) }
    if let Some(pane) = after(row, "access:") {
        let pane = if pane == "screen" { "screen" } else { "accessibility" };
        return later(window, facts::privacy(pane), |window, done| if let Err(error) = done { window.global::<App>().set_notice(error.into()) });
    }
    if let Some(url) = after(row, "pull:") {
        let chat = OPEN.with_borrow(|open| open.facts.pull_threads.get(url).map(|one| one.0.clone()));
        if let Some(chat) = chat { app.set_page(Page::Work); tell(Do::Open(chat)) }
        return;
    }
    if let Some(device) = after(row, "device:") { return save(window, "kodeRemote:forgetDevice", json!({ "deviceId": device })) }
    if let Some(provider) = after(row, "key:") { return press_key(window, provider, id) }
    if let Some(other) = after(row, "account:") {
        if id == "open" { return open_agent(window, other) }
        crate::work::models::activate(&settings::read(), other);
        return change(window, Map::new());
    }
    if let Some(name) = after(row, "variable:") {
        if id == "lock" { return lock(window, name) }
        let (agent, name) = (current(), name.to_string());
        later(window, facts::drop_secret(agent.clone(), name.clone()), |_, ()| ());
        return change_agent(window, &agent, |one| one.variables.retain(|one| one.name != name));
    }
    if let Some(key) = after(row, "draft:").and_then(|key| key.parse::<u32>().ok()) {
        return note(window, |facts| if id == "lock" { if let Some(one) = facts.drafts.iter_mut().find(|one| one.key == key) { one.secret = !one.secret } } else { facts.drafts.retain(|one| one.key != key) });
    }
    if let Some(model) = after(row, "model:") {
        return change_agent(window, &current(), |one| { one.models.custom.retain(|one| one.id != model); one.models.disabled.retain(|one| one != model) });
    }
    if let Some(automation) = after(row, "automation:") {
        if id == "run" { return tell(Do::WatchAutomation(automation.into())) }
        return super::places::open_automation(window, automation);
    }
    match (row, id) {
        ("update", "look") => super::update::look(window, false),
        ("update", "get") => super::update::get(window),
        ("started", "open") => super::welcome::open(window),
        ("setup", "open") => super::welcome::ask(window),
        ("update", "restart") => super::update::restart(window),
        ("made-with", _) => app.set_over(Over::About),
        ("one:accent", _) => change_agent(window, &current(), |one| one.accent = None),
        ("one:head", _) => { let agent = current(); press_agent(window, &agent, id) }
        ("one:remove", "remove") if OPEN.with_borrow(|open| open.facts.sure == "remove-agent") => {
            let agent = current();
            for one in settings::read().providers().iter().filter(|one| one.id == agent).flat_map(|one| &one.variables).filter(|one| one.secret) {
                later(window, facts::drop_secret(agent.clone(), one.name.clone()), |_, ()| ());
            }
            let patch = agents::without(&settings::read(), &agent);
            up(window);
            change(window, patch);
        }
        ("one:remove", "remove") => note(window, |facts| facts.sure = "remove-agent".into()),
        ("clear", "clear") if OPEN.with_borrow(|open| open.facts.sure == "clear") => {
            engine::device::store().apply(["kontinue:kode-import-context:v1", "kontinue.favorite-models", "kontinue.panel.width", "kontinue.panel.tab"].map(|key| (key.to_string(), None)));
            // Agents stay: they are yours, not a preference.
            let usual = settings::Settings::from_value(json!({}));
            let all: Value = settings::get();
            let patch = all.as_object().into_iter().flatten().filter(|(key, _)| !matches!(key.as_str(), "kodeProviders" | "kodeAgentsSeen" | "onboarded")).map(|(key, _)| (key.clone(), usual.value(key).clone())).collect();
            note(window, |facts| { facts.sure.clear(); facts.cleared = true });
            change(window, patch);
        }
        ("clear", "clear") => note(window, |facts| facts.sure = "clear".into()),
        (_, "cancel") => note(window, |facts| facts.sure.clear()),
        ("notificationSound", _) => facts::play(settings::read().text("notificationSoundName").into()),
        ("snapshot-keys", _) => app.set_section("shortcuts".into()),
        ("leave", _) => app.invoke_sign_out(),
        ("scan", "copy") => { let link = OPEN.with_borrow(|open| prefs::remote_link(&open.facts)); copied(window, "remote", &link) }
        ("scan", _) => open_link(&OPEN.with_borrow(|open| prefs::remote_link(&open.facts))),
        ("cleanup", _) => clean(window),
        ("pulls-done", _) => {
            if let (Ok(change), Some(app)) = (serde_json::from_value(json!({ "op": "clearFinished" })), ways(|ways| ways.app.clone())) { engine::prs::watch::pr_watch_change(app, change) }
            refresh(window);
        }
        ("cursor", _) => { set(window, "cursorUsage", json!(true)); ask_limits(window) }
        ("pace", _) => set(window, "defaultKodeModel", json!(engine::api::KODE_MODEL)),
        ("credit-limit", _) => {
            let limit = OPEN.with_borrow(|open| open.facts.usage.as_ref().and_then(|usage| usage["credits"]["monthlyLimit"].as_f64())).unwrap_or_default();
            window.global::<Sets>().set_limit(format!("{:.0}", limit / 1_000_000.0).into());
            app.set_over(Over::Limit);
        },
        ("tokens", kind) => super::hosts::open(window, kind, if kind == "gitlab" { "gitlab.com" } else { "bitbucket.org" }),
        ("buy", _) => app.invoke_open_web(format!("/settings?tab=usage&credits={id}").into()),
        _ => {}
    }
}

fn press_card(window: &MainWindow, id: &str) {
    match id {
        "automations-new" => super::places::open_automation(window, ""),
        "automations-open" => window.global::<App>().set_page(Page::Automations),
        "tools" => ask(window, vec![Ask::Tools]),
        "worktrees" => ask(window, vec![Ask::Worktrees]),
        "disk" => ask_disk(window),
        "limits" => ask_limits(window),
        "show-done" => note(window, |facts| facts.show_done = !facts.show_done),
        "forget-all" => command(Command::ForgetMemories),
        "agents" => { ask(window, vec![Ask::Newer]); look(window) }
        "update-all" => {
            // One program can serve several accounts.
            let all = OPEN.with_borrow(|open| {
                let mut paths = std::collections::HashSet::new();
                settings::read().providers().into_iter().filter(|one| agents::newer(one, &open.facts).is_some() && open.facts.status(&one.id)["path"].as_str().is_some_and(|path| paths.insert(path.to_string()))).map(|one| one.id).collect::<Vec<_>>()
            });
            all.iter().for_each(|one| run(window, one, Job::Update));
        }
        "add-agent" => super::agents::open(window, None),
        "add-account" => super::agents::open(window, Some(&current())),
        "models" => load_models(window, &current()),
        "add-model" => note(window, |facts| facts.adding_model = !facts.adding_model),
        "add-variable" => {
            let key = OPEN.with_borrow_mut(|open| { open.next_draft += 1; open.next_draft });
            note(window, |facts| facts.drafts.push(facts::Draft { key, ..Default::default() }));
        }
        "all-models" => {
            let agents = OPEN.with_borrow(|open| open.facts.agents.clone());
            change_agent(window, &current(), |one| {
                let all: Vec<String> = crate::work::models::catalog(one, &agents).into_iter().map(|one| one.id).collect();
                one.models.disabled = if all.iter().any(|id| one.models.disabled.contains(id)) { Vec::new() } else { all };
            });
        }
        _ => {}
    }
}

fn press_agent(window: &MainWindow, agent: &str, id: &str) {
    match id {
        "update" => run(window, agent, Job::Update),
        "sign-in" => run(window, agent, Job::SignIn),
        "sign-out" => run(window, agent, Job::SignOut),
        "install" => if let Some(managed) = settings::read().providers().iter().find(|one| one.id == agent).and_then(agents::managed) { run(window, agent, Job::Install(managed)) },
        "latest" => copied(window, "latest", agents::LATEST_CLAUDE),
        _ => {}
    }
}

/// The add-agent dialog is done: its page opens, and what it needs is installed.
pub fn agent_added(window: &MainWindow, id: &str) {
    look(window);
    open_agent(window, id);
    press_agent(window, id, "install");
}

fn press_key(window: &MainWindow, provider: &str, id: &str) {
    match id {
        "edit" => note(window, |facts| { facts.key_open = provider.into(); facts.key_error.clear() }),
        "cancel" => note(window, |facts| { facts.key_open.clear(); facts.key_error.clear() }),
        _ => if let Some((provider, ..)) = agents::KEYS.iter().find(|one| one.0 == provider) {
            later(window, facts::drop_key(provider), |window, done| {
                note(window, |facts| facts.key_error = done.err().unwrap_or_default());
                ask(window, vec![Ask::Keys]);
            });
        },
    }
}

fn archived(window: &MainWindow, chat: &str, restore: bool) {
    let app = window.global::<App>();
    let thread = OPEN.with_borrow(|open| open.facts.archived.iter().any(|one| one.0 == chat && one.3));
    let chat = chat.to_string();
    match (thread, restore) {
        (true, true) => tell(Do::Archive { chat, archived: false }),
        (true, false) => tell(Do::Delete(chat)),
        (false, true) => app.invoke_archive(chat.into(), false),
        (false, false) => app.invoke_delete(chat.into()),
    }
}

fn reveal(window: &MainWindow, path: &str) {
    later(window, facts::reveal(path.into()), |window, done| if let Err(error) = done { window.global::<App>().set_notice(error.into()) });
}

fn remove_tree(window: &MainWindow, path: &str) {
    let Some(tree) = OPEN.with_borrow(|open| open.facts.worktrees.as_ref()?.iter().find(|one| one["path"] == path).cloned()) else { return };
    let changes = tree["changes"].as_u64().unwrap_or_default();
    let lost = if changes == 0 { String::new() } else { format!("Its {} {} deleted. ", prefs::many(changes as usize, "uncommitted change"), if changes == 1 { "is" } else { "are" }) };
    let question = Question {
        title: format!("Remove the worktree for {}?", tree["branch"].as_str().unwrap_or_default()), about: format!("{lost}The branch and its commits are kept."),
        action: if changes > 0 { "Delete changes and remove" } else { "Remove" }.into(), danger: true, ..Default::default()
    };
    let (weak, path) = (window.as_weak(), path.to_string());
    confirm(window, question, move |_| {
        let Some(window) = weak.upgrade() else { return };
        note(&window, |facts| facts.busy = format!("tree:{path}"));
        later(&window, facts::remove_worktree(path, changes > 0), |window, done| {
            ask(window, vec![Ask::Worktrees]);
            note(window, |facts| { facts.busy.clear(); if let Err(error) = done { facts.errors.insert("worktrees", error); } });
        });
    });
}

fn clean(window: &MainWindow) {
    let question = Question { title: "Run the cleanup rules now?".into(), about: "Worktrees that match are removed. Their branches are kept.".into(), action: "Clean up".into(), danger: true, ..Default::default() };
    let weak = window.as_weak();
    confirm(window, question, move |_| {
        let (Some(window), Some(app)) = (weak.upgrade(), ways(|ways| ways.app.clone())) else { return };
        note(&window, |facts| { facts.busy = "cleanup".into(); facts.errors.remove("cleanup"); });
        later(&window, facts::clean(app), |window, done| {
            note(window, |facts| {
                facts.busy.clear();
                match done { Ok(()) => drop(facts.unfolded.insert("last-run".into())), Err(error) => drop(facts.errors.insert("cleanup", error)) }
            });
            ask(window, vec![Ask::Worktrees]);
            ask_disk(window);
        });
    });
}

fn up(window: &MainWindow) { open_agent(window, "") }

// ── Menus ───────────────────────────────────────────────────────────────────

fn line(id: impl std::fmt::Display, label: &str, about: &str) -> MenuLineItem { MenuLineItem { id: id.to_string().as_str().into(), label: label.into(), about: about.into(), ..plain() } }

pub fn list(_desk: &Desk, name: &str, subject: &str) -> Option<List> {
    if name != "set" { return None }
    let all = settings::read();
    let items = match subject {
        "notificationSound" => OPEN.with_borrow(|open| open.facts.sounds.iter().map(|one| marked(line(one, one, ""), *one == all.text("notificationSoundName"))).collect()),
        "one:authMethod" => {
            let id = current();
            let agent = all.providers().into_iter().find(|one| one.id == id)?;
            let ways = agents::methods(&agent);
            let now = ways.iter().position(|one| one.0 == agent.config.auth_method).unwrap_or(0);
            ways.iter().enumerate().map(|(at, (id, label, about))| marked(line(id, label, about), at == now)).collect()
        }
        "one:accent" => {
            let id = current();
            let now = all.providers().into_iter().find(|one| one.id == id)?.accent;
            std::iter::once(marked(line("", "None", ""), now.is_none())).chain(COLORS.iter().map(|(name, code)| marked(line(code, name, ""), now.as_deref() == Some(code)))).collect()
        }
        "responseStyle" => {
            let now = OPEN.with_borrow(|open| open.facts.personal.style.clone());
            prefs::choices(subject).iter().enumerate().map(|(at, one)| marked(line(at, &one.label, one.about), one.value == now.as_str())).collect()
        }
        "editor.fontSize" => {
            let now = OPEN.with_borrow(|open| open.facts.editor["fontSize"].as_f64().unwrap_or(12.5).floor());
            prefs::choices(subject).iter().enumerate().map(|(at, one)| marked(line(at, &one.label, ""), one.value.as_f64() == Some(now))).collect()
        }
        _ if subject.starts_with("agent:") => return Some(List { items: agent_menu(&subject[6..]), wide: 230.0, ..List::default() }),
        key => {
            let now = all.value(key);
            let same = |one: &prefs::Choice| one.value == *now || (one.value.is_number() && one.value.as_f64() == now.as_f64());
            prefs::choices(key).iter().enumerate().map(|(at, one)| marked(line(at, &one.label, one.about), same(one))).collect()
        }
    };
    let wide = if matches!(subject, "defaultKodeMode" | "snapshotMode" | "one:authMethod") { 300.0 } else { 240.0 };
    Some(List { items, wide, ..List::default() })
}

fn agent_menu(id: &str) -> Vec<MenuLineItem> {
    let all = settings::read();
    let Some(agent) = all.providers().into_iter().find(|one| one.id == id) else { return Vec::new() };
    let status = OPEN.with_borrow(|open| open.facts.status(id).clone());
    let chosen = crate::work::models::agent_model(all.text("defaultKodeModel")).is_some_and(|(one, _)| one == id);
    let off = |mut one: MenuLineItem, off: bool| { one.off = off; one };
    let mut items = vec![off(item("chat", "New chat", menus::Mark::Chat), !agent.enabled)];
    if crate::work::models::shell_command(&agent, cfg!(windows)).is_some() { items.push(item("terminal", "Open in a terminal", menus::Mark::Terminal)) }
    items.push(rule());
    items.push(off(line("default", "Make default", ""), !agent.enabled || chosen));
    if crate::work::models::account(&agent) != "acp:custom" { items.push(line("account", "Add another account", "")) }
    if status["updateCommand"].is_string() { items.push(line("update", "Update", "")) }
    if status["loggedIn"] == true { items.push(line("sign-out", "Sign out", "")) }
    if agent.open_as.is_some() { items.push(line("usual", "Open the way the others do", "")) }
    items
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    if menu != "set" { return false }
    let nth = || id.parse::<usize>().ok().and_then(|at| prefs::choices(subject).into_iter().nth(at));
    match subject {
        "notificationSound" => { set(window, "notificationSoundName", json!(id)); facts::play(id.into()) }
        "one:authMethod" => { let agent = current(); change_agent(window, &agent, |one| one.config.auth_method = id.into()); load_models(window, &agent) }
        "one:accent" => change_agent(window, &current(), |one| one.accent = (!id.is_empty()).then(|| id.into())),
        "responseStyle" => if let Some(at) = id.parse::<i32>().ok() {
            let app = window.global::<App>();
            app.set_you_style(at);
            app.invoke_personal_typed();
            refresh(window);
        },
        "editor.fontSize" => if let Some(size) = nth().and_then(|one| one.value.as_f64()) { super::files::set_size(window, size as f32); refresh(window) },
        _ if subject.starts_with("agent:") => pick_agent(window, &subject[6..], id),
        key => if let Some(one) = nth() {
            set(window, key, one.value);
            if key == "kodeCliHealthInterval" { look(window) }
        },
    }
    true
}

fn pick_agent(window: &MainWindow, agent: &str, id: &str) {
    let first = || DESK.with_borrow(|desk| desk.lists.models.iter().find(|one| one.agent == agent).map(|one| one.id.clone()));
    match id {
        "chat" => { window.global::<App>().set_page(Page::Work); tell(Do::StartWith(first())) }
        "terminal" => if let Some(one) = settings::read().providers().into_iter().find(|one| one.id == agent) {
            let command = crate::work::models::shell_command(&one, cfg!(windows));
            window.global::<App>().set_page(Page::Work);
            tell(Do::Terminal { pane: super::work::pane_in_use(), name: one.label.clone(), command, logo: Some(crate::work::models::logo(&one)) });
        },
        "default" => if let Some(model) = first() { set(window, "defaultKodeModel", json!(model)) },
        "account" => super::agents::open(window, Some(agent)),
        "usual" => change_agent(window, agent, |one| one.open_as = None),
        id => press_agent(window, agent, id),
    }
}

/// What a picker opened for a setting shows as chosen.
pub fn tuned(menu: &str) -> Option<Composer> {
    let key = menu.strip_prefix(PICKS)?;
    let all = settings::read();
    let model_id = Some(all.text(key)).filter(|id| !id.is_empty()).unwrap_or(engine::api::KODE_MODEL).to_string();
    Some(Composer { model_id, asked: all.text("kodeReasoning").into(), window: Some(all.number("kodeContextWindow")).filter(|size| *size > 0.0), ..Composer::default() })
}

/// Whether how hard a model thinks is picked along with it.
pub fn tunes(menu: &str) -> bool { menu == "set:defaultKodeModel" || (menu != super::bots::PICKS && !menu.starts_with(PICKS)) }

pub fn tune(window: &MainWindow, menu: &str, key: &str, value: Value) -> bool {
    if !menu.starts_with(PICKS) { return false }
    set(window, key, value);
    DESK.with_borrow(|desk| menus::picker(&window.global::<Work>(), desk, None));
    true
}

pub fn choose_model(window: &MainWindow, menu: &str, id: &str) -> bool {
    let Some(key) = menu.strip_prefix(PICKS) else { return false };
    window.global::<App>().set_over(Over::None);
    set(window, key, json!(id));
    true
}

// ── From the rest of the app ────────────────────────────────────────────────

pub fn memories(window: &MainWindow, all: Vec<Memory>) { note(window, |facts| facts.memories = all) }

/// Your profile picture, shown once it has been fetched.
pub fn picture(window: &MainWindow, url: &str) {
    OPEN.with_borrow_mut(|open| open.facts.picture.clear());
    let url = url.to_string();
    if url.is_empty() { return }
    later(window, super::pictures::fetch(url.clone()), move |window, found| if let Some(found) = found {
        super::pictures::keep(&url, found);
        note(window, |facts| facts.picture = url);
    });
}

/// Signed in, or out again: another account's numbers don't stay.
/// Your account's data, once it is connected.
pub fn data() -> Option<Arc<dyn Data>> { OPEN.with_borrow(|open| open.data.clone()) }

pub fn connected(weak: &Weak<MainWindow>, data: Option<Arc<dyn Data>>) {
    let _ = weak.upgrade_in_event_loop(move |window| {
        OPEN.with_borrow_mut(|open| {
            open.follow.drain(..).for_each(|one| one.abort());
            let facts = &mut open.facts;
            (facts.usage, facts.history, facts.month, facts.research) = Default::default();
            facts.devices.clear();
            open.data = data.clone();
        });
        super::assistant::account(&window, data.clone());
        super::canvas::account(&window, data.clone());
        super::moves::account(&window, data.clone());
        super::design::account(&window, data.clone());
        super::connect::account(&window, data);
        let app = window.global::<App>();
        if app.get_page() == Page::Settings { let page = app.get_section(); shown(&window, &page) }
    });
}

pub fn wire(window: &MainWindow, app: tauri::AppHandle, work: UnboundedSender<work::Event>, side: UnboundedSender<side::Event>, core: impl Fn(Command) + 'static, web: &str) {
    core(Command::UseMemory(settings::read().flag("kodeMemory")));
    WAYS.with_borrow_mut(|ways| *ways = Some(Ways { app, work, side, core: Box::new(core) }));
    let sets = window.global::<Sets>();
    OPEN.with_borrow_mut(|open| {
        open.facts.version = env!("CARGO_PKG_VERSION").into();
        open.facts.web = web.into();
        open.facts.device = crate::work::desk::device();
        sets.set_cards(ModelRc::from(open.cards.clone()));
    });
    nav(window);
    apply(window);
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            sets.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_search, |window| nav(&window));
    on!(on_first, |window| if let Some(page) = prefs::found(&window.global::<Sets>().get_words()).first().and_then(|(_, pages)| pages.first()) { go(&window, page.id) });
    on!(on_go, |window, id| go(&window, &id));
    on!(on_shown, |window, id| shown(&window, &id));
    on!(on_up, |window| up(&window));
    on!(on_leave, |window| { closed(); window.global::<App>().set_page(Page::Work) });
    on!(on_restore, |window| change(&window, prefs::restored()));
    on!(on_act, |window, row, what, value| act(&window, &row, &what, &value));
    on!(on_keep_limit, |window, dollars| if let Ok(dollars) = dollars.trim().parse::<f64>() && dollars >= 0.0 {
        window.global::<App>().set_over(Over::None);
        save(&window, "kodeUsage:setCreditSettings", json!({ "monthlyLimitMicros": (dollars * 1_000_000.0).round() }));
    });
}
