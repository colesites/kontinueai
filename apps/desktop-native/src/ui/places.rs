// The screens beside Workspaces and Chat: Notifications and Automations, what
// the rail shows, and what is told in the corner.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use engine::device::settings;
use kontinue_ui::{AutomationRow, HookRow, NeedsRow, NoticeRow, Places, QueueRow, StartIdea, ToastRow};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};
use tokio::sync::mpsc::UnboundedSender;

use super::bots::{DAYS_FROM, REPEATS, read_time};
use super::menus::{List, Mark, chosen, danger, item, plain, rule};
use super::work::{DESK, Desk};
use super::{App, MainWindow, MenuLineItem, Over, Page, Question, model, sync};
use crate::when;
use crate::work::models::{MODES, mode_name};
use crate::work::notices::{self, Kind};
use crate::work::shelf::{Automation, Shelf};
use crate::work::{self, Do};

const HOUR: f64 = 3_600_000.0;
/// Days ahead a prompt can wait for.
const AHEAD: u64 = 60;
const TOASTS: usize = 4;
const TOAST_STAYS: Duration = Duration::from_secs(6);
/// A list typed for a webhook is saved once you pause.
const PAUSE: Duration = Duration::from_millis(800);

/// What the rail can leave out: its name in Settings, on screen, its icon.
const RAIL: [(&str, &str, Mark); 7] = [("home", "Chat", Mark::Chat), ("notifications", "Notifications", Mark::Bell), ("tasks", "Tasks", Mark::Tasks), ("automations", "Automations", Mark::Due), ("plugins", "Plugins", Mark::Plugins), ("assistant", "Assistant", Mark::Assistant), ("canvas", "Canvas", Mark::Picture)];

/// name, prompt, repeat, time
const IDEAS: [(&str, &str, &str, &str); 3] = [
    ("Update dependencies", "Check for outdated dependencies. Update the ones that are safe, run the tests, and tell me what you left alone and why.", "weekly", "09:00"),
    ("Review yesterday's commits", "Read every commit from the last working day. List bugs, risky changes and missing tests, with file and line.", "weekdays", "08:30"),
    ("Fix failing checks", "Look at the open pull requests in this repository. For any with failing checks, find the cause and propose a fix.", "daily", "13:00"),
];

const KINDS: [(&str, &str, &str); 7] = [
    ("ci", "CI failures", "Failed GitHub workflow runs or checks, failed GitLab pipelines"),
    ("pull_request", "Pull requests", "Opened, reopened, ready for review or updated"),
    ("review", "Changes requested", "A review that asks for changes"),
    ("issue", "Issues", "Opened, reopened or labeled"),
    ("comment", "Comments", "New comments on issues and pull requests"),
    ("push", "Pushes", "Commits pushed to a branch"),
    ("other", "Other events", "Anything else, including services that aren't GitHub or GitLab"),
];

#[derive(Default, Clone, Copy, PartialEq)]
enum Form { #[default] Automation, Prompt, Hook }

#[derive(Default)]
struct Open {
    form: Form,
    /// What the automation or webhook in the form is set to.
    input: Automation,
    /// The thread a prompt is for, and the day it goes out.
    chat: String,
    day: f64,
    time: Option<String>,
    /// Webhooks you opened or closed yourself.
    flipped: HashMap<String, bool>,
    /// Webhooks whose secret is shown.
    shown: HashSet<String>,
    /// Filters you changed that the backend may not have yet.
    filters: HashMap<String, Value>,
}

#[derive(Default)]
struct Rows { notices: Rc<VecModel<NoticeRow>>, automations: Rc<VecModel<AutomationRow>>, queue: Rc<VecModel<QueueRow>>, hooks: Rc<VecModel<HookRow>>, toasts: Rc<VecModel<ToastRow>> }

thread_local! {
    static OPEN: RefCell<Open> = RefCell::default();
    static ROWS: Rows = Rows::default();
    /// The project Activity is narrowed to; "" for all.
    static NOTICE_PROJECT: RefCell<String> = const { RefCell::new(String::new()) };
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
    static SAVE: Timer = Timer::default();
    /// Whether the window has the keyboard.
    static FOCUSED: Cell<bool> = const { Cell::new(true) };
}

pub(super) fn tell(what: Do) { WORK.with_borrow(|work| if let Some(work) = work { drop(work.send(work::Event::Do(what))) }) }

pub fn focused(on: bool) { FOCUSED.set(on); crate::notify::set_front(on); }

fn project_of(desk: &Desk, chat: &str) -> String {
    let id = desk.lists.chats.iter().find(|one| one.0 == chat).map(|one| one.2.as_str()).unwrap_or_default();
    desk.lists.projects.iter().find(|one| one.id == id).map(|one| one.name.clone()).unwrap_or_default()
}

fn title_of<'a>(desk: &'a Desk, chat: &str) -> Option<&'a str> { desk.lists.chats.iter().find(|one| one.0 == chat).map(|one| one.1.as_str()) }

/// "Weekdays at 8:30 AM in shop, next in 2h 13m"
fn about(desk: &Desk, one: &Automation, now: f64) -> String {
    let bot = one.bot_id.as_ref().and_then(|id| desk.lists.bots.iter().find(|bot| bot.id == *id));
    let project = one.project_path.as_ref().and_then(|path| desk.lists.projects.iter().find(|one| one.path == *path));
    let place = match (bot, project) { (Some(bot), _) => format!(", {}", bot.name), (_, Some(project)) => format!(" in {}", project.name), _ => String::new() };
    let next = if one.enabled { format!(", next {}", when::countdown(one.next_run_at, now)) } else { String::new() };
    format!("{}{place}{next}", one.when())
}

fn said(hook: &Value, key: &str) -> String { hook[key].as_str().unwrap_or_default().into() }

fn listed(filters: &Value, key: &str) -> Vec<String> { filters[key].as_array().into_iter().flatten().filter_map(|one| Some(one.as_str()?.to_string())).collect() }

/// The address outside services call.
fn link(url: &str, token: &str) -> String {
    let url = url.trim_end_matches('/');
    format!("{}/kode/hooks/{token}", url.strip_suffix(".convex.cloud").map_or(url.to_string(), |site| format!("{site}.convex.site")))
}

fn filters(open: &Open, hook: &Value) -> Value { open.filters.get(hook["id"].as_str().unwrap_or_default()).unwrap_or(&hook["filters"]).clone() }

fn hook_row(open: &Open, hook: &Value, now: f64) -> HookRow {
    let id = said(hook, "id");
    let filters = filters(open, hook);
    let kinds = listed(&filters, "kinds");
    let reacts: Vec<&str> = KINDS.iter().filter(|kind| kinds.iter().any(|one| one == kind.0)).map(|kind| kind.1).collect();
    let project = Some(said(hook, "projectName")).filter(|name| !name.is_empty()).unwrap_or("No project".into());
    let called = hook["lastEventAt"].as_f64();
    HookRow {
        name: said(hook, "name").into(),
        about: format!("{project}, {}", called.map_or("not called yet".into(), |at| format!("last called {}", when::ago(at, now)))).into(),
        on: hook["enabled"] == true,
        // One that was never called still has to be put somewhere.
        open: open.flipped.get(&id).copied().unwrap_or(called.is_none()),
        told: said(hook, "instructions").into(),
        link: link(env!("KONTINUE_CONVEX_URL"), &said(hook, "token")).into(),
        secret: said(hook, "signingSecret").into(),
        shown: open.shown.contains(&id),
        signed: hook["requireSignature"] == true,
        reacts: if reacts.is_empty() { "Any event".into() } else { reacts.join(", ").into() },
        branches: listed(&filters, "branches").join(", ").into(),
        authors: listed(&filters, "authors").join(", ").into(),
        id: id.into(),
    }
}

/// Draws all of it again; rows that are the same stay.
pub fn fill(window: &MainWindow, desk: &Desk) {
    let places = window.global::<Places>();
    let now = when::now();

    // You are looking at that thread, so what it said is read.
    let here = window.global::<super::Work>().get_chat();
    if FOCUSED.get() && !here.is_empty() && window.global::<App>().get_page() == Page::Work { notices::read(|one| one.chat_id.as_deref() == Some(here.as_str())); }
    let all = notices::all();
    let unread = all.iter().filter(|one| !one.read).count();
    places.set_unread(unread > 0);
    places.set_unread_count(unread as i32);
    let (tab, words, only) = (places.get_notice_tab(), places.get_notice_words().trim().to_lowercase(), places.get_notice_project());
    let fits = |project: &str, texts: [&str; 3]| (only.is_empty() || only == project) && (words.is_empty() || texts.iter().any(|text| text.to_lowercase().contains(&words)));
    let mut day = String::new();
    let notices: Vec<NoticeRow> = all.iter().filter(|one| tab == 0 || (tab == 1 && !one.read)).filter_map(|one| {
        let chat = one.chat_id.clone().unwrap_or_default();
        let project = project_of(desk, &chat);
        if !fits(&project, [&one.title, &one.said, &one.body]) { return None }
        // Those that say nothing about an agent are from before this kept it.
        let logo = if one.logo.is_empty() { "kontinue" } else { &one.logo };
        let on = when::day_name(when::day_of(one.at), now);
        let heading = if on == day { String::new() } else { day.clone_from(&on); on };
        Some(NoticeRow {
            said: one.said.as_str().into(), logo: logo.into(), day: heading.into(),
            id: one.id.as_str().into(), title: one.title.as_str().into(), project: project.into(), body: if one.kind == Kind::Finished { "Done".into() } else { one.body.as_str().into() }, when: when::age(one.at, now).into(),
            kind: one.kind as i32, read: one.read, opens: title_of(desk, &chat).is_some(), chat: chat.into(),
        })
    }).collect();
    let needs: Vec<NeedsRow> = desk.lists.needs.iter().filter(|one| fits(&project_of(desk, &one.chat), [title_of(desk, &one.chat).unwrap_or_default(), &one.words, ""])).map(|one| NeedsRow {
        logo: one.logo.as_str().into(),
        chat: one.chat.as_str().into(), ask: one.ask.as_str().into(), title: title_of(desk, &one.chat).unwrap_or_default().into(), project: project_of(desk, &one.chat).into(),
        words: one.words.as_str().into(), choices: model(one.choices.iter().map(Into::into).collect::<Vec<_>>()), long: one.long,
    }).collect();
    places.set_needs(model(needs));

    let automations = desk.lists.automations.iter().map(|one| AutomationRow {
        id: one.id.as_str().into(), name: one.name.as_str().into(), about: about(desk, one, now).into(),
        face: one.bot_id.as_ref().and_then(|id| desk.lists.bots.iter().find(|bot| bot.id == *id)).map_or(-1, |bot| bot.face),
        project: one.project_path.as_ref().is_some_and(|path| desk.lists.projects.iter().any(|one| one.path == *path)),
        last: one.last_chat_id.as_deref().filter(|chat| title_of(desk, chat).is_some()).unwrap_or_default().into(), on: one.enabled,
    });
    let mut queue: Vec<_> = desk.lists.queue.iter().collect();
    queue.sort_by(|a, b| a.fire_at.total_cmp(&b.fire_at));
    let queue = queue.into_iter().map(|one| {
        let due = one.fire_at <= now;
        let (reason, tone) = match one.reason.as_str() { "limit" => ("After limit reset", 1), "pr" => ("Auto-fix", 2), _ => ("Scheduled", 0) };
        QueueRow {
            id: one.id.as_str().into(), chat: one.chat_id.as_str().into(), title: title_of(desk, &one.chat_id).or(one.chat_title.as_deref()).unwrap_or("Untitled thread").into(),
            reason: reason.into(), tone, words: one.text.as_str().into(), due,
            when: if due { "Sends when the thread is free".into() } else { format!("{}, {}", when::time_ahead(one.fire_at, now), when::countdown(one.fire_at, now)).into() },
        }
    });
    places.set_hooks_known(desk.lists.hooks.is_some());
    let hooks = OPEN.with_borrow(|open| desk.lists.hooks.iter().flatten().map(|hook| hook_row(open, hook, now)).collect());
    ROWS.with(|rows| {
        sync(&rows.notices, notices);
        sync(&rows.automations, automations.collect());
        sync(&rows.queue, queue.collect());
        sync(&rows.hooks, hooks);
    });
    places.set_has_bots(!desk.lists.bots.is_empty());
    rail(window);
    form(window, desk);
}

fn rail(window: &MainWindow) {
    let places = window.global::<Places>();
    let settings = settings::read();
    let hidden = settings.words("railHidden");
    let shows = |name: &str| !hidden.iter().any(|one| one == name);
    places.set_shows_chat(shows("home"));
    places.set_shows_notifications(shows("notifications"));
    places.set_shows_tasks(shows("tasks"));
    places.set_shows_automations(shows("automations"));
    places.set_shows_plugins(shows("plugins"));
    places.set_shows_assistant(shows("assistant"));
    places.set_shows_canvas(shows("canvas"));
    places.set_hides(settings.flag("railAutoHide"));
}

pub fn refresh(window: &MainWindow) { DESK.with_borrow(|desk| fill(window, desk)); }

/// What the open form is set to, but for the words in it.
fn form(window: &MainWindow, desk: &Desk) {
    let places = window.global::<Places>();
    OPEN.with_borrow(|open| {
        let input = &open.input;
        places.set_repeat(REPEATS.iter().position(|one| one.0 == input.repeat).unwrap_or(1) as i32);
        places.set_day(DAYS_FROM[input.day.min(6) as usize].into());
        places.set_mode(mode_name(&input.mode).into());
        places.set_bot(input.bot_id.as_ref().and_then(|id| desk.lists.bots.iter().find(|bot| bot.id == *id)).map(|bot| bot.name.as_str()).unwrap_or_default().into());
        let path = input.project_path.as_deref().unwrap_or_default();
        places.set_project(desk.lists.projects.iter().find(|one| !path.is_empty() && one.path == path).map_or("No project", |one| one.name.as_str()).into());
        places.set_thread(title_of(desk, &open.chat).map(|title| if title.is_empty() { "Untitled thread" } else { title }).unwrap_or_default().into());
        places.set_date(when::day_name(open.day, when::now()).into());
    });
    typed(window);
}

fn typed(window: &MainWindow) {
    let places = window.global::<Places>();
    let filled = |text: slint::SharedString| !text.trim().is_empty();
    OPEN.with_borrow_mut(|open| {
        open.time = read_time(&places.get_time());
        places.set_time_bad(open.time.is_none());
        places.set_ready(open.time.is_some() && filled(places.get_prompt()) && if open.form == Form::Automation { filled(places.get_name()) } else { !open.chat.is_empty() });
    });
}

/// Fills the form's words and shows the rest of it.
fn start(window: &MainWindow, open: Open, name: &str, prompt: &str, time: &str) {
    let places = window.global::<Places>();
    places.set_form_id(open.input.id.as_str().into());
    places.set_name(name.into());
    places.set_prompt(prompt.into());
    places.set_time(when::of_day(time).into());
    places.set_problem("".into());
    places.set_busy(false);
    OPEN.with_borrow_mut(|old| *old = Open { flipped: std::mem::take(&mut old.flipped), shown: std::mem::take(&mut old.shown), filters: std::mem::take(&mut old.filters), ..open });
    DESK.with_borrow(|desk| form(window, desk));
}

fn edit(window: &MainWindow, id: &str, idea: i32) {
    let old = DESK.with_borrow(|desk| desk.lists.automations.iter().find(|one| one.id == id).cloned());
    if old.is_none() && !id.is_empty() { return }
    let input = old.unwrap_or_else(|| {
        let (name, prompt, repeat, time) = usize::try_from(idea).ok().and_then(|at| IDEAS.get(at)).copied().unwrap_or(("", "", "daily", "09:00"));
        let settings = settings::read();
        let mode = settings.text("automationMode");
        Automation {
            name: name.into(), prompt: prompt.into(), repeat: repeat.into(), time: time.into(), day: 1,
            project_path: DESK.with_borrow(|desk| desk.lists.projects.iter().find(|one| !one.path.is_empty() && !Shelf::is_worktree(&one.path)).map(|one| one.path.clone())),
            mode: if mode != "plan" && MODES.iter().any(|one| one.0 == mode) { mode } else { "supervised" }.into(),
            ..Automation::default()
        }
    });
    let (name, prompt, time) = (input.name.clone(), input.prompt.clone(), input.time.clone());
    start(window, Open { form: Form::Automation, input, ..Open::default() }, &name, &prompt, &time);
    window.global::<App>().set_over(Over::Automation);
}

/// The form of an automation; "" for a new one.
pub fn open_automation(window: &MainWindow, id: &str) { edit(window, id, -1) }

fn save_automation(window: &MainWindow) {
    let places = window.global::<Places>();
    let change = OPEN.with_borrow(|open| {
        let one = &open.input;
        json!({ "op": "save", "id": Some(&one.id).filter(|id| !id.is_empty()), "input": {
            "name": places.get_name().trim(), "prompt": places.get_prompt().trim(), "projectPath": one.project_path, "modelId": one.model_id, "botId": one.bot_id, "mode": one.mode,
            "repeat": one.repeat, "time": open.time, "day": one.day,
        } })
    });
    tell(Do::Automate(change));
    window.global::<App>().set_over(Over::None);
}

/// A moment for the prompt that waits, in its two fields.
fn at(window: &MainWindow, ms: f64) {
    OPEN.with_borrow_mut(|open| open.day = when::day_of(ms));
    window.global::<Places>().set_time(when::of_day(&when::time_of(ms)).into());
    DESK.with_borrow(|desk| form(window, desk));
}

/// `kinds`, `branches` or `authors` of a webhook. The rest is sent as it was.
fn filter(id: &str, key: &str, value: Vec<String>) -> Option<Value> {
    DESK.with_borrow(|desk| {
        let hook = desk.lists.hooks.iter().flatten().find(|hook| hook["id"] == id)?;
        OPEN.with_borrow_mut(|open| {
            let mut now = filters(open, hook);
            now[key] = json!(value);
            open.filters.insert(id.into(), now.clone());
            Some(now)
        })
    })
}

const UPDATE: &str = "kodeWebhooks:updateWebhook";

fn set_hook(window: &MainWindow, id: &str, what: &str, value: &str) {
    let change = match what {
        "enabled" => json!({ "id": id, "enabled": !value.is_empty() }),
        "signed" => json!({ "id": id, "requireSignature": !value.is_empty() }),
        "show" => {
            OPEN.with_borrow_mut(|open| if !open.shown.remove(id) { open.shown.insert(id.into()); });
            return refresh(window);
        }
        // "branches" or "authors", while you type.
        _ => {
            let words = value.split([',', ' ']).map(str::trim).filter(|word| !word.is_empty()).map(Into::into).collect();
            let Some(filters) = filter(id, what, words) else { return };
            let id = id.to_string();
            return SAVE.with(|timer| timer.start(TimerMode::SingleShot, PAUSE, move || tell(Do::ChangeHook { mutation: UPDATE, change: json!({ "id": id, "filters": filters }) })));
        }
    };
    tell(Do::ChangeHook { mutation: UPDATE, change });
}

// ── Menus ───────────────────────────────────────────────────────────────────

pub fn list(desk: &Desk, name: &str, subject: &str) -> Option<List> {
    let wide = |wide, items| Some(List { items, wide, ..List::default() });
    let named = |id: &str, label: &str| MenuLineItem { id: id.into(), label: label.into(), ..plain() };
    OPEN.with_borrow(|open| match name {
        "rail" => {
            let settings = settings::read();
            let hidden = settings.words("railHidden");
            let mut items: Vec<_> = RAIL.iter().map(|(id, label, mark)| chosen(item(id, label, *mark), !hidden.iter().any(|one| one == id))).collect();
            items.extend([rule(), chosen(named("hide", "Auto-hide rail"), settings.flag("railAutoHide"))]);
            wide(208.0, items)
        }
        "activity-project" => {
            let now = NOTICE_PROJECT.with_borrow(Clone::clone);
            let mut names: Vec<&str> = desk.lists.projects.iter().filter(|one| !Shelf::is_worktree(&one.path)).map(|one| one.name.as_str()).collect();
            names.sort_unstable_by_key(|name| name.to_lowercase());
            names.dedup();
            wide(220.0, std::iter::once(chosen(named("", "All projects"), now.is_empty())).chain(names.into_iter().map(|name| chosen(named(name, name), now == name))).collect())
        }
        "activity-more" => wide(230.0, vec![item("settings", "Notification settings", Mark::Settings), rule(), danger(item("clear", "Clear all activity", Mark::Delete))]),
        "form-day" => wide(160.0, DAYS_FROM.iter().enumerate().map(|(at, label)| chosen(named(&at.to_string(), label), at as u32 == open.input.day)).collect()),
        "form-bot" => {
            let now = open.input.bot_id.clone().unwrap_or_default();
            let bots = desk.lists.bots.iter().map(|bot| chosen(MenuLineItem { about: "In its own thread, with its project and model".into(), ..named(&bot.id, &bot.name) }, bot.id == now));
            wide(300.0, std::iter::once(chosen(named("", "A new thread each time"), now.is_empty())).chain(bots).collect())
        }
        "form-project" => {
            let now = open.input.project_path.clone().unwrap_or_default();
            let mut items: Vec<_> = desk.lists.projects.iter().filter(|one| !one.path.is_empty() && !Shelf::is_worktree(&one.path)).map(|one| chosen(named(&one.path, &one.name), one.path == now)).collect();
            items.insert(if open.form == Form::Hook { 0 } else { items.len() }, chosen(named("", "No project"), now.is_empty()));
            wide(288.0, items)
        }
        "form-mode" => wide(288.0, MODES.iter().filter(|one| one.0 != "plan").map(|(id, label, says)| chosen(MenuLineItem { about: (*says).into(), ..named(id, label) }, *id == open.input.mode)).collect()),
        "prompt-thread" => wide(300.0, desk.lists.recent.iter().filter_map(|(id, _)| desk.lists.chats.iter().find(|chat| chat.0 == *id && !chat.4)).take(50).map(|chat| chosen(named(&chat.0, if chat.1.is_empty() { "Untitled thread" } else { &chat.1 }), chat.0 == open.chat)).collect()),
        "prompt-day" => {
            let now = when::now();
            wide(190.0, (0..AHEAD).map(|ahead| when::day_start(now, ahead)).map(|day| chosen(named(&day.to_string(), &when::day_name(day, now)), day == open.day)).collect())
        }
        "hook" => {
            let hook = desk.lists.hooks.iter().flatten().find(|hook| hook["id"] == subject)?;
            let mut items = vec![MenuLineItem { about: "The old link stops working".into(), ..item("link", "Make a new link", Mark::Again) }];
            if !said(hook, "signingSecret").is_empty() { items.push(MenuLineItem { about: "Change it in GitHub or GitLab too".into(), ..item("secret", "Make a new secret", Mark::Again) }); }
            items.extend([rule(), danger(item("delete", "Delete", Mark::Delete))]);
            wide(240.0, items)
        }
        "hook-kinds" => {
            let hook = desk.lists.hooks.iter().flatten().find(|hook| hook["id"] == subject)?;
            let on = listed(&filters(open, hook), "kinds");
            wide(300.0, KINDS.iter().map(|(id, label, hint)| chosen(MenuLineItem { about: (*hint).into(), ..named(id, label) }, on.iter().any(|one| one == id))).collect())
        }
        _ => None,
    })
}

/// Menus where you can choose more than once stay open. True when it was one.
pub fn flips(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    match (menu, id) {
        ("rail", "hide") => { let on = settings::read().flag("railAutoHide"); tell(Do::Set("railAutoHide".into(), json!(!on))); }
        ("rail", place) => {
            let mut hidden = settings::read().words("railHidden");
            match hidden.iter().position(|one| one == place) { Some(at) => { hidden.remove(at); } None => hidden.push(place.into()) }
            settings::settings_update([("railHidden".to_string(), json!(hidden))].into_iter().collect());
        }
        ("hook-kinds", kind) => {
            let mut on = DESK.with_borrow(|desk| desk.lists.hooks.iter().flatten().find(|hook| hook["id"] == subject).map(|hook| OPEN.with_borrow(|open| listed(&filters(open, hook), "kinds")))).unwrap_or_default();
            match on.iter().position(|one| one == kind) { Some(at) => { on.remove(at); } None => on.push(kind.into()) }
            if let Some(filters) = filter(subject, "kinds", on) { tell(Do::ChangeHook { mutation: UPDATE, change: json!({ "id": subject, "filters": filters }) }); }
        }
        _ => return false,
    }
    refresh(window);
    DESK.with_borrow(|desk| super::menus::show(window, desk, menu, subject));
    true
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    let some = |id: &str| Some(id.to_string()).filter(|id| !id.is_empty());
    match menu {
        "activity-project" => { NOTICE_PROJECT.set(id.into()); window.global::<Places>().set_notice_project(id.into()); refresh(window) }
        "activity-more" => if id == "settings" { super::settings::open(window, "notifications") } else { notices::clear(); refresh(window) },
        "form-day" => OPEN.with_borrow_mut(|open| open.input.day = id.parse().unwrap_or(1)),
        "form-bot" => OPEN.with_borrow_mut(|open| open.input.bot_id = some(id)),
        "form-project" => OPEN.with_borrow_mut(|open| open.input.project_path = some(id)),
        "form-mode" => OPEN.with_borrow_mut(|open| open.input.mode = id.into()),
        "prompt-thread" => OPEN.with_borrow_mut(|open| open.chat = id.into()),
        "prompt-day" => OPEN.with_borrow_mut(|open| open.day = id.parse().unwrap_or(open.day)),
        "hook" => {
            let change = |change| tell(Do::ChangeHook { mutation: UPDATE, change });
            match id {
                "link" => change(json!({ "id": subject, "rotateToken": true })),
                "secret" => change(json!({ "id": subject, "rotateSecret": true })),
                _ => {
                    let name = DESK.with_borrow(|desk| desk.lists.hooks.iter().flatten().find(|hook| hook["id"] == subject).map(|hook| said(hook, "name"))).unwrap_or_default();
                    let id = subject.to_string();
                    super::confirm(window, Question { title: format!("Delete {name}?"), about: "Its link stops working right away.".into(), action: "Delete".into(), danger: true, first: String::new() }, move |_| tell(Do::ChangeHook { mutation: "kodeWebhooks:deleteWebhook", change: json!({ "id": id }) }));
                }
            }
            return true;
        }
        _ => return false,
    }
    DESK.with_borrow(|desk| form(window, desk));
    true
}

// ── What threads report ─────────────────────────────────────────────────────

fn drop_toast(id: &str) { ROWS.with(|rows| if let Some(at) = rows.toasts.iter().position(|one| one.id == id) { rows.toasts.remove(at); }); }

/// Kept for the Notifications screen, and told where you asked for it.
pub fn told(window: &MainWindow, chat: &str, title: &str, kind: Kind, detail: &str, viewed: bool, (said, logo): (&str, &str)) {
    // Stopped by you: not news.
    if kind == Kind::Failed && detail.to_lowercase().contains("abort") { return }
    let settings = settings::read();
    let body = kind.told(detail);
    let focused = FOCUSED.get();
    let viewed = viewed && window.global::<App>().get_page() == Page::Work;
    notices::add(chat, title, &body, kind, focused && viewed, said, logo);
    // What it said tells more than that it finished.
    let body = if kind == Kind::Finished && !said.is_empty() { said.to_string() } else { body };
    let how = settings.text("threadNotifications");
    if how == "always" || (how == "background" && !focused) { crate::notify::show(title, &body); }
    // The sound comes with alerts off too.
    if settings.flag("notificationSound") {
        let name = settings.text("notificationSoundName").to_string();
        std::thread::spawn(move || if let Err(error) = engine::settings_info::play_sound(name) { tracing::debug!(%error, "no sound") });
    }
    if settings.flag("inAppNotifications") && focused && !viewed {
        let id = format!("toast-{:016x}", rand::random::<u64>());
        ROWS.with(|rows| {
            if rows.toasts.row_count() >= TOASTS { rows.toasts.remove(0); }
            rows.toasts.push(ToastRow { id: id.as_str().into(), chat: chat.into(), title: title.into(), body: body.into(), kind: kind as i32 });
        });
        Timer::single_shot(TOAST_STAYS, move || drop_toast(&id));
    }
}

/// The webhook in the form was made, or why it wasn't.
pub fn hook_made(window: &MainWindow, problem: Option<String>) {
    let (places, app) = (window.global::<Places>(), window.global::<App>());
    places.set_busy(false);
    match problem {
        Some(problem) => places.set_problem(problem.into()),
        None => if app.get_over() == Over::Hook { app.set_over(Over::None) },
    }
}

fn open_thread(window: &MainWindow, chat: &str) {
    tell(Do::Open(chat.into()));
    window.global::<App>().set_page(Page::Work);
}

pub fn wire(window: &MainWindow, to_work: UnboundedSender<work::Event>) {
    WORK.set(Some(to_work));
    let places = window.global::<Places>();
    ROWS.with(|rows| {
        places.set_notices(ModelRc::from(rows.notices.clone()));
        places.set_automations(ModelRc::from(rows.automations.clone()));
        places.set_queue(ModelRc::from(rows.queue.clone()));
        places.set_hooks(ModelRc::from(rows.hooks.clone()));
        places.set_toasts(ModelRc::from(rows.toasts.clone()));
    });
    places.set_ideas(model(IDEAS.iter().map(|(name, _, repeat, time)| StartIdea { name: (*name).into(), about: Automation { repeat: (*repeat).into(), time: (*time).into(), day: 1, ..Automation::default() }.when().into() }).collect::<Vec<_>>()));
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            places.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_refresh, |window| refresh(&window));
    on!(on_notice_tabbed, |window| refresh(&window));
    on!(on_open_notice, |window, id, chat| {
        notices::read(|one| one.id == id.as_str());
        refresh(&window);
        if !chat.is_empty() { open_thread(&window, &chat); }
    });
    on!(on_drop_notice, |window, id| { notices::remove(&id); refresh(&window) });
    on!(on_read_all, |window| { notices::read(|_| true); refresh(&window) });
    on!(on_clear_notices, |window| { notices::clear(); refresh(&window) });
    on!(on_decide, |_window, chat, ask, yes| tell(Do::Answer { chat: chat.into(), id: ask.into(), yes }));
    on!(on_choose, |_window, chat, ask, at| tell(Do::Pick { chat: chat.into(), id: ask.into(), at: at as usize }));
    on!(on_open_toast, |window, id, chat| { drop_toast(&id); if !chat.is_empty() { open_thread(&window, &chat); } });
    on!(on_drop_toast, |_window, id| drop_toast(&id));
    on!(on_open_thread, |window, chat| open_thread(&window, &chat));

    on!(on_edit_automation, |window, id, idea| edit(&window, &id, idea));
    on!(on_run_automation, |_window, id| tell(Do::WatchAutomation(id.into())));
    on!(on_drop_automation, |_window, id| tell(Do::Automate(json!({ "op": "remove", "id": id.as_str() }))));
    on!(on_flip_automation, |_window, id, on| tell(Do::Automate(json!({ "op": "enable", "id": id.as_str(), "enabled": on }))));
    on!(on_send_now, |_window, id| tell(Do::SendSoon(id.into())));
    on!(on_unqueue, |_window, id| tell(Do::Unschedule(id.into())));
    on!(on_copy, |window, words| if let Err(error) = super::copy(&words) { window.global::<App>().set_notice(error.to_string().into()) });

    on!(on_typed, |window| typed(&window));
    on!(on_pick_repeat, |window, at| {
        OPEN.with_borrow_mut(|open| open.input.repeat = REPEATS[(at as usize).min(3)].0.into());
        DESK.with_borrow(|desk| form(&window, desk));
    });
    on!(on_save_automation, |window| save_automation(&window));
    on!(on_new_prompt, |window| {
        let soon = when::now() + HOUR;
        let chat = DESK.with_borrow(|desk| desk.lists.recent.iter().find(|(id, _)| desk.lists.chats.iter().any(|chat| chat.0 == *id && !chat.4)).map(|one| one.0.clone())).unwrap_or_default();
        start(&window, Open { form: Form::Prompt, chat, day: when::day_of(soon), ..Open::default() }, "", "", &when::time_of(soon));
    });
    on!(on_preset, |window, preset| {
        let now = when::now();
        at(&window, match preset { 0 => now + HOUR, 1 => now + 3.0 * HOUR, _ => when::tomorrow_at_nine(now) });
    });
    on!(on_save_prompt, |window| {
        let text = window.global::<Places>().get_prompt().trim().to_string();
        let to = OPEN.with_borrow(|open| Some((open.chat.clone(), when::at_time(open.day, open.time.as_deref()?)?)));
        if let Some((chat, at)) = to { tell(Do::Queue { chat, text, at }); }
    });
    on!(on_new_hook, |window| {
        start(&window, Open { form: Form::Hook, ..Open::default() }, "", "", "09:00");
        window.global::<App>().set_over(Over::Hook);
    });
    on!(on_save_hook, |window| {
        let places = window.global::<Places>();
        if places.get_busy() { return }
        let (name, words) = (places.get_name().trim().to_string(), places.get_prompt().trim().to_string());
        let mut change = json!({ "name": if name.is_empty() { "Webhook".into() } else { name } });
        if !words.is_empty() { change["instructions"] = words.into(); }
        if let Some(path) = OPEN.with_borrow(|open| open.input.project_path.clone()) {
            change["projectName"] = places.get_project().as_str().into();
            change["projectPath"] = path.into();
        }
        places.set_problem("".into());
        places.set_busy(true);
        tell(Do::ChangeHook { mutation: "kodeWebhooks:createWebhook", change });
    });
    on!(on_flip_hook, |window, id| {
        let now = ROWS.with(|rows| rows.hooks.iter().find(|row| row.id == id).is_some_and(|row| row.open));
        OPEN.with_borrow_mut(|open| open.flipped.insert(id.into(), !now));
        refresh(&window);
    });
    on!(on_set_hook, |window, id, what, value| set_hook(&window, &id, &what, &value));
    refresh(window);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_webhook_says_where_it_goes_and_what_it_hears() {
        let hook = json!({ "id": "h", "name": "CI", "token": "abc", "enabled": true, "requireSignature": false, "filters": { "kinds": ["review", "ci"], "branches": ["main", "release/*"], "authors": [] } });
        let mut open = Open::default();
        let row = hook_row(&open, &hook, 0.0);
        assert_eq!((row.about.as_str(), row.reacts.as_str(), row.branches.as_str(), row.open), ("No project, not called yet", "CI failures, Changes requested", "main, release/*", true));
        assert!(row.link.ends_with("/kode/hooks/abc"), "{}", row.link);
        assert_eq!(link("https://quick-fox-1.convex.cloud/", "abc"), "https://quick-fox-1.convex.site/kode/hooks/abc");
        // What you changed counts before the backend has it.
        open.filters.insert("h".into(), json!({ "kinds": [], "branches": [], "authors": ["me"] }));
        open.flipped.insert("h".into(), false);
        let row = hook_row(&open, &json!({ "lastEventAt": 0.0, "projectName": "shop", "id": "h" }), 300_000.0);
        assert_eq!((row.about.as_str(), row.reacts.as_str(), row.authors.as_str(), row.open), ("shop, last called 5 min ago", "Any event", "me", false));
    }

    #[test]
    fn only_rows_that_changed_are_drawn_again() {
        let rows = VecModel::from(vec![1, 2, 3]);
        sync(&rows, vec![1, 4]);
        assert_eq!(rows.iter().collect::<Vec<_>>(), [1, 4]);
        sync(&rows, vec![1, 4, 5]);
        assert_eq!(rows.iter().collect::<Vec<_>>(), [1, 4, 5]);
        for now in [vec![1, 2, 4, 5], vec![0, 1, 4], vec![4], vec![], vec![7, 8, 9, 1], vec![1, 9, 8]] {
            sync(&rows, now.clone());
            assert_eq!(rows.iter().collect::<Vec<_>>(), now);
        }
    }

    #[test]
    fn ideas_can_be_saved_as_they_are() {
        for (_, prompt, repeat, time) in IDEAS { assert!(!prompt.is_empty() && REPEATS.iter().any(|one| one.0 == repeat) && read_time(time).as_deref() == Some(time)); }
    }
}
