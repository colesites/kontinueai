// The dialog that makes or changes a bot, the menu of its row in the sidebar,
// and the ideas a new one can start from.

use std::cell::RefCell;
use std::rc::Rc;

use chrono::NaiveTime;
use kontinue_ui::{BotHook, BotIdea, BotTime, BotWatch, Bots};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model, VecModel};
use tokio::sync::mpsc::UnboundedSender;

use super::menus::{List, Mark, chosen, danger, item, plain, rule};
use super::work::{DESK, Desk};
use super::{App, MainWindow, MenuLineItem, Over, Question, model};
use crate::when;
use crate::work::models::{MODES, bare_name, mode_name};
use crate::work::shelf::{Bot, DAYS, Shelf};
use crate::work::watch::{WATCHES, by_anyone};
use crate::work::{self, Do};

/// What `Work.menu-for` says while the model picker chooses for a bot.
pub const PICKS: &str = "bot";
pub use crate::work::shelf::DAYS as DAYS_FROM;
pub const REPEATS: [(&str, &str); 4] = [("hourly", "Hourly"), ("daily", "Daily"), ("weekdays", "Weekdays"), ("weekly", "Weekly")];

/// One schedule in the form.
#[derive(Debug, Clone, PartialEq)]
struct Time {
    /// The automation it already is.
    id: Option<String>,
    name: String,
    prompt: String,
    repeat: String,
    day: u32,
    /// "HH:MM"; none while what was typed isn't a time.
    time: Option<String>,
}

struct Idea { name: &'static str, face: i32, hint: &'static str, job: &'static str, work: Option<(&'static str, &'static str, &'static str, &'static str)>, watches: &'static [&'static str] }

const IDEAS: [Idea; 4] = [
    Idea {
        name: "Triage", face: 2, hint: "Starts on new issues and failing checks",
        job: "When an issue comes in or a check fails, find the cause in the code, say how serious it is and propose the fix. Don't push anything.",
        work: None, watches: &["issue", "failing"],
    },
    Idea {
        name: "Second eyes", face: 3, hint: "Reads what you are asked to review",
        job: "When someone asks for my review, read the whole change and the code around it first. Tell me what it does in two sentences, then what is wrong or risky, with file and line, the worst first. Say so if it is fine. Don't post anything.",
        work: None, watches: &["review", "changes"],
    },
    Idea {
        name: "Scout", face: 0, hint: "A digest every morning",
        job: "Keep me up to date on this repository: what changed, what is stuck and what needs me.",
        work: Some(("Morning digest", "Write the digest: what was merged since your last one, pull requests waiting on me, failing checks, and the one thing I should do first. Keep it under a page.", "weekdays", "08:30")), watches: &[],
    },
    Idea {
        name: "Tidy", face: 1, hint: "Weekly upkeep",
        job: "Keep this project healthy: dependencies, flaky tests, dead code. Make small changes that are easy to review.",
        work: Some(("Weekly upkeep", "Update the dependencies that are safe to update and run the tests. Tell me what you left alone and why.", "weekly", "09:00")), watches: &[],
    },
];

#[derive(Default)]
struct Open {
    bot: Bot,
    times: Vec<Time>,
    /// The same, as drawn. A row stays the same one while you type in it.
    rows: Rc<VecModel<BotTime>>,
    before: Vec<Time>,
    hooks: Vec<String>,
}

thread_local! {
    static OPEN: RefCell<Open> = RefCell::default();
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

fn tell(what: Do) { WORK.with_borrow(|work| if let Some(work) = work { drop(work.send(work::Event::Do(what))) }) }

/// "8:30 am", "8:30 AM", "08:30", "20:30" and "8pm" → "08:30", "20:30"
pub fn read_time(text: &str) -> Option<String> {
    let text: String = text.to_uppercase().split_whitespace().collect();
    let half = text.ends_with("AM") || text.ends_with("PM");
    let whole = if half && !text.contains(':') { format!("{}:00{}", &text[..text.len() - 2], &text[text.len() - 2..]) } else { text };
    NaiveTime::parse_from_str(&whole, if half { "%I:%M%p" } else { "%H:%M" }).ok().map(|at| at.format("%H:%M").to_string())
}

fn drawn(one: &Time, typed: Option<&str>) -> BotTime {
    BotTime {
        name: one.name.as_str().into(),
        prompt: one.prompt.as_str().into(),
        repeat: REPEATS.iter().find(|(id, _)| *id == one.repeat).map_or("Daily", |(_, name)| name).into(),
        day: if one.repeat == "weekly" { DAYS[one.day.min(6) as usize].into() } else { "".into() },
        time: typed.map_or_else(|| one.time.as_deref().map(when::of_day).unwrap_or_default(), Into::into).into(),
        bad: one.time.is_none(),
    }
}

/// Everything but the rows, which are changed one by one.
fn show(window: &MainWindow, desk: &Desk) {
    let bots = window.global::<Bots>();
    OPEN.with_borrow(|open| {
        let bot = &open.bot;
        let folder = bot.project_path.as_deref().filter(|path| !path.is_empty());
        bots.set_project(folder.map_or("No project".into(), |path| desk.lists.projects.iter().find(|one| one.path == path).map_or_else(|| crate::side::tree::name(path).into(), |one| one.name.as_str().into())));
        bots.set_mode(mode_name(&bot.mode).into());
        let model_of = desk.lists.models.iter().find(|one| one.id == bot.model_id);
        bots.set_model(model_of.map_or_else(|| bare_name(&bot.model_id), |one| one.name.as_str()).into());
        bots.set_logo(model_of.map_or("kontinue", |one| one.logo.as_str()).into());
        // Without a project there is no GitHub to watch.
        bots.set_watches(model(WATCHES.iter().filter(|_| folder.is_some()).map(|(id, said, _)| {
            let on = bot.watches.iter().any(|one| one == id);
            BotWatch { said: (*said).into(), about: if on && matches!(bot.mode.as_str(), "auto" | "full_access") && by_anyone(id) { "Asks before it runs commands, as anyone can open one".into() } else { "".into() }, on }
        }).collect::<Vec<_>>()));
        bots.set_hooks(model(open.hooks.iter().map(|name| BotHook { name: name.as_str().into(), on: bot.webhooks.contains(name) }).collect::<Vec<_>>()));
    });
    typed(window);
}

/// The words changed: is it ready, and is it still one of the ideas?
fn typed(window: &MainWindow) {
    let bots = window.global::<Bots>();
    let job = bots.get_job();
    let done = OPEN.with_borrow(|open| open.times.iter().all(|one| !one.prompt.trim().is_empty() && one.time.is_some()));
    bots.set_ready(!bots.get_name().trim().is_empty() && done);
    bots.set_ideas(model(IDEAS.map(|idea| BotIdea { name: idea.name.into(), face: idea.face, hint: idea.hint.into(), chosen: job == idea.job })));
}

fn draw_times(window: &MainWindow) {
    let rows = OPEN.with_borrow_mut(|open| {
        open.rows = Rc::new(VecModel::from_iter(open.times.iter().map(|one| drawn(one, None))));
        open.rows.clone()
    });
    window.global::<Bots>().set_times(rows.into());
}

/// "" makes a new one.
pub fn open(window: &MainWindow, id: &str) {
    let opened = DESK.with_borrow(|desk| {
        let settings = engine::device::settings::read();
        let bot = desk.lists.bots.iter().find(|bot| bot.id == id).cloned();
        if bot.is_none() && !id.is_empty() { return false }
        let bot = bot.unwrap_or_else(|| {
            let (wanted, mode) = (settings.text("defaultKodeModel"), settings.text("defaultKodeMode"));
            Bot {
                face: (desk.lists.bots.len() % 8) as i32,
                project_path: desk.lists.projects.iter().find(|one| !Shelf::is_worktree(&one.path)).map(|one| one.path.clone()),
                model_id: if wanted.is_empty() { engine::api::KODE_MODEL } else { wanted }.into(),
                mode: if mode != "plan" && MODES.iter().any(|one| one.0 == mode) { mode } else { "supervised" }.into(),
                ..Bot::default()
            }
        });
        let times: Vec<Time> = desk.lists.automations.iter().filter(|one| !id.is_empty() && one.bot_id.as_deref() == Some(id))
            .map(|one| Time { id: Some(one.id.clone()), name: one.name.clone(), prompt: one.prompt.clone(), repeat: one.repeat.clone(), day: one.day, time: Some(one.time.clone()) }).collect();
        let bots = window.global::<Bots>();
        bots.set_id(id.into());
        bots.set_title(if id.is_empty() { "New bot".into() } else { format!("Edit {}", bot.name).into() });
        bots.set_name(bot.name.as_str().into());
        bots.set_job(bot.job.as_str().into());
        bots.set_face(bot.face);
        OPEN.set(Open { bot, before: times.clone(), times, hooks: desk.lists.hooks.iter().flatten().filter_map(|hook| Some(hook["name"].as_str()?.to_string())).collect(), rows: Rc::default() });
        draw_times(window);
        show(window, desk);
        true
    });
    if opened { window.global::<App>().set_over(Over::Bot); }
}

fn save(window: &MainWindow) {
    let bots = window.global::<Bots>();
    if !bots.get_ready() { return }
    let (mut bot, work) = OPEN.with_borrow(|open| {
        let work = open.times.iter().map(|one| {
            let same = open.before.contains(one);
            let input = json!({ "name": one.name.trim(), "prompt": one.prompt.trim(), "repeat": one.repeat, "time": one.time, "day": one.day });
            (one.id.clone(), if same { Value::Null } else { input })
        }).collect();
        (open.bot.clone(), work)
    });
    // Its thread may have been made since the dialog opened.
    if let Some(now) = DESK.with_borrow(|desk| desk.lists.bots.iter().find(|one| one.id == bot.id).cloned()) { bot.chat_id = now.chat_id; }
    (bot.name, bot.job, bot.face) = (bots.get_name().trim().into(), bots.get_job().trim().into(), bots.get_face());
    window.global::<App>().set_over(Over::None);
    tell(Do::SaveBot { bot, work });
}

fn remove(window: &MainWindow, id: &str) {
    let Some((name, idle)) = DESK.with_borrow(|desk| desk.lists.bots.iter().find(|one| one.id == id).map(|one| (one.name.clone(), desk.lists.idle.contains(&one.id)))) else { return };
    let about = if idle { "Its schedules stop." } else { "Its schedules stop. Its thread moves to your other threads." };
    let (weak, id) = (window.as_weak(), id.to_string());
    super::confirm(window, Question { title: format!("Remove {name}?"), about: about.into(), action: "Remove".into(), danger: true, ..Question::default() }, move |_| {
        if let Some(window) = weak.upgrade() { window.global::<App>().set_over(Over::None); }
        tell(Do::RemoveBot(id));
    });
}

pub fn list(desk: &Desk, name: &str, subject: &str) -> Option<List> {
    let wide = |items| Some(List { items, wide: 288.0, ..List::default() });
    let named = |id: &str, label: &str| MenuLineItem { id: id.into(), label: label.into(), ..plain() };
    let time = || OPEN.with_borrow(|open| subject.parse::<usize>().ok().and_then(|at| open.times.get(at).cloned()));
    match name {
        "bot" => {
            let mut items: Vec<_> = desk.lists.automations.iter().filter(|one| one.bot_id.as_deref() == Some(subject)).map(|one| item(&format!("run:{}", one.id), &format!("Run {} now", one.name), Mark::Play)).collect();
            if !items.is_empty() { items.push(rule()); }
            items.extend([item("edit", "Edit", Mark::Rename), danger(item("remove", "Remove", Mark::Delete))]);
            Some(List { items, wide: 208.0, ..List::default() })
        }
        "bot-project" => {
            let now = OPEN.with_borrow(|open| open.bot.project_path.clone().unwrap_or_default());
            let folders = desk.lists.projects.iter().filter(|one| !one.path.is_empty() && !Shelf::is_worktree(&one.path)).map(|one| chosen(named(&one.path, &one.name), one.path == now));
            wide(folders.chain([chosen(named("", "No project"), now.is_empty())]).collect())
        }
        "bot-mode" => {
            let now = OPEN.with_borrow(|open| open.bot.mode.clone());
            wide(MODES.iter().filter(|one| one.0 != "plan").map(|(id, label, says)| chosen(MenuLineItem { about: (*says).into(), ..named(id, label) }, *id == now)).collect())
        }
        "bot-repeat" => time().and_then(|time| wide(REPEATS.iter().map(|(id, label)| chosen(named(id, label), *id == time.repeat)).collect())),
        "bot-day" => time().and_then(|time| wide(DAYS.iter().enumerate().map(|(at, label)| chosen(named(&at.to_string(), label), at as u32 == time.day)).collect())),
        _ => None,
    }
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    match menu {
        "bot" => {
            match id {
                "edit" => open(window, subject),
                "remove" => remove(window, subject),
                _ => if let Some(id) = id.strip_prefix("run:") { tell(Do::RunAutomation(id.into())) },
            }
            return true;
        }
        "bot-project" => OPEN.with_borrow_mut(|open| open.bot.project_path = Some(id.to_string()).filter(|path| !path.is_empty())),
        "bot-mode" => OPEN.with_borrow_mut(|open| open.bot.mode = id.into()),
        "bot-repeat" | "bot-day" => change(subject.parse().unwrap_or(usize::MAX), |one| if menu == "bot-day" { one.day = id.parse().unwrap_or(1) } else { one.repeat = id.into() }, None),
        _ => return false,
    }
    DESK.with_borrow(|desk| show(window, desk));
    true
}

/// `typed` is what its time field says, left as it is while you type.
fn change(at: usize, change: impl FnOnce(&mut Time), typed: Option<&str>) {
    OPEN.with_borrow_mut(|open| {
        let Some(one) = open.times.get_mut(at) else { return };
        change(one);
        let before = open.rows.row_data(at).map(|row| row.time.to_string());
        open.rows.set_row_data(at, drawn(one, typed.or(before.as_deref())));
    });
}

pub fn model_id() -> String { OPEN.with_borrow(|open| open.bot.model_id.clone()) }

/// The picker chose for the bot in the dialog.
pub fn choose_model(window: &MainWindow, id: &str) {
    OPEN.with_borrow_mut(|open| open.bot.model_id = id.into());
    DESK.with_borrow(|desk| show(window, desk));
}

pub fn wire(window: &MainWindow, to_work: UnboundedSender<work::Event>) {
    WORK.set(Some(to_work));
    let bots = window.global::<Bots>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            bots.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_open, |window, id| open(&window, &id));
    on!(on_typed, |window| typed(&window));
    on!(on_save, |window| save(&window));
    on!(on_remove, |window| { let id = window.global::<Bots>().get_id(); remove(&window, &id) });
    on!(on_run, |_window, id| tell(Do::RunAutomation(id.into())));
    on!(on_take_idea, |window, at| if let Some(idea) = IDEAS.get(at as usize) {
        let bots = window.global::<Bots>();
        bots.set_name(idea.name.into());
        bots.set_face(idea.face);
        bots.set_job(idea.job.into());
        OPEN.with_borrow_mut(|open| open.bot.watches = idea.watches.iter().map(|one| one.to_string()).collect());
        OPEN.with_borrow_mut(|open| open.times = idea.work.iter().map(|(name, prompt, repeat, time)| Time { id: None, name: (*name).into(), prompt: (*prompt).into(), repeat: (*repeat).into(), day: 1, time: Some((*time).into()) }).collect());
        draw_times(&window);
        DESK.with_borrow(|desk| show(&window, desk));
    });
    on!(on_flip_watch, |window, at| {
        OPEN.with_borrow_mut(|open| if let Some((id, ..)) = WATCHES.get(at as usize) {
            match open.bot.watches.iter().position(|one| one == id) {
                Some(at) => { open.bot.watches.remove(at); }
                None => open.bot.watches.push(id.to_string()),
            }
        });
        DESK.with_borrow(|desk| show(&window, desk));
    });
    on!(on_add_time, |window| {
        OPEN.with_borrow_mut(|open| {
            let one = Time { id: None, name: String::new(), prompt: String::new(), repeat: "daily".into(), day: 1, time: Some("09:00".into()) };
            open.rows.push(drawn(&one, None));
            open.times.push(one);
        });
        typed(&window);
    });
    on!(on_drop_time, |window, at| {
        OPEN.with_borrow_mut(|open| if (at as usize) < open.times.len() { open.times.remove(at as usize); open.rows.remove(at as usize); });
        typed(&window);
    });
    on!(on_type_time, |window, at, name, prompt, time| {
        change(at as usize, |one| (one.name, one.prompt, one.time) = (name.into(), prompt.into(), read_time(&time)), Some(&time));
        typed(&window);
    });
    on!(on_flip_hook, |window, at| {
        OPEN.with_borrow_mut(|open| if let Some(name) = open.hooks.get(at as usize).cloned() {
            match open.bot.webhooks.iter().position(|one| *one == name) {
                Some(at) => { open.bot.webhooks.remove(at); }
                None => open.bot.webhooks.push(name),
            }
        });
        DESK.with_borrow(|desk| show(&window, desk));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_as_people_type_them() {
        assert_eq!(["8:30 am", "08:30", "20:30", "8:05PM", "12:00 AM", "8pm"].map(|text| read_time(text).unwrap_or_default()), ["08:30", "08:30", "20:30", "20:05", "00:00", "20:00"]);
        for wrong in ["", "8", "25:00", "8:75", "13:00 PM", "soon", "éam"] { assert_eq!(read_time(wrong), None, "{wrong}"); }
    }

    #[test]
    fn every_idea_is_ready_to_save() {
        for idea in &IDEAS {
            assert!(idea.work.is_some() || !idea.watches.is_empty(), "{} starts by itself", idea.name);
            assert!(idea.watches.iter().all(|one| WATCHES.iter().any(|known| known.0 == *one)));
            if let Some((_, prompt, repeat, time)) = idea.work { assert!(!prompt.is_empty() && REPEATS.iter().any(|one| one.0 == repeat) && read_time(time).as_deref() == Some(time)); }
        }
        let weekly = Time { id: None, name: "Upkeep".into(), prompt: "Do it".into(), repeat: "weekly".into(), day: 1, time: Some("09:00".into()) };
        let row = drawn(&weekly, None);
        assert_eq!((row.day.as_str(), row.time.as_str(), row.bad), ("Monday", "9:00 AM", false));
        assert!(drawn(&Time { time: None, ..weekly }, Some("9:")).bad);
    }
}
