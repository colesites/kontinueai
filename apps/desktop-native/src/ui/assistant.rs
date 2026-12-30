// The Assistant: one lasting conversation, the same on the web and the phone
// (convex/assistantChat.ts). It writes first when something needs you, answers
// what you ask, and what it wants to change waits for your yes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use kontinue_ui::{Assist, AssistChip, AssistKind, AssistTurn, Places, Theme};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, VecModel};
use tokio::task::JoinHandle;

use super::canvas::{Call, Caller};
use super::menus::{List, Mark, chosen, danger, item, off, plain, rule};
use super::settings::later;
use super::{App, MainWindow, MenuLineItem, Page, Question, block, confirm, model, open_link};
use crate::backend::{Args, Data, to_convex};
use crate::{markdown, when};

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WATCH: [(f64, &str); 4] = [(1.0, "Every hour"), (2.0, "Every 2 hours"), (4.0, "Every 4 hours"), (8.0, "Twice a day")];
/// New things count as seen once you had time to look at them.
const SEEN: Duration = Duration::from_millis(2500);
/// How many messages are shown at first, and how many more each time.
const PAGE: usize = 60;

/// The blocks of a message, kept so that only what changed is drawn again.
#[derive(Default)]
struct Said { text: String, blocks: Vec<markdown::Block>, rows: Rc<VecModel<kontinue_ui::Block>> }

#[derive(Default)]
struct State {
    data: Option<Arc<dyn Data>>,
    call: Option<Caller>,
    follow: Vec<JoinHandle<()>>,
    /// Follows the conversation; started again when you ask for older messages.
    list: Option<JoinHandle<()>>,
    limit: usize,
    /// The answer of assistant:get, once it is there.
    about: Option<Value>,
    items: Option<Vec<Value>>,
    more: bool,
    trouble: String,
    said: HashMap<String, Said>,
    dark: bool,
    /// What you sent, until the account has it.
    sending: Option<(String, f64)>,
    /// The message you answer: its id and a few of its words.
    answers: Option<(String, String)>,
    /// Apps that are connected.
    apps: Vec<String>,
    /// Settings as you are changing them.
    draft: Value,
    web: String,
    /// Suggestions you answered, until the account says so too.
    busy: HashSet<String>,
    seen: Option<slint::Timer>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn app_name(id: &str) -> String {
    match id {
        "github" => "GitHub".into(), "gmail" => "Gmail".into(), "google_calendar" => "Google Calendar".into(), "google_drive" => "Google Drive".into(), "google_sheets" => "Google Sheets".into(),
        "notion" => "Notion".into(), "vercel" => "Vercel".into(), "todoist" => "Todoist".into(), "microsoft" => "Microsoft 365".into(),
        other => other.replace('_', " "),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str { value[key].as_str().unwrap_or_default() }

fn args(fields: Value) -> Args { fields.as_object().cloned().unwrap_or_default().into_iter().map(|(key, value)| (key, to_convex(value))).collect() }

/// "Clear the old invites" as the end of "It will …".
fn lower(said: &str) -> String {
    let mut letters = said.chars();
    letters.next().map_or_else(String::new, |first| first.to_lowercase().chain(letters).collect())
}

/// "Tomorrow, 8:00 AM" in the middle of a sentence; "Mon, 8:00 AM" stays.
fn day(said: &str) -> String { if said.starts_with("To") { lower(said) } else { said.into() } }

fn summary(about: Option<&Value>, now: f64) -> String {
    let Some(about) = about else { return String::new() };
    if about["settings"]["enabled"] != true { return "Answers you here. It doesn't write on its own yet.".into() }
    let brief = about["nextBriefAt"].as_f64().map(|at| format!("Next brief {}", day(&when::due(at, now))));
    let watch = about["nextWatchAt"].as_f64().map(|at| format!("next check {}", day(&when::due(at, now))));
    let said: Vec<String> = [brief, watch].into_iter().flatten().collect();
    if said.is_empty() { "On".into() } else { said.join(", ") }
}

/// A few words that say which message is meant.
fn named(one: &Value) -> String {
    let words = if text(one, "title").is_empty() { text(one, "body") } else { text(one, "title") };
    words.replace(['#', '*', '_', '`', '>'], "").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(160).collect()
}

/// "Reads Gmail and GitHub", or how to begin.
fn reads(apps: &[String]) -> String {
    let names: Vec<String> = apps.iter().map(|one| app_name(one)).collect();
    match names.as_slice() {
        [] => "Connect apps".into(),
        [one] => format!("Reads {one}"),
        [one, two] => format!("Reads {one} and {two}"),
        [one, two, rest @ ..] => format!("Reads {one}, {two} and {} more", rest.len()),
    }
}

fn kind_of(one: &Value) -> AssistKind {
    match text(one, "kind") { "user" => AssistKind::Yours, "brief" => AssistKind::Brief, "alert" => AssistKind::Alert, "action" => AssistKind::Action, _ => AssistKind::Reply }
}

fn day_words(at: f64, now: f64) -> String {
    let days = ((when::day_of(now) - when::day_of(at)) / 86_400_000.0).round();
    if days <= 0.0 { "Today".into() } else if days == 1.0 { "Yesterday".into() } else { when::day_name(when::day_of(at), now) }
}

/// The messages as rows. A row that didn't change stays the same, so what you
/// select or point at isn't drawn again while an answer grows.
fn rows(state: &mut State, now: f64) -> Vec<AssistTurn> {
    let State { items, said, dark, sending, busy, .. } = state;
    let (items, dark) = (items.as_deref().unwrap_or_default(), *dark);
    said.retain(|id, _| items.iter().any(|one| text(one, "_id") == id));
    let mut last = String::new();
    let mut fresh_day = |at: f64| { let day = day_words(at, now); if day == last { String::new() } else { last = day.clone(); day } };
    let mut all: Vec<AssistTurn> = items.iter().map(|one| {
        let (id, kind, at) = (text(one, "_id"), kind_of(one), one["createdAt"].as_f64().unwrap_or(now));
        let blocks = if matches!(kind, AssistKind::Yours | AssistKind::Action) { ModelRc::default() } else {
            let kept = said.entry(id.to_string()).or_default();
            if kept.text != text(one, "body") {
                let blocks = markdown::blocks(text(one, "body"));
                super::update_rows(&kept.rows, &kept.blocks, &blocks, |one| block(one, dark, ""));
                (kept.text, kept.blocks) = (text(one, "body").into(), blocks);
            }
            kept.rows.clone().into()
        };
        AssistTurn {
            id: id.into(), kind, day: fresh_day(at).into(), title: text(one, "title").into(), text: text(one, "body").into(), blocks,
            source: one["source"].as_str().map(app_name).unwrap_or_default().into(), when: when::clock_of(at).into(), url: text(one, "url").into(),
            will: one["actionSummary"].as_str().filter(|will| !will.is_empty()).unwrap_or(text(one, "body")).into(),
            status: text(one, "status").into(), result: text(one, "result").into(), working: text(one, "working").into(), about: text(&one["about"], "title").into(),
            busy: one["status"] == "running" || busy.contains(id),
        }
    }).collect();
    // It stands there at once, a little lighter until the account has it.
    if let Some((words, at)) = sending && !items.iter().any(|one| one["kind"] == "user" && text(one, "body") == words && one["createdAt"].as_f64().is_some_and(|made| made > *at - 5_000.0)) {
        all.push(AssistTurn { id: "sending".into(), kind: AssistKind::Yours, day: fresh_day(now).into(), text: words.as_str().into(), busy: true, ..AssistTurn::default() });
    }
    all
}

fn draw(window: &MainWindow) {
    let (assist, now) = (window.global::<Assist>(), when::now());
    let dark = window.global::<Theme>().get_dark();
    let turns = STATE.with_borrow_mut(|state| {
        // Code is coloured when it is made, so a new theme makes it again.
        if state.dark != dark { state.dark = dark; state.said.clear() }
        assist.set_loading(state.about.is_none() || state.items.is_none());
        assist.set_trouble(state.trouble.as_str().into());
        assist.set_summary(summary(state.about.as_ref(), now).into());
        assist.set_reads(reads(&state.apps).into());
        assist.set_about(state.answers.as_ref().map_or("", |one| one.1.as_str()).into());
        assist.set_earlier(state.more);
        if let Some(about) = &state.about {
            assist.set_can_use(about["canUse"] == true);
            assist.set_can_watch(about["canWatch"] == true);
            assist.set_enabled(about["settings"]["enabled"] == true);
        }
        let items = state.items.as_deref().unwrap_or_default();
        assist.set_writing(items.iter().any(|one| one["kind"] == "reply" && one["status"] == "running"));
        // On the rail: what is new, and what waits for your yes.
        window.global::<Places>().set_assistant_count(items.iter().filter(|one| one["status"] == "new" || one["status"] == "pending").count() as i32);
        rows(state, now)
    });
    assist.set_turns(super::kept(assist.get_turns(), turns));
    look_seen(window);
}

/// Tells the account that you saw what is new, after a moment.
fn look_seen(window: &MainWindow) {
    let here = window.global::<App>().get_page() == Page::Assistant && window.global::<Assist>().get_tab() == 0 && STATE.with_borrow(|state| state.items.iter().flatten().any(|one| one["status"] == "new"));
    STATE.with_borrow_mut(|state| {
        if !here { state.seen = None; return }
        if state.seen.is_some() { return }
        let (timer, weak) = (slint::Timer::default(), window.as_weak());
        timer.start(slint::TimerMode::SingleShot, SEEN, move || if let Some(window) = weak.upgrade() { STATE.with_borrow_mut(|state| state.seen = None); change(&window, "assistant:markAllSeen", json!({}), |_, _| {}) });
        state.seen = Some(timer);
    });
}

// ── Settings ────────────────────────────────────────────────────────────────

fn zone() -> String { iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into()) }

/// Starts the settings over from what the account has.
fn begin(window: &MainWindow) {
    let assist = window.global::<Assist>();
    let on = STATE.with_borrow_mut(|state| {
        let Some(about) = &state.about else { return false };
        state.draft = about["settings"].clone();
        // The first time, it is set up for where you are and only needs a click.
        if state.draft["enabled"] != true { (state.draft["enabled"], state.draft["timezone"]) = (true.into(), zone().into()) }
        true
    });
    if !on { return }
    STATE.with_borrow(|state| {
        let draft = &state.draft;
        assist.set_draft_enabled(draft["enabled"] == true);
        assist.set_draft_brief_enabled(draft["briefEnabled"] == true);
        assist.set_draft_brief_time(text(draft, "briefTime").into());
        assist.set_draft_timezone(text(draft, "timezone").replace('_', " ").into());
        assist.set_draft_watch_enabled(draft["watchEnabled"] == true);
        assist.set_draft_notes(text(draft, "notes").into());
        assist.set_draft_push(draft["deliverPush"] == true);
        assist.set_draft_email(draft["deliverEmail"] == true);
    });
    assist.set_save_error("".into());
    chips(window);
}

fn days(draft: &Value) -> Vec<u64> { draft["briefDays"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|day| day as u64).collect() }
/// None: every app that is connected.
fn sources(draft: &Value) -> Option<Vec<String>> { Some(draft["sources"].as_array()?.iter().filter_map(|one| one.as_str().map(str::to_string)).collect::<Vec<_>>()).filter(|all| !all.is_empty()) }

fn offered(least: f64) -> impl Iterator<Item = &'static (f64, &'static str)> { WATCH.iter().filter(move |one| one.0 >= least) }

fn chips(window: &MainWindow) {
    let assist = window.global::<Assist>();
    STATE.with_borrow(|state| {
        let (on, reads) = (days(&state.draft), sources(&state.draft));
        assist.set_draft_days(model(DAYS.iter().enumerate().map(|(at, label)| AssistChip { id: at.to_string().as_str().into(), label: (*label).into(), on: on.contains(&(at as u64)) }).collect::<Vec<_>>()));
        assist.set_draft_sources(model(state.apps.iter().map(|id| AssistChip { id: id.as_str().into(), label: app_name(id).into(), on: reads.as_ref().is_none_or(|all| all.contains(id)) }).collect::<Vec<_>>()));
        let every = state.draft["watchEveryHours"].as_f64().unwrap_or(4.0);
        assist.set_draft_watch(WATCH.iter().find(|one| one.0 == every).map_or("Every 4 hours", |one| one.1).into());
    });
}

/// "8:5" and "8.30" as the server wants them: "08:05", "08:30".
fn time(typed: &str) -> Option<String> {
    let (hour, minute) = typed.trim().split_once([':', '.'])?;
    let (hour, minute): (u32, u32) = (hour.trim().parse().ok()?, minute.trim().parse().ok()?);
    (hour < 24 && minute < 60).then(|| format!("{hour:02}:{minute:02}"))
}

fn save(window: &MainWindow) {
    let assist = window.global::<Assist>();
    let Some(at) = time(&assist.get_draft_brief_time()) else { return assist.set_save_error("Type the time like 08:00.".into()) };
    let fields = STATE.with_borrow_mut(|state| {
        let draft = &mut state.draft;
        draft["enabled"] = assist.get_draft_enabled().into();
        draft["briefEnabled"] = assist.get_draft_brief_enabled().into();
        draft["briefTime"] = at.into();
        draft["watchEnabled"] = (assist.get_draft_watch_enabled() && assist.get_can_watch()).into();
        draft["notes"] = assist.get_draft_notes().trim().into();
        draft["deliverPush"] = assist.get_draft_push().into();
        draft["deliverEmail"] = assist.get_draft_email().into();
        draft.clone()
    });
    (assist.set_saving(true), assist.set_save_error("".into()));
    change(window, "assistant:save", json!({ "settings": fields }), |window, came| {
        let assist = window.global::<Assist>();
        assist.set_saving(false);
        match came { Ok(()) => { assist.set_tab(0); say(window, "Saved") } Err(error) => assist.set_save_error(error.into()) }
    });
}

// ── Doing things ────────────────────────────────────────────────────────────

fn change(window: &MainWindow, mutation: &'static str, fields: Value, then: impl FnOnce(&MainWindow, Result<(), String>) + Send + 'static) {
    let Some(data) = STATE.with_borrow(|state| state.data.clone()) else { return then(window, Err("Sign in first.".into())) };
    later(window, data.change(mutation, args(fields)), move |window, came| then(window, came.map(drop).map_err(|error| error.to_string())));
}

/// Says something beside the name for a few seconds.
fn say(window: &MainWindow, what: &str) {
    window.global::<Assist>().set_notice(what.into());
    let (weak, what) = (window.as_weak(), what.to_string());
    slint::Timer::single_shot(Duration::from_secs(5), move || if let Some(window) = weak.upgrade() { let assist = window.global::<Assist>(); if assist.get_notice() == what.as_str() { assist.set_notice("".into()) } });
}

/// Your yes or no to something it wants to change.
fn settle(window: &MainWindow, mutation: &'static str, id: &str) {
    let id = id.to_string();
    STATE.with_borrow_mut(|state| state.busy.insert(id.clone()));
    draw(window);
    change(window, mutation, json!({ "itemId": id }), move |window, came| {
        STATE.with_borrow_mut(|state| state.busy.remove(&id));
        if let Err(error) = came { window.global::<App>().set_notice(error.into()) }
        draw(window);
    });
}

fn run_now(window: &MainWindow, mode: &str) {
    let brief = mode == "brief";
    say(window, if brief { "Making your brief. It comes here in a minute." } else { "Checking your apps. You hear from it only if something needs you." });
    change(window, "assistant:runNow", json!({ "mode": mode }), move |window, came| if let Err(error) = came { say(window, &error) });
}

/// Keeps what you wrote, and has the answer written.
fn send(window: &MainWindow, words: &str) {
    let words = words.trim().to_string();
    if words.is_empty() { return }
    let Some(data) = STATE.with_borrow(|state| state.data.clone()) else { return window.global::<App>().set_notice("Sign in first.".into()) };
    let assist = window.global::<Assist>();
    let answers = STATE.with_borrow_mut(|state| { state.sending = Some((words.clone(), when::now())); state.answers.take() });
    let mut fields = json!({ "text": words, "timezone": zone() });
    if let Some((id, _)) = &answers { fields["about"] = json!(id) }
    assist.set_draft("".into());
    draw(window);
    later(window, data.change("assistantChat:say", args(fields)), move |window, came| {
        STATE.with_borrow_mut(|state| state.sending = None);
        match came {
            Ok(came) => if let Some(reply) = came["replyId"].as_str() { write(window, reply) },
            Err(error) => {
                // Nothing you wrote is lost.
                let assist = window.global::<Assist>();
                if assist.get_draft().is_empty() { assist.set_draft(words.into()) }
                STATE.with_borrow_mut(|state| if state.answers.is_none() { state.answers = answers });
                window.global::<App>().set_notice(error.to_string().into());
            }
        }
        draw(window);
    });
}

/// Asks the web app to write this answer. It goes on there when this window closes.
fn write(window: &MainWindow, reply: &str) {
    let Some(call) = STATE.with_borrow(|state| state.call.clone()) else { return };
    let reply = reply.to_string();
    later(window, call(Call::Post("/api/assistant/reply", json!({ "replyId": reply }))), move |window, came| if let Err(error) = came {
        // A page instead of an answer: that server doesn't have this yet.
        let why = if error.contains('<') || error.len() > 240 { "The answer couldn't be started. Try again.".to_string() } else { error };
        change(window, "assistantChat:fail", json!({ "replyId": reply, "why": why }), |_, _| {});
    });
}

fn again(window: &MainWindow, reply: &str) {
    let id = reply.to_string();
    change(window, "assistantChat:retry", json!({ "replyId": reply }), move |window, came| match came { Ok(()) => write(window, &id), Err(error) => window.global::<App>().set_notice(error.into()) });
}

/// Stops the answer that is being written; what is there stays.
fn stop(window: &MainWindow) {
    let running = STATE.with_borrow(|state| state.items.iter().flatten().rev().find(|one| one["kind"] == "reply" && one["status"] == "running").map(|one| text(one, "_id").to_string()));
    if let Some(id) = running { change(window, "assistantChat:stop", json!({ "replyId": id }), |_, _| {}) }
}

/// The next message answers this one; an empty id answers none.
fn answer(window: &MainWindow, id: &str) {
    STATE.with_borrow_mut(|state| state.answers = state.items.iter().flatten().find(|one| text(one, "_id") == id).map(|one| (id.to_string(), named(one))));
    draw(window);
    let assist = window.global::<Assist>();
    assist.set_focus(assist.get_focus() + 1);
}

fn follow(window: &MainWindow) {
    STATE.with_borrow_mut(|state| {
        let Some(data) = state.data.clone().filter(|_| state.follow.is_empty()) else { return };
        let mut hear = |query: &'static str, keep: fn(&mut State, Value)| {
            let weak = window.as_weak();
            state.follow.push(data.follow(query, args(json!({})), Box::new(move |came| {
                let Ok(came) = came else { return };
                let _ = weak.upgrade_in_event_loop(move |window| { STATE.with_borrow_mut(|state| keep(state, came)); draw(&window); chips(&window) });
            })));
        };
        hear("assistant:get", |state, came| state.about = Some(came));
        hear("connectors:listConnectors", |state, came| state.apps = came.as_array().into_iter().flatten().filter(|one| one["connected"] == true).filter_map(|one| one["provider"].as_str().map(str::to_string)).collect());
    });
    if STATE.with_borrow(|state| state.list.is_none()) { listen(window, PAGE) }
}

/// Follows the newest messages, this many.
fn listen(window: &MainWindow, limit: usize) {
    let Some(data) = STATE.with_borrow(|state| state.data.clone()) else { return };
    let weak = window.as_weak();
    let list = data.follow("assistantChat:list", args(json!({ "limit": limit as f64 })), Box::new(move |came| {
        let _ = weak.upgrade_in_event_loop(move |window| {
            STATE.with_borrow_mut(|state| {
                if state.limit != limit { return }
                match came {
                    Ok(came) => { state.items = Some(came["items"].as_array().cloned().unwrap_or_default()); state.more = came["more"] == true; state.trouble.clear() }
                    Err(error) => { tracing::warn!(%error, "the conversation with the assistant didn't come"); state.trouble = "The conversation couldn't be loaded. It comes back by itself.".into() }
                }
            });
            draw(&window);
        });
    }));
    STATE.with_borrow_mut(|state| { state.limit = limit; if let Some(old) = state.list.replace(list) { old.abort() } });
}

/// Signed in, or out again.
pub fn account(window: &MainWindow, data: Option<Arc<dyn Data>>) {
    STATE.with_borrow_mut(|state| {
        state.follow.drain(..).chain(state.list.take()).for_each(|one| one.abort());
        (state.data, state.about, state.items, state.sending, state.answers) = (data, None, None, None, None);
        (state.apps, state.said, state.trouble) = Default::default();
    });
    window.global::<Places>().set_assistant_count(0);
    // Followed from the start: the rail says when something waits for you.
    follow(window);
    draw(window);
}

pub fn list(name: &str) -> Option<List> {
    if name == "assist-more" {
        let (watches, empty) = STATE.with_borrow(|state| (state.about.as_ref().is_some_and(|about| about["canWatch"] == true), state.items.as_ref().is_none_or(Vec::is_empty)));
        let mut items = vec![item("brief", "Brief me now", Mark::Assistant)];
        if watches { items.push(item("watch", "Check my apps now", Mark::Bell)) }
        items.extend([item("apps", "Connected apps", Mark::Plugins), rule(), danger(off(item("clear", "Clear the conversation", Mark::Delete), empty))]);
        return Some(List { items, wide: 230.0, ..List::default() });
    }
    if name != "assist-watch" { return None }
    let (every, least) = STATE.with_borrow(|state| (state.draft["watchEveryHours"].as_f64(), state.about.as_ref().and_then(|about| about["minWatchHours"].as_f64()).unwrap_or(4.0)));
    let items = offered(least).map(|(hours, label)| chosen(MenuLineItem { id: hours.to_string().as_str().into(), label: (*label).into(), ..plain() }, every == Some(*hours))).collect();
    Some(List { items, wide: 200.0, ..List::default() })
}

pub fn pick(window: &MainWindow, menu: &str, id: &str) -> bool {
    if menu == "assist-more" {
        match id {
            "apps" => super::plugins::open(window, 2),
            "clear" => {
                let weak = window.as_weak();
                confirm(window, Question { title: "Clear the conversation?".into(), about: "Everything you two wrote is deleted, on all your devices. This can't be undone.".into(), action: "Clear".into(), danger: true, ..Question::default() }, move |_| if let Some(window) = weak.upgrade() { change(&window, "assistantChat:clear", json!({}), |window, came| if let Err(error) = came { window.global::<App>().set_notice(error.into()) }) });
            }
            mode => run_now(window, mode),
        }
        return true;
    }
    if menu != "assist-watch" { return false }
    if let Ok(hours) = id.parse::<f64>() { STATE.with_borrow_mut(|state| state.draft["watchEveryHours"] = json!(hours)); chips(window) }
    true
}

pub fn wire(window: &MainWindow, web: &str, call: Caller) {
    STATE.with_borrow_mut(|state| { state.web = web.trim_end_matches('/').into(); state.call = Some(call) });
    let assist = window.global::<Assist>();
    assist.set_loading(true);
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            assist.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_tabbed, |window, at| { follow(&window); draw(&window); if at == 1 { begin(&window) } });
    on!(on_send, |window, words| send(&window, &words));
    on!(on_stop, |window| stop(&window));
    on!(on_answer, |window, id| answer(&window, &id));
    on!(on_again, |window, id| again(&window, &id));
    on!(on_show_earlier, |window| listen(&window, STATE.with_borrow(|state| state.limit) + PAGE));
    on!(on_approve, |window, id| settle(&window, "assistant:approve", &id));
    on!(on_dismiss, |window, id| settle(&window, "assistant:dismiss", &id));
    assist.on_open_link(|url| open_link(&url));
    on!(on_toggle_day, |window, day| {
        STATE.with_borrow_mut(|state| {
            let mut on = days(&state.draft);
            if on.contains(&(day as u64)) { on.retain(|one| *one != day as u64) } else { on.push(day as u64) }
            on.sort_unstable();
            state.draft["briefDays"] = json!(on);
        });
        chips(&window);
    });
    on!(on_toggle_source, |window, id| {
        STATE.with_borrow_mut(|state| {
            let mut on = sources(&state.draft).unwrap_or_else(|| state.apps.clone());
            if on.iter().any(|one| one == id.as_str()) { on.retain(|one| one != id.as_str()) } else { on.push(id.to_string()) }
            // Every app is an empty list, so that one you connect later is read too.
            if on.len() == state.apps.len() { on.clear() }
            state.draft["sources"] = json!(on);
        });
        chips(&window);
    });
    on!(on_save, |window| save(&window));
    assist.on_see_plans(|| open_link(&format!("{}/pricing", STATE.with_borrow(|state| state.web.clone()))));
    on!(on_connect_apps, |window| super::plugins::open(&window, 2));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_as_people_type_them() {
        assert_eq!(time("8:05").as_deref(), Some("08:05"));
        assert_eq!(time(" 18.30 ").as_deref(), Some("18:30"));
        for wrong in ["", "8", "24:00", "8:75", "morning"] { assert_eq!(time(wrong), None, "{wrong}"); }
    }

    #[test]
    fn messages_become_rows() {
        let now = when::now();
        let mut state = State { items: Some(vec![
            json!({ "_id": "b", "kind": "brief", "status": "seen", "title": "Your brief", "body": "**Two** things.", "createdAt": now - 86_400_000.0 }),
            json!({ "_id": "u", "kind": "user", "status": "seen", "title": "", "body": "Thanks", "createdAt": now - 2.0 }),
            json!({ "_id": "r", "kind": "reply", "status": "running", "title": "", "body": "Half", "working": "Reading Gmail", "createdAt": now - 1.0 }),
        ]), sending: Some(("And this".into(), now)), ..State::default() };
        let first = rows(&mut state, now);
        assert_eq!(first.iter().map(|one| one.day.as_str()).collect::<Vec<_>>(), ["Yesterday", "Today", "", ""]);
        assert!(first[2].busy && first[3].busy && first[3].text == "And this");
        // What didn't change is the same row, so it isn't drawn again.
        state.items.as_mut().unwrap()[2]["body"] = json!("Half and more");
        let next = rows(&mut state, now);
        assert!(first[0] == next[0] && first[2] != next[2] && first[2].blocks == next[2].blocks);
        // The account has it now.
        state.items.as_mut().unwrap().push(json!({ "_id": "u2", "kind": "user", "status": "seen", "body": "And this", "createdAt": now }));
        assert_eq!(rows(&mut state, now).len(), 4);
    }

    #[test]
    fn says_what_it_reads() {
        let of = |all: &[&str]| reads(&all.iter().map(|one| one.to_string()).collect::<Vec<_>>());
        assert_eq!(of(&[]), "Connect apps");
        assert_eq!(of(&["gmail", "github"]), "Reads Gmail and GitHub");
        assert_eq!(of(&["gmail", "github", "notion", "vercel"]), "Reads Gmail, GitHub and 2 more");
    }

    #[test]
    fn what_is_next() {
        assert_eq!(summary(Some(&json!({ "settings": { "enabled": false } })), 0.0), "Answers you here. It doesn't write on its own yet.");
        assert_eq!(summary(Some(&json!({ "settings": { "enabled": true }, "nextBriefAt": null })), 0.0), "On");
        let now = when::now();
        let said = summary(Some(&json!({ "settings": { "enabled": true }, "nextBriefAt": now + 3_600_000.0 })), now);
        assert!(said.starts_with("Next brief "), "{said}");
    }
}
