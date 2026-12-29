// What stands beside the threads: the project's files, changes, pull requests
// and reviews, how much of each plan is used, and what runs on this computer.
// One task owns it; slow work runs elsewhere and comes back as an event.

pub mod ledger;
pub mod pulls;
pub mod review;
pub mod ship;
pub mod tree;
pub mod usage;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use engine::activity::ProcessUse;
use engine::device::{settings, store};
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::ipc::Channel;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::backend::Data;
use crate::when;
use crate::work::run::{Agents, Heard, Running, Turn};
use crate::work::{self, Hire, models};
use pulls::{Comment, Pull};
use review::Review;
use ship::{Draft, Info};
use tree::{Entry, Naming, Tree};

const USAGE_EVERY: u64 = 5 * 60;
const SERVERS_EVERY: u64 = 12;
const OPENED_WITH: &str = "kontinue.open-in";
const TREE_VIEW: &str = "kontinue.changes.tree";
const TITLES: &str = "kontinue/kode-1.0";

const APPS: [(&str, &str); 17] = [
    ("cursor", "Cursor"), ("vscode", "VS Code"), ("vscode-insiders", "VS Code Insiders"), ("windsurf", "Windsurf"), ("zed", "Zed"), ("sublime", "Sublime Text"),
    ("webstorm", "WebStorm"), ("intellij", "IntelliJ IDEA"), ("pycharm", "PyCharm"), ("goland", "GoLand"), ("rustrover", "RustRover"), ("android-studio", "Android Studio"),
    ("xcode", "Xcode"), ("ghostty", "Ghostty"), ("iterm", "iTerm"), ("warp", "Warp"), ("terminal", "Terminal"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab { #[default] Environment, Files, Changes, Review, Pulls }

#[derive(Debug, Clone)]
pub enum Do {
    /// The thread in front changed: its folder, its name, what git says there.
    Front { root: String, chat: String, title: String, git: Arc<Value> },
    Tab(Tab),
    Refresh(Tab),
    // Git
    Message(String),
    Commit { push: bool },
    Push,
    Fetch,
    Stage { paths: Vec<String>, on: bool },
    Discard(Vec<Value>),
    Write,
    GroupChanges(bool),
    // Files
    Fold(String),
    FoldAll,
    Find(String),
    Name(Naming),
    Named(String),
    NotNamed,
    Trash(String),
    Duplicate(String),
    Hold { path: String, moves: bool },
    Paste(String),
    OpenOutside(String),
    /// The file in front in the main area.
    Current(String),
    // Pull requests
    AllPulls(bool),
    Pull(String),
    Merge(String),
    MergeWith(String),
    Judge { url: String, action: &'static str, words: String },
    FixPull(String),
    ReviewPull(String),
    AutoFix { url: String, on: bool },
    // Reviews
    Scope(Value),
    Review,
    Again,
    StopReview,
    Show(String),
    Unfold(String),
    Mark { ids: Vec<String>, state: &'static str },
    /// Never report this kind again in this project.
    Learn(String),
    Fix(Vec<String>),
    Ask(String),
    Apply(String),
    Recheck,
    /// A turn of this thread changed files there.
    Changed { chat: String, root: String },
    Post,
    // The bar at the bottom
    Usage { all: bool },
    HidePlan(String),
    SignIn(String),
    Awake,
    Activity(bool),
    Servers,
    StopServer { root: String, pid: u32 },
    StopTask(String),
    // The folder
    OpenWith(String),
    Ship(ShipDo),
}

/// The dialog that commits, pushes and opens a pull request.
#[derive(Debug, Clone)]
pub enum ShipDo { Open(Goal), Close, Goal(Goal), Everything(bool), AsDraft(bool), Go(Draft) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Goal { Commit, Push, #[default] Pull }

/// The dialog as it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shipping {
    pub goal: Goal,
    pub draft: Draft,
    /// Goes up when a new draft should replace what the fields say.
    pub drafts: i32,
    pub drafting: bool,
    pub on_default: bool,
    pub branch: String,
    pub base: String,
    pub files: usize,
    pub commits: usize,
    /// Files that aren't staged, when only some are.
    pub left: usize,
    pub everything: bool,
    pub as_draft: bool,
    pub steps: Vec<(String, Step)>,
    pub problem: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step { Todo, Doing, Done, Failed }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Git { pub busy: String, pub problem: String, pub notice: String, pub writing: bool, pub grouped: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pulls { pub list: Vec<Pull>, pub known: bool, pub loading: bool, pub problem: String, pub all: bool, pub open: String, pub comments: Vec<Comment>, pub busy: String, pub failed: String, pub threads: HashMap<String, (String, String)>, pub fixes_itself: HashSet<String>, pub method: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reviewing { pub review: Option<Review>, pub scope: Value, pub show: String, pub open: HashSet<String>, pub commits: Vec<(String, String)>, pub problem: String, pub posted: bool, pub busy: bool }

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Server { pub pid: u32, pub port: u16, pub command: String, pub root: String }

/// Something the agent left running, or that ended.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Job { pub id: String, pub command: String, pub name: Option<String>, pub status: String, pub port: Option<u16>, pub started_at: f64 }

pub enum Show {
    Files { rows: Vec<tree::Row>, loading: bool, problem: String, finding: bool, held: bool },
    Git(Git),
    Message(String),
    Pulls(Box<Pulls>),
    Review(Box<Reviewing>),
    Usage { plans: Vec<usage::Plan>, known: bool, loading: bool, all: Vec<(String, String, String, bool)> },
    Here { computer: String, apps: Vec<(&'static str, &'static str)>, first: String },
    Awake(bool),
    Servers(Vec<Server>),
    Jobs { servers: Vec<Server>, jobs: Vec<Job> },
    Activity(Vec<(String, usize, f64, u64)>),
    Ship(Option<Box<Shipping>>),
    Tab(Tab),
    Notice(String),
}

pub trait Screen: Send + Sync {
    fn show(&self, what: Show);
}

pub enum Event {
    Do(Do),
    Connected(Arc<dyn Data>),
    SignedOut,
    Engine(String, Value),
    Account(Value),
    Here(String, Vec<&'static str>),
    Read { root: String, dir: String, entries: Result<Vec<Entry>, String> },
    All { root: String, files: Vec<String> },
    /// A change to the files is done; these folders look different, and this file opens.
    Changed { root: String, dirs: Vec<String>, open: Option<String>, problem: String },
    Done { root: String, result: Result<String, String>, clears: bool },
    Written { root: String, message: Result<String, String> },
    Pulls { root: String, all: bool, list: Result<Vec<Pull>, String> },
    Comments { url: String, list: Vec<Comment> },
    PullDone { result: Result<(), String> },
    Say { chat: Option<String>, text: String, send: bool },
    Commits(Vec<(String, String)>),
    Reviewed { root: String, id: String, event: Value },
    /// Something was committed there; this is what the branch is at now.
    Committed { root: String, sha: Option<String> },
    Doing { root: String, text: String },
    Applied { root: String, id: String, result: Result<(), String> },
    Posted(Result<(), String>),
    Used(Vec<usage::Saved>),
    Servers(Vec<Server>),
    Jobs(String, Vec<Server>, Vec<Job>),
    Activity(Vec<ProcessUse>),
    Drafted { number: u64, info: Option<Info>, staged: bool, left: usize, draft: Draft, last: bool },
    Shipped { at: usize, result: Result<Option<String>, String> },
}

pub struct Side {
    screen: Arc<dyn Screen>,
    tell: UnboundedSender<Event>,
    /// Workspaces, for what happens in a thread.
    work: UnboundedSender<work::Event>,
    app: tauri::AppHandle,
    hire: Hire,
    /// Asks Kontinue's small model one question.
    ask: AskOnce,
    data: Option<Arc<dyn Data>>,
    agents: Option<Arc<dyn Agents>>,
    root: String,
    chat: String,
    title: String,
    git_now: Arc<Value>,
    tab: Tab,
    git: Git,
    message: String,
    trees: HashMap<String, Tree>,
    reading: HashSet<String>,
    files_problem: String,
    pulls: Pulls,
    reviews: BTreeMap<String, Review>,
    /// The run of a project's review, and the agents answering it.
    running: HashMap<String, (String, Vec<Arc<dyn Running>>)>,
    reviewing: Reviewing,
    /// Reviews that started by themselves.
    alone: HashSet<String>,
    /// The thread that last changed files in a project, and its last commit that was seen.
    wrote: HashMap<String, String>,
    commits: HashMap<String, String>,
    providers: Value,
    account: Value,
    checking: usize,
    servers: Vec<Server>,
    activity: bool,
    seconds: u64,
    /// What the agents' own count said when the bar last showed it.
    counted: u64,
    shipping: Option<Shipping>,
    draft_number: u64,
    going: Option<Draft>,
    staged_only: bool,
    follow: Vec<tokio::task::JoinHandle<()>>,
}

pub type AskOnce = Arc<dyn Fn(String) -> futures_util::future::BoxFuture<'static, Result<String, String>> + Send + Sync>;

/// The small model that writes titles and commit messages.
pub fn small_model(clerk: Arc<crate::auth::Clerk>) -> AskOnce {
    Arc::new(move |said| {
        let clerk = clerk.clone();
        Box::pin(async move {
            let token = clerk.token("", false).await.map_err(|error| error.to_string())?;
            engine::ask_once(TITLES, token, &said).await
        })
    })
}

fn ship_info(root: &str, staged: bool) -> Result<Info, String> {
    let info = engine::panel::panel_git_ship_info(root.into(), None, Some(staged))?;
    let mut info: Info = serde_json::to_value(info).and_then(serde_json::from_value).map_err(|error| error.to_string())?;
    if staged {
        info.status = ship::staged(&info.status);
    }
    Ok(info)
}

fn text(value: &Value, key: &str) -> String { value[key].as_str().unwrap_or_default().to_string() }

impl Side {
    pub fn new(screen: Arc<dyn Screen>, work: UnboundedSender<work::Event>, app: tauri::AppHandle, hire: Hire, ask: AskOnce) -> (Self, UnboundedSender<Event>, UnboundedReceiver<Event>) {
        let (tell, events) = unbounded_channel();
        let side = Self {
            screen, tell: tell.clone(), work, app, hire, ask, data: None, agents: None, root: String::new(), chat: String::new(), title: String::new(), git_now: Arc::default(), tab: Tab::default(),
            git: Git { grouped: store().get(TREE_VIEW).as_deref() == Some("1"), ..Git::default() }, message: String::new(), trees: HashMap::new(), reading: HashSet::new(), files_problem: String::new(),
            pulls: Pulls::default(), reviews: review::saved(), running: HashMap::new(), reviewing: Reviewing { scope: json!({ "kind": "uncommitted" }), ..Reviewing::default() },
            alone: HashSet::new(), wrote: HashMap::new(), commits: HashMap::new(), providers: Value::Null, account: Value::Null, checking: 0, servers: Vec::new(), activity: false, seconds: 0, counted: 0, shipping: None, draft_number: 0, going: None, staged_only: false, follow: Vec::new(),
        };
        (side, tell, events)
    }

    pub async fn run(mut self, mut events: UnboundedReceiver<Event>) {
        self.job(|| {
            let apps = engine::open_in::open_in_apps();
            Event::Here(engine::remote_host::kode_computer_name().unwrap_or_else(|| "This computer".into()), apps)
        });
        self.awake();
        self.show_usage();
        self.screen.show(Show::Git(self.git.clone()));
        let mut second = tokio::time::interval(Duration::from_secs(1));
        second.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => self.on(event),
                    None => return,
                },
                _ = second.tick() => self.second(),
            }
        }
    }

    /// Work that blocks, on a thread of its own.
    fn job(&self, work: impl FnOnce() -> Event + Send + 'static) {
        let tell = self.tell.clone();
        tokio::task::spawn_blocking(move || drop(tell.send(work())));
    }

    fn later(&self, work: impl Future<Output = Event> + Send + 'static) {
        let tell = self.tell.clone();
        tokio::spawn(async move { drop(tell.send(work.await)) });
    }

    fn work(&self, what: work::Do) {
        let _ = self.work.send(work::Event::Do(what));
    }

    fn second(&mut self) {
        self.seconds += 1;
        if self.seconds % USAGE_EVERY == 0 {
            self.read_usage(true);
        }
        if self.counted != ledger::version() {
            self.counted = ledger::version();
            self.show_usage();
        }
        if self.seconds % SERVERS_EVERY == 0 {
            self.find_servers();
        }
        if self.activity && self.seconds % 2 == 0 {
            self.job(|| Event::Activity(engine::activity::app_activity()));
        }
        if self.tab == Tab::Environment && self.seconds % 5 == 0 {
            self.find_jobs();
        }
        if self.reviews.get(&self.root).is_some_and(Review::running) {
            self.show_review();
        }
    }

    fn on(&mut self, event: Event) {
        match event {
            Event::Do(what) => self.act(what),
            Event::Connected(data) => {
                self.agents = Some((self.hire)(data.clone()));
                let tell = self.tell.clone();
                self.follow.drain(..).for_each(|one| one.abort());
                self.follow.push(data.follow("kodeUsage:getUsage", Default::default(), Box::new(move |usage| {
                    if let Ok(usage) = usage {
                        let _ = tell.send(Event::Account(usage));
                    }
                })));
                self.data = Some(data);
                self.read_usage(true);
                self.find_servers();
            }
            Event::SignedOut => {
                self.follow.drain(..).for_each(|one| one.abort());
                (self.data, self.agents, self.account) = (None, None, Value::Null);
                self.show_usage();
            }
            Event::Engine(name, value) => self.engine(&name, value),
            Event::Account(usage) => {
                self.account = usage;
                self.show_usage();
            }
            Event::Here(computer, apps) => {
                let apps: Vec<_> = apps.into_iter().filter_map(|id| APPS.into_iter().find(|(known, _)| *known == id)).collect();
                let last = store().get(OPENED_WITH);
                let first = apps.iter().find(|(id, _)| Some(*id) == last.as_deref()).or(apps.first()).map(|(id, _)| id.to_string()).unwrap_or_default();
                self.screen.show(Show::Here { computer, apps, first });
            }
            Event::Read { root, dir, entries } => {
                self.reading.remove(&format!("{root}\n{dir}"));
                let Some(tree) = self.trees.get_mut(&root) else { return };
                match entries {
                    Ok(entries) => {
                        tree.put(&dir, entries);
                        self.files_problem.clear();
                    }
                    Err(problem) if dir.is_empty() => self.files_problem = problem,
                    // The folder was removed since.
                    Err(_) => {
                        tree.inside.remove(&dir);
                        tree.open.remove(&dir);
                    }
                }
                self.show_files();
            }
            Event::All { root, files } => {
                if let Some(tree) = self.trees.get_mut(&root) {
                    tree.all = Some(files);
                }
                self.show_files();
            }
            Event::Changed { root, dirs, open, problem } => {
                self.files_problem = problem;
                if let Some(tree) = self.trees.get_mut(&root) {
                    tree.all = None;
                    dirs.iter().filter(|dir| !dir.is_empty()).for_each(|dir| { tree.open.insert(dir.clone()); });
                }
                dirs.into_iter().for_each(|dir| self.read(&root, dir));
                if let Some(path) = open {
                    self.work(work::Do::OpenFile { root: root.clone(), path, keep: true, beside: false });
                }
                self.work(work::Do::Look(root));
                self.show_files();
            }
            Event::Done { root, result, clears } => {
                self.git.busy.clear();
                match result {
                    Ok(said) => {
                        self.git.notice = said;
                        if clears {
                            self.message.clear();
                            self.screen.show(Show::Message(String::new()));
                        }
                    }
                    Err(problem) => self.git.problem = problem,
                }
                self.screen.show(Show::Git(self.git.clone()));
                self.work(work::Do::Look(root));
            }
            Event::Written { root, message } => {
                self.git.writing = false;
                match message {
                    Ok(message) if root == self.root => {
                        self.message = message.clone();
                        self.screen.show(Show::Message(message));
                    }
                    Ok(_) => {}
                    Err(problem) => self.git.problem = problem,
                }
                self.screen.show(Show::Git(self.git.clone()));
            }
            Event::Pulls { root, all, list } if root == self.root && all == self.pulls.all => {
                (self.pulls.loading, self.pulls.known) = (false, true);
                match list {
                    Ok(mut list) => {
                        pulls::sort(&mut list);
                        (self.pulls.list, self.pulls.problem) = (list, String::new());
                    }
                    Err(problem) => self.pulls.problem = problem,
                }
                self.show_pulls();
            }
            Event::Pulls { .. } => {}
            Event::Comments { url, list } => {
                if url == self.pulls.open {
                    self.pulls.comments = list;
                    self.show_pulls();
                }
            }
            Event::PullDone { result } => {
                self.pulls.busy.clear();
                self.pulls.failed = result.err().unwrap_or_default();
                self.list_pulls();
            }
            Event::Say { chat, text, send } => {
                self.pulls.busy.clear();
                self.show_pulls();
                self.say(chat, text, send);
            }
            Event::Commits(commits) => {
                if self.reviewing.scope["kind"] == "commit" && self.reviewing.scope["sha"].is_null() {
                    self.reviewing.scope = json!({ "kind": "commit", "sha": commits.first().map(|(sha, _)| sha.clone()) });
                }
                self.reviewing.commits = commits;
                self.show_review();
            }
            Event::Reviewed { root, id, event } => self.reviewed(&root, &id, event),
            Event::Doing { root, text } => {
                if let Some(review) = self.reviews.get_mut(&root).filter(|review| review.running()) {
                    review.activity = text;
                }
                self.show_review();
            }
            Event::Applied { root, id, result } => match result {
                Ok(()) => {
                    self.mark(&root, &[id], "sent");
                    self.work(work::Do::Look(root.clone()));
                    self.recheck(&root);
                }
                Err(problem) => {
                    self.reviewing.problem = problem;
                    self.show_review();
                }
            },
            Event::Committed { root, sha } => {
                let Some(sha) = sha else { return };
                if self.commits.insert(root.clone(), sha.clone()).as_ref() != Some(&sha) {
                    self.review_in(&root, json!({ "kind": "commit", "sha": sha }), true);
                }
            }
            Event::Posted(result) => {
                self.reviewing.busy = false;
                self.reviewing.posted = result.is_ok();
                self.reviewing.problem = result.err().unwrap_or_default();
                self.show_review();
            }
            Event::Used(said) => {
                self.checking = self.checking.saturating_sub(1);
                usage::keep(said);
                self.show_usage();
            }
            Event::Servers(servers) => {
                if servers != self.servers {
                    self.servers = servers.clone();
                    self.screen.show(Show::Servers(servers));
                }
            }
            Event::Jobs(root, servers, jobs) => {
                if root == self.root {
                    let ports: HashSet<u16> = jobs.iter().filter(|job| job.status == "running").filter_map(|job| job.port).collect();
                    self.screen.show(Show::Jobs { servers: servers.into_iter().filter(|server| !ports.contains(&server.port)).collect(), jobs });
                }
            }
            Event::Activity(list) => {
                let rows: Vec<Value> = list.iter().filter_map(|one| serde_json::to_value(one).ok()).collect();
                let rows = rows.iter().map(|one| (text(one, "name"), one["count"].as_u64().unwrap_or(1) as usize, one["cpu"].as_f64().unwrap_or_default(), one["memory"].as_u64().unwrap_or_default()));
                self.screen.show(Show::Activity(rows.collect()));
            }
            Event::Drafted { number, info, staged, left, draft, last } => self.drafted(number, info, staged, left, draft, last),
            Event::Shipped { at, result } => self.shipped(at, result),
        }
    }

    fn engine(&mut self, name: &str, value: Value) {
        match name {
            "providers-changed" => {
                self.providers = value;
                self.show_usage();
            }
            "settings-changed" => {
                self.awake();
                self.show_usage();
            }
            "project-changed" => {
                let root = text(&value, "root");
                if value["commit"] == true && settings::read().flag("autoReviewCommits") {
                    // The message is written before the commit is there, and hooks run in between.
                    let root = root.clone();
                    self.later(async move {
                        tokio::time::sleep(Duration::from_millis(2500)).await;
                        let place = root.clone();
                        let sha = tokio::task::spawn_blocking(move || engine::review::review_head(place)).await.ok().flatten();
                        Event::Committed { root, sha }
                    });
                }
                let Some(tree) = self.trees.get_mut(&root).filter(|_| value["structure"] == true || value["overflow"] == true) else { return };
                tree.all = None;
                let paths: Vec<&str> = value["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let dirs: Vec<String> = tree.inside.keys().filter(|dir| value["overflow"] == true || paths.iter().any(|path| tree::parent(path) == *dir || path == dir)).cloned().collect();
                dirs.into_iter().for_each(|dir| self.read(&root, dir));
            }
            "device-changed" => self.show_pulls(),
            "agent-spent" => {
                ledger::record(value["instance"].as_str().unwrap_or_default(), 1, value["tokens"].as_u64().unwrap_or_default());
                self.show_usage();
            }
            _ => {}
        }
    }

    fn act(&mut self, what: Do) {
        match what {
            Do::Front { root, chat, title, git } => self.front(root, chat, title, git),
            Do::Tab(tab) => {
                self.tab = tab;
                self.look();
            }
            Do::Refresh(tab) => match tab {
                Tab::Pulls => self.list_pulls(),
                Tab::Files => {
                    let dirs: Vec<String> = self.trees.get(&self.root).map(|tree| tree.inside.keys().cloned().collect()).unwrap_or_default();
                    let root = self.root.clone();
                    dirs.into_iter().for_each(|dir| self.read(&root, dir));
                }
                _ => self.work(work::Do::Look(self.root.clone())),
            },

            Do::Message(message) => self.message = message,
            Do::Commit { push } => self.commit(push),
            Do::Push => self.git("push", |root| engine::panel::panel_git_push(root).map(|()| "Pushed".into())),
            Do::Fetch => self.git("pull", |root| engine::panel::panel_git_pull(root).map(|()| "Up to date".into())),
            Do::Stage { paths, on } => self.git("stage", move |root| engine::panel::panel_git_stage(root, paths, on).map(|()| String::new())),
            Do::Discard(files) => self.git("discard", move |root| {
                for file in &files {
                    engine::panel::panel_git_discard(root.clone(), text(file, "path"), file["oldPath"].as_str().map(Into::into))?;
                }
                Ok(if files.iter().any(|file| file["status"] != "deleted") { format!("Your version is in {}", bin()) } else { String::new() })
            }),
            Do::Write => self.write(),
            Do::GroupChanges(on) => {
                self.git.grouped = on;
                store().set(TREE_VIEW, if on { "1" } else { "0" }.into());
                self.screen.show(Show::Git(self.git.clone()));
            }

            Do::Fold(dir) => {
                let tree = self.tree();
                tree.here = dir.clone();
                if !tree.open.remove(&dir) {
                    tree.open.insert(dir);
                }
                self.look();
            }
            Do::FoldAll => {
                self.tree().open.clear();
                self.show_files();
            }
            Do::Find(words) => {
                let root = self.root.clone();
                let tree = self.tree();
                tree.looking = words;
                if tree.all.is_none() && !tree.looking.trim().is_empty() {
                    self.job(move || Event::All { files: engine::api::project_files(root.clone()).unwrap_or_default(), root });
                }
                self.show_files();
            }
            Do::Name(naming) => {
                let tree = self.tree();
                tree.looking.clear();
                if let Naming::New { dir, .. } = &naming
                    && !dir.is_empty()
                {
                    tree.open.extend(tree::above(&format!("{dir}/x")));
                }
                tree.naming = Some(naming);
                self.look();
            }
            Do::Named(name) => self.named(name),
            Do::NotNamed => {
                self.tree().naming = None;
                self.show_files();
            }
            Do::Trash(path) => self.files(move |root| {
                engine::api::trash_path(root, path.clone())?;
                Ok((vec![tree::parent(&path).into()], None))
            }),
            Do::Duplicate(path) => self.files(move |root| {
                let to = beside(&root, tree::parent(&path), tree::name(&path))?;
                engine::api::copy_path(root, path.clone(), to)?;
                Ok((vec![tree::parent(&path).into()], None))
            }),
            Do::Hold { path, moves } => {
                self.tree().held = Some((path, moves));
                self.show_files();
            }
            Do::Paste(dir) => {
                let Some((from, moves)) = self.tree().held.clone() else { return };
                if moves {
                    self.tree().held = None;
                }
                self.files(move |root| {
                    if dir == from || dir.starts_with(&format!("{from}/")) {
                        return Err("A folder can't go inside itself.".into());
                    }
                    if moves && tree::parent(&from) == dir {
                        return Ok((Vec::new(), None));
                    }
                    let to = beside(&root, &dir, tree::name(&from))?;
                    if moves { engine::api::rename_path(root, from.clone(), to)? } else { engine::api::copy_path(root, from.clone(), to)? }
                    Ok((vec![dir, tree::parent(&from).into()], None))
                });
            }
            Do::OpenOutside(path) => {
                let app = self.app.clone();
                self.files(move |root| engine::api::open_path(app, root, path).map(|()| (Vec::new(), None)));
            }
            Do::Current(path) => {
                let above = tree::above(&path);
                let tree = self.tree();
                if tree.current != path {
                    tree.open.extend(above);
                    tree.here = tree::parent(&path).into();
                    tree.current = path;
                    self.look();
                }
            }

            Do::AllPulls(all) => {
                self.pulls = Pulls { all, ..Pulls::default() };
                self.list_pulls();
            }
            Do::Pull(url) => {
                (self.pulls.comments, self.pulls.failed) = (Vec::new(), String::new());
                self.pulls.open = if self.pulls.open == url { String::new() } else { url.clone() };
                if let Some(number) = self.pull(&url).map(|pull| pull.number).filter(|_| !self.pulls.open.is_empty()) {
                    let root = self.root.clone();
                    self.later(async move {
                        let list = engine::panel::panel_pr_comments(root, number).await.unwrap_or_default();
                        let list: Vec<Comment> = serde_json::to_value(list).and_then(serde_json::from_value).unwrap_or_default();
                        Event::Comments { url, list: list.into_iter().filter(|one| !one.body.trim().is_empty()).collect() }
                    });
                }
                self.show_pulls();
            }
            Do::Merge(url) => {
                let Some(pull) = self.pull(&url).cloned() else { return };
                let (root, method) = (self.root.clone(), self.pulls.method.clone());
                self.with_pull("merge", async move { engine::panel::panel_pr_merge(root, pull.number, method).await });
            }
            Do::MergeWith(method) => {
                settings::settings_update([("prMergeMethod".to_string(), json!(method))].into_iter().collect());
                self.show_pulls();
            }
            Do::Judge { url, action, words } => {
                let Some(number) = self.pull(&url).map(|pull| pull.number) else { return };
                let root = self.root.clone();
                self.with_pull(action, async move { engine::panel::panel_pr_review(root, number, action.into(), (!words.is_empty()).then_some(words)).await });
            }
            Do::FixPull(url) => {
                self.pulls.busy = "fix".into();
                self.show_pulls();
                let root = self.root.clone();
                let chat = self.pulls.threads.get(&url.to_lowercase()).map(|(chat, _)| chat.clone());
                self.later(async move {
                    // Asked for again: the engine wants every field GitHub gave.
                    let prompt = async {
                        let whole = engine::panel::panel_pr_view(root.clone(), url).await?;
                        engine::prs::watch::pr_fix_prompt(root, serde_json::from_value(whole).map_err(|error| error.to_string())?).await
                    };
                    match prompt.await {
                        Ok(text) => Event::Say { chat, text, send: true },
                        Err(problem) => Event::PullDone { result: Err(problem) },
                    }
                });
            }
            Do::ReviewPull(url) => {
                let Some(pull) = self.pull(&url).cloned() else { return };
                self.review(json!({ "kind": "pr", "number": pull.number, "title": pull.title }));
                self.screen.show(Show::Tab(Tab::Review));
                self.tab = Tab::Review;
            }
            Do::AutoFix { url, on } => {
                let Some((chat, _)) = self.pulls.threads.get(&url.to_lowercase()).cloned() else { return };
                let change = json!({ "op": "patch", "url": url, "chatId": chat, "patch": { "autoFix": on } });
                match serde_json::from_value(change) {
                    Ok(change) => engine::prs::watch::pr_watch_change(self.app.clone(), change),
                    Err(error) => tracing::warn!(%error, "the pull request watch didn't change"),
                }
                self.show_pulls();
            }

            Do::Scope(scope) => {
                if scope["kind"] == "commit" && self.reviewing.commits.is_empty() {
                    let root = self.root.clone();
                    self.job(move || {
                        let list = serde_json::to_value(engine::review::review_commits(root)).unwrap_or_default();
                        Event::Commits(list.as_array().into_iter().flatten().map(|one| (text(one, "sha"), text(one, "title"))).collect())
                    });
                }
                self.reviewing.scope = scope;
                self.show_review();
            }
            Do::Review => self.review(self.reviewing.scope.clone()),
            Do::Again => {
                if let Some(scope) = self.reviews.get(&self.root).map(|review| review.scope.clone()) {
                    self.review(scope);
                }
            }
            Do::StopReview => {
                if let Some((run, agents)) = self.running.get(&self.root) {
                    engine::session::run_stop(run.clone());
                    agents.iter().for_each(|agent| agent.stop());
                }
            }
            Do::Show(category) => {
                self.reviewing.show = if self.reviewing.show == category { String::new() } else { category };
                self.show_review();
            }
            Do::Unfold(id) => {
                if !self.reviewing.open.remove(&id) {
                    self.reviewing.open.insert(id);
                }
                self.show_review();
            }
            Do::Mark { ids, state } => self.mark(&self.root.clone(), &ids, state),
            Do::Learn(id) => {
                let Some(finding) = self.finding(&id) else { return };
                let root = self.root.clone();
                self.mark(&root, std::slice::from_ref(&id), "dismissed");
                let note = match engine::review::learn(&root, &finding.file, &finding.title) { Ok(()) => "Won't be reported again in this project.".to_string(), Err(problem) => problem };
                if let Some(one) = self.reviews.get_mut(&root).and_then(|review| review.findings.iter_mut().find(|one| one.id == id)) { one.note = Some(note); }
                review::save(&self.reviews);
                self.show_review();
            }
            Do::Fix(ids) => {
                let Some(review) = self.reviews.get(&self.root) else { return };
                let findings: Vec<_> = review.findings.iter().filter(|one| one.open() && ids.contains(&one.id)).cloned().collect();
                if !findings.is_empty() {
                    self.say(None, review::fix_prompt(&findings), true);
                    self.mark(&self.root.clone(), &ids, "sent");
                }
            }
            Do::Ask(id) => {
                if let Some(finding) = self.finding(&id) {
                    self.say(None, review::question(&finding), false);
                }
            }
            Do::Apply(id) => {
                let Some(review::Finding { file, original: Some(original), replacement: Some(replacement), .. }) = self.finding(&id) else { return };
                let root = self.root.clone();
                self.job(move || Event::Applied { result: engine::review::review_apply(root.clone(), file, original, replacement), root, id });
            }
            Do::Recheck => self.recheck(&self.root.clone()),
            Do::Changed { chat, root } => {
                self.wrote.insert(root.clone(), chat);
                // Checking a fix comes instead of a new review, or fixing would never end.
                if self.reviews.get(&root).is_some_and(|review| review.findings.iter().any(|one| one.state == "sent")) {
                    self.recheck(&root);
                } else if settings::read().flag("autoReview") {
                    self.review_in(&root, json!({ "kind": "uncommitted" }), true);
                }
            }
            Do::Post => {
                let Some((number, words)) = self.reviews.get(&self.root).and_then(|review| Some((review.pull()?, review.comment()))) else { return };
                self.reviewing.busy = true;
                self.show_review();
                let root = self.root.clone();
                self.later(async move { Event::Posted(engine::panel::panel_pr_review(root, number, "comment".into(), Some(words)).await) });
            }

            Do::Usage { all } => self.read_usage(!all),
            Do::HidePlan(id) => {
                let mut hidden = settings::read().words("usageHidden");
                match hidden.iter().position(|one| *one == id) {
                    Some(at) => drop(hidden.remove(at)),
                    None => hidden.push(id),
                }
                settings::settings_update([("usageHidden".to_string(), json!(hidden))].into_iter().collect());
                self.show_usage();
                self.read_usage(true);
            }
            Do::SignIn(id) => {
                settings::settings_update([("cursorUsage".to_string(), json!(true))].into_iter().filter(|_| id == "cursor").collect());
                self.show_usage();
                self.read_usage(false);
            }
            Do::Awake => {
                let on = !settings::read().flag("keepAwake");
                settings::settings_update([("keepAwake".to_string(), json!(on))].into_iter().collect());
                self.awake();
            }
            Do::Activity(on) => {
                self.activity = on;
                if on {
                    self.job(|| Event::Activity(engine::activity::app_activity()));
                }
            }
            Do::Servers => self.find_servers(),
            Do::StopServer { root, pid } => {
                let roots = roots();
                self.job(move || {
                    if let Err(error) = engine::bg_tasks::kode_stop_detected_server(root, pid) {
                        tracing::warn!(error, "the server didn't stop");
                    }
                    Event::Servers(servers(roots))
                });
                self.find_jobs();
            }
            Do::StopTask(id) => {
                let _ = engine::bg_tasks::kode_bg_stop(id);
                self.find_jobs();
            }
            Do::OpenWith(id) => {
                store().set(OPENED_WITH, id.clone());
                let (root, screen) = (self.root.clone(), self.screen.clone());
                tokio::task::spawn_blocking(move || {
                    if let Err(problem) = engine::open_in::open_in_app(id, root) {
                        screen.show(Show::Notice(problem));
                    }
                });
                self.job(|| Event::Here(engine::remote_host::kode_computer_name().unwrap_or_else(|| "This computer".into()), engine::open_in::open_in_apps()));
            }
            Do::Ship(what) => self.ship(what),
        }
    }

    // ── The folder in front ─────────────────────────────────────────────────

    fn front(&mut self, root: String, chat: String, title: String, git: Arc<Value>) {
        let moved = root != self.root;
        (self.title, self.git_now) = (title, git);
        let chat_changed = std::mem::replace(&mut self.chat, chat) != self.chat;
        if moved {
            let watch = self.app.state::<engine::project_watch::WatchState>();
            if !self.root.is_empty() {
                engine::project_watch::project_unwatch(watch, self.root.clone());
            }
            self.root = root;
            if !self.root.is_empty()
                && let Err(error) = engine::project_watch::project_watch(self.app.clone(), watch, self.root.clone())
            {
                tracing::warn!(error, "changes in this folder won't be noticed");
            }
            (self.git.problem, self.git.notice) = (String::new(), String::new());
            self.message.clear();
            self.screen.show(Show::Message(String::new()));
            self.screen.show(Show::Git(self.git.clone()));
            self.pulls = Pulls { all: self.pulls.all, ..Pulls::default() };
            self.reviewing = Reviewing { scope: json!({ "kind": "uncommitted" }), ..Reviewing::default() };
            self.files_problem.clear();
            self.look();
        }
        if chat_changed || moved {
            self.find_jobs();
        }
        if self.tab == Tab::Files {
            self.show_files();
        } else if self.tab == Tab::Review {
            self.show_review();
        }
    }

    fn look(&mut self) {
        if self.root.is_empty() {
            return;
        }
        match self.tab {
            Tab::Files => {
                let root = self.root.clone();
                let unread = self.tree().unread();
                unread.into_iter().for_each(|dir| self.read(&root, dir));
                self.show_files();
            }
            Tab::Pulls if !self.pulls.known && !self.pulls.loading => self.list_pulls(),
            Tab::Pulls => self.show_pulls(),
            Tab::Review => self.show_review(),
            Tab::Environment => self.find_jobs(),
            Tab::Changes => {}
        }
    }

    /// Words for an agent: in this thread, or in a new one of this project.
    fn say(&self, chat: Option<String>, text: String, send: bool) {
        self.work(work::Do::Compose { chat, root: self.root.clone(), text, send });
    }

    // ── Git ─────────────────────────────────────────────────────────────────

    fn git(&mut self, name: &str, work: impl FnOnce(String) -> Result<String, String> + Send + 'static) {
        if !self.git.busy.is_empty() || self.root.is_empty() {
            return;
        }
        (self.git.busy, self.git.problem, self.git.notice) = (name.into(), String::new(), String::new());
        self.screen.show(Show::Git(self.git.clone()));
        let (root, clears) = (self.root.clone(), name == "commit");
        self.job(move || Event::Done { result: work(root.clone()), root, clears });
    }

    fn some_staged(&self) -> bool { self.git_now["files"].as_array().into_iter().flatten().any(|file| file["staged"] == true) }

    fn commit(&mut self, push: bool) {
        let (staged, message, title) = (self.some_staged(), self.message.trim().to_string(), self.title.clone());
        self.git("commit", move |root| {
            let message = if message.is_empty() { ship::plain(&ship_info(&root, staged)?, &title).message } else { message };
            engine::panel::panel_git_commit(root.clone(), message, Some(staged))?;
            if push {
                engine::panel::panel_git_push(root)?;
            }
            Ok(if push { "Committed and pushed" } else { "Committed" }.into())
        });
    }

    fn write(&mut self) {
        if std::mem::replace(&mut self.git.writing, true) {
            return;
        }
        self.git.problem.clear();
        self.screen.show(Show::Git(self.git.clone()));
        let (root, title, staged, ask) = (self.root.clone(), self.title.clone(), self.some_staged(), self.ask.clone());
        self.later(async move {
            let place = root.clone();
            let message = async {
                let info = tokio::task::spawn_blocking(move || ship_info(&place, staged)).await.map_err(|error| error.to_string())??;
                let plain = ship::plain(&info, &title);
                Ok(match ask(ship::question(&info, &title)).await {
                    Ok(answer) => ship::read(&answer, plain).message,
                    Err(_) => plain.message,
                })
            };
            Event::Written { message: message.await, root }
        });
    }

    // ── Files ───────────────────────────────────────────────────────────────

    fn tree(&mut self) -> &mut Tree { self.trees.entry(self.root.clone()).or_default() }

    fn read(&mut self, root: &str, dir: String) {
        if root.is_empty() || !self.reading.insert(format!("{root}\n{dir}")) {
            return;
        }
        let root = root.to_string();
        self.job(move || {
            let entries = engine::api::list_dir(root.clone(), dir.clone()).map(|list| list.into_iter().map(|one| Entry { path: one.path, folder: one.is_dir }).collect());
            Event::Read { root, dir, entries }
        });
    }

    /// Changes files; the folders that changed are read again.
    fn files(&mut self, work: impl FnOnce(String) -> Result<(Vec<String>, Option<String>), String> + Send + 'static) {
        let root = self.root.clone();
        self.job(move || match work(root.clone()) {
            Ok((dirs, open)) => Event::Changed { root, dirs, open, problem: String::new() },
            Err(problem) => Event::Changed { root, dirs: Vec::new(), open: None, problem },
        });
    }

    fn named(&mut self, typed: String) {
        let Some(naming) = self.tree().naming.take() else { return };
        let name = typed.trim().to_string();
        if name.is_empty() {
            return self.show_files();
        }
        if name.contains("..") || name.starts_with('/') {
            self.files_problem = "Use a plain name, or a path inside the folder.".into();
            return self.show_files();
        }
        self.show_files();
        match naming {
            Naming::New { dir, folder } => self.files(move |root| {
                let path = tree::inside(&dir, &name);
                engine::api::create_entry(root, path.clone(), folder)?;
                let mut dirs = vec![dir];
                dirs.extend(tree::above(&path));
                Ok((dirs, (!folder).then_some(path)))
            }),
            Naming::Rename { path, .. } => {
                let to = tree::inside(tree::parent(&path), &name);
                if to != path {
                    self.work(work::Do::FileMoved { root: self.root.clone(), from: path.clone(), to: to.clone() });
                    self.files(move |root| {
                        engine::api::rename_path(root, path.clone(), to.clone())?;
                        Ok((vec![tree::parent(&path).into(), tree::parent(&to).into()], None))
                    });
                }
            }
        }
    }

    fn show_files(&mut self) {
        if self.root.is_empty() {
            return self.screen.show(Show::Files { rows: Vec::new(), loading: false, problem: String::new(), finding: false, held: false });
        }
        let git = std::mem::take(&mut self.git_now);
        let marks: HashMap<&str, &str> = git["files"].as_array().into_iter().flatten().filter_map(|file| Some((file["path"].as_str()?, file["status"].as_str()?))).collect();
        let problem = self.files_problem.clone();
        let tree = self.tree();
        let finding = !tree.looking.trim().is_empty();
        let loading = problem.is_empty() && if finding { tree.all.is_none() } else { !tree.inside.contains_key("") };
        let (rows, held) = (tree.rows(&marks), tree.held.is_some());
        drop(marks);
        self.git_now = git;
        self.screen.show(Show::Files { rows, loading, problem, finding, held });
    }

    // ── Pull requests ───────────────────────────────────────────────────────

    fn pull(&self, url: &str) -> Option<&Pull> { self.pulls.list.iter().find(|pull| pull.url == url) }

    fn list_pulls(&mut self) {
        if self.root.is_empty() {
            return;
        }
        self.pulls.loading = true;
        self.show_pulls();
        let (root, all) = (self.root.clone(), self.pulls.all);
        self.later(async move {
            let list = engine::panel::panel_pr_list(root.clone(), Some(if all { "all" } else { "open" }.into())).await;
            Event::Pulls { root, all, list: list.and_then(|list| serde_json::from_value(list).map_err(|error| error.to_string())) }
        });
    }

    fn with_pull(&mut self, busy: &str, work: impl Future<Output = Result<(), String>> + Send + 'static) {
        (self.pulls.busy, self.pulls.failed) = (busy.into(), String::new());
        self.show_pulls();
        self.later(async move { Event::PullDone { result: work.await } });
    }

    fn show_pulls(&mut self) {
        let threads: HashMap<String, Value> = store().json("kode.pr-threads");
        self.pulls.threads = threads.into_iter().map(|(url, one)| (url, (text(&one, "chatId"), text(&one, "chatTitle")))).collect();
        let watches: Value = store().json("kode.pr-watch");
        let watched = watches.get("watches").unwrap_or(&watches);
        self.pulls.fixes_itself = watched.as_object().into_iter().flatten().filter(|(_, one)| one["autoFix"] == true).map(|(url, _)| url.clone()).collect();
        self.pulls.method = Some(settings::read().text("prMergeMethod").to_string()).filter(|method| !method.is_empty()).unwrap_or("squash".into());
        self.screen.show(Show::Pulls(Box::new(self.pulls.clone())));
    }

    // ── Reviews ─────────────────────────────────────────────────────────────

    fn finding(&self, id: &str) -> Option<review::Finding> { self.reviews.get(&self.root)?.findings.iter().find(|one| one.id == id).cloned() }

    fn mark(&mut self, root: &str, ids: &[String], state: &str) {
        if let Some(review) = self.reviews.get_mut(root) {
            review.mark(ids, state);
            review::save(&self.reviews);
        }
        self.show_review();
    }

    fn review(&mut self, scope: Value) { self.review_in(&self.root.clone(), scope, false) }

    fn review_in(&mut self, root: &str, scope: Value, alone: bool) {
        let root = root.to_string();
        if root.is_empty() || self.reviews.get(&root).is_some_and(Review::running) {
            return;
        }
        let settings = settings::read();
        let model = [settings.text("reviewModelId"), settings.text("defaultKodeModel")].into_iter().find(|id| !id.is_empty()).unwrap_or(TITLES).to_string();
        let review = Review::new(&root, scope.clone(), &model);
        if root == self.root {
            (self.reviewing.posted, self.reviewing.show, self.reviewing.problem) = (false, String::new(), String::new());
            self.reviewing.open.clear();
        }
        if alone { self.alone.insert(review.id.clone()); }
        let run = work::uuid();
        self.running.insert(root.clone(), (run.clone(), Vec::new()));
        let request = json!({ "runId": run, "root": root, "scope": scope, "doubleCheck": settings.flag("reviewDoubleCheck") });
        let (window, events) = (self.app.window(), self.hear(&root, &review.id));
        self.reviews.insert(root, review);
        match serde_json::from_value(request) {
            Ok(request) => drop(tokio::spawn(engine::review::engine::review_run(window, request, events))),
            Err(error) => tracing::error!(%error, "the review can't start"),
        }
        self.show_review();
    }

    fn hear(&self, root: &str, id: &str) -> Channel<engine::review::engine::ReviewEvent> {
        let (tell, root, id) = (self.tell.clone(), root.to_string(), id.to_string());
        Channel::json(move |event| drop(tell.send(Event::Reviewed { root: root.clone(), id: id.clone(), event })))
    }

    fn recheck(&mut self, root: &str) {
        if self.running.contains_key(root) {
            return;
        }
        let Some(review) = self.reviews.get_mut(root) else { return };
        let sent: Vec<_> = review.findings.iter().filter(|one| one.state == "sent").cloned().collect();
        if sent.is_empty() {
            return;
        }
        (review.state, review.activity) = ("running".into(), "Checking the fixes".into());
        let id = review.id.clone();
        let run = work::uuid();
        let (window, events) = (self.app.window(), self.hear(root, &id));
        self.running.insert(root.into(), (run.clone(), Vec::new()));
        match serde_json::from_value(json!(sent)) {
            Ok(findings) => drop(tokio::spawn(engine::review::engine::review_recheck(window, run, findings, events))),
            Err(error) => tracing::error!(%error, "the fixes can't be checked"),
        }
        self.show_review();
    }

    fn reviewed(&mut self, root: &str, id: &str, event: Value) {
        if self.reviews.get(root).is_none_or(|review| review.id != id) {
            return;
        }
        let kind = text(&event, "type");
        if kind == "ask" {
            return self.answer(root, &event);
        }
        let Some(review) = self.reviews.get_mut(root) else { return };
        match kind.as_str() {
            "update" if event["patch"]["checks"].is_array() => {
                let sent: Vec<_> = review.findings.iter().filter(|one| one.state == "sent").cloned().collect();
                review.checked(&sent, &event["patch"]["checks"]);
            }
            "update" => review.patch(&event["patch"]),
            "found" => review.found(&event["findings"]),
            "done" | "stopped" | "failed" => {
                review.state = kind;
                review.error = event["message"].as_str().map(Into::into);
                review.activity.clear();
                review.finished_at = Some(when::now());
                self.running.remove(root);
                review::save(&self.reviews);
                self.work(work::Do::Look(root.into()));
                if self.alone.remove(id) { self.fix_critical(root) }
            }
            _ => {}
        }
        self.show_review();
    }

    /// After a review nobody asked for: what is critical goes back to the thread
    /// that wrote it, when you chose that. It still asks before it edits.
    fn fix_critical(&mut self, root: &str) {
        let Some(chat) = self.wrote.get(root).cloned().filter(|_| settings::read().flag("autoFixCritical")) else { return };
        let Some(review) = self.reviews.get(root).filter(|review| review.state == "done") else { return };
        let findings: Vec<_> = review.findings.iter().filter(|one| one.open() && one.severity == "critical").cloned().collect();
        if findings.is_empty() { return }
        self.work(work::Do::Tell { chat, text: review::fix_prompt(&findings) });
        self.mark(root, &findings.into_iter().map(|one| one.id).collect::<Vec<_>>(), "sent");
    }

    /// One read-only answer from the agent that reviews.
    fn answer(&mut self, root: &str, event: &Value) {
        let Some((run, agents)) = self.running.get_mut(root) else { return };
        let (run, call) = (run.clone(), event["callId"].as_u64().unwrap_or_default());
        let Some(hired) = self.agents.clone() else {
            return engine::session::run_answer(run, call, Value::Null, Some("You're offline. Try again when you're connected.".into()));
        };
        let settings = settings::read();
        let second = settings.text("reviewSecondModelId");
        let model = if event["second"] == true && !second.is_empty() { second.to_string() } else { self.reviews[root].model_id.clone() };
        let (system, prompt) = (text(event, "system"), text(event, "prompt"));
        let yours = models::agent_model(&model).is_some();
        let said = if yours {
            format!("{system}\n\nThis is one read-only answer: change no files, run no commands that change anything, ask no questions, and make no plan or checklist.\n\n{prompt}")
        } else {
            prompt
        };
        let turn = Turn {
            root: Some(root.into()), model, mode: if yours { "supervised" } else { "plan" }.into(), text: said, personal: if yours { String::new() } else { system }, ..Turn::default()
        };
        let (tell, place, whole) = (self.tell.clone(), root.to_string(), std::sync::Mutex::new(String::new()));
        agents.push(hired.run(turn, Arc::new(move |heard| match heard {
            Heard::Text(more) => whole.lock().unwrap().push_str(&more),
            Heard::Step(step) if step.running() => drop(tell.send(Event::Doing { root: place.clone(), text: step.description.clone() })),
            // Nobody is there to say yes.
            Heard::Approve(_, reply) => drop(reply.send(false)),
            Heard::Choose(_, reply) => drop(reply.send(Vec::new())),
            Heard::Ended(end) => {
                let error = if end.stopped { Some("Stopped.".into()) } else { end.error };
                let text = if end.text.is_empty() { std::mem::take(&mut *whole.lock().unwrap()) } else { end.text };
                engine::session::run_answer(run.clone(), call, Value::String(text), error);
            }
            _ => {}
        })));
    }

    fn show_review(&mut self) {
        let mut view = self.reviewing.clone();
        view.review = self.reviews.get(&self.root).cloned();
        self.screen.show(Show::Review(Box::new(view)));
    }

    // ── The bar at the bottom ───────────────────────────────────────────────

    fn read_usage(&mut self, free: bool) {
        for account in usage::accounts(&settings::read(), &self.providers, free) {
            let Ok(account) = serde_json::from_value(account) else { continue };
            self.checking += 1;
            self.later(async move {
                let said = engine::agent_usage::settings_agent_usage(vec![account]).await;
                Event::Used(serde_json::to_value(said).and_then(serde_json::from_value).unwrap_or_default())
            });
        }
        self.show_usage();
    }

    fn show_usage(&self) {
        let settings = settings::read();
        let (plans, known) = usage::plans(&settings, &self.providers, &self.account, when::now());
        let hidden = settings.words("usageHidden");
        let mut all = vec![("kontinue".to_string(), "Kontinue".to_string(), "kontinue".to_string(), !hidden.iter().any(|id| id == "kontinue"))];
        all.extend(settings.providers().iter().filter(|one| one.enabled).map(|one| (one.id.clone(), one.label.clone(), models::logo(one), !hidden.contains(&one.id))));
        self.screen.show(Show::Usage { plans, known, loading: self.checking > 0, all });
    }

    fn awake(&self) {
        let on = settings::read().flag("keepAwake");
        if let Err(error) = engine::remote_host::kode_keep_awake(on, Some("status-bar".into())) {
            tracing::warn!(error, "the computer may sleep");
        }
        self.screen.show(Show::Awake(on));
    }

    fn find_servers(&self) {
        let roots = roots();
        self.job(move || Event::Servers(servers(roots)));
    }

    fn find_jobs(&self) {
        let (root, chat) = (self.root.clone(), self.chat.clone());
        if root.is_empty() {
            return;
        }
        self.job(move || {
            let found = serde_json::to_value(engine::bg_tasks::kode_detect_servers(root.clone())).and_then(serde_json::from_value).unwrap_or_default();
            let jobs = serde_json::to_value(engine::bg_tasks::kode_bg_list(Some(chat))).and_then(serde_json::from_value).unwrap_or_default();
            Event::Jobs(root, found, jobs)
        });
    }

    // ── Commit, push and pull request in one go ─────────────────────────────

    fn ship(&mut self, what: ShipDo) {
        match what {
            ShipDo::Open(goal) => {
                self.shipping = Some(Shipping { goal, drafting: true, ..Shipping::default() });
                self.draft(false);
            }
            ShipDo::Close => self.shipping = None,
            ShipDo::Goal(goal) => {
                if let Some(ship) = &mut self.shipping {
                    ship.goal = goal;
                }
            }
            ShipDo::AsDraft(on) => {
                if let Some(ship) = &mut self.shipping {
                    ship.as_draft = on;
                }
            }
            ShipDo::Everything(on) => {
                if let Some(ship) = &mut self.shipping {
                    (ship.everything, ship.drafting) = (on, true);
                }
                self.draft(on);
            }
            ShipDo::Go(draft) => {
                let Some(ship) = &mut self.shipping else { return };
                ship.problem.clear();
                ship.draft = draft.clone();
                let mut steps = Vec::new();
                if ship.goal == Goal::Pull && ship.on_default {
                    steps.push(format!("Create {}", draft.branch));
                }
                if ship.files > 0 {
                    steps.push("Commit".to_string());
                }
                if ship.goal != Goal::Commit {
                    steps.push("Push".into());
                }
                if ship.goal == Goal::Pull {
                    steps.push("Open the pull request".into());
                }
                ship.steps = steps.into_iter().map(|step| (step, Step::Todo)).collect();
                self.going = Some(draft);
                self.go(0);
            }
        }
        self.show_ship();
    }

    fn show_ship(&self) { self.screen.show(Show::Ship(self.shipping.clone().map(Box::new))); }

    /// Plain words at once, better ones when the model has read the diff.
    fn draft(&mut self, everything: bool) {
        self.draft_number += 1;
        let (number, root, title, ask, tell) = (self.draft_number, self.root.clone(), self.title.clone(), self.ask.clone(), self.tell.clone());
        self.later(async move {
            let read = tokio::task::spawn_blocking(move || {
                let all = ship_info(&root, false).ok()?;
                let left = if ship::staged(&all.status).is_empty() { 0 } else { ship::not_staged(&all.status) };
                let staged = left > 0 && !everything;
                Some((if staged { ship_info(&root, true).ok()? } else { all }, staged, left))
            });
            let Some((info, staged, left)) = read.await.ok().flatten() else {
                return Event::Drafted { number, info: None, staged: false, left: 0, draft: Draft::default(), last: true };
            };
            let plain = ship::plain(&info, &title);
            let _ = tell.send(Event::Drafted { number, info: Some(info.clone()), staged, left, draft: plain.clone(), last: false });
            let draft = match ask(ship::question(&info, &title)).await {
                Ok(answer) => ship::read(&answer, plain),
                Err(_) => plain,
            };
            Event::Drafted { number, info: Some(info), staged, left, draft, last: true }
        });
    }

    fn drafted(&mut self, number: u64, info: Option<Info>, staged: bool, left: usize, draft: Draft, last: bool) {
        let Some(ship) = self.shipping.as_mut().filter(|ship| number == self.draft_number && ship.steps.is_empty()) else { return };
        match info {
            None => ship.problem = "The changes couldn't be read.".into(),
            Some(info) => {
                ship.on_default = ship::is_default(info.branch.as_deref(), info.default_branch.as_deref());
                (ship.files, ship.commits) = (info.status.lines().filter(|line| line.len() > 3).count(), info.commits.lines().count());
                (ship.branch, ship.base) = (info.branch.unwrap_or_default(), info.default_branch.unwrap_or("main".into()));
                ship.left = left;
                self.staged_only = staged;
                if ship.draft != draft {
                    ship.draft = draft;
                    ship.drafts += 1;
                }
            }
        }
        ship.drafting = !last;
        self.show_ship();
    }

    fn go(&mut self, at: usize) {
        let (Some(ship), Some(draft)) = (&mut self.shipping, self.going.clone()) else { return };
        let Some(step) = ship.steps.get_mut(at) else { return };
        step.1 = Step::Doing;
        let (name, root, staged, as_draft) = (step.0.clone(), self.root.clone(), self.staged_only, ship.as_draft);
        // Off the default branch, the pull request goes back into it.
        let base = ship.base.clone();
        self.later(async move {
            let blocking = |work: Box<dyn FnOnce() -> Result<(), String> + Send>| async { tokio::task::spawn_blocking(work).await.map_err(|error| error.to_string())? };
            let result = match name.as_str() {
                "Commit" => blocking(Box::new(move || engine::panel::panel_git_commit(root, draft.message, Some(staged)).map(drop))).await.map(|()| None),
                "Push" => blocking(Box::new(move || engine::panel::panel_git_push(root))).await.map(|()| None),
                "Open the pull request" => engine::panel::panel_pr_create(root, draft.title, draft.body, Some(base), as_draft).await.map(Some),
                _ => blocking(Box::new(move || engine::panel::panel_git_switch(root, draft.branch, true))).await.map(|()| None),
            };
            Event::Shipped { at, result }
        });
    }

    fn shipped(&mut self, at: usize, result: Result<Option<String>, String>) {
        let more = match (&mut self.shipping, result) {
            (Some(ship), Ok(url)) => {
                ship.steps[at].1 = Step::Done;
                ship.url = url.unwrap_or_default();
                at + 1 < ship.steps.len()
            }
            (Some(ship), Err(problem)) => {
                (ship.steps[at].1, ship.problem) = (Step::Failed, problem);
                false
            }
            // Closed meanwhile: what was started is finished, and nothing more.
            (None, _) => false,
        };
        if more {
            self.go(at + 1);
        } else {
            self.work(work::Do::Look(self.root.clone()));
            self.pulls.known = false;
        }
        self.show_ship();
    }
}

fn roots() -> Vec<String> {
    let folders: Vec<Value> = store().json("kontinue:kode-folders:v1");
    folders.iter().map(|folder| text(folder, "path")).filter(|path| !path.is_empty()).collect()
}

fn servers(roots: Vec<String>) -> Vec<Server> {
    if roots.is_empty() {
        return Vec::new();
    }
    serde_json::to_value(engine::bg_tasks::kode_detect_all_servers(roots)).and_then(serde_json::from_value).unwrap_or_default()
}

/// A free name for `name` in a folder.
fn beside(root: &str, dir: &str, name: &str) -> Result<String, String> {
    let taken: Vec<String> = engine::api::list_dir(root.into(), dir.into())?.into_iter().map(|one| one.name).collect();
    Ok(tree::inside(dir, &tree::free_name(name, &taken)))
}

pub fn bin() -> &'static str { if cfg!(windows) { "the Recycle Bin" } else { "the Trash" } }
