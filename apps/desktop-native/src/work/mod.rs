// Workspaces without its window: projects, threads in panes of tabs, and the
// agents working in them. One task owns it all, like the chats in core.rs; the
// window sends commands and is told what to show.

pub mod asked;
pub mod around;
pub mod bring;
mod compose;
pub mod handoff;
pub mod helpers;
pub mod limits;
mod heads;
mod log;
pub mod models;
pub mod environment;
pub mod desk;
pub mod notes;
pub mod panes;
pub mod rest;
pub mod rows;
pub mod run;
pub mod shelf;
pub mod steps;
/// Your threads as they were last seen, kept on this computer: they open at
/// once and can be read without a connection.
pub struct Copies { pub store: crate::storage::Store, pub user: String }

const KEPT_THREADS: &str = "work-chats";

impl Copies {
    fn of<T: serde::de::DeserializeOwned>(&self, kind: &str) -> Option<T> { self.store.copy(&self.user, kind) }
    fn keep<T: Serialize>(&self, kind: &str, value: &T) { self.store.keep_copy(&self.user, kind, value) }
}

/// What the chat side hears that Workspaces needs too: who is signed in, how
/// they like replies, and which models their plan has.
pub struct Both<V> { pub chat: V, pub tell: UnboundedSender<Event>, pub side: UnboundedSender<crate::side::Event>, pub store: crate::storage::Store }

impl<V: crate::core::View> crate::core::View for Both<V> {
    fn show(&self, update: crate::core::Update) {
        use crate::core::{Gate, Update};
        let event = match &update {
            Update::Gate(Gate::Out { .. }) => Some(Event::SignedOut),
            Update::Gate(Gate::In(you)) => Some(Event::SignedIn(Copies { store: self.store.clone(), user: you.id.clone() })),
            Update::Personal(personal) => Some(Event::Personal(personal.clone())),
            Update::Memories(memories, used) => Some(Event::Memories(if *used { memories.clone() } else { Vec::new() })),
            Update::Models(models) => Some(Event::Models(models.list.coding.clone())),
            _ => None,
        };
        if let Some(event) = event {
            if matches!(event, Event::SignedOut) {
                let _ = self.side.send(crate::side::Event::SignedOut);
            }
            let _ = self.tell.send(event);
        }
        self.chat.show(update);
    }
}

/// Workspaces and its panel work with the same connection as the chats.
pub fn also(connect: crate::core::Connect, tell: UnboundedSender<Event>, side: UnboundedSender<crate::side::Event>, then: impl Fn(Arc<dyn Data>) + Send + Sync + 'static) -> crate::core::Connect {
    let then = Arc::new(then);
    Arc::new(move || {
        let (connecting, tell, side, then) = (connect(), tell.clone(), side.clone(), then.clone());
        Box::pin(async move {
            let data = connecting.await?;
            let _ = tell.send(Event::Connected(data.clone()));
            let _ = side.send(crate::side::Event::Connected(data.clone()));
            then(data.clone());
            Ok(data)
        })
    })
}

#[cfg(test)]
mod tests;
pub mod remote;
mod turns;
pub use turns::{branch_prefix, uuid};
pub mod notices;
pub mod pulls;
pub mod view;
pub mod watch;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use engine::device::settings;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

use crate::attachments::{self, Attachment};
use crate::composer::slash;
use crate::backend::{Chat, Data, args, text};
use crate::models::CodeModel;
use crate::personal::{Memory, Personal};
use crate::when;
use asked::Asked;
use models::{Choice, agent_model};
use panes::{DRAFT, Dir, Panes, Tab, thread_tab};
use rows::Arranged;
use run::{Agents, Heard};
use shelf::{Folder, Shelf};
use steps::Todo;
use turns::{Prompt, Run};
use view::*;

/// Messages shown when a thread opens; "Show earlier" adds as many again.
const PAGE: usize = 60;
/// A reply is redrawn this often at most, not once per word.
const REDRAW: Duration = Duration::from_millis(50);
/// The shortest pause between two looks at git in one folder.
const GIT_REST: Duration = Duration::from_millis(300);
/// Threads nobody looks at are let go of after this many.
const KEPT: usize = 12;
/// The smallest a pane gets, in points.
const LEAST: (f64, f64) = (320.0, 260.0);

#[derive(Debug, Clone)]
pub enum Do {
    /// Goes on with this thread's work in a new one, which is told the story.
    Onward(String),
    /// A session of another app that was saved as a thread.
    Brought { chat: String, root: Option<String>, agent: Option<String>, model: Option<String>, session: Option<(String, String)> },
    Open(String),
    OpenBeside(String),
    Fold(String),
    FoldAll,
    /// The card beside a thread you point at; "" when you left it.
    Peek(String),
    More(String),
    /// "" for a new thread here, "-" outside any project, or a project.
    Draft(String),
    /// A new thread the way your default agent opens: a chat, or its own interface in a terminal.
    Start(String),
    /// A new thread here that runs on this model.
    StartWith(Option<String>),
    AddFolder(PathBuf),
    RenameFolder { id: String, name: String },
    RemoveFolder(String),
    /// A project from another computer is set up here, with its threads.
    Arrived { path: String, threads: Vec<String> },
    Focus(String),
    /// All the space for a pane, or back beside the others.
    Widen(String),
    PickTab(String),
    CloseTab(String),
    CloseOthers(String),
    /// Into a pane of its own, to the right or below.
    MoveTab { tab: String, down: bool },
    /// You let go of a tab, a thread or a file over a pane.
    DropTab { tab: String, pane: String, side: panes::Side, at: Option<usize> },
    /// Puts a page in a pane, or beside what you are in. `quiet`: your keyboard stays.
    Browse { id: String, url: String, pane: Option<String>, quiet: bool },
    PageAt { id: String, to: String },
    /// A phone in a tab; `quiet` leaves your keyboard where it is.
    Phone { id: String, device: Option<String>, pane: Option<String>, quiet: bool },
    PhoneAt { id: String, to: String },
    /// Brings Design to the front, in this pane if it isn't open yet.
    Design(Option<String>),
    OpenBot(String),
    /// With its schedules: the id each has already, and what it is.
    SaveBot { bot: shelf::Bot, work: Vec<(Option<String>, Value)> },
    RemoveBot(String),
    RunAutomation(String),
    /// Runs it, and shows the thread it runs in.
    WatchAutomation(String),
    /// Adds, changes or drops a schedule.
    Automate(Value),
    /// Words for a thread, sent at that time.
    Queue { chat: String, text: String, at: f64 },
    /// As soon as its thread is free.
    SendSoon(String),
    /// Makes, changes or deletes a webhook.
    ChangeHook { mutation: &'static str, change: Value },
    /// Answers a thread from outside it: yes or no, or the choice at a place.
    Answer { chat: String, id: String, yes: bool },
    Pick { chat: String, id: String, at: usize },
    KeepTab(String),
    Reopen,
    Split { pane: String, down: bool },
    Resize { pane: String, across: f64, down: f64 },
    /// How big the space for panes is, in points.
    Space(f64, f64),
    Send { pane: String, text: String },
    /// Hands what is queued to the work that is running.
    SendNow(String),
    Stop(String),
    /// One an agent started, by its thread.
    StopThread(String),
    /// Picks up a turn that stopped halfway.
    GoOn(String),
    /// After a usage limit: at a time, on another account, or your words back.
    Later { pane: String, at: f64 },
    Account { pane: String, agent: String },
    Again(String),
    SendScheduled(String),
    Unschedule(String),
    Typed { pane: String, text: String },
    Attach { pane: String, files: Vec<PathBuf> },
    /// A project file named with `@`.
    Mention { pane: String, path: String },
    /// Another thread, as something to know.
    Context { pane: String, chat: String },
    Chip { pane: String, entry: slash::Entry },
    /// Takes the last chip off.
    Unchip(String),
    /// A stashed draft, below what is typed.
    PutBack { pane: String, text: String },
    /// Reads what `/` offers in a pane's project again.
    Guides(String),
    Detach { pane: String, at: usize },
    Unqueue { pane: String, at: usize },
    /// Your yes or no; `always` lets such commands through from now on.
    Decide { pane: String, id: String, yes: bool, always: bool },
    AllowEdits { pane: String, id: String },
    Choose { pane: String, id: String, at: usize },
    Say { pane: String, id: String, text: String },
    Earlier(String),
    Rewind { chat: String, message: String },
    /// Goes back as the dialog asked: the files too, or only the thread.
    GoBack { code: bool },
    /// Something for a pull request on the bar of a pane.
    Pull { pane: String, url: String, what: String },
    Fork { chat: String, message: String },
    Edit { chat: String, message: String, text: String },
    Rename { chat: String, title: String },
    Pin { chat: String, pinned: bool },
    Archive { chat: String, archived: bool },
    /// Out of the list until there is news.
    Settle(String),
    /// Out of the list until then; 0 is until you bring it back.
    Snooze { chat: String, until: f64 },
    BringBack(String),
    Delete(String),
    Place { chat: String, folder: Option<String> },
    PickModel { pane: String, model: String },
    PickMode { pane: String, mode: String },
    PickEffort { pane: String, effort: String },
    Ultra { pane: String, on: bool },
    PickWindow { pane: String, size: f64 },
    /// Settings changed somewhere else.
    Settings,
    /// Changes one of the settings.
    Set(String, Value),
    Star(String),
    /// The branch a project's next worktree starts from.
    Base { root: String, branch: Option<String> },
    /// A new worktree on this branch, and a new thread in it.
    Worktree { root: String, branch: String },
    /// A new thread in this folder.
    Folder(String),
    /// The project's files may have changed.
    Look(String),
    OpenFile { root: String, path: String, keep: bool, beside: bool },
    /// What changed, at one file or from the top.
    OpenDiff(Option<String>),
    /// A file, or everything in a folder, has another name now.
    /// A note goes with the next message of the thread in front.
    /// A terminal in a tab; with a command, an agent's own.
    Terminal { pane: String, name: String, command: Option<String>, logo: Option<String> },
    NameTab { tab: String, name: String },
    /// The next (1) or previous (-1) tab of the pane in front, or pane.
    Cycle(i32),
    StepPane(i32),
    /// Back (-1) or forward (1) through the tabs you looked at.
    Revisit(i32),
    /// The next or previous thread in the sidebar's order, or the one at a number.
    StepThread(i32),
    JumpThread(usize),
    Note(notes::Note),
    DropNote(String),
    /// The file you are in, for the agent.
    Editing(notes::Editing),
    FileMoved { root: String, from: String, to: String },
    /// Words for an agent: in that thread, in the one in front when it works in
    /// `root`, or in a new one there.
    Compose { chat: Option<String>, root: String, text: String, send: bool },
    /// Has an agent build a design in its project, in a new thread.
    Build { root: String, text: String, files: Vec<Attachment> },
    /// What came of an agent's call to the window.
    Told { call: u64, answer: Result<Value, String> },
    /// A new thread in the project in front, that says this at once.
    StartNow { text: String, files: Vec<Attachment>, model: Option<String>, mode: String },
    /// Says this in a thread and leaves you where you are.
    Tell { chat: String, text: String },
}

pub enum Event {
    Do(Do),
    Connected(Arc<dyn Data>),
    SignedIn(Copies),
    SignedOut,
    Chats(Result<Vec<Chat>>),
    Messages(String, Result<Page>),
    /// Something the engine says: providers, settings, files that changed.
    Engine(String, Value),
    Models(Vec<CodeModel>),
    Personal(Personal),
    Memories(Vec<Memory>),
    Git(String, Value),
    /// Git may look at this folder again; it is about this look.
    Rested(String, u64),
    Attached(String, Vec<Result<Attachment>>),
    /// The thread a first message made.
    Made { run: u64, chat: String, place: Option<String> },
    Worktree(Result<String, String>),
    Ready { run: u64, turn: Box<run::Turn>, intro: String },
    /// The turn couldn't start.
    Failed { run: u64, error: String },
    Heard(u64, Heard),
    /// A part of a turn was saved as this message, or wasn't.
    Kept { run: u64, part: usize, id: Result<String> },
    /// A copy of a thread, set like the first one.
    Filed { chat: String, folder: Option<String>, prefs: Box<shelf::Prefs> },
    /// The files as they were before this message.
    Before { message: String, root: String, tree: String },
    /// What the turn it started changed.
    Changed { message: String, changes: Vec<around::Change> },
    /// What going back would do to the files.
    Plan { going: around::Going, plan: Result<around::Restore, String> },
    /// A message was taken back; its words return to the composer. With how many files were put back, and where.
    Rewound { chat: String, text: String, done: Result<(usize, Option<String>)> },
    /// Something was done with a pull request.
    Pulled { url: String, root: String, done: Result<Vec<(String, bool)>, String> },
    Titled { chat: String, was: String, title: String },
    /// What `/` offers in a folder.
    Guides(String, Vec<slash::Guide>),
    /// What `/triage` found, for a thread.
    Triage { key: String, prompt: Box<turns::Prompt>, model: String },
    Notice(String),
    /// The engine wants something that needs your account.
    Ask { call: u64, kind: String, payload: Value },
    /// A thread made in the background, or why it wasn't.
    Opened { chat: Result<String, String>, title: String, folder: Option<String>, next: desk::Next },
    HookList(Vec<Value>),
    /// Time to see what bots watch for.
    LookAround,
    LookedAround { root: String, came: Result<watch::Read, String> },
    /// The thread that was just opened is one you asked to see.
    Watch,
    /// A webhook was made, or why it wasn't.
    HookMade(Option<String>),
    Hooks(Vec<desk::Hook>),
    Hook { ours: bool, hook: desk::Hook },
    /// About your phone and other devices that steer this one.
    Remote(remote::News),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct About { pub model: Option<String>, pub todos: Vec<Todo> }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Message {
    #[serde(rename = "_id")]
    pub id: String,
    pub role: String,
    pub content: String,
    pub created_at: f64,
    pub metadata: Option<About>,
}

impl Message {
    fn yours(&self) -> bool { self.role == "user" }
    fn model(&self) -> &str { self.metadata.as_ref().and_then(|about| about.model.as_deref()).unwrap_or_default() }
    fn todos(&self) -> &[Todo] { self.metadata.as_ref().map(|about| about.todos.as_slice()).unwrap_or_default() }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Page { pub messages: Vec<Message>, pub has_more: bool }

/// Where Workspaces shows itself. Called from its own task.
pub trait Screen: Send + Sync {
    fn show(&self, what: Show);
}

pub enum Show {
    /// An agent uses the browser, or checks a page against its design. It hears
    /// back through `Do::Told`.
    Page { call: u64, check: bool, args: Value, root: String, front: bool },
    /// An agent works a phone.
    Phone { call: u64, args: Value, front: bool },
    Peek(Option<Peek>),
    Sidebar(Sidebar),
    Panes(Vec<PaneView>),
    /// The thread in front, and the folder it works in.
    Front(Front),
    /// What there is to choose from, when that changed.
    Lists(Arc<Lists>),
    Notice(String),
    /// Files changed in a project: which, and by what.
    Disk(Value),
    /// Told outside the window: a thread's title, and what happened.
    Notify { chat: String, title: String, kind: notices::Kind, detail: String, /** The thread is open in a pane. */ viewed: bool, /** What the reply ends with. */ said: String, logo: String },
    /// An account ran out: ask how much of it is used, and until when.
    Spent,
    /// Look at Workspaces: a thread you asked for is there now.
    Opened,
    /// The webhook you asked for was made, or why it wasn't.
    HookMade(Option<String>),
    /// A turn changed files in this project.
    Changed { chat: String, root: String },
    /// Asks how far a thread goes back.
    Back(around::Back),
}

/// More about a thread in the sidebar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Peek { pub chat: String, pub title: String, pub project: String, pub branch: String, pub worktree: bool, pub model: String, pub logo: String, pub pr: (u32, i32), pub at: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Front { pub pane: String, /** The file open there, if it is one. */ pub file: String, pub chat: String, pub root: String, pub git: Arc<Value>, pub share: f64, pub about: String, /** Its sub-agents. */ pub agents: Vec<helpers::AgentView> }

/// A thread that waits for you, for the Notifications screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Needs { pub chat: String, pub logo: String, pub ask: String, pub words: String, pub choices: Vec<String>, /** Too much to answer outside its thread. */ pub long: bool }

/// What menus list.
#[derive(Debug, Default, PartialEq)]
pub struct Lists {
    /// Your threads are known.
    pub loaded: bool,
    /// The engine's `providers_state`.
    pub agents: Arc<Value>,
    pub models: Vec<Choice>,
    pub starred: Vec<String>,
    /// Why an agent's models can't be used yet, by agent.
    pub troubles: Vec<models::Trouble>,
    pub projects: Vec<Folder>,
    /// id, title, and the project's id or "".
    pub chats: Vec<(String, String, String, bool, bool)>,
    pub bases: HashMap<String, String>,
    pub bots: Vec<shelf::Bot>,
    pub automations: Vec<shelf::Automation>,
    /// Your webhooks, once they are known.
    pub hooks: Option<Vec<Value>>,
    pub queue: Vec<engine::schedule::Prompt>,
    pub needs: Vec<Needs>,
    /// Bots whose thread was never used.
    pub idle: Vec<String>,
    /// Threads at work or waiting for you, and what each is doing.
    pub busy: Vec<(String, Mood, String)>,
    pub fast: bool,
    pub apart: bool,
    /// Agents that can run in a terminal of their own: name, command, logo.
    pub shells: Vec<(String, String, String)>,
    /// Threads as they were last used, newest first, and when.
    pub recent: Vec<(String, f64)>,
}

#[derive(Default)]
struct Thread {
    follow: Option<JoinHandle<()>>,
    messages: Vec<Message>,
    loaded: bool,
    earlier: bool,
    count: usize,
    /// What `messages` look like; made again only when they change.
    turns: Arc<Vec<TurnView>>,
    run: Option<Run>,
    queued: Vec<Prompt>,
    /// You stopped the reply: what is queued waits until you send it.
    held: bool,
    /// How the last reply ended, when not well.
    ended: Mood,
    files: Vec<Attachment>,
    notes: Vec<notes::Note>,
    asked: Vec<Asked>,
    /// Every edit in it was allowed.
    edits: bool,
    problem: String,
    limit: Option<Limit>,
    /// Commands and skills picked for the message, commands and skills first.
    chips: Vec<slash::Entry>,
    /// The message being written, and how often it was changed for you.
    typed: String,
    draft_at: i32,
}

impl Thread {
    fn new() -> Self {
        let mut thread = Self::default();
        thread.count = PAGE;
        thread
    }

    fn busy(&self) -> bool { self.run.as_ref().is_some_and(|run| !run.over) }

    /// From your message to the reply that was saved for it, in ms.
    fn took(&self, message: &Message) -> Option<f64> {
        let before = self.messages.iter().take_while(|one| one.id != message.id);
        let asked = before.filter(|one| one.yours()).last().filter(|_| !message.yours())?;
        Some(message.created_at - asked.created_at).filter(|took| *took >= 1000.0)
    }

    fn put_draft(&mut self, text: String) {
        self.typed = text;
        self.draft_at += 1;
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        if let Some(follow) = &self.follow {
            follow.abort();
        }
    }
}

/// A step from `at` that goes round at the ends.
fn around(at: usize, by: i32, count: usize) -> usize { (at as i64 + i64::from(by)).rem_euclid(count as i64) as usize }

/// Makes what runs turns, once there is an account to run them for.
pub type Hire = Arc<dyn Fn(Arc<dyn Data>) -> Arc<dyn Agents> + Send + Sync>;

pub struct Work {
    screen: Arc<dyn Screen>,
    tell: UnboundedSender<Event>,
    hire: Hire,
    data: Option<Arc<dyn Data>>,
    agents: Option<Arc<dyn Agents>>,
    follow: Vec<JoinHandle<()>>,
    shelf: Shelf,
    panes: Panes,
    space: (f64, f64),
    chats: Vec<Chat>,
    chats_loaded: bool,
    threads: HashMap<String, Thread>,
    /// The order threads were last looked at, newest last.
    looked: Vec<String>,
    /// Finished while you were looking at something else.
    unseen: HashSet<String>,
    arranged: Arranged,
    providers: Arc<Value>,
    server: Vec<CodeModel>,
    choices: Vec<Choice>,
    personal: Personal,
    memories: Vec<Memory>,
    git: HashMap<String, Arc<Value>>,
    /// Folders git is looking at or has just looked at: whether to look again
    /// after it, and which look it is.
    asking: HashMap<String, (bool, u64)>,
    bases: HashMap<String, String>,
    /// Pull requests by thread, as in `Row::pr`.
    prs: HashMap<String, (u32, i32)>,
    pulls: HashMap<String, Vec<pulls::Pull>>,
    pull_news: HashMap<String, pulls::News>,
    points: around::Points,
    /// The thread the dialog about going back is for.
    going: Option<around::Going>,
    lists: Arc<Lists>,
    scheduled: Vec<engine::schedule::Prompt>,
    runs: u64,
    dirty: bool,
    editing: notes::Editing,
    /// The tabs you looked at, and where in them you are.
    seen: (Vec<String>, usize),
    // Work that starts by itself.
    /// Bots whose thread is being made, and what for.
    making: HashMap<String, Vec<desk::For>>,
    /// Threads just made for bots, which the list may not have yet.
    fresh: HashSet<String>,
    /// What `/` offers in each folder, and when that was read.
    guides: HashMap<String, compose::Known>,
    /// Sub-agents at work for your threads.
    helpers: helpers::Helpers,
    /// Webhook events this device has seen to.
    claimed: HashSet<String>,
    /// Projects whose GitHub is being read for bots, and those where it can't be.
    watching: HashSet<String>,
    blind: HashSet<String>,
    /// Which phone a tab shows that isn't in a pane yet.
    phones: HashMap<String, String>,
    hook_list: Option<Vec<Value>>,
    /// What other agents were last told.
    published: Value,
    seconds: u64,
    /// When snoozed threads were last looked through.
    woken: f64,
    looks: u64,
    heads: heads::Heads,
    copies: Option<Copies>,
    remote: remote::Remote,
}

impl Work {
    pub fn new(screen: Arc<dyn Screen>, shelf: Shelf, hire: Hire) -> (Self, UnboundedSender<Event>, UnboundedReceiver<Event>) {
        let (tell, events) = unbounded_channel();
        let panes = shelf.panes();
        let mut work = Self {
            screen, tell: tell.clone(), hire, data: None, agents: None, follow: Vec::new(), shelf, panes, space: (1000.0, 800.0), chats: Vec::new(), chats_loaded: false,
            threads: HashMap::new(), looked: Vec::new(), unseen: HashSet::new(), arranged: Arranged::default(), providers: Arc::default(), server: Vec::new(), choices: Vec::new(),
            personal: Personal::default(), memories: Vec::new(), git: HashMap::new(), asking: HashMap::new(), bases: HashMap::new(), prs: HashMap::new(), pulls: HashMap::new(), pull_news: HashMap::new(), points: around::Points::read(), going: None, lists: Arc::default(), scheduled: Vec::new(), runs: 0, dirty: true, editing: notes::Editing::default(), seen: Default::default(), making: HashMap::new(), fresh: HashSet::new(), helpers: Default::default(), guides: HashMap::new(), claimed: HashSet::new(), watching: HashSet::new(), blind: HashSet::new(), phones: HashMap::new(), hook_list: None, published: Value::Null, seconds: 0, woken: when::now(), looks: 0, heads: Default::default(), copies: None, remote: Default::default(),
        };
        work.settings();
        (work, tell, events)
    }

    pub async fn run(mut self, mut events: UnboundedReceiver<Event>) {
        let mut draw = tokio::time::interval(REDRAW);
        draw.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut second = tokio::time::interval(Duration::from_secs(1));
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => self.on(event),
                    None => return,
                },
                _ = draw.tick(), if self.dirty => self.draw(),
                _ = second.tick() => self.second(),
            }
        }
    }

    fn notice(&self, said: impl ToString) { self.screen.show(Show::Notice(said.to_string())); }

    /// Times run on, and a reply being written is kept in case the app goes away.
    fn second(&mut self) {
        self.publish();
        self.seconds += 1;
        self.remote_second();
        if self.seconds % 2 == 0 {
            let roots: HashSet<String> = self.panes.on_screen().into_iter().filter_map(|key| self.root(key)).collect();
            for root in roots {
                let known = self.git.get(&root).and_then(|status| status["branch"].as_str()).unwrap_or_default();
                if self.heads.moved(&root, known) {
                    self.ask_git(root);
                }
            }
        }
        self.wake();
        if self.seconds % 60 == 30 { self.archive_old() }
        // The time left is told in minutes.
        if self.seconds % 5 == 0 && self.check_limits() {
            self.dirty = true;
            if self.seconds % 120 == 0 {
                self.screen.show(Show::Spent);
            }
        }
        let busy: Vec<String> = self.helpers.busy().into_iter().map(str::to_string).collect();
        for chat in busy {
            self.dirty = true;
            self.helped(&chat);
        }
        for (chat, thread) in self.threads.iter().filter(|(chat, thread)| thread.busy() && *chat != DRAFT) {
            self.dirty = true;
            if let Some(run) = &thread.run {
                self.shelf.save_unfinished(chat, run.unfinished(chat).as_ref());
            }
        }
    }

    /// Threads in which nothing happened for as long as you chose leave the
    /// list. A few at a time: turning this on can mean hundreds.
    fn archive_old(&mut self) {
        let days = settings::read().number("autoArchiveInactiveDays");
        if days <= 0.0 || !self.chats_loaded || self.data.is_none() { return }
        for chat in self.left_alone_since(when::now() - days * 86_400_000.0) { self.act(Do::Archive { chat, archived: true }) }
    }

    fn left_alone_since(&self, before: f64) -> Vec<String> {
        let shown = self.panes.on_screen();
        let old = self.chats.iter().filter(|chat| {
            let kept = chat.archived || chat.pinned() || shown.contains(&chat.id.as_str()) || self.shelf.bot_of(&chat.id).is_some();
            chat.updated_at < before && !kept && !matches!(self.mood(&chat.id), Mood::Working | Mood::Needs)
        });
        old.take(20).map(|chat| chat.id.clone()).collect()
    }

    /// Snoozed threads whose time came are back, and marked as news.
    fn wake(&mut self) {
        let now = when::now();
        let before = std::mem::replace(&mut self.woken, now);
        for chat in self.shelf.rests().iter().filter(|(_, rest)| rest.wakes(before, now)).map(|(chat, _)| chat.clone()).collect::<Vec<_>>() {
            self.unseen.insert(chat);
            self.dirty = true;
        }
    }

    // ── What happens ────────────────────────────────────────────────────────

    pub fn on(&mut self, event: Event) {
        let dirty = std::mem::replace(&mut self.dirty, true);
        match event {
            Event::Do(what) => {
                // Nothing else shows what you are writing.
                if matches!(what, Do::Typed { .. } | Do::Peek(_)) { self.dirty = dirty; }
                self.act(what);
            }
            Event::Connected(data) => self.connected(data),
            Event::SignedIn(copies) => self.signed_in(copies),
            Event::SignedOut => self.signed_out(),
            Event::Chats(Ok(chats)) => {
                if let Some(copies) = &self.copies { copies.keep(KEPT_THREADS, &chats) }
                self.chats = chats;
                let first = !std::mem::replace(&mut self.chats_loaded, true);
                self.drop_gone();
                if first {
                    self.send_due();
                }
            }
            Event::Chats(Err(error)) => self.notice(error),
            Event::Messages(chat, page) => self.messages(&chat, page),
            Event::Engine(name, value) => self.engine(&name, value, dirty),
            Event::Models(models) => {
                self.server = models;
                self.list_models();
            }
            Event::Personal(personal) => self.personal = personal,
            Event::Memories(memories) => self.memories = memories,
            Event::Git(root, status) => {
                // Most looks find what was there: nothing to draw again then.
                if self.git.get(&root).is_some_and(|known| **known == status) { self.dirty = dirty; } else { self.git.insert(root, Arc::new(status)); }
            }
            Event::Rested(root, look) => {
                self.dirty = dirty;
                if let Some((again, _)) = self.asking.get(&root).copied().filter(|(_, now)| *now == look) {
                    self.asking.remove(&root);
                    if again { self.ask_git(root); }
                }
            }
            Event::Attached(key, files) => self.attached(&key, files),
            Event::Made { run, chat, place } => self.made(run, chat, place),
            Event::Worktree(Ok(path)) => self.act(Do::Folder(path)),
            Event::Worktree(Err(error)) => self.notice(error),
            Event::Ready { run, turn, intro } => self.ready(run, *turn, intro),
            Event::Failed { run, error } => self.heard(run, Heard::Ended(run::End { error: Some(error), ..run::End::default() })),
            Event::Heard(run, heard) => self.heard(run, heard),
            Event::Kept { run, part, id } => self.kept(run, part, id),
            Event::Filed { chat, folder, prefs } => self.filed(chat, folder, *prefs),
            Event::Before { message, root, tree } => self.points.add(message, root, tree),
            Event::Changed { message, changes } => self.files_changed(&message, changes),
            Event::Plan { going, plan } => self.planned(going, plan),
            Event::Rewound { chat, text, done } => self.rewound(chat, text, done),
            Event::Pulled { url, root, done } => self.pulled(url, root, done),
            Event::Titled { chat, was, title } => self.titled(&chat, &was, &title),
            Event::Guides(root, guides) => drop(self.guides.insert(root, compose::Known::new(guides))),
            Event::Triage { key, prompt, model } => {
                self.shelf.set_prefs(&key, |prefs| prefs.model_id = Some(model));
                self.submit(&key, *prompt);
            }
            Event::Notice(said) => self.notice(said),
            Event::Ask { call, kind, payload } => self.asked(call, &kind, payload),
            Event::Opened { chat, title, folder, next } => self.opened(chat, title, folder, next),
            Event::LookAround => self.look_around(),
            Event::LookedAround { root, came } => self.looked_around(root, came),
            Event::HookList(hooks) => self.hook_list = Some(hooks),
            Event::Watch => self.screen.show(Show::Opened),
            Event::HookMade(problem) => self.screen.show(Show::HookMade(problem)),
            Event::Hooks(hooks) => self.hooks(hooks),
            Event::Hook { ours, hook } => if ours { self.hook(hook) },
            Event::Remote(news) => {
                self.dirty = dirty;
                self.remote(news);
            }
        }
    }

    fn connected(&mut self, data: Arc<dyn Data>) {
        self.follow.drain(..).for_each(|old| old.abort());
        self.agents = Some((self.hire)(data.clone()));
        self.remote.rest();
        let tell = self.tell.clone();
        let heard = move |answer: Result<Value>| {
            let chats = answer.and_then(|value| Ok(serde_json::from_value(value)?));
            let _ = tell.send(Event::Chats(chats));
        };
        self.follow.push(data.follow("kode:getUserChats", args([]), Box::new(heard)));
        self.data = Some(data);
        for thread in self.threads.values_mut() {
            thread.follow.take().inspect(JoinHandle::abort);
        }
        self.save_leftovers();
        self.open_desk();
        self.keep_watch();
        self.look();
    }

    fn signed_in(&mut self, copies: Copies) {
        if self.copies.as_ref().is_some_and(|known| known.user == copies.user) {
            return;
        }
        if !self.chats_loaded {
            self.chats = copies.of(KEPT_THREADS).unwrap_or_default();
        }
        self.copies = Some(copies);
        self.look_at_prs();
        self.look();
    }

    /// What was last seen of a thread, until your account answers.
    fn show_copy(&mut self, chat: &str) {
        let Some(page) = self.copies.as_ref().and_then(|copies| copies.of::<Page>(&format!("messages:work:{chat}"))) else { return };
        let thread = self.thread(chat);
        if thread.loaded || page.messages.is_empty() {
            return;
        }
        (thread.loaded, thread.earlier, thread.messages) = (true, page.has_more, page.messages);
        self.read_again(chat);
    }

    fn signed_out(&mut self) {
        self.copies = None;
        self.remote.rest();
        self.follow.drain(..).for_each(|old| old.abort());
        for thread in self.threads.values() {
            if let Some(running) = thread.run.as_ref().and_then(|run| run.running.as_ref()) {
                running.stop();
            }
        }
        self.threads.clear();
        self.chats.clear();
        self.chats_loaded = false;
        self.memories.clear();
        self.personal = Personal::default();
        (self.data, self.agents) = (None, None);
    }

    fn engine(&mut self, name: &str, value: Value, dirty: bool) {
        match name {
            "providers-changed" => {
                self.providers = Arc::new(value);
                self.list_models();
            }
            "settings-changed" => self.settings(),
            "schedule-due" => self.send_due(),
            "subagents-changed" => if let Some(chat) = self.helpers.fold(value) { self.helped(&chat); },
            "project-changed" => {
                self.dirty = dirty;
                if let Some(root) = value["root"].as_str() {
                    self.ask_git(root.into());
                }
                self.screen.show(Show::Disk(value));
            }
            // Rust wrote one of the entries itself: a worktree, a bot's thread.
            "device-changed" => { self.shelf.reload(); self.look_at_prs(); }
            _ => {}
        }
    }

    fn look_at_prs(&mut self) {
        let state = |state: &str| match state { "MERGED" => 2, "CLOSED" => 3, _ => 1 };
        self.prs = engine::prs::watch::by_thread().into_iter().map(|(chat, number, is)| (chat, (number, state(&is)))).collect();
        self.pulls = pulls::all();
    }

    fn settings(&mut self) {
        let settings = settings::read();
        self.arranged.order = settings.text("projectOrder").into();
        self.arranged.flat = settings.text("sidebarGroup") == "recent";
        self.arranged.bots_hidden = settings.flag("botsHidden");
        for section in self.shelf.folded_sections() { self.arranged.folded.insert(section); }
        self.list_models();
    }

    fn list_models(&mut self) {
        self.choices = models::choices(&settings::read(), &self.providers, &self.server, &self.shelf);
    }

    /// Tabs of threads that were deleted somewhere else close.
    fn drop_gone(&mut self) {
        let known: HashSet<&str> = self.chats.iter().map(|chat| chat.id.as_str()).collect();
        let gone: Vec<String> = self.panes.tabs.iter().filter_map(|(id, tab)| match tab {
            // One made here a moment ago may not be in the list yet.
            Tab::Thread { chat_id, .. } if !known.contains(chat_id.as_str()) && self.threads.get(chat_id).is_none_or(|thread| thread.run.is_none() && thread.messages.is_empty()) => Some(id.clone()),
            _ => None,
        }).collect();
        for id in gone {
            self.panes.close(&id, false, None);
        }
        self.look();
    }

    // ── Threads ─────────────────────────────────────────────────────────────

    fn thread(&mut self, key: &str) -> &mut Thread {
        self.threads.entry(key.into()).or_insert_with(Thread::new)
    }

    fn follow_thread(&mut self, chat: &str) {
        let Some(data) = self.data.clone() else { return };
        let (tell, id) = (self.tell.clone(), chat.to_string());
        let thread = self.thread(chat);
        let limit = thread.count as f64;
        if let Some(old) = thread.follow.take() {
            old.abort();
        }
        let heard = move |answer: Result<Value>| {
            let page = answer.and_then(|value| Ok(serde_json::from_value(value)?));
            let _ = tell.send(Event::Messages(id.clone(), page));
        };
        thread.follow = Some(data.follow("kode:getRecentMessages", args([("chatId", text(chat)), ("limit", limit.into())]), Box::new(heard)));
    }

    /// Loads what is on screen and lets go of threads nobody looks at.
    fn look(&mut self) {
        if let Some(front) = self.panes.panes.get(&self.panes.focused).and_then(|pane| pane.active.clone()) {
            let (past, at) = &mut self.seen;
            if past.get(*at) != Some(&front) {
                past.truncate(*at + 1);
                past.push(front);
                let extra = past.len().saturating_sub(50);
                past.drain(..extra);
                *at = past.len() - 1;
            }
        }
        let shown: Vec<String> = self.panes.panes.keys().filter_map(|pane| self.panes.chat_in(pane)).map(str::to_string).collect();
        for chat in &shown {
            self.looked.retain(|one| one != chat);
            self.looked.push(chat.clone());
            if !self.thread(chat).loaded {
                self.show_copy(chat);
            }
            if self.thread(chat).follow.is_none() {
                self.follow_thread(chat);
            }
            if let Some(root) = self.shelf.place(chat).map(|folder| folder.path.clone()).filter(|root| !self.git.contains_key(root)) {
                self.ask_git(root);
            }
        }
        if let Some(root) = self.root(DRAFT).filter(|root| !self.git.contains_key(root)) {
            self.ask_git(root);
        }
        for chat in self.panes.on_screen() {
            self.unseen.remove(chat);
        }
        while self.looked.len() > KEPT {
            let Some(at) = self.looked.iter().position(|chat| !shown.contains(chat) && self.threads.get(chat).is_none_or(|thread| thread.run.is_none() && thread.queued.is_empty() && thread.typed.is_empty())) else { break };
            let chat = self.looked.remove(at);
            self.threads.remove(&chat);
        }
        self.shelf.save_panes(&self.panes);
    }

    fn messages(&mut self, chat: &str, page: Result<Page>) {
        let thread = self.thread(chat);
        thread.loaded = true;
        match page {
            Ok(page) => {
                thread.earlier = page.has_more;
                if thread.messages != page.messages {
                    // Earlier pages come from your account when you ask for them.
                    if thread.count == PAGE && let Some(copies) = &self.copies {
                        copies.keep(&format!("messages:work:{chat}"), &page);
                    }
                    let thread = self.thread(chat);
                    thread.messages = page.messages;
                    self.read_again(chat);
                }
                let thread = self.thread(chat);
                thread.problem.clear();
                self.settle(chat);
            }
            Err(error) => thread.problem = error.to_string(),
        }
    }

    /// Makes a thread's saved turns from its messages.
    fn read_again(&mut self, chat: &str) {
        let Some(thread) = self.threads.get_mut(chat) else { return };
        let turns = thread.messages.iter().filter(|message| message.role != "system").map(|message| {
            saved(&message.id, message.yours(), &message.content, message.todos(), message.created_at, thread.took(message), &self.helpers)
        });
        let mut turns: Vec<TurnView> = turns.collect();
        self.points.put(&mut turns);
        thread.turns = Arc::new(turns);
    }

    /// Sub-agents or threads it started went on: the replies that show them
    /// follow, and only those.
    fn helped(&mut self, chat: &str) {
        let Some(thread) = self.threads.get_mut(chat) else { return };
        let mut turns = thread.turns.clone();
        for (at, turn) in thread.turns.iter().enumerate() {
            let shows = |message: &&Message| message.id == turn.id && (message.content.contains("run_subagents") || message.content.contains("start_thread"));
            let Some(message) = thread.messages.iter().find(shows) else { continue };
            Arc::make_mut(&mut turns)[at] = TurnView { changes: turn.changes.clone(), ..saved(&message.id, false, &message.content, message.todos(), message.created_at, thread.took(message), &self.helpers) };
        }
        thread.turns = turns;
    }

    /// How the threads stand that other threads' agents started.
    fn children_stand(&mut self) {
        let logos: HashMap<&str, &str> = self.choices.iter().map(|choice| (choice.id.as_str(), choice.logo.as_str())).collect();
        let shown: Vec<String> = self.panes.panes.keys().filter_map(|pane| self.panes.chat_in(pane)).map(str::to_string).collect();
        let mut parents = Vec::new();
        let mut all = Vec::new();
        for parent in shown {
            let children = self.shelf.children(&parent);
            for chat in &children {
                let model = self.model_id(chat);
                let thread = self.threads.get(chat);
                let run = thread.and_then(|thread| thread.run.as_ref());
                let status = match self.mood(chat) {
                    Mood::Needs => helpers::Status::Needs,
                    Mood::Working => helpers::Status::Working,
                    _ if self.at_work(chat) => helpers::Status::Waiting,
                    _ => match thread.map(|thread| thread.ended) {
                        Some(Mood::Failed) => helpers::Status::Failed,
                        Some(Mood::Stopped) => helpers::Status::Stopped,
                        _ => helpers::Status::Done,
                    },
                };
                all.push(helpers::AgentView {
                    key: chat.clone(),
                    chat: chat.clone(),
                    thread: true,
                    name: self.title(chat),
                    logo: logos.get(model.as_str()).map(|logo| logo.to_string()).unwrap_or_else(|| guess_logo(&model)),
                    model: self.model_name(&model),
                    line: run.map(Run::doing).unwrap_or_default(),
                    time: run.map(Run::time).unwrap_or_default(),
                    status,
                    ..helpers::AgentView::default()
                });
            }
            if !children.is_empty() { parents.push(parent); }
        }
        if self.helpers.threads(all) { for parent in parents { self.helped(&parent); } }
    }

    fn peek(&self, chat: &str) -> Option<Peek> {
        let known = self.chats.iter().find(|one| one.id == chat)?;
        let folder = self.shelf.place(chat);
        let model = self.model_id(chat);
        let root = folder.map(|folder| folder.path.as_str()).unwrap_or_default();
        Some(Peek {
            chat: chat.into(),
            title: known.title.clone(),
            project: folder.map(|folder| self.shelf.home_of(folder).name.clone()).unwrap_or_default(),
            branch: self.git.get(root).and_then(|status| status["branch"].as_str()).map(str::to_string).or_else(|| Shelf::worktree_label(root)).unwrap_or_default(),
            worktree: Shelf::is_worktree(root),
            logo: self.choices.iter().find(|choice| choice.id == model).map_or_else(|| guess_logo(&model), |choice| choice.logo.clone()),
            model: self.model_name(&model),
            pr: self.prs.get(chat).copied().unwrap_or_default(),
            at: when::age(known.updated_at, when::now()),
        })
    }

    fn title(&self, chat: &str) -> String {
        self.chats.iter().find(|one| one.id == chat).map_or("New thread".into(), |one| one.title.clone())
    }

    /// The folder a thread works in.
    fn folder(&self, key: &str) -> Option<&Folder> {
        if key == DRAFT { self.panes.draft_project().and_then(|id| self.shelf.folder(id)) } else { self.shelf.place(key) }
    }

    fn root(&self, key: &str) -> Option<String> { self.folder(key).map(|folder| folder.path.clone()) }

    /// One look at a time in a folder, with a pause as long as it took: an agent
    /// changes files all the time, and in a big project a look is work.
    fn ask_git(&mut self, root: String) {
        if let Some((again, _)) = self.asking.get_mut(&root) {
            *again = true;
            return;
        }
        let Some(agents) = self.agents.clone() else { return };
        self.git.entry(root.clone()).or_default();
        self.looks += 1;
        let (tell, look) = (self.tell.clone(), self.looks);
        self.asking.insert(root.clone(), (false, look));
        tokio::spawn(async move {
            let began = std::time::Instant::now();
            let status = agents.git(root.clone()).await;
            let _ = tell.send(Event::Git(root.clone(), status));
            tokio::time::sleep((began.elapsed() * 2).clamp(GIT_REST, GIT_REST * 20)).await;
            let _ = tell.send(Event::Rested(root, look));
        });
    }

    /// With what it started. One you're looking at leaves its pane.
    fn rest(&mut self, chat: &str, rest: Option<rest::Rest>) {
        let leaves = rest.as_ref().is_some_and(|rest| !rest.open);
        for one in self.shelf.children(chat).into_iter().chain([chat.to_string()]) {
            self.shelf.set_rest(&one, rest.clone());
            self.unseen.remove(&one);
            if leaves { self.panes.close(&thread_tab(&one), false, None); }
        }
        if leaves { self.look(); }
    }

    fn mood(&self, chat: &str) -> Mood {
        match self.threads.get(chat) {
            Some(thread) if !thread.asked.is_empty() => Mood::Needs,
            Some(thread) if thread.busy() => Mood::Working,
            Some(thread) if thread.ended == Mood::Failed && self.unseen.contains(chat) => Mood::Failed,
            _ if self.unseen.contains(chat) => Mood::Done,
            _ => Mood::None,
        }
    }

    // ── What each thread is set to ──────────────────────────────────────────

    /// The model a thread runs on, by id; it may be one that is gone.
    fn model_id(&self, key: &str) -> String {
        let said = || self.threads.get(key).and_then(|thread| thread.messages.iter().rfind(|message| !message.model().is_empty()).map(|message| message.model().to_string()));
        let default = || Some(environment::settings(self.root(key).as_deref()).text("defaultKodeModel").to_string()).filter(|id| !id.is_empty());
        // The first that can answer: an agent that isn't set up would only fail.
        let stuck = |choice: &&Choice| !choice.issue.is_empty() || self.lists.troubles.iter().any(|one| one.agent == choice.agent);
        let first = || {
            let mut fits = self.choices.iter().filter(|choice| choice.included);
            fits.clone().find(|choice| !stuck(choice)).or_else(|| fits.next()).map(|choice| choice.id.clone())
        };
        let id = self.shelf.prefs(key).model_id.or_else(said).or_else(default).or_else(first).unwrap_or_default();
        // One level of a model is that model.
        self.choices.iter().find(|choice| choice.is(&id)).map(|choice| choice.id.clone()).unwrap_or(id)
    }

    fn model_name(&self, id: &str) -> String {
        let known = self.choices.iter().find(|choice| choice.is(id)).map(|choice| choice.name.clone());
        known.unwrap_or_else(|| models::bare_name(id).into())
    }

    fn mode(&self, key: &str) -> String {
        self.shelf.prefs(key).mode.unwrap_or_else(|| environment::settings(self.root(key).as_deref()).text("defaultKodeMode").into())
    }

    fn asked_effort(&self, key: &str) -> String {
        self.shelf.prefs(key).reasoning.unwrap_or_else(|| environment::settings(self.root(key).as_deref()).text("kodeReasoning").into())
    }

    /// The size of context you want: this thread's, else the project's or yours.
    fn wanted_window(&self, key: &str) -> Option<f64> {
        let own = self.shelf.prefs(key).context_window;
        // Your default is for Kontinue's models; an agent manages its own.
        if agent_model(&self.model_id(key)).is_some() { return own }
        own.or_else(|| Some(environment::settings(self.root(key).as_deref()).number("kodeContextWindow")).filter(|size| *size > 0.0))
    }

    /// How full the model's context is: tokens, and the window's size.
    fn context(&self, key: &str) -> Option<(f64, f64)> {
        let id = self.model_id(key);
        let window = self.choices.iter().find(|choice| choice.id == id)?.budget(self.wanted_window(key))?;
        let counted = self.shelf.tokens(key, agent_model(&id).is_some());
        let guess = || self.threads.get(key).map(|thread| thread.messages.iter().map(|message| message.content.len() as f64 / 4.0).sum());
        Some((counted.or_else(guess).unwrap_or_default(), window))
    }

    // ── What you do ─────────────────────────────────────────────────────────

    /// Threads as the sidebar has them: pinned first, then the latest.
    fn in_order(&self) -> Vec<String> {
        let front = self.key(&self.panes.focused);
        let resting = |chat: &Chat| rest::stand(chat, self.mood(&chat.id), self.shelf.rest(&chat.id), chat.id == front, when::now()) != rest::Stand::Listed;
        let mut all: Vec<&Chat> = self.chats.iter().filter(|chat| !chat.archived && !self.shelf.is_helper(&chat.id) && !resting(chat)).collect();
        all.sort_by(|a, b| b.pinned_at.unwrap_or_default().total_cmp(&a.pinned_at.unwrap_or_default()).then(b.updated_at.total_cmp(&a.updated_at)));
        all.into_iter().map(|chat| chat.id.clone()).collect()
    }

    /// The thread or draft a pane holds.
    fn key(&self, pane: &str) -> String { self.panes.thread_of(pane).unwrap_or(DRAFT).to_string() }

    fn act(&mut self, what: Do) {
        match what {
            Do::Open(chat) => {
                let busy: HashSet<String> = self.threads.iter().filter(|(_, thread)| thread.busy()).map(|(id, _)| id.clone()).collect();
                self.panes.show_thread(&chat, |id| busy.contains(id));
                self.look();
            }
            Do::OpenBeside(chat) => {
                self.panes.show_beside(&thread_tab(&chat), Tab::Thread { chat_id: chat, kept: true });
                self.look();
            }
            Do::Fold(id) => {
                let folds = !self.arranged.folded.remove(&id);
                if id.starts_with(':') { self.shelf.fold_section(&id, folds); }
                if folds {
                    self.arranged.folded.insert(id);
                }
            }
            Do::Peek(chat) => {
                let card = self.peek(&chat);
                self.screen.show(Show::Peek(card));
            }
            Do::FoldAll => {
                let all: HashSet<String> = self.shelf.projects().iter().map(|project| project.id.clone()).collect();
                let kept = self.arranged.folded.iter().filter(|id| id.contains(':')).cloned().collect::<HashSet<_>>();
                self.arranged.folded = if all.is_subset(&self.arranged.folded) { kept } else { all.into_iter().chain([rows::LOOSE.to_string()]).chain(kept).collect() };
            }
            Do::More(id) => *self.arranged.more.entry(id).or_default() += 10,
            Do::Draft(place) => {
                let here = self.folder(&self.key(&self.panes.focused)).map(|folder| folder.id.clone());
                let project = match place.as_str() {
                    "" => here,
                    "-" => None,
                    id => Some(id.to_string()),
                };
                self.panes.show_draft(project.as_deref());
                self.look();
            }
            Do::Onward(chat) => {
                let (folder, model) = (self.shelf.place(&chat).map(|folder| folder.id.clone()), self.model_id(&chat));
                self.act(Do::Draft(folder.unwrap_or_else(|| "-".into())));
                let key = self.key(&self.panes.focused);
                self.shelf.set_prefs(&key, |prefs| prefs.model_id = Some(model));
                self.add_context(key, chat);
            }
            Do::Brought { chat, root, agent, model, session } => {
                let folder = root.map(|root| self.shelf.add_folder(&root));
                self.shelf.put_in(&chat, folder.as_deref());
                // The agent it ran on goes on, on the same model when it still has it.
                let of = |choice: &&Choice| agent.as_ref().is_some_and(|agent| choice.agent == *agent);
                let same = model.as_ref().and_then(|model| self.choices.iter().filter(of).find(|choice| choice.id.ends_with(model.as_str())));
                if let Some(id) = same.or_else(|| self.choices.iter().find(of)).map(|choice| choice.id.clone()) { self.shelf.set_prefs(&chat, |prefs| prefs.model_id = Some(id)); }
                if let Some((agent, session)) = session { self.shelf.save_session(&chat, &agent, Some(&session)); }
            }
            Do::Start(place) => {
                let folder = if place.is_empty() { self.folder(&self.key(&self.panes.focused)) } else { self.shelf.folders.iter().find(|folder| folder.id == place) };
                let root = folder.map(|folder| folder.path.clone());
                match root.zip(models::default_terminal(&settings::read(), &self.providers)) {
                    Some((root, (name, command, logo))) => {
                        self.panes.show(&panes::new_id("terminal"), Tab::Terminal { root: Some(root), name, command: Some(command), logo: Some(logo) }, None);
                        self.look();
                    }
                    None => self.act(Do::Draft(place)),
                }
            }
            Do::StartWith(model) => {
                self.act(Do::Draft(String::new()));
                if model.is_some() { self.shelf.set_prefs(&self.key(&self.panes.focused), |prefs| prefs.model_id = model); }
            }
            Do::AddFolder(path) => {
                let id = self.shelf.add_folder(&path.to_string_lossy());
                self.act(Do::Draft(id));
            }
            Do::Arrived { path, threads } => {
                let id = self.shelf.add_folder(&path);
                for chat in &threads { self.shelf.put_in(chat, Some(&id)); }
                self.act(Do::Draft(id));
            }
            Do::RenameFolder { id, name } => self.shelf.rename_folder(&id, name.trim()),
            Do::RemoveFolder(id) => {
                self.shelf.remove_folder(&id);
                if self.panes.draft_project().is_some_and(|project| self.shelf.folder(project).is_none()) {
                    self.panes.tabs.insert(DRAFT.into(), Tab::Draft { project_id: None });
                }
            }
            Do::Focus(pane) => {
                self.panes.focus(&pane);
                self.look();
            }
            Do::Widen(pane) => {
                self.panes.widen(&pane);
                self.look();
            }
            Do::PickTab(tab) => {
                self.panes.activate(&tab);
                self.look();
            }
            Do::CloseTab(tab) => {
                let project = self.folder(tab.strip_prefix("thread:").unwrap_or(DRAFT)).map(|folder| folder.id.clone());
                self.panes.close(&tab, true, project.as_deref());
                self.look();
            }
            Do::CloseOthers(tab) => {
                let others: Vec<String> = self.panes.panes.values().find(|pane| pane.tabs.contains(&tab)).map(|pane| pane.tabs.iter().filter(|one| **one != tab).cloned().collect()).unwrap_or_default();
                others.into_iter().for_each(|one| self.act(Do::CloseTab(one)));
            }
            Do::DropTab { tab, pane, side, at } => {
                // A thread or a file can come from its list too.
                if !self.panes.tabs.contains_key(&tab) {
                    let info = match (tab.strip_prefix("thread:"), tab.strip_prefix("file:")) {
                        (Some(chat), _) => Tab::Thread { chat_id: chat.into(), kept: true },
                        (_, Some(file)) => {
                            let root = self.root(&self.key(&self.panes.focused)).unwrap_or_default();
                            let Some(path) = file.strip_prefix(&format!("{root}/")) else { return };
                            Tab::File { root: root.clone(), path: path.into(), kept: true }
                        }
                        _ => return,
                    };
                    self.panes.show(&tab, info, Some(&pane));
                }
                self.panes.keep(&tab);
                self.panes.drop_tab(&tab, &pane, side, at);
                self.look();
            }
            Do::Browse { id, url, pane, quiet } => {
                let url = Some(url).filter(|url| !url.is_empty());
                let info = Tab::Browser { initial_url: url.clone(), url };
                let from = self.panes.focused.clone();
                match pane { Some(pane) => self.panes.show(&id, info, Some(&pane)), None => self.panes.show_near(&id, info) }
                // An agent opened it: your keyboard stays where it is.
                if quiet { self.panes.focus(&from); }
                self.look();
            }
            Do::Design(pane) => {
                match pane { Some(pane) => self.panes.show(panes::DESIGN, Tab::Design {}, Some(&pane)), None => self.panes.show(panes::DESIGN, Tab::Design {}, None) }
                self.look();
            }
            Do::PageAt { id, to } => if let Some(Tab::Browser { url, .. }) = self.panes.tabs.get_mut(&id) {
                *url = Some(to).filter(|to| !to.is_empty());
                self.shelf.save_panes(&self.panes);
            },
            Do::Phone { id, device, pane, quiet } => {
                let from = self.panes.focused.clone();
                // It may have been told which one before it had a tab.
                let device = device.or_else(|| self.phones.remove(&id));
                match pane { Some(pane) => self.panes.show(&id, Tab::Phone { device }, Some(&pane)), None => self.panes.show_phone(&id, Tab::Phone { device }) }
                if quiet { self.panes.focus(&from); }
                self.look();
            }
            Do::PhoneAt { id, to } => {
                match self.panes.tabs.get_mut(&id) {
                    Some(Tab::Phone { device }) => { *device = Some(to); self.shelf.save_panes(&self.panes); }
                    _ => { self.phones.insert(id, to); }
                }
                self.look();
            }
            Do::MoveTab { tab, down } => {
                if let Some(pane) = self.panes.pane_of(&tab) {
                    self.panes.split_with(&pane, if down { Dir::Column } else { Dir::Row }, &tab, false);
                }
                self.look();
            }
            Do::OpenBot(id) => {
                self.bot_thread(&id, desk::For::Look);
            }
            Do::SaveBot { bot, work } => self.save_bot(bot, work),
            Do::RemoveBot(id) => self.remove_bot(&id),
            Do::RunAutomation(id) => self.run_automation(id, false),
            Do::WatchAutomation(id) => self.run_automation(id, true),
            Do::Automate(change) => if let Some(agents) = &self.agents { agents.automate(change) },
            Do::Queue { chat, text, at } => self.queue_at(&chat, text, at),
            Do::SendSoon(id) => if let Some(agents) = &self.agents { self.scheduled = agents.schedule(json!({ "op": "move", "id": id, "fireAt": when::now() })) },
            Do::ChangeHook { mutation, change } => self.change_hook(mutation, change),
            Do::Answer { chat, id, yes } => self.reply(&chat, &id, |asked| asked.decide(yes)),
            Do::Pick { chat, id, at } => self.reply(&chat, &id, |asked| asked.choose(at)),
            Do::KeepTab(tab) => self.panes.keep(&tab),
            Do::Cycle(by) => {
                let Some(pane) = self.panes.panes.get(&self.panes.focused) else { return };
                let Some(at) = pane.active.as_ref().and_then(|active| pane.tabs.iter().position(|tab| tab == active)).filter(|_| pane.tabs.len() > 1) else { return };
                let next = pane.tabs[around(at, by, pane.tabs.len())].clone();
                self.act(Do::PickTab(next));
            }
            Do::StepPane(by) => {
                let all = self.panes.layout.leaves();
                let Some(at) = all.iter().position(|pane| *pane == self.panes.focused).filter(|_| all.len() > 1) else { return };
                let next = all[around(at, by, all.len())].to_string();
                self.act(Do::Focus(next));
            }
            Do::Revisit(by) => {
                let (past, now) = &self.seen;
                let found = (1..=past.len() as i64).map(|far| *now as i64 + far * i64::from(by)).take_while(|at| (0..past.len() as i64).contains(at)).find(|at| self.panes.tabs.contains_key(&past[*at as usize]));
                if let Some(at) = found.map(|at| at as usize) {
                    let tab = past[at].clone();
                    self.seen.1 = at;
                    self.act(Do::PickTab(tab));
                }
            }
            Do::StepThread(by) => {
                let all = self.in_order();
                if all.is_empty() { return }
                let here = self.key(&self.panes.focused);
                let at = match all.iter().position(|chat| *chat == here) {
                    Some(at) => around(at, by, all.len()),
                    None if by > 0 => 0,
                    None => all.len() - 1,
                };
                self.act(Do::Open(all[at].clone()));
            }
            Do::JumpThread(number) => if let Some(chat) = self.in_order().get(number.wrapping_sub(1)) { self.act(Do::Open(chat.clone())) },
            Do::Reopen => {
                let chats = &self.chats;
                self.panes.reopen(|tab| !matches!(tab, Tab::Thread { chat_id, .. } if !chats.iter().any(|chat| chat.id == *chat_id)));
                self.look();
            }
            Do::Split { pane, down } => {
                let project = self.folder(&self.key(&pane)).map(|folder| folder.id.clone());
                // There is one new thread at a time; with one open already, a terminal comes.
                let other = if self.panes.tabs.contains_key(DRAFT) {
                    (panes::new_id("terminal"), Tab::Terminal { root: self.root(&self.key(&pane)), name: "Terminal".into(), command: None, logo: None })
                } else { (DRAFT.into(), Tab::Draft { project_id: project }) };
                self.panes.split(&pane, if down { Dir::Column } else { Dir::Row }, other);
                self.look();
            }
            Do::Resize { pane, across, down } => {
                self.panes.resize(&pane, across, down);
                self.shelf.save_panes(&self.panes);
            }
            Do::Space(width, height) => self.space = (width.max(1.0), height.max(1.0)),
            Do::Send { pane, text } => {
                let key = self.key(&pane);
                let thread = self.thread(&key);
                let (files, notes) = (std::mem::take(&mut thread.files), std::mem::take(&mut thread.notes));
                thread.typed.clear();
                let text = slash::typed(&std::mem::take(&mut thread.chips), &text);
                let text = if text.trim().is_empty() && !notes.is_empty() { notes::ONLY.into() } else { text };
                self.submit(&key, Prompt { text, files, notes, ..Prompt::default() });
            }
            Do::SendNow(pane) => self.send_now(&self.key(&pane)),
            Do::Stop(pane) => self.stop(&self.key(&pane)),
            Do::StopThread(chat) => self.stop(&chat),
            Do::GoOn(pane) => self.submit(&self.key(&pane), Prompt { text: "continue".into(), ..Prompt::default() }),
            Do::Later { pane, at } => self.schedule(&self.key(&pane), at),
            Do::Account { pane, agent } => self.switch_account(&self.key(&pane), &agent),
            Do::Again(pane) => {
                let key = self.key(&pane);
                let thread = self.thread(&key);
                thread.limit = None;
                thread.put_draft(turns::GO_ON.into());
            }
            Do::SendScheduled(id) => self.send_scheduled(&id),
            Do::Unschedule(id) => self.unschedule(&id),
            Do::Typed { pane, text } => {
                let key = self.key(&pane);
                self.thread(&key).typed = text;
            }
            Do::Attach { pane, files } => {
                let (key, tell) = (self.key(&pane), self.tell.clone());
                tokio::task::spawn_blocking(move || {
                    let read = files.iter().map(|file| attachments::read(file)).collect();
                    let _ = tell.send(Event::Attached(key, read));
                });
            }
            Do::Mention { pane, path } => {
                let key = self.key(&pane);
                let (Some(root), tell) = (self.root(&key), self.tell.clone()) else { return };
                self.thread(&key).files.retain(|file| file.name != path);
                tokio::task::spawn_blocking(move || {
                    let file = engine::api::read_file(root, path.clone()).map(|text| Attachment::words(path, text)).map_err(anyhow::Error::msg);
                    let _ = tell.send(Event::Attached(key, vec![file]));
                });
            }
            Do::Context { pane, chat } => self.add_context(self.key(&pane), chat),
            Do::Chip { pane, entry } => {
                let key = self.key(&pane);
                // A message has one command or skill.
                self.thread(&key).chips = vec![entry];
            }
            Do::Unchip(pane) => {
                let key = self.key(&pane);
                self.thread(&key).chips.pop();
            }
            Do::PutBack { pane, text } => {
                let key = self.key(&pane);
                let thread = self.thread(&key);
                let before = thread.typed.trim_end();
                thread.put_draft(if before.is_empty() { text } else { format!("{before}\n\n{text}") });
            }
            Do::Guides(pane) => self.read_guides(&self.key(&pane)),
            Do::Detach { pane, at } => {
                let key = self.key(&pane);
                let files = &mut self.thread(&key).files;
                if at < files.len() {
                    files.remove(at);
                }
            }
            Do::Unqueue { pane, at } => {
                let key = self.key(&pane);
                let queued = &mut self.thread(&key).queued;
                if at < queued.len() {
                    queued.remove(at);
                }
            }
            Do::Decide { pane, id, yes, always } => {
                let key = self.key(&pane);
                if always {
                    self.always_allow(&key, &id);
                }
                self.reply(&key, &id, |asked| asked.decide(yes));
            }
            Do::AllowEdits { pane, id } => {
                let key = self.key(&pane);
                self.thread(&key).edits = true;
                self.reply(&key, &id, |asked| asked.decide(true));
            }
            Do::Choose { pane, id, at } => self.reply(&self.key(&pane), &id, |asked| asked.choose(at)),
            Do::Say { pane, id, text } => self.reply(&self.key(&pane), &id, |asked| asked.say(&text)),
            Do::Earlier(pane) => {
                let key = self.key(&pane);
                self.thread(&key).count += PAGE;
                self.follow_thread(&key);
            }
            Do::Rewind { chat, message } => self.rewind(chat, message),
            Do::GoBack { code } => if let Some(going) = self.going.take() { self.go_back(going, code) },
            Do::Pull { pane, url, what } => { let key = self.key(&pane); self.pull(&key, url, &what) }
            Do::Fork { chat, message } => self.fork(chat, &message),
            Do::Edit { chat, message, text } => {
                if !text.trim().is_empty() {
                    self.shelf.save_session(&chat, "", None);
                    self.submit(&chat, Prompt { text, instead_of: Some(message), ..Prompt::default() });
                }
            }
            Do::Rename { chat, title } => self.change("kode:updateChatTitle", vec![("chatId", text(&chat)), ("title", text(title.trim()))]),
            Do::Pin { chat, pinned } => self.change("kode:toggleChatPin", vec![("chatId", text(&chat)), ("pinned", pinned.into())]),
            Do::Archive { chat, archived } => {
                self.panes.close(&thread_tab(&chat), false, None);
                self.change("kode:setChatArchived", vec![("chatId", text(&chat)), ("archived", archived.into())]);
                self.look();
            }
            Do::Settle(chat) => self.rest(&chat, Some(rest::Rest::settled(when::now()))),
            Do::Snooze { chat, until } => self.rest(&chat, Some(rest::Rest::snoozed(when::now(), until))),
            Do::BringBack(chat) => self.rest(&chat, Some(rest::Rest::back(when::now()))),
            Do::Delete(chat) => {
                self.stop(&chat);
                self.panes.close(&thread_tab(&chat), false, None);
                self.change("kode:deleteChat", vec![("chatId", text(&chat))]);
                self.threads.remove(&chat);
                self.shelf.forget(&chat);
                self.look();
            }
            Do::Place { chat, folder } => self.shelf.put_in(&chat, folder.as_deref()),
            Do::PickModel { pane, model } => self.shelf.set_prefs(&self.key(&pane), |prefs| prefs.model_id = Some(model)),
            Do::PickMode { pane, mode } => {
                let key = self.key(&pane);
                if let Some(running) = self.threads.get(&key).and_then(|thread| thread.run.as_ref()?.running.as_ref()) {
                    running.set_mode(&mode);
                }
                self.shelf.set_prefs(&key, |prefs| prefs.mode = Some(mode));
            }
            Do::PickEffort { pane, effort } => self.shelf.set_prefs(&self.key(&pane), |prefs| {
                prefs.reasoning = Some(effort);
                prefs.ultra = prefs.ultra.map(|_| false);
            }),
            Do::Ultra { pane, on } => self.shelf.set_prefs(&self.key(&pane), |prefs| prefs.ultra = Some(on)),
            Do::PickWindow { pane, size } => self.shelf.set_prefs(&self.key(&pane), |prefs| prefs.context_window = Some(size)),
            Do::Settings => self.settings(),
            Do::Set(key, value) => {
                settings::settings_update([(key, value)].into_iter().collect());
                self.settings();
            }
            Do::Star(model) => self.shelf.star(&model),
            Do::Base { root, branch } => drop(match branch {
                Some(branch) => self.bases.insert(root, branch),
                None => self.bases.remove(&root),
            }),
            Do::Worktree { root, branch } => {
                let Some(agents) = self.agents.clone() else { return };
                let (tell, base) = (self.tell.clone(), self.bases.get(&root).cloned());
                tokio::spawn(async move { drop(tell.send(Event::Worktree(agents.worktree(root, branch, base).await))) });
            }
            Do::Folder(path) => {
                let id = self.shelf.add_folder(&path);
                self.act(Do::Draft(id));
            }
            Do::Look(root) => self.ask_git(root),
            Do::OpenFile { root, path, keep, beside } => {
                if beside {
                    self.panes.show_beside(&panes::file_tab(&root, &path), Tab::File { root, path, kept: true });
                } else {
                    self.panes.show_file(&root, &path, keep);
                }
                self.look();
            }
            Do::OpenDiff(path) => {
                self.panes.show_diff(path);
                self.look();
            }
            Do::Terminal { pane, name, command, logo } => {
                if !pane.is_empty() { self.panes.focus(&pane); }
                let root = self.root(&self.key(&self.panes.focused));
                self.panes.show(&panes::new_id("terminal"), Tab::Terminal { root, name, command, logo }, None);
                self.look();
            }
            Do::NameTab { tab, name } => if let Some(Tab::Terminal { name: now, .. }) = self.panes.tabs.get_mut(&tab) { *now = name },
            Do::Note(note) => {
                let key = self.key(&self.panes.focused);
                self.thread(&key).notes.push(note);
            }
            Do::DropNote(id) => self.threads.values_mut().for_each(|thread| thread.notes.retain(|note| note.id != id)),
            Do::Editing(editing) => self.editing = editing,
            Do::FileMoved { root, from, to } => self.panes.rename_files(&root, &from, &to),
            Do::StartNow { text, files, model, mode } => {
                self.act(Do::Draft(String::new()));
                self.shelf.set_prefs(DRAFT, |prefs| {
                    prefs.model_id = model.or(prefs.model_id.take());
                    prefs.mode = Some(mode).filter(|mode| !mode.is_empty()).or(prefs.mode.take());
                });
                self.submit(DRAFT, Prompt { text, files, ..Prompt::default() });
            }
            Do::Told { call, answer } => if let Some(agents) = &self.agents { agents.answer(call, answer) },
            Do::Build { root, text, files } => {
                let id = self.shelf.add_folder(&root);
                self.act(Do::Draft(id));
                self.submit(DRAFT, Prompt { text, files, ..Prompt::default() });
            }
            Do::Tell { chat, text } => self.submit(&chat, Prompt { text, ..Prompt::default() }),
            Do::Compose { chat, root, text, send } => {
                let front = self.key(&self.panes.focused);
                match chat {
                    Some(chat) => self.act(Do::Open(chat)),
                    None if front != DRAFT && self.root(&front).as_deref() == Some(&root) => {}
                    None => {
                        let project = self.shelf.folders.iter().find(|folder| folder.path == root).map_or("-".to_string(), |folder| folder.id.clone());
                        self.act(Do::Draft(project));
                    }
                }
                let key = self.key(&self.panes.focused);
                if send {
                    self.submit(&key, Prompt { text, ..Prompt::default() });
                } else {
                    self.thread(&key).put_draft(text);
                }
            }
        }
    }

    fn change(&self, mutation: &'static str, fields: Vec<(&'static str, convex::Value)>) {
        let Some(data) = self.data.clone() else { return self.notice("You're offline. Try again when you're connected.") };
        let tell = self.tell.clone();
        let fields = fields.into_iter().map(|(key, value)| (key.to_string(), value)).collect();
        tokio::spawn(async move {
            if let Err(error) = data.change(mutation, fields).await {
                let _ = tell.send(Event::Notice(error.to_string()));
            }
        });
    }

    fn attached(&mut self, key: &str, read: Vec<Result<Attachment>>) {
        for file in read {
            let files = &mut self.thread(key).files;
            match file {
                Ok(file) => {
                    files.push(file);
                    if !attachments::fit(files) {
                        files.pop();
                        self.notice("These files are too large to send together.");
                    }
                }
                Err(error) => self.notice(error),
            }
        }
    }

    fn reply(&mut self, key: &str, id: &str, answer: impl FnOnce(Asked) -> Option<Asked>) {
        let asked = &mut self.thread(key).asked;
        let Some(at) = asked.iter().position(|one| one.card.id == id) else { return };
        if let Some(rest) = answer(asked.remove(at)) {
            asked.insert(at, rest);
        }
    }

    fn always_allow(&self, key: &str, id: &str) {
        let pattern = self.threads.get(key).and_then(|thread| thread.asked.iter().find(|one| one.card.id == id)).map(|one| one.card.always.clone());
        let (Some(pattern), Some(root)) = (pattern.filter(|pattern| !pattern.is_empty()), self.root(key)) else { return };
        let mut rules: Vec<Value> = settings::read().list("kodeAllowRules");
        if !rules.iter().any(|rule| rule["root"] == root.as_str() && rule["pattern"] == pattern.as_str()) {
            rules.push(json!({ "root": root, "tool": "run_command", "pattern": pattern, "createdAt": when::now() }));
            settings::settings_update([("kodeAllowRules".to_string(), json!(rules))].into_iter().collect());
        }
    }

    // ── What it looks like ──────────────────────────────────────────────────

    fn draw(&mut self) {
        self.dirty = false;
        self.mirror();
        for thread in self.threads.values_mut() {
            thread.asked.retain(Asked::open);
        }
        self.children_stand();
        let front = self.key(&self.panes.focused);
        let logos: HashMap<&str, &str> = self.choices.iter().map(|choice| (choice.id.as_str(), choice.logo.as_str())).collect();
        let now = when::now();
        let about = |chat: &str| {
            let run = self.threads.get(chat).and_then(|thread| thread.run.as_ref());
            let model = self.shelf.prefs(chat).model_id.unwrap_or_default();
            let mut agents = self.helpers.of(chat, now);
            agents.retain(|one| matches!(one.status, helpers::Status::Working | helpers::Status::Waiting));
            rows::Now {
                doing: run.map(Run::doing).unwrap_or_default(),
                time: run.map(Run::time).unwrap_or_default(),
                logo: logos.get(model.as_str()).map(|logo| logo.to_string()).unwrap_or_else(|| guess_logo(&model)),
                agents,
                pr: self.prs.get(chat).copied().unwrap_or_default(),
                ended: self.threads.get(chat).map(|thread| thread.ended).unwrap_or_default(),
            }
        };
        let open = if front == DRAFT { "" } else { &front };
        self.screen.show(Show::Sidebar(rows::sidebar(&self.chats, &self.shelf, open, rows::Live { mood: &|chat| self.mood(chat), about: &about }, &self.arranged)));

        let settings = settings::read();
        let lists = Lists {
            loaded: self.chats_loaded,
            agents: self.providers.clone(),
            models: self.choices.clone(),
            starred: self.shelf.starred(),
            troubles: models::troubles(&settings, &self.providers, &self.choices),
            projects: self.shelf.projects().into_iter().cloned().collect(),
            chats: self.chats.iter().map(|chat| (chat.id.clone(), chat.title.clone(), self.shelf.place(&chat.id).map(|folder| self.shelf.home_of(folder).id.clone()).unwrap_or_default(), chat.pinned(), chat.archived)).collect(),
            bases: self.bases.clone(),
            bots: self.shelf.bots.clone(),
            automations: self.shelf.automations.clone(),
            hooks: self.hook_list.clone(),
            queue: self.scheduled.clone(),
            needs: self.chats.iter().filter_map(|chat| Some(self.threads.get(&chat.id)?.asked.iter().find(|one| one.open())?.outside(&chat.id))).map(|one| Needs { logo: self.logo_of(&one.chat), ..one }).collect(),
            idle: self.shelf.bots.iter().filter(|bot| bot.chat_id.as_deref().is_some_and(|chat| self.unused(chat))).map(|bot| bot.id.clone()).collect(),
            busy: self.threads.keys().filter(|chat| *chat != DRAFT && matches!(self.mood(chat), Mood::Working | Mood::Needs)).map(|chat| { (chat.clone(), self.mood(chat), about(chat).doing) }).collect(),
            fast: settings.flag("kodeFastMode"),
            apart: settings.text("newThreadWorkspace") == "worktree",
            shells: models::terminals(&settings, &self.providers),
            recent: {
                let mut recent: Vec<(String, f64)> = self.chats.iter().map(|chat| (chat.id.clone(), chat.updated_at)).collect();
                recent.sort_by(|a, b| b.1.total_cmp(&a.1));
                recent
            },
        };
        if *self.lists != lists {
            self.lists = Arc::new(lists);
            self.screen.show(Show::Lists(self.lists.clone()));
        }

        let least = (LEAST.0 / self.space.0, LEAST.1 / self.space.1);
        let placed = self.panes.placed(least);
        let top_right = placed.iter().filter(|(_, at)| at.y < 1e-6).max_by(|a, b| a.1.x.total_cmp(&b.1.x)).map(|(id, _)| id.clone());
        let mut seen = BTreeSet::new();
        let panes = placed.into_iter().map(|(id, at)| {
            let key = self.key(&id);
            seen.insert(key.clone());
            let corner = top_right.as_deref() == Some(&id);
            PaneView { at, corner, ..self.pane(&id, &key) }
        });
        self.screen.show(Show::Panes(panes.collect()));

        let root = self.root(&front).unwrap_or_default();
        let (used, window) = self.context(&front).unwrap_or_default();
        let share = if window > 0.0 { (used / window).min(1.0) } else { 0.0 };
        let file = if let Some(Tab::File { path, .. }) = self.panes.active(&self.panes.focused) { path.clone() } else { String::new() };
        self.screen.show(Show::Front(Front {
            file,
            pane: self.panes.focused.clone(),
            chat: open.into(),
            git: self.git.get(&root).cloned().unwrap_or_default(),
            root,
            agents: self.helpers.of(open, when::now()),
            about: if window == 0.0 { String::new() } else { filled(used, window) },
            share,
        }));
    }

    fn tab(&self, id: &str, active: bool) -> TabView {
        let plain = |kind, title: &str| TabView { id: id.into(), kind, title: title.into(), closable: true, active, ..TabView::default() };
        let name = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
        match self.panes.tabs.get(id) {
            Some(Tab::Thread { chat_id, kept }) => {
                let model = self.model_id(chat_id);
                let logo = self.choices.iter().find(|choice| choice.id == model).map_or_else(|| guess_logo(&model), |choice| choice.logo.clone());
                let mood = if active { Mood::None } else { self.mood(chat_id) };
                TabView { logo, preview: !kept, mood, ..plain(TabKind::Thread, &self.title(chat_id)) }
            }
            Some(Tab::File { path, kept, root }) => TabView { preview: !kept, file: Some((root.clone(), path.clone())), ..plain(TabKind::File, &name(path)) },
            Some(Tab::Diff { path }) => plain(TabKind::Diff, &path.as_deref().map_or("Changes".into(), name)),
            Some(Tab::Terminal { name, logo, root, command }) => TabView { shell: Some(view::Shell { root: root.clone(), command: command.clone() }), logo: logo.clone().unwrap_or_default(), ..plain(TabKind::Terminal, name) },
            Some(Tab::Design {}) => plain(TabKind::Design, "Design"),
            Some(Tab::Phone { device }) => TabView { page: device.clone().unwrap_or_default(), ..plain(TabKind::Phone, "Phone") },
            Some(Tab::Browser { url, .. }) => TabView { page: url.clone().unwrap_or_default(), ..plain(TabKind::Browser, "New page") },
            // The only tab there is stays.
            _ => TabView { closable: self.panes.tabs.len() > 1, ..plain(TabKind::Draft, "New thread") },
        }
    }

    fn pane(&self, id: &str, key: &str) -> PaneView {
        let empty = Thread::default();
        let thread = self.threads.get(key).unwrap_or(&empty);
        let pane = &self.panes.panes[id];
        let tabs: Vec<TabView> = pane.tabs.iter().map(|tab| self.tab(tab, pane.active.as_deref() == Some(tab))).collect();
        let kind = tabs.iter().find(|tab| tab.active).map(|tab| tab.kind).unwrap_or_default();
        let open = match pane.active.as_ref().and_then(|tab| self.panes.tabs.get(tab)) {
            Some(Tab::File { root, path, .. }) => view::Open::File { root: root.clone(), path: path.clone() },
            Some(Tab::Diff { path }) => view::Open::Diff { root: self.root(key).unwrap_or_default(), path: path.clone() },
            _ => view::Open::None,
        };
        let folder = self.folder(key);
        let home = folder.map(|folder| self.shelf.home_of(folder));
        let path = folder.map(|folder| folder.path.clone()).unwrap_or_default();
        let run = thread.run.as_ref();
        let plan = run.filter(|run| !run.todos.is_empty()).map(|run| run.todos.clone()).or_else(|| {
            let last = thread.messages.iter().rfind(|message| !message.todos().is_empty())?;
            // A finished plan leaves once you go on.
            let open = last.todos().iter().any(|todo| todo.state() < 2);
            (open || thread.messages.last().is_some_and(|message| message.id == last.id)).then(|| last.todos().to_vec())
        });
        let prefs = self.shelf.prefs(key);
        let model = self.model_id(key);
        let choice = self.choices.iter().find(|choice| choice.id == model);
        let effort = match choice {
            _ if prefs.ultra == Some(true) => "Ultra",
            Some(choice) if choice.efforts.is_empty() && !choice.guess_effort => "",
            Some(_) if self.asked_effort(key) == "off" => "No thinking",
            Some(choice) => choice.effort(&self.asked_effort(key)).map_or("", |level| models::effort_name(&level)),
            None => "",
        };
        let mode = self.mode(key);
        let full = self.context(key);
        let context = full.map(|(used, window)| (used / window).min(1.0));
        PaneView {
            root: self.root(key).unwrap_or_default(),
            id: id.into(),
            at: panes::Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
            focused: self.panes.focused == id,
            corner: false,
            wide: self.panes.is_wide(id),
            tabs,
            kind,
            open,
            chat: if key == DRAFT { String::new() } else { key.into() },
            turns: thread.turns.clone(),
            live: run.map(|run| run.view(&thread.messages, &self.helpers)).unwrap_or_default(),
            loading: key != DRAFT && !thread.loaded,
            earlier: thread.earlier,
            busy: thread.busy(),
            plan: plan.unwrap_or_default(),
            asked: thread.asked.iter().map(|one| one.card.clone()).collect(),
            queued: thread.queued.iter().map(|prompt| if prompt.text.is_empty() { "(attachments)".into() } else { prompt.text.replace('\n', " ") }).collect(),
            joining: run.map(|run| run.joining.iter().map(|(_, prompt)| prompt.text.replace('\n', " ")).collect()).unwrap_or_default(),
            problem: thread.problem.clone(),
            bot: (thread.loaded && thread.messages.is_empty() && run.is_none()).then(|| self.shelf.bots.iter().find(|bot| bot.chat_id.as_deref() == Some(key))).flatten().map(|bot| view::BotView {
                id: bot.id.clone(), name: bot.name.clone(), job: bot.job.clone(), face: bot.face,
                work: self.shelf.work_of(&bot.id).iter().map(|one| (one.id.clone(), format!("{}, {}", one.name, one.when()))).chain(watch::said(&bot.watches).map(|said| (String::new(), said))).collect(),
            }),
            limit: thread.limit.clone(),
            pulls: self.pulls_of(key, self.git.get(&path).and_then(|status| status["branch"].as_str()).unwrap_or_default()),
            scheduled: self.scheduled.iter().filter(|one| one.chat_id == key).map(|one| Waiting { id: one.id.clone(), at: one.fire_at, said: format!("with {}: {}", self.model_name(&one.model_id), one.text) }).collect(),
            project: home.map(|home| home.name.clone()).unwrap_or_default(),
            project_id: home.map(|home| home.id.clone()).unwrap_or_default(),
            worktree: Shelf::is_worktree(&path),
            branch: self.git.get(&path).and_then(|status| status["branch"].as_str()).unwrap_or_default().into(),
            folder: path,
            composer: Composer {
                model: if model.is_empty() { String::new() } else { self.model_name(&model).trim_start_matches("Claude ").into() },
                model_id: model.clone(),
                asked: self.asked_effort(key),
                ultra: prefs.ultra == Some(true),
                window: self.wanted_window(key),
                enter_sends: environment::settings(self.root(key).as_deref()).flag("sendOnEnter"),
                logo: choice.map_or_else(|| guess_logo(&model), |choice| choice.logo.clone()),
                effort: effort.into(),
                mode_name: models::mode_name(&mode).into(),
                mode,
                context: context.map(percent).unwrap_or_default(),
                share: context.unwrap_or_default() as f32,
                filled: full.map(|(used, window)| filled(used, window)).unwrap_or_default(),
                files: thread.files.iter().map(|file| file.name.clone()).collect(),
                looks: thread.files.iter().map(|file| file.look.clone()).collect(),
                chips: thread.chips.clone(),
                slash: self.slash(key),
                notes: thread.notes.clone(),
                draft: thread.typed.clone(),
                draft_at: thread.draft_at,
            },
        }
    }
}

/// For a thread whose model isn't in the list (its agent is switched off).
impl Work {
    /// The logo of the agent a thread works with.
    fn logo_of(&self, chat: &str) -> String {
        let model = self.model_id(chat);
        self.choices.iter().find(|choice| choice.id == model).map_or_else(|| guess_logo(&model), |choice| choice.logo.clone())
    }
}

fn guess_logo(model: &str) -> String {
    match agent_model(model) {
        Some((agent, _)) if agent.starts_with("claude") => "claude",
        Some((agent, _)) if agent.starts_with("codex") => "openai",
        Some((agent, _)) if agent.starts_with("cursor") => "cursor",
        Some((agent, _)) => agent,
        None => model.split_once('/').map_or("kontinue", |(maker, _)| maker),
    }
    .to_string()
}

/// One answer to a query, for work that doesn't stay to listen.
pub fn once(data: &Arc<dyn Data>, query: &'static str, fields: crate::backend::Args) -> BoxFuture<'static, Result<Value>> {
    let (answer, mut answers) = unbounded_channel();
    let follow = data.follow(query, fields, Box::new(move |heard| drop(answer.send(heard))));
    Box::pin(async move {
        let first = tokio::time::timeout(Duration::from_secs(30), answers.recv()).await;
        follow.abort();
        first.ok().flatten().unwrap_or_else(|| Err(anyhow::anyhow!("Kontinue didn't answer. Check your connection and try again.")))
    })
}
