// Sub-agents: one task sent to several models at once, each in its own git
// worktree and its own chat. Kode's agent starts them with its `run_subagents`
// tool, other agents through Kontinue's MCP server, and both get every result
// back to compare. Nobody watches a run: edits are accepted, and anything that
// would need your approval is declined.

mod request;
#[cfg(test)]
mod tests;
mod work;

pub use request::*;
pub use work::App;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Serialize;
use tauri::AppHandle;
use tokio::sync::{oneshot, watch};

use crate::agent::{Step, Todo};
use crate::schedule::now_ms;

/// Running at once; each is a full agent with its own worktree and process.
const MAX_PARALLEL: usize = 6;
const REPLY_CHARS: usize = 2_000;
const PREVIEW_CHARS: usize = 160;
/// Steps kept per run for its expanded row (the newest).
const MAX_STEPS: usize = 60;
/// A reply streams in small pieces; its preview needs only so many a second.
const PREVIEW_EVERY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Starting,
    Running,
    Done,
    Error,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub model_id: String,
    pub model_name: String,
    /// Logo key for the model's provider.
    pub provider: Option<String>,
    pub status: Status,
    pub chat_id: Option<String>,
    /// None for a read-only run, which works in the project itself.
    pub worktree: Option<String>,
    pub branch: String,
    /// Last bit of the reply, for status.
    pub preview: String,
    /// End of the final reply, for the calling agent to compare.
    pub reply: String,
    pub error: Option<String>,
    pub files: Option<usize>,
    pub additions: u32,
    pub deletions: u32,
    pub started_at: f64,
    pub finished_at: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub run: Run,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    /// The chat whose agent started these.
    parent_chat_id: Option<String>,
    prompt: String,
    mode: String,
    created_at: f64,
    pub runs: Vec<Shown>,
}

/// What the window folds into the groups it shows.
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    Group { group: Group },
    Run { group_id: String, run: Run, step: Option<Step> },
}

// ─── What a run needs from the outside ──────────────────────────────────────

#[derive(Clone)]
pub struct Stop(Arc<watch::Sender<bool>>);

impl Stop {
    fn new() -> Self {
        Self(Arc::new(watch::Sender::new(false)))
    }

    pub fn stop(&self) {
        self.0.send_replace(true);
    }

    pub fn stopped(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn until(&self) {
        let _ = self.0.subscribe().wait_for(|stop| *stop).await;
    }
}

/// What a run reports while it works.
pub enum News {
    Text(String),
    Step(Step),
    Todos(Vec<Todo>),
    /// The agent's own session, so its chat can go on with it.
    Session { instance: String, id: String },
    /// Something nobody was there to approve.
    Declined(String),
}

pub type Report = Arc<dyn Fn(News) + Send + Sync>;

pub struct Job {
    pub model_id: String,
    pub mode: String,
    pub root: String,
    pub task: String,
}

pub struct Reply {
    pub text: String,
    pub stopped: bool,
}

/// A finished run, as its chat.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    title: String,
    prompt: String,
    model_id: String,
    model_name: String,
    parent_chat_id: Option<String>,
    root: String,
    reply: String,
    steps: Vec<Step>,
    todos: Vec<Todo>,
    session: Option<(String, String)>,
}

/// The app behind the runs; tests script it.
pub trait Helpers: Send + Sync + 'static {
    fn changed(&self, change: Change);
    fn worktree(&self, root: &str, branch: &str) -> impl Future<Output = Result<String, String>> + Send;
    /// Wait for a new worktree's setup; returns what the agent should know.
    fn setup(&self, root: &str, report: &Report, stop: &Stop) -> impl Future<Output = String> + Send;
    fn work(&self, job: Job, report: Report, stop: &Stop) -> impl Future<Output = Result<Reply, String>> + Send;
    /// Files changed, lines added and removed.
    fn changes(&self, root: &str) -> impl Future<Output = Option<(usize, u32, u32)>> + Send;
    /// Save it as a chat; returns the chat's id.
    fn save(&self, record: Record) -> impl Future<Output = Result<String, String>> + Send;
}

// ─── Every group started since the app opened ───────────────────────────────

struct Live {
    group: Group,
    stops: Vec<Stop>,
}

/// Newest first. The chats are what lasts.
static GROUPS: Mutex<Vec<Live>> = Mutex::new(Vec::new());

fn with_run<T>(id: &str, index: usize, read: impl FnOnce(&mut Shown) -> T) -> Option<T> {
    let mut groups = GROUPS.lock().unwrap();
    groups.iter_mut().find(|live| live.group.id == id).map(|live| read(&mut live.group.runs[index]))
}

fn runs_of(id: &str) -> Vec<Run> {
    let groups = GROUPS.lock().unwrap();
    groups.iter().find(|live| live.group.id == id).map(|live| live.group.runs.iter().map(|shown| shown.run.clone()).collect()).unwrap_or_default()
}

#[tauri::command(async)]
pub fn subagents_state() -> Vec<Group> {
    GROUPS.lock().unwrap().iter().map(|live| live.group.clone()).collect()
}

fn stop_where(pick: impl Fn(&Group, &Run) -> bool) {
    let groups = GROUPS.lock().unwrap();
    for live in groups.iter() {
        for (shown, stop) in live.group.runs.iter().zip(&live.stops) {
            if pick(&live.group, &shown.run) {
                stop.stop();
            }
        }
    }
}

#[tauri::command]
pub fn subagents_stop(run_id: String) {
    stop_where(|_, run| run.id == run_id);
}

/// The helpers a chat started: they stop when it does.
pub fn stop_for(chat: &str) {
    stop_where(|group, _| group.parent_chat_id.as_deref() == Some(chat));
}

pub fn stop_all() {
    stop_where(|_, _| true);
}

// ─── Running ────────────────────────────────────────────────────────────────

pub struct Start {
    pub root: String,
    pub prompt: String,
    pub models: Vec<Model>,
    pub mode: String,
    pub parent_chat_id: Option<String>,
}

pub struct Started {
    pub id: String,
    done: oneshot::Receiver<()>,
}

impl Started {
    pub async fn finished(&mut self) -> Vec<Run> {
        let _ = (&mut self.done).await;
        runs_of(&self.id)
    }

    pub fn progress(&self) -> Vec<Run> {
        runs_of(&self.id)
    }

    pub fn stop(&self) {
        stop_where(|group, _| group.id == self.id);
    }
}

/// One run per model, at most MAX_PARALLEL at a time.
pub fn start<H: Helpers>(helpers: Arc<H>, input: Start) -> Started {
    let now = now_ms();
    let id = format!("fanout-{now}-{:04x}", rand::random::<u16>());
    let stamp: String = base36(now as u64).chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    let prefix = branch_prefix(crate::device::settings::read().text("branchPrefix"));
    let runs = input.models.iter().enumerate().map(|(index, model)| Shown {
        run: Run {
            id: format!("{id}-{index}"),
            model_id: model.id.clone(),
            model_name: model.name.clone(),
            provider: model.provider.clone(),
            status: Status::Queued,
            chat_id: None,
            worktree: None,
            branch: branch_name(&prefix, &input.prompt, &model.name, &format!("{stamp}{index}")),
            preview: String::new(),
            reply: String::new(),
            error: None,
            files: None,
            additions: 0,
            deletions: 0,
            started_at: now,
            finished_at: None,
        },
        steps: Vec::new(),
    });
    let group = Group {
        id: id.clone(),
        parent_chat_id: input.parent_chat_id.clone(),
        prompt: input.prompt.clone(),
        mode: input.mode.clone(),
        created_at: now,
        runs: runs.collect(),
    };
    let stops = group.runs.iter().map(|_| Stop::new()).collect();
    GROUPS.lock().unwrap().insert(0, Live { group: group.clone(), stops });
    helpers.changed(Change::Group { group });
    let (tell, done) = oneshot::channel();
    tauri::async_runtime::spawn(run_all(helpers, id.clone(), input, tell));
    Started { id, done }
}

/// Boxed: a Kode agent can start sub-agents, which are Kode agents again.
fn run_all<H: Helpers>(helpers: Arc<H>, id: String, input: Start, tell: oneshot::Sender<()>) -> Pin<Box<dyn Future<Output = ()> + Send>> {
    Box::pin(async move {
        let count = input.models.len();
        futures_util::stream::iter(0..count)
            .for_each_concurrent(MAX_PARALLEL, |index| {
                let task = Task { helpers: helpers.clone(), group: id.clone(), index };
                let input = &input;
                async move { task.run(input).await }
            })
            .await;
        let _ = tell.send(());
    })
}

/// What a run has done so far.
#[derive(Default)]
struct Log {
    text: String,
    steps: Vec<Step>,
    todos: Vec<Todo>,
    session: Option<(String, String)>,
    declined: Vec<String>,
    shown_at: Option<Instant>,
}

fn tail(text: &str, max: usize) -> String {
    text.chars().skip(text.chars().count().saturating_sub(max)).collect()
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Task<H> {
    helpers: Arc<H>,
    group: String,
    index: usize,
}

impl<H> Clone for Task<H> {
    fn clone(&self) -> Self {
        Self { helpers: self.helpers.clone(), group: self.group.clone(), index: self.index }
    }
}

impl<H: Helpers> Task<H> {
    fn change(&self, edit: impl FnOnce(&mut Run)) {
        self.show(None, edit);
    }

    fn show(&self, step: Option<Step>, edit: impl FnOnce(&mut Run)) {
        let run = with_run(&self.group, self.index, |shown| {
            edit(&mut shown.run);
            if let Some(step) = &step {
                keep(&mut shown.steps, step.clone());
            }
            shown.run.clone()
        });
        if let Some(run) = run {
            self.helpers.changed(Change::Run { group_id: self.group.clone(), run, step });
        }
    }

    fn hear(&self, log: &Mutex<Log>, news: News) {
        let mut log = log.lock().unwrap();
        match news {
            News::Text(delta) => {
                log.text.push_str(&delta);
                if log.shown_at.is_some_and(|at| at.elapsed() < PREVIEW_EVERY) {
                    return;
                }
                log.shown_at = Some(Instant::now());
                // Only the end is shown, so only the end is looked at.
                let preview = tail(&one_line(&tail(&log.text, PREVIEW_CHARS * 4)), PREVIEW_CHARS);
                self.change(|run| run.preview = preview);
            }
            News::Step(step) => {
                keep(&mut log.steps, step.clone());
                self.show(Some(step), |_| {});
            }
            News::Todos(todos) => log.todos = todos,
            News::Session { instance, id } => log.session = Some((instance, id)),
            News::Declined(what) => {
                if !log.declined.contains(&what) {
                    log.declined.push(what);
                }
            }
        }
    }

    async fn run(self, input: &Start) {
        let stop = GROUPS.lock().unwrap().iter().find(|live| live.group.id == self.group).map(|live| live.stops[self.index].clone());
        let Some(stop) = stop else { return };
        if stop.stopped() {
            return self.change(|run| {
                run.status = Status::Stopped;
                run.finished_at = Some(now_ms());
            });
        }
        self.change(|run| {
            run.status = Status::Starting;
            run.started_at = now_ms();
        });
        let log = Arc::new(Mutex::new(Log::default()));
        let mut place = input.root.clone();
        let ended = self.attempt(input, &stop, &log, &mut place).await;
        let (text, declined) = {
            let log = log.lock().unwrap();
            (log.text.trim().to_string(), log.declined.join(", "))
        };
        let (status, error, reply) = match ended {
            Ok(reply) => {
                let text = reply.text.trim();
                let note = if declined.is_empty() { String::new() } else { format!("\n\n> Ran without you, so these needed approval and were skipped: {declined}.") };
                let all = format!("{text}{note}");
                let all = match all.trim() {
                    "" if reply.stopped => "_Stopped._",
                    "" => "_No reply._",
                    all => all,
                };
                self.change(|run| {
                    run.preview = tail(&one_line(text), PREVIEW_CHARS);
                    run.reply = tail(text, REPLY_CHARS);
                });
                (if reply.stopped { Status::Stopped } else { Status::Done }, None, all.to_string())
            }
            // Keep what it did before it ended.
            Err(_) if stop.stopped() => (Status::Stopped, None, format!("{text}\n\n> Stopped.")),
            Err(error) => (Status::Error, Some(error.clone()), format!("{text}\n\n> Failed: {error}")),
        };
        let nothing = text.is_empty() && log.lock().unwrap().steps.is_empty();
        // A run that never got going leaves no empty chat behind.
        let failed_at_once = nothing && !matches!(status, Status::Done);
        let saved = if failed_at_once { None } else { Some(self.helpers.save(self.record(input, &log, &place, reply)).await) };
        // A read-only run shares the project, so its git status would count
        // your own uncommitted work as this run's changes.
        let changes = if place == input.root { None } else { self.helpers.changes(&place).await };
        self.change(|run| {
            run.status = status;
            run.error = error;
            run.finished_at = Some(now_ms());
            match saved {
                Some(Ok(chat)) => run.chat_id = Some(chat),
                Some(Err(why)) if run.error.is_none() => run.error = Some(format!("Its chat could not be saved: {why}")),
                _ => {}
            }
            if let Some((files, additions, deletions)) = changes {
                (run.files, run.additions, run.deletions) = (Some(files), additions, deletions);
            }
        });
    }

    async fn attempt(&self, input: &Start, stop: &Stop, log: &Arc<Mutex<Log>>, place: &mut String) -> Result<Reply, String> {
        let (branch, model_id) = with_run(&self.group, self.index, |shown| (shown.run.branch.clone(), shown.run.model_id.clone())).ok_or("Gone.")?;
        // Runs that can edit get their own worktree so they can't trample each
        // other or your checkout; read-only ones just look around.
        let read_only = input.mode == "plan";
        if !read_only {
            *place = self.helpers.worktree(&input.root, &branch).await?;
        }
        let worktree = (!read_only).then(|| place.clone());
        self.change(|run| {
            run.worktree = worktree;
            run.status = Status::Running;
        });
        let report: Report = {
            let (task, log) = (self.clone(), log.clone());
            Arc::new(move |news| task.hear(&log, news))
        };
        let note = if read_only { String::new() } else { self.helpers.setup(place, &report, stop).await };
        if stop.stopped() {
            return Err("Stopped.".into());
        }
        let job = Job { model_id, mode: input.mode.clone(), root: place.clone(), task: format!("{note}{}", input.prompt) };
        let mut reply = self.helpers.work(job, report, stop).await?;
        if reply.text.trim().is_empty() {
            reply.text = log.lock().unwrap().text.clone();
        }
        Ok(reply)
    }

    fn record(&self, input: &Start, log: &Mutex<Log>, root: &str, reply: String) -> Record {
        let (model_id, model_name) =
            with_run(&self.group, self.index, |shown| (shown.run.model_id.clone(), shown.run.model_name.clone())).unwrap_or_default();
        let log = log.lock().unwrap();
        Record {
            title: format!("{} · {model_name}", one_line(&input.prompt).chars().take(48).collect::<String>()),
            prompt: input.prompt.clone(),
            model_id,
            model_name,
            parent_chat_id: input.parent_chat_id.clone(),
            root: root.into(),
            reply: reply.trim().into(),
            steps: log.steps.clone(),
            todos: log.todos.clone(),
            session: log.session.clone(),
        }
    }
}

/// Add a step, or replace it as its state changes.
fn keep(steps: &mut Vec<Step>, step: Step) {
    match steps.iter_mut().find(|known| known.id == step.id) {
        Some(known) => *known = step,
        None => steps.push(step),
    }
    if steps.len() > MAX_STEPS {
        steps.drain(..steps.len() - MAX_STEPS);
    }
}

pub fn app(handle: &AppHandle) -> Arc<App> {
    Arc::new(App(handle.clone()))
}
