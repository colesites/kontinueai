// The first run, the list of what there is to set up and try, and the tips
// that come up while you work. A step is done once the app has seen it; a tip
// is said once, when it is of use, and never two in a row.

use std::cell::RefCell;
use std::collections::BTreeSet;

use kontinue_ui::{Icons, Lesson, Welcome, WelcomeAgent, WelcomeMode, WelcomeStep};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slint::{ComponentHandle, Image};

use super::work::{DESK, Desk};
use super::{App, MainWindow, MenuKeys, Over, Page, Work, kept, settings as pages};
use crate::when;
use crate::work::models::{MODES, agent_model};
use crate::work::view::{Mood, TabKind};
use engine::device::{settings, store};

const DONE: &str = "kontinue.getting-started";
const TIPS: &str = "kontinue.tips";
/// Between one tip and the next.
const APART: f64 = 20.0 * 60_000.0;

struct Step { id: &'static str, group: &'static str, title: &'static str, text: &'static str, action: &'static str, icon: fn(&Icons) -> Image }

const STEPS: [Step; 10] = [
    Step { id: "agent", group: "Set up", title: "Connect an agent", text: "Claude Code, Codex, Cursor, Gemini and others run here with their own sign-in, on the plan you already pay for.", action: "Choose agents", icon: |icons| icons.get_bot() },
    Step { id: "project", group: "", title: "Open a project", text: "Pick a folder. Agents work in it, and it keeps its own threads, files and terminals.", action: "Open a folder", icon: |icons| icons.get_folder_new() },
    Step { id: "thread", group: "", title: "Start a thread", text: "Say what should be built or fixed. The agent reads the code, makes the change and shows you every line.", action: "New thread", icon: |icons| icons.get_new() },
    Step { id: "import", group: "", title: "Bring a session with you", text: "Go on with a session from Claude Code, Codex, Cursor, Gemini or OpenCode, or with a ChatGPT or Claude link.", action: "Import", icon: |icons| icons.get_import() },
    Step { id: "phone", group: "", title: "Take it with you", text: "Follow threads, answer questions and send work from your phone while this computer does it.", action: "Set it up", icon: |icons| icons.get_phone() },
    Step { id: "parallel", group: "Try next", title: "Run two threads at once", text: "Start a second one while the first works. In a worktree of its own it never touches the same files.", action: "New thread", icon: |icons| icons.get_columns() },
    Step { id: "browser", group: "", title: "Point at your app", text: "Open your app in a browser tab, click what should change and write a note. The agent gets the element and a picture.", action: "Open the browser", icon: |icons| icons.get_web() },
    Step { id: "design", group: "", title: "Design a screen", text: "Say what you need and change it by hand. The agent builds it and checks the result against the design.", action: "Open Design", icon: |icons| icons.get_design() },
    Step { id: "pr", group: "", title: "Open a pull request", text: "Commit, push and open it from Source control. The agent can then keep its checks green.", action: "Source control", icon: |icons| icons.get_pull() },
    Step { id: "bot", group: "", title: "Give a bot a job", text: "It starts by itself: every morning, when a check fails, or when someone asks for your review.", action: "New bot", icon: |icons| icons.get_due() },
];

struct Tip { id: &'static str, title: &'static str, text: &'static str, action: &'static str, when: fn(&Desk) -> bool }

/// The first one that is of use now is said.
const LESSONS: [Tip; 6] = [
    Tip { id: "steer", title: "Keep writing while it works", text: "What you send joins the work at its next step, or waits its turn. Nothing is stopped.", action: "", when: |desk| desk.panes.iter().any(|pane| pane.busy) },
    Tip { id: "tabs", title: "Put two side by side", text: "Drag a tab to the edge of the page and let go where it turns blue.", action: "", when: |desk| desk.panes.len() == 1 && desk.panes[0].tabs.len() > 1 },
    Tip { id: "review", title: "Read it before you ship it", text: "Source control shows every line that changed. Leave a note on one and the agent gets it.", action: "Show changes", when: |desk| desk.lists.recent.len() > 1 && desk.panes.iter().any(|pane| !pane.busy && pane.turns.len() > 1 && !pane.project.is_empty()) },
    Tip { id: "search", title: "Find anything", text: "Threads, messages, files, settings and commands are one search away.", action: "Search", when: |desk| desk.lists.chats.len() > 4 },
    Tip { id: "phone", title: "Leave the desk", text: "Answer an agent's questions and send it work from your phone.", action: "Set it up", when: |desk| desk.lists.chats.len() > 6 && !settings::read().flag("remoteControl") },
    Tip { id: "bot", title: "Something you ask every week?", text: "Give it to a bot. It works on a schedule, or when something happens on GitHub.", action: "New bot", when: |desk| desk.lists.chats.len() > 12 && desk.lists.bots.is_empty() },
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Tips { said: Vec<String>, last: f64 }

#[derive(Default)]
struct State { done: BTreeSet<String>, tips: Tips, /** The tip on screen. */ now: Option<&'static Tip>, /** You asked for the first questions again. */ asked: bool, began: f64 }

thread_local!(static STATE: RefCell<State> = RefCell::default());

/// The next tip, unless one was said a moment ago.
fn next(tips: &Tips, now: f64, of_use: impl Fn(&Tip) -> bool) -> Option<&'static Tip> {
    if now - tips.last < APART { return None }
    LESSONS.iter().find(|tip| !tips.said.iter().any(|id| id == tip.id) && of_use(tip))
}

/// What the app can see is done.
fn seen(desk: &Desk) -> Vec<&'static str> {
    let lists = &desk.lists;
    let has = |yes: bool, id| yes.then_some(id);
    let tab = |kind: TabKind| desk.panes.iter().any(|pane| pane.tabs.iter().any(|tab| tab.kind == kind));
    [
        has(lists.models.iter().any(|one| !one.agent.is_empty() && one.issue.is_empty()), "agent"),
        has(!lists.projects.is_empty(), "project"),
        has(!lists.chats.is_empty(), "thread"),
        has(settings::read().flag("remoteControl"), "phone"),
        has(lists.busy.iter().filter(|one| one.1 == Mood::Working).count() > 1, "parallel"),
        has(tab(TabKind::Browser), "browser"),
        has(tab(TabKind::Design), "design"),
        has(store().get("kode.pr-threads").is_some_and(|text| text.len() > 2), "pr"),
        has(!lists.bots.is_empty(), "bot"),
    ].into_iter().flatten().collect()
}

/// Something happened that the lists don't show.
pub fn did(window: &MainWindow, id: &str) {
    if STATE.with_borrow_mut(|state| state.done.insert(id.into())) { keep_done(); draw(window) }
}

fn keep_done() { STATE.with_borrow(|state| store().set(DONE, json!(state.done).to_string())) }

/// The lists changed: what is done now, and is there something worth saying?
pub fn look(window: &MainWindow, desk: &Desk) {
    let welcome = window.global::<Welcome>();
    let read = settings::read();
    let used = !desk.lists.projects.is_empty() || !desk.lists.chats.is_empty();
    // Someone with threads already knows their way around.
    if !read.flag("onboarded") && used && !welcome.get_first() { settings::settings_update([("onboarded".to_string(), json!(true))].into_iter().collect()); }
    let asked = STATE.with_borrow(|state| state.asked);
    let first = asked || (desk.lists.loaded && !used && !read.flag("onboarded"));
    if first && !welcome.get_first() { welcome.set_page(0) }
    welcome.set_first(first);
    if first { questions(window, desk) }

    let more = STATE.with_borrow_mut(|state| seen(desk).into_iter().filter(|id| state.done.insert(id.to_string())).count() > 0);
    if more { keep_done() }
    let now = when::now();
    STATE.with_borrow_mut(|state| {
        // Not in the first minute, and not over the questions.
        if state.now.is_none() && !first && read.flag("showTips") && now - state.began > 60_000.0 { state.now = next(&state.tips, now, |tip| (tip.when)(desk)) }
        if !read.flag("showTips") { state.now = None }
    });
    draw(window);
}

fn draw(window: &MainWindow) {
    let (welcome, icons) = (window.global::<Welcome>(), window.global::<Icons>());
    let (steps, done, tip) = STATE.with_borrow(|state| (
        STEPS.iter().map(|step| WelcomeStep { id: step.id.into(), group: step.group.into(), title: step.title.into(), text: step.text.into(), action: step.action.into(), icon: (step.icon)(&icons), done: state.done.contains(step.id) }).collect::<Vec<_>>(),
        STEPS.iter().filter(|step| state.done.contains(step.id)).count(),
        state.now.map(|tip| Lesson { id: tip.id.into(), title: tip.title.into(), text: tip.text.into(), action: tip.action.into() }).unwrap_or_default(),
    ));
    welcome.set_steps(kept(welcome.get_steps(), steps));
    welcome.set_done(done as i32);
    welcome.set_aside(done < STEPS.len() && !settings::read().flag("gettingStartedHidden"));
    welcome.set_lesson(tip);
}

// ── The first questions ─────────────────────────────────────────────────────

fn questions(window: &MainWindow, desk: &Desk) {
    let (welcome, read) = (window.global::<Welcome>(), settings::read());
    let state: &Value = &desk.lists.agents;
    let chosen = agent_model(read.text("defaultKodeModel")).map(|(agent, _)| agent.to_string()).unwrap_or_default();
    let mut agents = vec![WelcomeAgent { id: "".into(), name: "Kode".into(), logo: "kontinue".into(), note: "Ours, always here".into(), careful: false, chosen: chosen.is_empty() }];
    for one in read.providers() {
        let status = state["statuses"].as_array().into_iter().flatten().find(|status| status["instance"] == one.id.as_str());
        let Some(status) = status.filter(|status| status["installed"] == true) else { continue };
        let out = status["loggedIn"] == false;
        agents.push(WelcomeAgent { id: one.id.as_str().into(), name: one.label.as_str().into(), logo: crate::work::models::logo(&one).into(), note: if out { "Not signed in" } else if status["loggedIn"] == true { "Signed in" } else { "On this computer" }.into(), careful: out, chosen: chosen == one.id });
    }
    welcome.set_looking(!state["statuses"].is_array());
    welcome.set_agents(kept(welcome.get_agents(), agents));
    let mode = Some(read.text("defaultKodeMode")).filter(|mode| MODES.iter().any(|one| one.0 == *mode)).unwrap_or("supervised").to_string();
    welcome.set_modes(kept(welcome.get_modes(), MODES.iter().filter(|one| one.0 != "plan").map(|(id, name, about)| WelcomeMode { id: (*id).into(), name: (*name).into(), about: (*about).into(), chosen: *id == mode })));
    welcome.set_tells(read.text("threadNotifications") != "off");
}

fn choose(window: &MainWindow, key: &str, value: Value) {
    pages::change(window, [(key.to_string(), value)].into_iter().collect());
    DESK.with_borrow(|desk| questions(window, desk));
}

/// The first questions, again.
pub fn ask(window: &MainWindow) {
    STATE.with_borrow_mut(|state| state.asked = true);
    window.global::<App>().set_over(Over::None);
    DESK.with_borrow(|desk| look(window, desk));
}

pub fn open(window: &MainWindow) {
    let welcome = window.global::<Welcome>();
    let first = STATE.with_borrow(|state| STEPS.iter().find(|step| !state.done.contains(step.id)).map(|step| step.id));
    welcome.set_at(first.unwrap_or_default().into());
    draw(window);
    window.global::<App>().set_over(Over::Started);
}

/// Goes to where a step is done.
fn act(window: &MainWindow, step: &str) {
    let (app, work) = (window.global::<App>(), window.global::<Work>());
    app.set_over(Over::None);
    let settings = |section: &str| { app.set_section(section.into()); app.set_page(Page::Settings) };
    match step {
        "agent" => settings("agents"),
        "phone" => settings("remote"),
        "project" => { app.set_page(Page::Work); work.invoke_add_project() }
        "thread" | "parallel" => { app.set_page(Page::Work); work.invoke_start("".into()) }
        "import" => app.set_over(Over::Import),
        "browser" => { app.set_page(Page::Work); window.global::<super::NewTab>().invoke_go("browser".into()) }
        "design" => super::design::show(window),
        "pr" | "review" => window.global::<MenuKeys>().invoke_menu("changes".into()),
        "bot" => super::bots::open(window, ""),
        "search" => app.set_over(Over::Palette),
        _ => {}
    }
}

pub fn wire(window: &MainWindow) {
    STATE.with_borrow_mut(|state| *state = State {
        done: store().json::<Vec<String>>(DONE).into_iter().collect(), tips: store().json(TIPS), began: when::now(), ..State::default()
    });
    let welcome = window.global::<Welcome>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            welcome.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_choose_agent, |window, id| {
        // The first model it offers; none for our own.
        let model = DESK.with_borrow(|desk| desk.lists.models.iter().find(|one| one.agent == id.as_str() && one.issue.is_empty() && !id.is_empty()).map(|one| one.id.clone()));
        if !id.is_empty() && model.is_none() { return window.global::<App>().set_notice("Sign in to it first: Settings, Agents.".into()) }
        choose(&window, "defaultKodeModel", model.map_or(Value::Null, Value::String));
    });
    on!(on_choose_mode, |window, id| choose(&window, "defaultKodeMode", json!(id.as_str())));
    on!(on_set_tells, |window, on| choose(&window, "threadNotifications", json!(if on { "background" } else { "off" })));
    on!(on_finish, |window, then| {
        STATE.with_borrow_mut(|state| state.asked = false);
        pages::change(&window, [("onboarded".to_string(), json!(true))].into_iter().collect());
        window.global::<Welcome>().set_first(false);
        match then.as_str() { "folder" => act(&window, "project"), "import" => act(&window, "import"), "agents" => act(&window, "agent"), _ => {} }
        draw(&window);
    });
    on!(on_act, |window, step| act(&window, &step));
    on!(on_open, |window| open(&window));
    on!(on_put_away, |window| { pages::change(&window, [("gettingStartedHidden".to_string(), json!(true))].into_iter().collect()); draw(&window) });
    on!(on_learned, |window, how| {
        let Some(tip) = STATE.with_borrow_mut(|state| {
            let tip = state.now.take()?;
            state.tips.said.push(tip.id.into());
            state.tips.last = when::now();
            store().set(TIPS, json!(state.tips).to_string());
            Some(tip)
        }) else { return };
        match how.as_str() {
            "do" => act(&window, tip.id),
            "never" => { pages::change(&window, [("showTips".to_string(), json!(false))].into_iter().collect()); window.global::<App>().set_notice("No more tips. They are in Settings, General.".into()) }
            _ => {}
        }
        draw(&window);
    });
    draw(window);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tip_is_said_once_and_not_right_after_another() {
        let mut tips = Tips::default();
        let any = |_: &Tip| true;
        let first = next(&tips, 1e12, any).unwrap();
        assert_eq!(first.id, "steer");
        (tips.said, tips.last) = (vec![first.id.into()], 1e12);
        assert!(next(&tips, 1e12 + APART / 2.0, any).is_none());
        assert_eq!(next(&tips, 1e12 + APART, any).unwrap().id, "tabs");
        assert!(next(&tips, 1e12 + APART, |tip| tip.id == "steer").is_none());
    }

    #[test]
    fn every_step_and_tip_has_a_place_to_go() {
        let ids: BTreeSet<_> = STEPS.iter().map(|step| step.id).collect();
        assert_eq!(ids.len(), STEPS.len());
        for tip in LESSONS.iter().filter(|tip| !tip.action.is_empty()) { assert!(ids.contains(tip.id) || matches!(tip.id, "review" | "search"), "{}", tip.id) }
    }
}
