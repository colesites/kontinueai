// The pull requests and issues of your projects on the Tasks screen, and the
// threads they start.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use engine::device::store;
use kontinue_ui::{GitAsk, GitLabel, GitRow, Reviewer, TaskFilter, Tasks};
use serde::Deserialize;
use serde_json::Value;
use slint::{Color, ComponentHandle, Weak};
use tokio::sync::mpsc::UnboundedSender;

use super::menus::{List, Mark, chosen, item, rule};
use super::work::{DESK, Desk};
use super::{App, MainWindow, Over, Page, kept, model};
use crate::side::pulls::{CheckState, Pull, Tone};
use crate::when;
use crate::work::{self, Do, shelf::Folder};

const TAB: &str = "kontinue.tasks.tab";
const TABS: [&str; 3] = ["mine", "prs", "issues"];
/// Which thread opened which pull request.
const THREADS: &str = "kode.pr-threads";
/// The most of an issue's text that goes to an agent.
const MOST: usize = 6_000;
const LABELS: usize = 3;
/// The most that is shown among your own tasks.
const ASKS: usize = 6;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Person { login: Option<String>, name: Option<String> }

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Label { name: String, color: Option<String> }

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Review { author: Option<Person>, state: String }

/// Fields GitHub leaves empty come as null.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Request {
    #[serde(flatten)]
    pull: Pull,
    author: Option<Person>,
    labels: Option<Vec<Label>>,
    latest_reviews: Option<Vec<Review>>,
    review_requests: Option<Vec<Person>>,
    state: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Issue {
    number: u32,
    title: String,
    url: String,
    author: Option<Person>,
    assignees: Option<Vec<Person>>,
    labels: Option<Vec<Label>>,
    updated_at: String,
    comments: Option<Vec<Value>>,
    body: Option<String>,
    state: String,
}

#[derive(Default)]
struct Loaded { pulls: Vec<(Request, Folder)>, issues: Vec<(Issue, Folder)>, problems: Vec<(Folder, String)>, /** Your name on GitHub. */ me: String, /** Closed ones are in it too. */ all: bool }

#[derive(Default)]
struct Open {
    /// Kept between visits, so coming back shows the lists at once.
    known: Option<Loaded>,
    loading: bool,
    /// The project that is shown, or all.
    project: Option<Folder>,
    /// What the lists are narrowed to, by the ids of `NARROW`.
    only: HashSet<String>,
    /// The one a new issue goes to.
    issue_in: Folder,
}

thread_local! {
    static OPEN: RefCell<Open> = RefCell::default();
    /// Open ones, closed ones or both.
    static STATE: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

fn tell(what: Do) { WORK.with_borrow(|work| if let Some(work) = work { drop(work.send(work::Event::Do(what))) }) }

fn projects() -> Vec<Folder> { DESK.with_borrow(|desk| folders(desk)) }
fn folders(desk: &Desk) -> Vec<Folder> { desk.lists.projects.iter().filter(|one| !one.path.is_empty()).cloned().collect() }

impl Request {
    /// Who has reviewed it and who was asked to, once each.
    fn reviewers(&self) -> Vec<(String, i32)> {
        let mut seen: Vec<(String, i32)> = Vec::new();
        let mut put = |who: Option<&String>, tone| {
            let Some(who) = who.filter(|who| !who.is_empty()) else { return };
            match seen.iter_mut().find(|one| one.0 == *who) { Some(one) => one.1 = tone, None => seen.push((who.clone(), tone)) }
        };
        for review in self.latest_reviews.iter().flatten() {
            put(review.author.as_ref().and_then(|author| author.login.as_ref()), match review.state.as_str() { "APPROVED" => 2, "CHANGES_REQUESTED" => 3, _ => 0 });
        }
        for asked in self.review_requests.iter().flatten() { put(asked.login.as_ref().filter(|login| !login.is_empty()).or(asked.name.as_ref()), 0); }
        seen
    }

    fn checks(&self) -> (String, i32) {
        let count = |state| self.pull.checks().iter().filter(|one| one.1 == state).count();
        match (count(CheckState::Failed), count(CheckState::Running), count(CheckState::Passed)) {
            (failed @ 1.., ..) => (format!("{failed} failing"), 3),
            (_, running @ 1.., _) => (format!("{running} running"), 1),
            (.., passed @ 1..) => (format!("{passed} passed"), 2),
            _ => ("None".into(), 4),
        }
    }

    fn prompt(&self) -> String {
        let pull = &self.pull;
        let todo = if pull.mergeable == "CONFLICTING" { "Resolve its merge conflicts with the base branch." }
            else if !pull.failing().is_empty() { "Find out why its checks fail and fix them." }
            else if pull.review_decision.as_deref() == Some("CHANGES_REQUESTED") { "Address the changes its reviewers asked for." }
            else { "Review it: read the diff, run what makes sense, and tell me what to change before it merges." };
        format!("Pull request #{}: {}\n{}\nBranch {} into {}.\n\n{todo}", pull.number, pull.title, pull.url, pull.head_ref_name, pull.base_ref_name)
    }
}

impl Issue {
    fn prompt(&self) -> String {
        let body: String = self.body.as_deref().unwrap_or_default().trim().chars().take(MOST).collect();
        format!("Work on issue #{}: {}\n{}\n\n{body}", self.number, self.title, self.url).trim().to_string()
    }
}

/// Every word is in its number, title, author, labels, or `more`.
fn matches(words: &str, number: u32, title: &str, author: &Option<Person>, labels: &Option<Vec<Label>>, more: &str) -> bool {
    let labels: Vec<&str> = labels.iter().flatten().map(|label| label.name.as_str()).collect();
    let text = format!("#{number} {title} {} {} {more}", author.as_ref().and_then(|one| one.login.as_deref()).unwrap_or_default(), labels.join(" ")).to_lowercase();
    words.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

fn labels(all: &Option<Vec<Label>>) -> slint::ModelRc<GitLabel> {
    model(all.iter().flatten().take(LABELS).map(|label| GitLabel {
        name: label.name.as_str().into(),
        ink: label.color.as_deref().and_then(|hex| u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()).map_or(Color::default(), |ink| Color::from_argb_encoded(0xff00_0000 | ink)),
    }).collect::<Vec<_>>())
}

fn thread_of(threads: &HashMap<String, Value>, url: &str) -> Option<String> { Some(threads.get(&url.to_lowercase())?["chatId"].as_str()?.to_string()) }

/// The buttons above the lists: id, name, and the tab they belong to.
const NARROW: [(&str, &str, i32); 6] = [("mine", "Yours", 1), ("review", "Needs your review", 1), ("failing", "Failing checks", 1), ("draft", "Drafts", 1), ("assigned", "Assigned to you", 2), ("opened", "Opened by you", 2)];
const STATES: [&str; 3] = ["Open", "Closed", "Open and closed"];

fn is(person: &Option<Person>, me: &str) -> bool { !me.is_empty() && person.as_ref().and_then(|one| one.login.as_deref()).is_some_and(|login| login.eq_ignore_ascii_case(me)) }
fn among(people: &Option<Vec<Person>>, me: &str) -> bool { people.iter().flatten().any(|one| is(&Some(one.clone()), me)) }
/// 0 open, 1 merged, 2 closed.
fn state_of(state: &str) -> i32 { match state { "MERGED" => 1, "CLOSED" => 2, _ => 0 } }
/// The chosen state is 0 for open, 1 for closed and 2 for both.
fn in_state(state: &str, chosen: i32) -> bool { chosen == 2 || (chosen == 0) == (state_of(state) == 0) }

impl Request {
    fn narrowed(&self, id: &str, me: &str) -> bool {
        match id { "mine" => is(&self.author, me), "review" => among(&self.review_requests, me), "failing" => self.checks().1 == 3, "draft" => self.pull.is_draft, _ => true }
    }

    /// Why it waits for you: its button, the words and their tone.
    fn waits(&self, me: &str) -> Option<(&'static str, String, i32)> {
        if state_of(&self.state) != 0 { return None }
        if among(&self.review_requests, me) { return Some(("Review", "Wants your review".into(), 1)) }
        if !is(&self.author, me) || self.pull.is_draft { return None }
        if self.pull.mergeable == "CONFLICTING" { return Some(("Fix", "Has conflicts".into(), 3)) }
        if self.checks().1 == 3 { return Some(("Fix", "Checks failing".into(), 3)) }
        if self.pull.review_decision.as_deref() == Some("CHANGES_REQUESTED") { return Some(("Fix", "Changes asked for".into(), 1)) }
        (self.pull.review_decision.as_deref() == Some("APPROVED")).then(|| ("Open", "Approved".into(), 2))
    }
}

impl Issue {
    fn narrowed(&self, id: &str, me: &str) -> bool { match id { "assigned" => among(&self.assignees, me), "opened" => is(&self.author, me), _ => true } }
}

fn draw(window: &MainWindow) {
    let tasks = window.global::<Tasks>();
    let (tab, words, now) = (tasks.get_tab(), tasks.get_words().to_string(), when::now());
    let projects = projects();
    OPEN.with_borrow_mut(|open| {
        // One that was removed since is all of them again.
        if open.project.as_ref().is_some_and(|one| !projects.iter().any(|other| other.id == one.id)) { open.project = None; }
        let mine = |project: &Folder| open.project.as_ref().is_none_or(|one| one.id == project.id);
        tasks.set_project(open.project.as_ref().map_or("All projects", |one| one.name.as_str()).into());
        tasks.set_one_project(open.project.is_some());
        tasks.set_has_projects(!projects.is_empty());
        tasks.set_loading(open.loading);
        tasks.set_known(open.known.is_some());
        let state = tasks.get_state();
        tasks.set_state_name(STATES[state.clamp(0, 2) as usize].into());
        let noun = if tab == 1 { "pull requests" } else { "issues" };
        let searched = words.trim();
        tasks.set_empty(if projects.is_empty() { "Add a project folder to see its pull requests and issues.".into() } else if searched.is_empty() { format!("No open {noun}.") } else { format!("No open {noun} match \"{searched}\".") }.into());
        let nothing = open.known.as_ref().is_none_or(|known| known.pulls.is_empty() && known.issues.is_empty());
        let said = |what: &str| open.known.as_ref().is_some_and(|known| known.problems.iter().any(|one| one.1.contains(what)));
        tasks.set_hub(if !nothing { 0 } else if said("isn't signed in") { 1 } else if said("isn't installed") { 2 } else { 0 });
        let Some(known) = &open.known else {
            tasks.set_filters(model(Vec::new()));
            tasks.set_asks(model(Vec::new()));
            tasks.set_rows(model(Vec::new()));
            return tasks.set_problems(model(Vec::new()));
        };
        tasks.set_pull_count(known.pulls.iter().filter(|one| mine(&one.1) && state_of(&one.0.state) == 0).count() as i32);
        tasks.set_issue_count(known.issues.iter().filter(|one| mine(&one.1) && state_of(&one.0.state) == 0).count() as i32);
        tasks.set_problems(model(known.problems.iter().filter(|one| mine(&one.0)).map(|(project, said)| format!("{}: {said}", project.name).into()).collect::<Vec<_>>()));
        let when = |at: &str| when::read(at).map(|at| when::age(at, now)).unwrap_or_default().into();
        let me = known.me.as_str();
        let on = |id: &str| open.only.contains(id);
        tasks.set_filters(model(NARROW.iter().filter(|one| tasks.get_hub() == 0 && one.2 == tab && (!me.is_empty() || matches!(one.0, "failing" | "draft"))).map(|(id, label, _)| TaskFilter {
            id: (*id).into(), label: (*label).into(), on: on(id),
            count: if tab == 1 { known.pulls.iter().filter(|one| mine(&one.1) && in_state(&one.0.state, state) && one.0.narrowed(id, me)).count() } else { known.issues.iter().filter(|one| mine(&one.1) && in_state(&one.0.state, state) && one.0.narrowed(id, me)).count() } as i32,
        }).collect::<Vec<_>>()));
        let pulls = known.pulls.iter().enumerate().filter_map(|(at, (one, project))| {
            let (action, why, tone) = one.waits(me)?;
            Some(GitAsk { issue: false, at: at as i32, title: one.pull.title.as_str().into(), place: format!("{} #{}", project.name, one.pull.number).into(), why: why.into(), tone, action: action.into() })
        });
        let issues = known.issues.iter().enumerate().filter(|(_, one)| state_of(&one.0.state) == 0 && among(&one.0.assignees, me)).map(|(at, (one, project))| GitAsk {
            issue: true, at: at as i32, title: one.title.as_str().into(), place: format!("{} #{}", project.name, one.number).into(), why: "Assigned to you".into(), tone: 0, action: "Start".into(),
        });
        tasks.set_asks(model(pulls.chain(issues).take(ASKS).collect::<Vec<_>>()));
        let narrowed = |fits: &dyn Fn(&str) -> bool| NARROW.iter().filter(|one| one.2 == tab && on(one.0)).all(|one| fits(one.0));
        let mut rows: Vec<GitRow> = if tab == 1 {
            let threads: HashMap<String, Value> = store().json(THREADS);
            known.pulls.iter().enumerate().filter(|(_, (one, project))| mine(project) && in_state(&one.state, state) && narrowed(&|id| one.narrowed(id, me)) && matches(&words, one.pull.number, &one.pull.title, &one.author, &one.labels, &format!("{} {}", project.name, one.pull.head_ref_name))).map(|(at, (one, project))| {
                let ((checks, checks_tone), (_, merge, tone)) = (one.checks(), one.pull.ready());
                GitRow {
                    at: at as i32,
                    number: format!("#{}", one.pull.number).into(),
                    title: one.pull.title.as_str().into(),
                    draft: one.pull.is_draft,
                    state: state_of(&one.state),
                    author: one.author.as_ref().and_then(|one| one.login.as_deref()).unwrap_or_default().into(),
                    labels: labels(&one.labels),
                    project: project.name.as_str().into(),
                    branch: one.pull.head_ref_name.as_str().into(),
                    added: format!("+{}", one.pull.additions).into(),
                    removed: format!("−{}", one.pull.deletions).into(),
                    people: model(one.reviewers().into_iter().map(|(name, tone)| Reviewer { name: name.into(), tone }).collect::<Vec<_>>()),
                    checks: checks.into(),
                    checks_tone,
                    merge: merge.into(),
                    merge_tone: match tone { Tone::Good => 2, Tone::Wait => 1, Tone::Bad => 3, Tone::Quiet => 0 },
                    when: when(&one.pull.updated_at),
                    action: if thread_of(&threads, &one.pull.url).is_some() { "Open thread" } else { "Start" }.into(),
                    ..GitRow::default()
                }
            }).collect()
        } else {
            known.issues.iter().enumerate().filter(|(_, (one, project))| mine(project) && in_state(&one.state, state) && narrowed(&|id| one.narrowed(id, me)) && matches(&words, one.number, &one.title, &one.author, &one.labels, &project.name)).map(|(at, (one, project))| GitRow {
                issue: true,
                state: state_of(&one.state),
                at: at as i32,
                number: format!("#{}", one.number).into(),
                title: one.title.as_str().into(),
                labels: labels(&one.labels),
                project: project.name.as_str().into(),
                author: one.author.as_ref().and_then(|one| one.login.as_deref()).filter(|login| !login.is_empty()).unwrap_or_default().into(),
                people: model(one.assignees.iter().flatten().filter_map(|one| Some(Reviewer { name: one.login.as_deref()?.into(), tone: 0 })).collect::<Vec<_>>()),
                comments: one.comments.as_ref().map_or(0, Vec::len).to_string().into(),
                when: when(&one.updated_at),
                action: "Start".into(),
                ..GitRow::default()
            }).collect()
        };
        if !rows.is_empty() { rows.insert(0, GitRow { header: true, issue: tab == 2, ..GitRow::default() }); }
        tasks.set_rows(kept(tasks.get_rows(), rows));
    });
}

async fn both(root: String, all: bool) -> (Result<Value, String>, Result<Value, String>) {
    #[cfg(any(debug_assertions, feature = "drive"))]
    if let Some(found) = crate::preview::github(&root) { return found }
    let state = || Some(if all { "all" } else { "open" }.to_string());
    tokio::join!(engine::panel::panel_pr_list(root.clone(), state()), engine::panel::panel_issue_list(root.clone(), state()))
}

fn load(window: &MainWindow) {
    if OPEN.with_borrow_mut(|open| std::mem::replace(&mut open.loading, true)) { return }
    draw(window);
    let (weak, projects, all) = (window.as_weak(), projects(), window.global::<Tasks>().get_state() != 0);
    drop(tauri::async_runtime::spawn(async move {
        let who = projects.first().map(|project| tauri::async_runtime::spawn(me(project.path.clone())));
        // All at once: each is its own call to GitHub's tool.
        let reading: Vec<_> = projects.into_iter().map(|project| (tauri::async_runtime::spawn(both(project.path.clone(), all)), project)).collect();
        let mut next = Loaded { all, ..Loaded::default() };
        for (read, project) in reading {
            let Ok((pulls, issues)) = read.await else { continue };
            match pulls.and_then(|all| serde_json::from_value::<Vec<Request>>(all).map_err(|error| error.to_string())) {
                Ok(all) => next.pulls.extend(all.into_iter().map(|one| (one, project.clone()))),
                // A folder that isn't on GitHub has nothing to show, which is no problem.
                Err(why) if why.to_lowercase().contains("no github remote") => {}
                Err(why) => next.problems.push((project.clone(), why)),
            }
            match issues.and_then(|all| serde_json::from_value::<Vec<Issue>>(all).map_err(|error| error.to_string())) {
                Ok(all) => next.issues.extend(all.into_iter().map(|one| (one, project.clone()))),
                Err(why) => tracing::debug!(%why, "no issues"),
            }
        }
        next.pulls.sort_by(|a, b| b.0.pull.updated_at.cmp(&a.0.pull.updated_at));
        next.issues.sort_by(|a, b| b.0.updated_at.cmp(&a.0.updated_at));
        if let Some(who) = who { next.me = who.await.unwrap_or_default(); }
        let _ = weak.upgrade_in_event_loop(move |window| {
            OPEN.with_borrow_mut(|open| (open.known, open.loading) = (Some(next), false));
            draw(&window);
            // You asked for closed ones while the open ones were being read.
            if !all && window.global::<Tasks>().get_state() != 0 { load(&window); }
        });
    }));
}

fn show_tab(window: &MainWindow, at: i32) {
    window.global::<Tasks>().set_tab(at);
    store().set(TAB, TABS[at.clamp(0, 2) as usize].into());
    draw(window);
}

async fn me(root: String) -> String {
    #[cfg(any(debug_assertions, feature = "drive"))]
    if crate::preview::github(&root).is_some() { return "sam".into() }
    engine::panel::github_login(&root).await.unwrap_or_default()
}

/// The address, number and title of the one at a place.
fn about(issue: bool, at: usize) -> Option<(String, u32, String)> {
    OPEN.with_borrow(|open| {
        let known = open.known.as_ref()?;
        if issue { known.issues.get(at).map(|one| (one.0.url.clone(), one.0.number, one.0.title.clone())) } else { known.pulls.get(at).map(|one| (one.0.pull.url.clone(), one.0.pull.number, one.0.pull.title.clone())) }
    })
}

/// A new thread in a project with these words ready to send.
pub(super) fn begin(window: &MainWindow, text: String) {
    let root = window.global::<super::Work>().get_root().to_string();
    let all = projects();
    let Some(project) = OPEN.with_borrow(|open| open.project.clone()).or_else(|| all.iter().find(|one| one.path == root).or(all.first()).cloned()) else {
        tell(Do::Draft("-".into()));
        tell(Do::Compose { chat: None, root: String::new(), text, send: false });
        return window.global::<App>().set_page(Page::Work);
    };
    tell(Do::Draft(project.id));
    tell(Do::Compose { chat: None, root: project.path, text, send: false });
    window.global::<App>().set_page(Page::Work);
}

/// What a row's button does: the thread it has, or a new one about it.
fn start(window: &MainWindow, issue: bool, at: usize) {
    let asked = OPEN.with_borrow(|open| {
        let known = open.known.as_ref()?;
        if !issue { known.pulls.get(at).map(|(one, project)| (Some(one.pull.url.clone()), one.prompt(), project.clone())) } else { known.issues.get(at).map(|(one, project)| (None, one.prompt(), project.clone())) }
    });
    let Some((url, text, project)) = asked else { return };
    match url.and_then(|url| thread_of(&store().json(THREADS), &url)) {
        Some(chat) => tell(Do::Open(chat)),
        None => {
            tell(Do::Draft(project.id));
            tell(Do::Compose { chat: None, root: project.path, text, send: false });
        }
    }
    window.global::<App>().set_page(Page::Work);
}

fn create(window: &MainWindow) {
    let tasks = window.global::<Tasks>();
    if tasks.get_issue_busy() || tasks.get_issue_title().trim().is_empty() { return }
    tasks.set_issue_busy(true);
    tasks.set_issue_problem("".into());
    let root = OPEN.with_borrow(|open| open.issue_in.path.clone());
    let (title, body) = (tasks.get_issue_title().to_string(), tasks.get_issue_body().to_string());
    let weak: Weak<MainWindow> = window.as_weak();
    drop(tauri::async_runtime::spawn(async move {
        let made = engine::panel::panel_issue_create(root, title, body).await;
        let _ = weak.upgrade_in_event_loop(move |window| {
            let (app, tasks) = (window.global::<App>(), window.global::<Tasks>());
            tasks.set_issue_busy(false);
            match made {
                Ok(_) => {
                    if app.get_over() == Over::Issue { app.set_over(Over::None); }
                    show_tab(&window, 2);
                    load(&window);
                }
                Err(why) => tasks.set_issue_problem(why.into()),
            }
        });
    }));
}

pub fn list(desk: &Desk, name: &str) -> Option<List> {
    let (every, now) = OPEN.with_borrow(|open| match name {
        "tasks-project" => Some((true, open.project.as_ref().map(|one| one.id.clone()))),
        "issue-project" => Some((false, Some(open.issue_in.id.clone()))),
        _ => None,
    }).or_else(|| (name == "tasks-state").then_some((false, None)))?;
    if name == "tasks-state" {
        let now = STATE.get();
        return Some(List { items: STATES.iter().enumerate().map(|(at, label)| chosen(kontinue_ui::MenuLineItem { id: at.to_string().into(), label: (*label).into(), ..super::menus::plain() }, at as i32 == now)).collect(), wide: 180.0, ..List::default() });
    }
    let mut items = Vec::new();
    if every { items.extend([chosen(item("all", "All projects", Mark::Repository), now.is_none()), rule()]); }
    items.extend(folders(desk).iter().map(|one| chosen(item(&format!("in:{}", one.id), &one.name, Mark::Folder), now.as_ref() == Some(&one.id))));
    Some(List { items, wide: 224.0, ..List::default() })
}

pub fn pick(window: &MainWindow, menu: &str, id: &str) -> bool {
    if menu == "tasks-state" {
        let state = id.parse().unwrap_or(0);
        STATE.set(state);
        window.global::<Tasks>().set_state(state);
        draw(window);
        if state != 0 && OPEN.with_borrow(|open| open.known.as_ref().is_none_or(|known| !known.all)) { load(window); }
        return true;
    }
    if menu != "tasks-project" && menu != "issue-project" { return false }
    let project = id.strip_prefix("in:").and_then(|id| projects().into_iter().find(|one| one.id == id));
    if menu == "tasks-project" {
        OPEN.with_borrow_mut(|open| open.project = project);
        draw(window);
    } else if let Some(project) = project {
        window.global::<Tasks>().set_issue_project(project.name.as_str().into());
        OPEN.with_borrow_mut(|open| open.issue_in = project);
    }
    true
}

pub fn wire(window: &MainWindow, to_work: UnboundedSender<work::Event>) {
    WORK.set(Some(to_work));
    let tasks = window.global::<Tasks>();
    let saved = store().get(TAB).unwrap_or_default();
    tasks.set_tab(TABS.iter().position(|tab| *tab == saved).unwrap_or(0) as i32);
    tasks.set_find_keys(super::shortcuts::label("mod+f").into());
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            tasks.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_shown, |window| { draw(&window); load(&window) });
    on!(on_refresh, |window| load(&window));
    on!(on_tabbed, |window, at| show_tab(&window, at));
    on!(on_find, |window| draw(&window));
    on!(on_start, |window, at| start(&window, window.global::<Tasks>().get_tab() == 2, at as usize));
    on!(on_start_ask, |window, issue, at| start(&window, issue, at as usize));
    on!(on_open_ask, |window, issue, at| if let Some((url, ..)) = about(issue, at as usize) { window.global::<App>().invoke_open_link(url.into()) });
    on!(on_take, |window, at| {
        let Some((url, number, title)) = about(window.global::<Tasks>().get_tab() == 2, at as usize) else { return };
        super::todo::keep(format!("{title} (#{number})"), url);
        window.global::<App>().set_notice("Added to your tasks".into());
    });
    on!(on_filter, |window, id| {
        OPEN.with_borrow_mut(|open| if !open.only.remove(id.as_str()) { open.only.insert(id.to_string()); });
        draw(&window);
    });
    on!(on_open_hub, |window| {
        let tab = window.global::<Tasks>().get_tab();
        let first = OPEN.with_borrow(|open| open.known.as_ref().and_then(|known| {
            let mine = |project: &Folder| open.project.as_ref().is_none_or(|one| one.id == project.id);
            known.pulls.iter().filter(|one| mine(&one.1)).map(|one| one.0.pull.url.clone()).chain(known.issues.iter().filter(|one| mine(&one.1)).map(|one| one.0.url.clone())).next()
        }));
        // ".../owner/repo/pull/7" is in ".../owner/repo".
        let url = first.and_then(|url| Some(format!("{}/{}", url.rsplitn(3, '/').nth(2)?, if tab == 1 { "pulls" } else { "issues" })));
        let every = if tab == 1 { "https://github.com/pulls" } else { "https://github.com/issues" };
        let one = OPEN.with_borrow(|open| open.project.is_some());
        window.global::<App>().invoke_open_link(url.filter(|_| one).unwrap_or_else(|| every.into()).into());
    });
    on!(on_set_up_hub, |window| {
        let command = if window.global::<Tasks>().get_hub() == 1 { "gh auth login --web --git-protocol https" } else if cfg!(target_os = "macos") { "brew install gh && gh auth login --web --git-protocol https" } else if cfg!(windows) { "winget install --id GitHub.cli" } else { "xdg-open https://github.com/cli/cli#installation" };
        window.global::<App>().set_page(Page::Work);
        tell(Do::Terminal { pane: super::work::pane_in_use(), name: "GitHub".into(), command: Some(command.into()), logo: Some("github".into()) });
    });
    on!(on_open, |window, at| if let Some((url, ..)) = about(window.global::<Tasks>().get_tab() == 2, at as usize) { window.global::<App>().invoke_open_link(url.into()) });
    on!(on_new_issue, |window| {
        let tasks = window.global::<Tasks>();
        let Some(project) = OPEN.with_borrow(|open| open.project.clone()).or_else(|| projects().into_iter().next()) else { return };
        tasks.set_issue_project(project.name.as_str().into());
        tasks.set_issue_title("".into());
        tasks.set_issue_body("".into());
        tasks.set_issue_problem("".into());
        OPEN.with_borrow_mut(|open| open.issue_in = project);
    });
    on!(on_create_issue, |window| create(&window));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_pull_request_says_what_to_do_about_it() {
        let read = |more: Value| -> Request {
            let mut whole = json!({ "number": 7, "title": "Pay", "url": "u", "headRefName": "feat/pay", "baseRefName": "main", "mergeable": "MERGEABLE", "labels": null, "latestReviews": null, "statusCheckRollup": null });
            whole.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            serde_json::from_value(whole).unwrap()
        };
        assert!(read(json!({})).prompt().starts_with("Pull request #7: Pay\nu\nBranch feat/pay into main.\n\nReview it"));
        assert!(read(json!({ "mergeable": "CONFLICTING" })).prompt().ends_with("Resolve its merge conflicts with the base branch."));
        let failed = read(json!({ "statusCheckRollup": [{ "__typename": "CheckRun", "name": "t", "status": "COMPLETED", "conclusion": "FAILURE" }] }));
        assert_eq!(failed.checks(), ("1 failing".into(), 3));
        assert!(failed.prompt().ends_with("fix them."));
        assert_eq!(read(json!({})).checks(), ("None".into(), 4));
    }

    #[test]
    fn a_reviewer_is_named_once() {
        let one: Request = serde_json::from_value(json!({ "latestReviews": [{ "author": { "login": "lena" }, "state": "APPROVED" }, { "author": { "login": "kwame" }, "state": "COMMENTED" }], "reviewRequests": [{ "login": "lena" }, { "name": "Core" }] })).unwrap();
        assert_eq!(one.reviewers(), [("lena".to_string(), 0), ("kwame".to_string(), 0), ("Core".to_string(), 0)]);
    }

    #[test]
    fn a_search_needs_every_word() {
        let author = Some(Person { login: Some("ada".into()), name: None });
        let labels = Some(vec![Label { name: "bug".into(), color: None }]);
        assert!(matches("#12 BUG ada", 12, "Double charge", &author, &labels, "shop"));
        assert!(matches("", 12, "Double charge", &None, &None, ""));
        assert!(!matches("bug other", 12, "Double charge", &author, &labels, "shop"));
    }
}
