// The app without its window. One task owns everything it knows; the window
// sends it commands and is told what to show.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::api::{Api, Source};
use crate::attachments::{self, Attachment};
use crate::personal::{self, Memory, Personal};
use crate::auth::{BrowserSignIn, Clerk, Profile, SignedOut};
use crate::backend::{Args, Chat, Data, Message, Project, Research, Usage, args};
use crate::models::{Catalogue, Model};
use crate::reply::{Reply, title};
use crate::shared_link;
use crate::storage::Store;
use crate::tasks::Task;

/// Messages shown when a chat opens; "Show earlier" adds as many again.
const PAGE: usize = 40;
/// A reply is redrawn this often at most, not once per word.
const REDRAW: Duration = Duration::from_millis(40);

const PROFILE: &str = "profile";
const MODEL: &str = "model";
const REASONING: &str = "reasoning";
const STARRED: &str = "starred-models";
const USE_MEMORY: &str = "use-memory";

#[derive(Debug, Clone)]
pub enum Command {
    SignIn { new_account: bool },
    CancelSignIn,
    SignOut,
    /// In a project, or in none.
    NewChat(Option<String>),
    Open(String),
    /// Bring in a chat from the link someone shared.
    Import(String),
    /// Carry on from this message in a new chat.
    Fork(String),
    /// Take the chat back to before this message and edit it again.
    Rewind(String),
    Send { text: String, web: bool },
    /// Ask for a deep research report instead of a reply.
    Research(String),
    Attach(Vec<PathBuf>),
    /// A copied picture: how wide, how high, and its pixels.
    Paste(usize, usize, Vec<u8>),
    SavePersonal(Personal),
    /// Send what is remembered with each message, or don't.
    UseMemory(bool),
    AddMemory(String),
    ChangeMemory { id: String, content: String },
    ForgetMemories,
    /// Only what was learnt about one project.
    ForgetMemoriesOf(String),
    /// A new, empty chat with this title.
    StartChat(String),
    Detach(usize),
    Stop,
    Regenerate,
    /// Change a message of yours and ask again from there.
    Edit { message: String, text: String },
    Earlier,
    Rename { chat: String, title: String },
    Pin { chat: String, pinned: bool },
    Archive { chat: String, archived: bool },
    Delete(String),
    /// Makes one when the id is empty.
    SaveProject { id: String, name: String, description: String },
    DeleteProject(String),
    MoveChat { chat: String, project: Option<String> },
    Star(String),
    /// `again` brings back one that was deleted.
    AddTask { task: Box<Task>, again: bool },
    ToggleTask(String),
    /// The fields to change; null empties one.
    ChangeTask { id: String, changes: serde_json::Value },
    DeleteTask(String),
    PickModel(String),
    Reasoning(bool),
    RetryModels,
}

pub enum Event {
    TaskDone(TaskWork, Option<String>),
    Do(Command),
    Loaded(Result<bool>),
    SignInUrl(String),
    /// Signed in, or not; `true` when you asked for it just now.
    Session(bool, Result<Profile>),
    Connected(Result<Arc<dyn Data>>),
    Known(bool),
    Chats(Result<Vec<Chat>>),
    Projects(Result<Vec<Project>>),
    Tasks(Result<Vec<Task>>),
    Personal(Result<Option<Personal>>),
    Memories(Result<Option<Vec<Memory>>>),
    /// The new chat an import or a fork made.
    Made(Result<String>),
    Messages(String, Result<Vec<Message>>),
    Models(Result<Catalogue>),
    Research(String, Result<Option<Research>>),
    /// The question, the chat, whether that chat was made for it, and what happened.
    Asked(String, Option<String>, Result<()>),
    Usage(Option<Usage>),
    Attached(Vec<Result<Attachment>>),
    Notice(String),
    Began(u64, String),
    Status(u64, &'static str),
    Written(u64, String),
    Thought(u64, String),
    /// Your message didn't arrive.
    Unsent(u64, anyhow::Error),
    /// The reply was written but not saved.
    Unsaved(u64, anyhow::Error),
    Ended(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Gate {
    /// Looking for a saved sign-in.
    Checking,
    Out { error: String },
    /// The browser is open.
    Waiting { url: String },
    In(Profile),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Turn {
    pub id: String,
    pub yours: bool,
    pub text: String,
    pub at: f64,
    pub model: String,
    pub sources: Vec<Source>,
    pub thinking: String,
    pub status: String,
    /// Not in the database yet, so it can't be changed.
    pub live: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thread {
    pub chat: String,
    pub title: String,
    pub turns: Vec<Turn>,
    pub earlier: bool,
    pub loading: bool,
    /// A reply is being written here.
    pub busy: bool,
    /// How far an import is, in percent, and what it is doing.
    pub importing: Option<(i32, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Models {
    pub list: Catalogue,
    /// None until there is one to use.
    pub chosen: Option<Model>,
    pub reasoning: bool,
    pub problem: String,
    pub starred: Vec<String>,
}

/// What you asked for on the Tasks screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskWork { Add, Restore, Change, Toggle, Delete }

#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Gate(Gate),
    Chats { list: Vec<Chat>, projects: Vec<Project>, loading: bool },
    /// None until they are known.
    Tasks(Option<Vec<Task>>),
    /// A change to them is saved, or why it isn't.
    TaskDone(TaskWork, Option<String>),
    Personal(Personal),
    /// What is remembered, and whether it is used.
    Memories(Vec<Memory>, bool),
    /// The link is being read into a chat (empty), or why it couldn't be.
    Import(String),
    Thread(Thread),
    /// The reply being written, more often than the rest.
    Live(Option<Turn>),
    Models(Models),
    /// Names of the files waiting to be sent, and whether each is a picture.
    /// Name, whether it is a picture, and what its small copy is known by.
    Attachments(Vec<(String, bool, String)>),
    Usage(Usage),
    Notice(String),
    /// Put a message that wasn't sent back in the composer.
    Restore(String),
}

pub trait View: Send + Sync {
    fn show(&self, update: Update);
}

pub type Connect = Arc<dyn Fn() -> BoxFuture<'static, Result<Arc<dyn Data>>> + Send + Sync>;

struct Run {
    chat: Option<String>,
    /// Your message until the database has it, and how many it had before.
    asked: Option<String>,
    attached: Vec<Attachment>,
    before: usize,
    model: String,
    written: String,
    thought: String,
    status: &'static str,
    stop: watch::Sender<bool>,
}

pub struct Core {
    view: Arc<dyn View>,
    store: Store,
    clerk: Arc<Clerk>,
    api: Api,
    web_url: String,
    connect: Connect,
    tell: UnboundedSender<Event>,

    user: Option<Profile>,
    data: Option<Arc<dyn Data>>,
    /// Everything started for this account; stopped when it signs out.
    tasks: Vec<JoinHandle<()>>,
    sign_in: Option<JoinHandle<()>>,

    /// The database has recognised the account, so an empty answer is true.
    known: bool,
    heard_chats: Option<Vec<Chat>>,
    chats: Vec<Chat>,
    projects: Vec<Project>,
    tasks_list: Option<Vec<Task>>,
    attached: Vec<Attachment>,
    personal: Personal,
    memories: Vec<Memory>,
    use_memory: bool,

    open: Option<String>,
    /// Where a new chat on screen will be filed.
    project: Option<String>,
    following: Vec<JoinHandle<()>>,
    research: Option<Research>,
    /// Asked for, but not in the database yet.
    asking_research: bool,
    messages: Vec<Message>,
    loading: bool,
    shown: usize,

    models: Models,

    runs: HashMap<u64, Run>,
    last_run: u64,
    /// The new chat on screen has no id until its first message arrives.
    draft: Option<u64>,
    redraw: bool,
}

impl Core {
    pub fn new(view: Arc<dyn View>, store: Store, clerk: Arc<Clerk>, api: Api, web_url: &str, connect: Connect) -> (Self, UnboundedSender<Event>, UnboundedReceiver<Event>) {
        let (tell, events) = unbounded_channel();
        let reasoning = store.preference(REASONING).as_deref() != Some("off");
        let use_memory = store.preference(USE_MEMORY).as_deref() != Some("off");
        let starred = store.preference(STARRED).and_then(|saved| serde_json::from_str(&saved).ok()).unwrap_or_default();
        let core = Self {
            view,
            store,
            clerk,
            api,
            web_url: web_url.to_string(),
            connect,
            tell: tell.clone(),
            user: None,
            data: None,
            tasks: Vec::new(),
            sign_in: None,
            known: false,
            heard_chats: None,
            chats: Vec::new(),
            projects: Vec::new(),
            tasks_list: None,
            attached: Vec::new(),
            personal: Personal::default(),
            memories: Vec::new(),
            use_memory,
            open: None,
            project: None,
            following: Vec::new(),
            research: None,
            asking_research: false,
            messages: Vec::new(),
            loading: false,
            shown: PAGE,
            models: Models { reasoning, starred, ..Models::default() },
            runs: HashMap::new(),
            last_run: 0,
            draft: None,
            redraw: false,
        };
        (core, tell, events)
    }

    pub async fn run(mut self, mut events: UnboundedReceiver<Event>) {
        self.view.show(Update::Gate(Gate::Checking));
        let (clerk, tell) = (self.clerk.clone(), self.tell.clone());
        tokio::spawn(async move { tell.send(Event::Loaded(clerk.load().await)) });
        let mut tick = tokio::time::interval(REDRAW);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => self.handle(event),
                    None => return,
                },
                _ = tick.tick(), if self.redraw => {
                    self.redraw = false;
                    self.show_live();
                }
            }
        }
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Do(command) => self.command(command),
            Event::Loaded(Ok(true)) => {
                // Show your chats at once; the session is checked meanwhile.
                if let Some(profile) = self.store.preference(PROFILE).and_then(|saved| serde_json::from_str(&saved).ok()) {
                    self.enter(profile);
                }
                self.check_session();
            }
            Event::Loaded(Ok(false)) => self.leave(""),
            Event::Loaded(Err(error)) => self.leave(&error.to_string()),
            Event::SignInUrl(url) if self.sign_in.is_some() => self.view.show(Update::Gate(Gate::Waiting { url })),
            Event::SignInUrl(_) => {}
            Event::Session(asked, Ok(profile)) => {
                if asked && self.sign_in.take().is_none() {
                    return;
                }
                self.enter(profile);
            }
            Event::Session(true, Err(error)) => {
                if self.sign_in.take().is_some() {
                    self.view.show(Update::Gate(Gate::Out { error: error.to_string() }));
                }
            }
            Event::Session(false, Err(error)) if error.is::<SignedOut>() => self.sign_out(&error.to_string()),
            Event::Session(false, Err(error)) => {
                // Offline: carry on with the saved copy and try again.
                if self.user.is_none() {
                    self.view.show(Update::Gate(Gate::Out { error: error.to_string() }));
                } else {
                    let (clerk, tell) = (self.clerk.clone(), self.tell.clone());
                    self.tasks.push(tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(15)).await;
                        let _ = tell.send(Event::Session(false, clerk.session().await));
                    }));
                }
            }
            // Heard just after signing out.
            Event::Known(_) | Event::Chats(_) | Event::Models(_) | Event::Connected(_) | Event::Usage(_) | Event::Asked(..) | Event::Projects(_) | Event::Tasks(_) | Event::Personal(_) | Event::Memories(_) | Event::Made(_) if self.user.is_none() => {}
            Event::Connected(Ok(data)) => self.connected(data),
            Event::Connected(Err(error)) => {
                tracing::warn!(%error, "could not connect");
                self.connect_after(Duration::from_secs(5));
            }
            Event::Known(known) => {
                self.known = known;
                self.take_chats();
            }
            Event::Chats(Ok(chats)) => {
                self.heard_chats = Some(chats);
                self.take_chats();
            }
            Event::Chats(Err(error)) => self.notice(format!("Your chats couldn't be loaded. {error}")),
            Event::Projects(Ok(projects)) => {
                if self.known {
                    self.keep("projects", &projects);
                    self.projects = projects;
                    self.show_chats();
                }
            }
            Event::Projects(Err(error)) => tracing::warn!(%error, "could not load the projects"),
            Event::Tasks(Ok(tasks)) => {
                if self.known {
                    self.keep("tasks", &tasks);
                    self.tasks_list = Some(tasks);
                    self.view.show(Update::Tasks(self.tasks_list.clone()));
                }
            }
            Event::Tasks(Err(error)) => tracing::warn!(%error, "could not load the tasks"),
            Event::TaskDone(work, problem) => {
                // The screen showed the change at once: put back what is true.
                if problem.is_some() { self.view.show(Update::Tasks(self.tasks_list.clone())); }
                self.view.show(Update::TaskDone(work, problem));
            }
            Event::Personal(Ok(personal)) => {
                if self.known {
                    self.personal = personal.unwrap_or_default();
                    self.keep("personal", &self.personal);
                    self.view.show(Update::Personal(self.personal.clone()));
                }
            }
            Event::Personal(Err(error)) => tracing::warn!(%error, "could not load the personalization"),
            Event::Memories(Ok(memories)) => {
                if self.known {
                    self.memories = memories.unwrap_or_default();
                    self.keep("memories", &self.memories);
                    self.show_memories();
                }
            }
            Event::Memories(Err(error)) => tracing::warn!(%error, "could not load what is remembered"),
            Event::Made(Ok(chat)) => {
                self.view.show(Update::Import(String::new()));
                self.open_chat(chat);
            }
            Event::Made(Err(error)) => {
                self.view.show(Update::Import(error.to_string()));
                self.notice(error.to_string());
            }
            Event::Messages(chat, heard) => self.take_messages(chat, heard),
            Event::Models(heard) => self.take_models(heard),
            Event::Research(chat, Ok(research)) => {
                if self.open.as_deref() == Some(&chat) {
                    self.asking_research &= research.is_none();
                    self.research = research;
                    self.show_thread();
                }
            }
            Event::Research(_, Err(error)) => tracing::warn!(%error, "could not follow the research"),
            Event::Asked(question, chat, result) => self.research_asked(question, chat, result),
            Event::Usage(usage) => {
                if let Some(usage) = usage {
                    self.view.show(Update::Usage(usage));
                }
            }
            Event::Attached(files) => self.take_attachments(files),
            Event::Notice(text) => self.notice(text),
            Event::Began(id, chat) => self.began(id, chat),
            Event::Status(id, status) => {
                if let Some(run) = self.runs.get_mut(&id) {
                    run.status = status;
                    self.redraw = true;
                }
            }
            Event::Written(id, more) => {
                if let Some(run) = self.runs.get_mut(&id) {
                    run.written.push_str(&more);
                    self.redraw = true;
                }
            }
            Event::Thought(id, more) => {
                if let Some(run) = self.runs.get_mut(&id) {
                    run.thought.push_str(&more);
                    self.redraw = true;
                }
            }
            Event::Unsent(id, error) => {
                let Some(run) = self.runs.remove(&id) else { return };
                if self.draft == Some(id) || run.chat.is_some() && run.chat == self.open {
                    self.view.show(Update::Restore(run.asked.unwrap_or_default()));
                    self.attached = run.attached;
                    self.show_attachments();
                }
                self.draft = self.draft.filter(|draft| *draft != id);
                self.notice(format!("Your message wasn't sent. {error}"));
                // Bring back what an edit had already taken off the screen.
                self.follow_messages();
                self.show_thread();
            }
            Event::Unsaved(id, error) if self.runs.contains_key(&id) => self.notice(format!("The reply couldn't be saved. {error}")),
            Event::Unsaved(..) => {}
            Event::Ended(id) => {
                self.runs.remove(&id);
                self.show_thread();
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::SignIn { new_account } => self.start_sign_in(new_account),
            Command::CancelSignIn => {
                if let Some(task) = self.sign_in.take() {
                    task.abort();
                    self.view.show(Update::Gate(Gate::Out { error: String::new() }));
                }
            }
            Command::SignOut => self.sign_out(""),
            Command::NewChat(project) => {
                self.close_chat();
                self.project = project;
                self.show_thread();
            }
            Command::Open(chat) => self.open_chat(chat),
            Command::Import(link) => self.import(&link),
            Command::Fork(message) => self.fork(&message),
            Command::Rewind(message) => {
                // From a reply, it goes back to what you asked.
                let known = self.messages.iter().position(|known| known.id == message);
                let Some(at) = known.and_then(|at| self.messages[..=at].iter().rposition(|one| one.role == "user").or(Some(at))) else { return };
                if self.current_run().is_some() {
                    return;
                }
                let message = self.messages[at].id.clone();
                self.view.show(Update::Restore(self.messages[at].content.clone()));
                self.change(move |data| async move { data.rewind(&message, true).await });
            }
            Command::SaveProject { id, name, description } => {
                if !name.trim().is_empty() {
                    self.change(move |data| async move { data.save_project(&id, name.trim(), description.trim()).await });
                }
            }
            Command::DeleteProject(id) => self.change(move |data| async move { data.delete_project(&id).await }),
            Command::MoveChat { chat, project } => self.change(move |data| async move { data.file_chat(&chat, project.as_deref()).await }),
            Command::Star(model) => {
                let starred = &mut self.models.starred;
                match starred.iter().position(|known| *known == model) {
                    Some(at) => drop(starred.remove(at)),
                    None => starred.push(model),
                }
                if let Ok(saved) = serde_json::to_string(&self.models.starred) {
                    self.store.set_preference(STARRED, &saved);
                }
                self.show_models();
            }
            Command::AddTask { task, again } => self.change_tasks(if again { TaskWork::Restore } else { TaskWork::Add }, move |data| async move { data.add_task(&task).await }),
            Command::ToggleTask(id) => self.change_tasks(TaskWork::Toggle, move |data| async move { data.toggle_task(&id).await }),
            Command::ChangeTask { id, changes } => self.change_tasks(TaskWork::Change, move |data| async move { data.change_task(&id, changes).await }),
            Command::DeleteTask(id) => self.change_tasks(TaskWork::Delete, move |data| async move { data.delete_task(&id).await }),
            Command::Send { text, web } => self.send(text, web, None, self.messages.len()),
            Command::Research(question) => self.ask_research(question),
            Command::Paste(width, height, pixels) => {
                let tell = self.tell.clone();
                tokio::task::spawn_blocking(move || tell.send(Event::Attached(vec![attachments::pasted(width, height, pixels)])));
            }
            Command::SavePersonal(personal) => {
                if personal != self.personal {
                    self.personal = personal.clone();
                    self.change(move |data| async move { data.save_personal(&personal).await });
                }
            }
            Command::UseMemory(on) => {
                self.use_memory = on;
                self.store.set_preference(USE_MEMORY, if on { "on" } else { "off" });
                self.show_memories();
            }
            Command::AddMemory(content) => {
                let content = personal::tidy(&content);
                let known = self.memories.iter().any(|memory| memory.scope.is_none() && memory.content.to_lowercase() == content.to_lowercase());
                if !content.is_empty() && !known {
                    self.change(move |data| async move { data.add_memory(&content).await });
                }
            }
            Command::ChangeMemory { id, content } => {
                let content = personal::tidy(&content);
                self.change(move |data| async move { data.change_memory(&id, &content).await });
            }
            Command::ForgetMemories => self.change(move |data| async move { data.forget_memories(None).await }),
            Command::ForgetMemoriesOf(project) => self.change(move |data| async move { data.forget_memories(Some(&project)).await }),
            Command::StartChat(title) => self.start_chat(title),
            Command::Attach(files) => {
                let tell = self.tell.clone();
                tokio::task::spawn_blocking(move || tell.send(Event::Attached(files.iter().map(|file| attachments::read(file)).collect())));
            }
            Command::Detach(at) => {
                if at < self.attached.len() {
                    self.attached.remove(at);
                    self.show_attachments();
                }
            }
            Command::Stop => {
                if let Some(id) = self.research.as_ref().filter(|research| research.running()).map(|research| research.id.clone()) {
                    self.change(move |data| async move { data.cancel_research(&id).await });
                }
                if let Some((_, run)) = self.current_run() {
                    let _ = run.stop.send(true);
                }
            }
            Command::Regenerate => self.regenerate(),
            Command::Edit { message, text } => {
                if let Some(at) = self.messages.iter().position(|known| known.id == message && known.role == "user") {
                    self.send(text, false, Some((message, true)), at);
                }
            }
            Command::Earlier => {
                self.shown += PAGE;
                self.show_thread();
            }
            Command::Rename { chat, title } => {
                let title = title.trim().to_string();
                if !title.is_empty() {
                    self.change(move |data| async move { data.rename(&chat, &title).await });
                }
            }
            Command::Pin { chat, pinned } => self.change(move |data| async move { data.pin(&chat, pinned).await }),
            Command::Archive { chat, archived } => self.change(move |data| async move { data.archive(&chat, archived).await }),
            Command::Delete(chat) => {
                self.runs.retain(|_, run| {
                    let here = run.chat.as_deref() == Some(&chat);
                    if here {
                        let _ = run.stop.send(true);
                    }
                    !here
                });
                if self.open.as_deref() == Some(&chat) {
                    self.close_chat();
                    self.show_thread();
                }
                self.change(move |data| async move { data.delete(&chat).await });
            }
            Command::PickModel(id) => {
                if self.models.list.get(&id).is_some_and(|model| model.included) {
                    self.store.set_preference(MODEL, &id);
                    self.choose_model();
                }
            }
            Command::Reasoning(on) => {
                self.models.reasoning = on;
                self.store.set_preference(REASONING, if on { "on" } else { "off" });
                self.show_models();
            }
            Command::RetryModels => self.load_models(),
        }
    }

    fn notice(&self, text: String) {
        self.view.show(Update::Notice(text));
    }

    fn change_tasks<F, W>(&self, what: TaskWork, work: F)
    where
        F: FnOnce(Arc<dyn Data>) -> W,
        W: Future<Output = Result<()>> + Send + 'static,
    {
        let tell = self.tell.clone();
        let Some(data) = self.data.clone() else {
            let _ = tell.send(Event::TaskDone(what, Some("You're offline. Try again in a moment.".into())));
            return;
        };
        let work = work(data);
        tokio::spawn(async move { let _ = tell.send(Event::TaskDone(what, work.await.err().map(|error| error.to_string()))); });
    }

    /// Runs a change to your account; the live queries show the result.
    fn change<F, W>(&self, work: F)
    where
        F: FnOnce(Arc<dyn Data>) -> W,
        W: Future<Output = Result<()>> + Send + 'static,
    {
        let Some(data) = self.data.clone() else { return self.notice("You're offline. Try again in a moment.".into()) };
        let (work, tell) = (work(data), self.tell.clone());
        tokio::spawn(async move {
            if let Err(error) = work.await {
                let _ = tell.send(Event::Notice(error.to_string()));
            }
        });
    }

    // Signing in and out

    fn check_session(&self) {
        let (clerk, tell) = (self.clerk.clone(), self.tell.clone());
        tokio::spawn(async move { tell.send(Event::Session(false, clerk.session().await)) });
    }

    fn start_sign_in(&mut self, new_account: bool) {
        if let Some(earlier) = self.sign_in.take() {
            earlier.abort();
        }
        let (clerk, tell, web_url) = (self.clerk.clone(), self.tell.clone(), self.web_url.clone());
        self.sign_in = Some(tokio::spawn(async move {
            let signed_in = async {
                let browser = BrowserSignIn::start(&web_url, new_account).await?;
                let _ = tell.send(Event::SignInUrl(browser.url.clone()));
                let ticket = browser.ticket().await?;
                clerk.use_ticket(&ticket).await
            };
            let result = signed_in.await;
            let _ = tell.send(Event::Session(true, result));
        }));
    }

    fn enter(&mut self, profile: Profile) {
        self.view.show(Update::Gate(Gate::In(profile.clone())));
        if let Ok(saved) = serde_json::to_string(&profile) {
            self.store.set_preference(PROFILE, &saved);
        }
        let same = self.user.as_ref().is_some_and(|user| user.id == profile.id);
        self.user = Some(profile);
        if same {
            // Checked again after starting from the saved copy.
            self.sync_user();
            return;
        }
        self.chats = self.copy("chats").unwrap_or_default();
        self.projects = self.copy("projects").unwrap_or_default();
        self.tasks_list = self.copy("tasks");
        self.view.show(Update::Tasks(self.tasks_list.clone()));
        self.personal = self.copy("personal").unwrap_or_default();
        self.memories = self.copy("memories").unwrap_or_default();
        self.view.show(Update::Personal(self.personal.clone()));
        self.show_memories();
        self.models.list = self.copy("models").unwrap_or_default();
        self.choose_model();
        self.show_chats();
        self.show_thread();
        self.connect_after(Duration::ZERO);
        self.load_models();
    }

    fn sign_out(&mut self, why: &str) {
        let clerk = self.clerk.clone();
        tokio::spawn(async move { clerk.sign_out().await });
        self.leave(why);
    }

    /// Back to the sign-in screen, with nothing of the account left behind.
    fn leave(&mut self, why: &str) {
        for run in self.runs.values() {
            let _ = run.stop.send(true);
        }
        self.runs.clear();
        for task in self.tasks.drain(..) {
            task.abort();
        }
        self.close_chat();
        self.projects.clear();
        self.tasks_list = None;
        self.view.show(Update::Tasks(None));
        self.personal = Personal::default();
        self.memories.clear();
        self.view.show(Update::Personal(Personal::default()));
        self.show_memories();
        self.attached.clear();
        self.show_attachments();
        if let Some(user) = self.user.take() {
            self.store.forget(&user.id);
        }
        self.store.set_preference(PROFILE, "");
        self.data = None;
        self.known = false;
        self.heard_chats = None;
        self.chats.clear();
        self.models = Models { reasoning: self.models.reasoning, starred: self.models.starred.clone(), ..Models::default() };
        self.view.show(Update::Gate(Gate::Out { error: why.to_string() }));
        self.show_chats();
        self.show_thread();
    }

    fn connect_after(&mut self, wait: Duration) {
        let (connect, tell) = (self.connect.clone(), self.tell.clone());
        self.tasks.push(tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = tell.send(Event::Connected(connect().await));
        }));
    }

    fn connected(&mut self, data: Arc<dyn Data>) {
        self.data = Some(data);
        let known = self.follow::<Option<serde_json::Value>>("users:getCurrentUser", args([]), |user| Event::Known(matches!(user, Ok(Some(_)))));
        let chats = self.follow("chats:getUserChats", args([]), Event::Chats);
        let projects = self.follow("projects:listProjects", args([]), Event::Projects);
        let tasks = self.follow("tasks:listTasks", args([]), Event::Tasks);
        let personal = self.follow("users:getPersonalization", args([]), Event::Personal);
        let memories = self.follow("memories:listKodeMemories", args([]), Event::Memories);
        self.tasks.extend(personal.into_iter().chain(memories));
        let usage = self.follow("webResearch:getUsage", args([]), |usage| Event::Usage(usage.ok().flatten()));
        self.tasks.extend(known.into_iter().chain(chats).chain(projects).chain(tasks).chain(usage));
        self.sync_user();
        if self.open.is_some() {
            self.follow_messages();
        }
    }

    fn sync_user(&mut self) {
        let (Some(data), Some(profile)) = (self.data.clone(), self.user.clone()) else { return };
        let api = self.api.clone();
        self.tasks.push(tokio::spawn(async move {
            match data.sync_user(&profile).await {
                Ok(()) => api.sync_billing().await,
                Err(error) => tracing::warn!(%error, "could not sync the account"),
            }
        }));
    }

    fn follow<T: DeserializeOwned>(&self, query: &'static str, args: Args, event: impl Fn(Result<T>) -> Event + Send + 'static) -> Option<JoinHandle<()>> {
        let tell = self.tell.clone();
        let heard = move |answer: Result<serde_json::Value>| {
            let _ = tell.send(event(answer.and_then(|value| Ok(serde_json::from_value(value)?))));
        };
        Some(self.data.as_ref()?.follow(query, args, Box::new(heard)))
    }

    fn copy<T: DeserializeOwned>(&self, kind: &str) -> Option<T> {
        self.store.copy(&self.user.as_ref()?.id, kind)
    }

    fn keep<T: serde::Serialize>(&self, kind: &str, value: &T) {
        if let Some(user) = &self.user {
            self.store.keep_copy(&user.id, kind, value);
        }
    }

    // Chats

    fn take_chats(&mut self) {
        if !self.known {
            return;
        }
        let Some(mut chats) = self.heard_chats.clone() else { return };
        chats.sort_by(|a, b| b.active_at().total_cmp(&a.active_at()));
        self.chats = chats;
        self.keep("chats", &self.chats);
        self.show_chats();
        // Deleted somewhere else.
        let gone = self.open.as_ref().is_some_and(|open| !self.chats.iter().any(|chat| chat.id == *open));
        if gone && self.current_run().is_none() && !self.loading {
            self.close_chat();
        }
        self.show_thread();
    }

    fn show_chats(&self) {
        let loading = self.user.is_some() && self.chats.is_empty() && (!self.known || self.heard_chats.is_none());
        self.view.show(Update::Chats { list: self.chats.clone(), projects: self.projects.clone(), loading });
    }

    fn import(&mut self, link: &str) {
        let checked = shared_link::check(link).and_then(|url| Ok((url, self.data.clone().ok_or_else(|| anyhow::anyhow!("You're offline. Try again in a moment."))?)));
        let (url, data) = match checked {
            Ok(both) => both,
            Err(error) => return self.view.show(Update::Import(error.to_string())),
        };
        let tell = self.tell.clone();
        // Not one of `tasks`: the server is told to finish even if you sign out.
        tokio::spawn(async move {
            let made = data.create_chat(shared_link::STARTING, Vec::new(), Some((shared_link::provider(&url), url.as_str()))).await;
            let chat = made.as_ref().ok().cloned();
            let _ = tell.send(Event::Made(made));
            if let Some(chat) = chat {
                data.import(&chat, url.as_str()).await;
            }
        });
    }

    fn start_chat(&self, title: String) {
        let Some(data) = self.data.clone() else { return self.notice("You're offline. Try again in a moment.".into()) };
        let tell = self.tell.clone();
        tokio::spawn(async move { tell.send(Event::Made(data.new_chat(&title).await)) });
    }

    fn fork(&mut self, message: &str) {
        let Some(at) = self.messages.iter().position(|known| known.id == message) else { return };
        let Some(data) = self.data.clone() else { return self.notice("You're offline. Try again in a moment.".into()) };
        let name = self.chats.iter().find(|chat| Some(&chat.id) == self.open.as_ref()).map_or("Chat", |chat| &chat.title);
        let (title, tell) = (format!("{name} fork"), self.tell.clone());
        let messages = self.messages[..=at].iter().map(|message| (message.role.clone(), message.content.clone())).collect();
        tokio::spawn(async move { tell.send(Event::Made(data.create_chat(&title, messages, None).await)) });
    }

    /// A new chat begun inside a project belongs to it.
    fn file_new_chat(&mut self, chat: &str) {
        if let Some(project) = self.project.take() {
            let chat = chat.to_string();
            self.change(move |data| async move { data.file_chat(&chat, Some(&project)).await });
        }
    }

    fn close_chat(&mut self) {
        for task in self.following.drain(..) {
            task.abort();
        }
        self.research = None;
        self.asking_research = false;
        self.open = None;
        self.project = None;
        self.draft = None;
        self.messages.clear();
        self.loading = false;
        self.shown = PAGE;
    }

    fn open_chat(&mut self, chat: String) {
        if self.open.as_deref() == Some(&chat) {
            return;
        }
        self.close_chat();
        let copy: Option<Vec<Message>> = self.copy(&format!("messages:{chat}"));
        self.loading = copy.is_none();
        self.messages = copy.unwrap_or_default();
        self.open = Some(chat);
        self.follow_messages();
        self.show_thread();
    }

    fn follow_messages(&mut self) {
        let Some(chat) = self.open.clone() else { return };
        for earlier in self.following.drain(..) {
            earlier.abort();
        }
        let fields = args([("chatId", chat.clone().into())]);
        let of = chat.clone();
        let messages = self.follow("messages:getMessages", fields.clone(), move |heard| Event::Messages(of.clone(), heard));
        let research = self.follow("webResearchRuns:forChat", fields, move |heard| Event::Research(chat.clone(), heard));
        self.following.extend(messages.into_iter().chain(research));
    }

    fn take_messages(&mut self, chat: String, heard: Result<Vec<Message>>) {
        if self.open.as_deref() != Some(&chat) {
            return;
        }
        match heard {
            // Before the database knows you it answers with nothing.
            Ok(messages) if messages.is_empty() && !self.known => return,
            Ok(mut messages) => {
                messages.retain(|message| matches!(message.role.as_str(), "user" | "assistant"));
                self.keep(&format!("messages:{chat}"), &messages);
                self.messages = messages;
            }
            Err(error) => self.notice(format!("This chat couldn't be loaded. {error}")),
        }
        self.loading = false;
        self.show_thread();
    }

    fn current_run(&self) -> Option<(u64, &Run)> {
        let here = |(id, run): &(&u64, &Run)| match &self.open {
            Some(open) => run.chat.as_ref() == Some(open),
            None => self.draft == Some(**id),
        };
        self.runs.iter().find(here).map(|(id, run)| (*id, run))
    }

    fn model_name(&self, id: &str) -> String {
        self.models.list.get(id).map_or_else(|| id.rsplit('/').next().unwrap_or(id).to_string(), |model| model.name.clone())
    }

    fn show_thread(&mut self) {
        let start = self.messages.len().saturating_sub(self.shown);
        let mut turns: Vec<Turn> = self.messages[start..]
            .iter()
            .map(|message| Turn {
                id: message.id.clone(),
                yours: message.role == "user",
                text: message.content.clone(),
                at: message.at,
                model: message.model.as_deref().map(|id| self.model_name(id)).unwrap_or_default(),
                sources: message.sources().to_vec(),
                ..Turn::default()
            })
            .collect();
        let run = self.current_run().map(|(_, run)| run);
        if let Some(asked) = run.and_then(|run| run.asked.clone().filter(|_| self.messages.len() <= run.before)) {
            turns.push(Turn { yours: true, text: attachments::note(&asked, &run.map(|run| run.attached.clone()).unwrap_or_default()), live: true, ..Turn::default() });
        }
        let title = self.chats.iter().find(|chat| Some(&chat.id) == self.open.as_ref()).map(|chat| chat.title.clone());
        let importing = title.as_deref().and_then(shared_link::progress).filter(|_| turns.is_empty());
        let thread = Thread {
            importing,
            chat: self.open.clone().unwrap_or_default(),
            title: title.unwrap_or_default(),
            turns,
            earlier: start > 0,
            loading: self.loading,
            busy: run.is_some() || self.researching(),
        };
        self.view.show(Update::Thread(thread));
        self.show_live();
    }

    fn researching(&self) -> bool {
        self.asking_research || self.research.as_ref().is_some_and(Research::running)
    }

    /// The report being written, or why there is none.
    fn research_turn(&self) -> Option<Turn> {
        let Some(research) = &self.research else {
            return self.asking_research.then(|| Turn { status: "Starting the research".into(), live: true, ..Turn::default() });
        };
        let mut turn = Turn { model: "Deep research".into(), live: true, ..Turn::default() };
        match research.status.as_str() {
            _ if research.running() && research.searches >= 1.0 => turn.status = format!("Researching, {} searches so far", research.searches),
            _ if research.running() => turn.status = "Researching. This takes a few minutes".into(),
            "cancelled" => turn.text = "> The research was stopped.".into(),
            _ => turn.text = "> The research didn't finish. Ask again to retry.".into(),
        }
        Some(turn)
    }

    fn show_live(&self) {
        let live = self.current_run().map(|(_, run)| run).filter(|run| {
            // Saved a moment before the reply says it ended: never show both.
            !self.messages.last().is_some_and(|last| last.role == "assistant" && self.messages.len() > run.before && last.content.starts_with(run.written.trim()))
        });
        let live = live.map(|run| Turn {
            text: run.written.clone(),
            model: run.model.clone(),
            thinking: run.thought.clone(),
            status: run.status.to_string(),
            live: true,
            ..Turn::default()
        });
        self.view.show(Update::Live(live.or_else(|| self.research_turn())));
    }

    // Sending

    fn send(&mut self, text: String, web: bool, rewind: Option<(String, bool)>, history: usize) {
        let text = text.trim().to_string();
        if text.is_empty() || self.current_run().is_some() || self.researching() {
            return;
        }
        if !self.start(Some(text.clone()), web, rewind, history) {
            self.view.show(Update::Restore(text));
        }
    }

    fn take_attachments(&mut self, files: Vec<Result<Attachment>>) {
        for file in files {
            let problem = match file {
                Ok(file) => {
                    self.attached.push(file);
                    if attachments::fit(&self.attached) {
                        continue;
                    }
                    self.attached.pop().map(|file| format!("{} doesn't fit. A message can carry up to 3 MB.", file.name)).unwrap_or_default()
                }
                Err(error) => error.to_string(),
            };
            self.notice(problem);
        }
        self.show_attachments();
    }

    fn show_memories(&self) {
        self.view.show(Update::Memories(self.memories.clone(), self.use_memory));
    }

    fn show_attachments(&self) {
        self.view.show(Update::Attachments(self.attached.iter().map(|one| (one.name.clone(), one.is_picture(), one.look.clone())).collect()));
    }

    /// The server adds the question to the chat, and later the report.
    fn ask_research(&mut self, question: String) {
        let question = question.trim().to_string();
        if question.is_empty() || self.current_run().is_some() || self.researching() {
            return;
        }
        let problem = if !self.attached.is_empty() {
            "Deep research can't read attachments. Remove them, or turn it off."
        } else if self.data.is_none() {
            "You're offline. Your question is still here; send it again when you're connected."
        } else {
            ""
        };
        if !problem.is_empty() {
            self.notice(problem.into());
            return self.view.show(Update::Restore(question));
        }
        let Some(data) = self.data.clone() else { return };
        let (api, tell, open) = (self.api.clone(), self.tell.clone(), self.open.clone());
        self.asking_research = true;
        self.research = None;
        self.show_thread();
        tokio::spawn(async move {
            let made = match &open {
                Some(_) => Ok(None),
                None => data.new_chat(&title(&question)).await.map(Some),
            };
            let (made, result) = match made {
                Err(error) => (None, Err(error)),
                Ok(made) => {
                    let chat = open.or_else(|| made.clone()).unwrap_or_default();
                    let result = api.research(&question, &chat).await;
                    if let (Err(_), Some(made)) = (&result, &made) {
                        let _ = data.delete(made).await;
                    }
                    (made, result)
                }
            };
            let _ = tell.send(Event::Asked(question, made, result));
        });
    }

    fn research_asked(&mut self, question: String, made: Option<String>, result: Result<()>) {
        // You may have moved to another chat meanwhile.
        let here = self.asking_research;
        match result {
            Ok(()) => {
                if let Some(chat) = made.filter(|_| here && self.open.is_none()) {
                    self.file_new_chat(&chat);
                    self.open_chat(chat);
                }
            }
            Err(error) => {
                self.asking_research = false;
                if here {
                    self.view.show(Update::Restore(question));
                }
                self.notice(error.to_string());
                self.show_thread();
            }
        }
    }

    fn regenerate(&mut self) {
        if self.current_run().is_some() || self.researching() {
            return;
        }
        let Some(at) = self.messages.iter().rposition(|message| message.role == "user") else { return };
        self.start(None, false, Some((self.messages[at].id.clone(), false)), at + 1);
    }

    /// Whether it could begin.
    fn start(&mut self, text: Option<String>, web: bool, rewind: Option<(String, bool)>, history: usize) -> bool {
        let Some(data) = self.data.clone() else {
            self.notice("You're offline. Your message is still here; send it again when you're connected.".into());
            return false;
        };
        let Some(model) = self.models.chosen.clone() else {
            self.notice("The model list hasn't loaded, so there is no model to ask. Try again in a moment.".into());
            self.load_models();
            return false;
        };
        let attached = if text.is_some() && rewind.is_none() { std::mem::take(&mut self.attached) } else { Vec::new() };
        if attached.iter().any(Attachment::is_picture) && !model.vision {
            self.attached = attached;
            self.notice(format!("{} can't see pictures. Pick another model, or remove them.", model.name));
            return false;
        }
        self.show_attachments();
        let (stop, stopped) = watch::channel(false);
        self.last_run += 1;
        let id = self.last_run;
        // What is taken back disappears at once instead of a moment later.
        self.messages.truncate(history);
        let run = Run {
            chat: self.open.clone(),
            asked: text.clone(),
            attached: attached.clone(),
            before: self.messages.len(),
            model: model.name.clone(),
            written: String::new(),
            thought: String::new(),
            status: "",
            stop,
        };
        self.runs.insert(id, run);
        if self.open.is_none() {
            self.draft = Some(id);
        }
        let reply = Reply {
            run: id,
            chat: self.open.clone(),
            text,
            attached,
            rewind,
            history: self.messages.iter().map(|message| (message.role.clone(), message.content.clone())).collect(),
            reasoning: self.models.reasoning && model.reasoning,
            personal: personal::prompt(&self.personal, if self.use_memory { &self.memories } else { &[] }),
            model,
            web,
            data,
            api: self.api.clone(),
            tell: self.tell.clone(),
            stop: stopped,
        };
        tokio::spawn(reply.run());
        self.show_thread();
        true
    }

    fn began(&mut self, id: u64, chat: String) {
        let Some(run) = self.runs.get_mut(&id) else { return };
        run.chat = Some(chat.clone());
        if self.draft == Some(id) && self.open.is_none() {
            // The new chat on screen now has a name and a place.
            self.file_new_chat(&chat);
            self.open = Some(chat);
            self.draft = None;
            self.loading = false;
            self.follow_messages();
            self.show_thread();
        }
    }

    // Models

    fn load_models(&mut self) {
        let (api, tell) = (self.api.clone(), self.tell.clone());
        self.tasks.push(tokio::spawn(async move {
            let _ = tell.send(Event::Models(api.models().await));
        }));
    }

    fn take_models(&mut self, heard: Result<Catalogue>) {
        match heard {
            Ok(list) => {
                self.keep("models", &list);
                crate::models::keep_canvas(&list.canvas);
                self.models.list = list;
                self.models.problem.clear();
            }
            Err(error) => {
                tracing::warn!(%error, "could not load the models");
                self.models.problem = error.to_string();
            }
        }
        self.choose_model();
        self.show_thread();
    }

    fn choose_model(&mut self) {
        let wanted = self.store.preference(MODEL);
        self.models.chosen = self.models.list.choose(wanted.as_deref()).cloned();
        self.show_models();
    }

    fn show_models(&self) {
        self.view.show(Update::Models(self.models.clone()));
    }
}

#[cfg(test)]
mod tests;
