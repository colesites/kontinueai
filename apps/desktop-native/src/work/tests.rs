// Workspaces without a window, an account or an agent: a pretend database, and
// an agent that says what the test tells it to.

use std::sync::Mutex;
use std::sync::atomic::Ordering;

use convex::Value as Field;
use serde_json::{Value as Json, json};
use tokio::sync::oneshot;

use super::run::{Agents, End, Hear, Heard, Running, Turn};
use super::shelf::tests::Memory;
use super::*;
use crate::backend::{Args, Heard as Answer};

type Listener = (&'static str, Args, Answer);

#[derive(Default)]
struct World {
    chats: Mutex<Vec<Json>>,
    messages: Mutex<Vec<(String, Json)>>,
    listeners: Mutex<Vec<Listener>>,
    changes: Mutex<Vec<String>>,
    offline: Mutex<bool>,
    looks: std::sync::atomic::AtomicUsize,
    // The agents
    turns: Mutex<Vec<(Turn, Hear, Arc<Pretend>)>>,
    queue: Mutex<Vec<Json>>,
    /// What a turn changes, what going back would do, and whether it was done.
    changed: Mutex<Vec<around::Change>>,
    plan: Mutex<around::Restore>,
    restored: Mutex<Vec<bool>>,
    /// The hooks that ran, and what a prompt is stopped for.
    hooks: Mutex<Vec<&'static str>>,
    blocked: Mutex<Option<String>>,
    linked: Mutex<Vec<(String, usize, String)>>,
    /// What the account keeps for your other devices, and what it was told.
    host: Mutex<Json>,
    remote: Mutex<Vec<(String, Json)>>,
    /// Threads whose sub-agents were stopped.
    helpers: Mutex<Vec<String>>,
    // The window
    panes: Mutex<Vec<PaneView>>,
    asked: Mutex<Vec<around::Back>>,
    /// Projects in which a turn changed files.
    touched: Mutex<Vec<String>>,
    sidebar: Mutex<Sidebar>,
    told: Mutex<Vec<String>>,
}

#[derive(Default)]
struct Pretend { stopped: Mutex<bool>, said: Mutex<Vec<(String, String)>>, deaf: bool, mode: Mutex<String> }

impl Running for Pretend {
    fn stop(&self) { *self.stopped.lock().unwrap() = true; }
    fn say(&self, id: &str, text: &str, _: &[String]) -> bool {
        self.said.lock().unwrap().push((id.into(), text.into()));
        !self.deaf
    }
    fn set_mode(&self, mode: &str) { *self.mode.lock().unwrap() = mode.into(); }
}

fn field(fields: &Args, key: &str) -> String {
    if let Some(Field::String(text)) = fields.get(key) { text.clone() } else { String::new() }
}

impl World {
    fn answer(&self, query: &str, fields: &Args) -> Json {
        let of = || -> Vec<Json> { self.messages.lock().unwrap().iter().filter(|(chat, _)| *chat == field(fields, "chatId")).map(|(_, message)| message.clone()).collect() };
        match query {
            "kode:getUserChats" => json!(*self.chats.lock().unwrap()),
            "kode:getMessages" => json!(of()),
            "kode:getRecentMessages" => json!({ "messages": of(), "hasMore": false }),
            "kodeWebhooks:listWebhooks" => json!([]),
            "kodeRemote:hostState" => self.host.lock().unwrap().clone(),
            _ => panic!("unknown query {query}"),
        }
    }

    fn tell(&self) {
        for (query, fields, heard) in self.listeners.lock().unwrap().iter() {
            heard(Ok(self.answer(query, fields)));
        }
    }
}

struct Base(Arc<World>);

impl Data for Base {
    fn follow(&self, query: &'static str, args: Args, heard: Answer) -> JoinHandle<()> {
        heard(Ok(self.0.answer(query, &args)));
        self.0.listeners.lock().unwrap().push((query, args, heard));
        tokio::spawn(async {})
    }

    fn change(&self, mutation: &'static str, args: Args) -> BoxFuture<'static, Result<Json>> {
        let world = &self.0;
        if *world.offline.lock().unwrap() {
            return Box::pin(async { Err(anyhow::anyhow!("offline")) });
        }
        if let Some(what) = mutation.strip_prefix("kodeRemote:") {
            world.remote.lock().unwrap().push((what.into(), Field::Object(args).export()));
            return Box::pin(async { Ok(Json::Null) });
        }
        world.changes.lock().unwrap().push(mutation.into());
        let count = world.messages.lock().unwrap().len() + world.chats.lock().unwrap().len();
        // Unlike any other test's: what is kept on the device is shared by them.
        let id = format!("{:x}-{count}", Arc::as_ptr(world) as usize);
        match mutation {
            "kode:createChat" => world.chats.lock().unwrap().push(json!({ "_id": id, "title": field(&args, "title"), "updatedAt": when::now() })),
            "kode:addMessage" => world.messages.lock().unwrap().push((field(&args, "chatId"), json!({
                "_id": id, "role": field(&args, "role"), "content": field(&args, "content"), "createdAt": when::now(), "metadata": { "model": field(&args, "model") },
            }))),
            "kode:deleteMessagesAfter" => {
                let mut messages = world.messages.lock().unwrap();
                let at = messages.iter().position(|(_, one)| one["_id"] == field(&args, "messageId").as_str()).unwrap();
                messages.truncate(at);
            }
            "kode:updateChatTitle" => world.chats.lock().unwrap().iter_mut().filter(|chat| chat["_id"] == field(&args, "chatId").as_str()).for_each(|chat| chat["title"] = json!(field(&args, "title"))),
            "kode:deleteChat" => world.chats.lock().unwrap().retain(|chat| chat["_id"] != field(&args, "chatId").as_str()),
            _ => {}
        }
        world.tell();
        Box::pin(async move { Ok(json!(id)) })
    }

    fn act(&self, _: &'static str, _: Args) -> BoxFuture<'static, Result<Json>> { Box::pin(async { Ok(Json::Null) }) }
}

struct Crew(Arc<World>);

impl Agents for Crew {
    fn run(&self, turn: Turn, hear: Hear) -> Arc<dyn Running> {
        let running = Arc::new(Pretend { deaf: turn.model.contains("deaf"), ..Pretend::default() });
        self.0.turns.lock().unwrap().push((turn, hear, running.clone()));
        running
    }
    fn stop_helpers(&self, chat: &str) { self.0.helpers.lock().unwrap().push(chat.into()) }
    fn git(&self, _: String) -> BoxFuture<'static, Json> { self.0.looks.fetch_add(1, Ordering::Relaxed); Box::pin(async { json!({ "branch": "main", "files": [{ "path": "cart.ts", "status": "M", "additions": 3, "deletions": 1 }] }) }) }
    fn checkpoint(&self, _: String) -> BoxFuture<'static, Option<String>> { Box::pin(async { Some("tree".into()) }) }
    fn changes(&self, _: String, _: String) -> BoxFuture<'static, Vec<around::Change>> { let changed = self.0.changed.lock().unwrap().clone(); Box::pin(async { changed }) }
    fn restore(&self, _: String, _: String, look: bool) -> BoxFuture<'static, Result<around::Restore, String>> {
        self.0.restored.lock().unwrap().push(!look);
        let plan = self.0.plan.lock().unwrap().clone();
        Box::pin(async { Ok(plan) })
    }
    fn hooks(&self, event: &'static str, _: String, _: String, _: Option<String>) -> BoxFuture<'static, (Option<String>, Vec<String>)> {
        self.0.hooks.lock().unwrap().push(event);
        let blocked = self.0.blocked.lock().unwrap().clone().filter(|_| event == "UserPromptSubmit");
        Box::pin(async move { (blocked, if event == "SessionStart" { vec!["Say hi first.".into()] } else { Vec::new() }) })
    }
    fn link(&self, turn: super::run::Finished) { self.0.linked.lock().unwrap().push((turn.model, turn.steps.len(), turn.reply)) }
    fn worktree(&self, root: String, branch: String, _: Option<String>) -> BoxFuture<'static, Result<String, String>> {
        Box::pin(async move { Ok(format!("/home/.kontinue/worktrees/{}/{branch}", root.rsplit('/').next().unwrap())) })
    }
    fn title(&self, _: String) -> BoxFuture<'static, Option<String>> { Box::pin(async { Some("\"Fix the cart.\"".into()) }) }
    fn schedule(&self, change: Json) -> Vec<engine::schedule::Prompt> {
        let mut queue = self.0.queue.lock().unwrap();
        match change["op"].as_str() {
            Some("add") => queue.extend(change["prompts"].as_array().unwrap().iter().cloned()),
            _ => queue.retain(|one| one["id"] != change["id"]),
        }
        serde_json::from_value(json!(*queue)).unwrap()
    }
}

struct Window(Arc<World>);

impl Screen for Window {
    fn show(&self, what: Show) {
        match what {
            Show::Panes(panes) => *self.0.panes.lock().unwrap() = panes,
            Show::Sidebar(sidebar) => *self.0.sidebar.lock().unwrap() = sidebar,
            Show::Notice(said) => self.0.told.lock().unwrap().push(said),
            Show::Notify { title, kind, detail, .. } => self.0.told.lock().unwrap().push(format!("{title}: {}", kind.told(&detail))),
            Show::Front(_) | Show::Spent | Show::Lists(_) | Show::Disk(_) | Show::Opened | Show::HookMade(_) => {}
            Show::Peek(_) | Show::Page { .. } | Show::Phone { .. } => {}
            Show::Back(back) => self.0.asked.lock().unwrap().push(back),
            Show::Changed { root, .. } => self.0.touched.lock().unwrap().push(root),
        }
    }
}

struct Stage { world: Arc<World>, tell: UnboundedSender<Event>, folder: PathBuf }

impl Drop for Stage {
    /// Only ever a folder of its own: a test once gave it the whole temporary folder.
    fn drop(&mut self) {
        if self.folder.parent() == Some(std::env::temp_dir().components().as_path()) && self.folder.file_name().is_some_and(|name| name.to_string_lossy().starts_with("kontinue-")) { let _ = std::fs::remove_dir_all(&self.folder); }
    }
}

const CLAUDE: &str = "cli:claude:claude-opus-5-6";

fn server(id: &str) -> CodeModel {
    serde_json::from_value(json!({ "id": id, "name": id, "provider": "kontinue", "included": true, "needs": "", "efforts": [], "canDisable": false, "contextWindow": 200000.0 })).unwrap()
}

impl Stage {
    async fn open(model: &str) -> Self {
        // Settings come from an empty folder, not from yours.
        static READY: std::sync::Once = std::sync::Once::new();
        READY.call_once(|| {
            engine::device::FOLDER.get_or_init(|| std::env::temp_dir().join(format!("kontinue-tests-{}", std::process::id())));
            let claude = json!([{ "id": "claude", "kind": "claude", "label": "Claude Code", "enabled": true, "builtIn": true }]);
            settings::settings_update([("kodeProviders".to_string(), claude)].into_iter().collect());
        });
        let folder = std::env::temp_dir().join(format!("kontinue-shop-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        let world = Arc::new(World::default());
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        shelf.set_prefs(DRAFT, |prefs| (prefs.model_id, prefs.mode) = (Some(model.into()), Some("ask".into())));
        let crew = world.clone();
        let (work, tell, events) = Work::new(Arc::new(Window(world.clone())), shelf, Arc::new(move |_| Arc::new(Crew(crew.clone()))));
        tokio::spawn(work.run(events));
        let stage = Self { world, tell, folder };
        let agent = |id: &str| json!({ "instance": id, "installed": true });
        stage.event(Event::Engine("providers-changed".into(), json!({ "statuses": [agent("claude")] })));
        stage.event(Event::Models(vec![server("ours"), server("deaf")]));
        stage.event(Event::Connected(Arc::new(Base(stage.world.clone()))));
        stage.act(Do::AddFolder(stage.folder.clone()));
        stage
    }

    fn event(&self, event: Event) { self.tell.send(event).ok().unwrap(); }
    fn act(&self, what: Do) { self.event(Event::Do(what)); }

    async fn until<T>(&self, what: &str, look: impl Fn(&World) -> Option<T>) -> T {
        for _ in 0..500 {
            if let Some(found) = look(&self.world) {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never saw {what}: {:#?} {:?}", self.world.panes.lock().unwrap(), self.world.told.lock().unwrap());
    }

    async fn pane(&self, what: &str, wanted: impl Fn(&PaneView) -> bool) -> PaneView {
        self.until(what, |world| world.panes.lock().unwrap().iter().find(|pane| pane.focused && wanted(pane)).cloned()).await
    }

    async fn send(&self, text: &str) {
        let pane = self.pane("a pane", |_| true).await.id;
        self.act(Do::Send { pane, text: text.into() });
    }

    /// The turn the agent was asked for, counted from 0.
    async fn turn(&self, at: usize) -> (Turn, Hear, Arc<Pretend>) {
        self.until("the turn", |world| world.turns.lock().unwrap().get(at).cloned()).await
    }

    fn saved(&self) -> Vec<(String, String)> {
        self.world.messages.lock().unwrap().iter().map(|(_, one)| (one["role"].as_str().unwrap().into(), one["content"].as_str().unwrap().into())).collect()
    }

    async fn saved_all(&self, count: usize) -> Vec<(String, String)> {
        self.until("the messages", |_| Some(self.saved()).filter(|all| all.len() >= count)).await
    }
}

fn did(id: &str, name: &str, state: &str) -> Step {
    serde_json::from_value(json!({ "id": id, "name": name, "args": { "path": "src/cart.ts" }, "description": "Edit `src/cart.ts`", "state": state })).unwrap()
}
use super::steps::Step;

fn done() -> Heard { Heard::Ended(End::default()) }

#[tokio::test]
async fn a_first_message_makes_a_thread_in_its_project() {
    let stage = Stage::open(CLAUDE).await;
    stage.send("Fix the cart so that it adds up the right way for everyone").await;
    let (turn, hear, _) = stage.turn(0).await;
    assert_eq!((turn.root.as_deref(), turn.model.as_str(), turn.mode.as_str()), (stage.folder.to_str(), CLAUDE, "ask"));
    assert!(turn.text.starts_with("Fix the cart so") && turn.session.is_none() && !turn.remembers);
    hear(Heard::Session("s1".into()));
    hear(Heard::Step(did("1", "edit_file", "running")));
    stage.pane("the work", |pane| pane.busy && pane.turns.len() == 1 && pane.live.len() == 1 && pane.live[0].parts.iter().any(|part| matches!(part, Part::Work { entries, .. } if entries.len() == 1))).await;
    let row = stage.world.sidebar.lock().unwrap().rows.iter().find(|row| row.kind == RowKind::Thread).cloned().unwrap();
    assert_eq!((row.line.as_str(), row.mood), ("Edit cart.ts", Mood::Working));
    hear(Heard::Step(did("1", "edit_file", "done")));
    hear(Heard::Text("All ".into()));
    hear(Heard::Text("done.".into()));
    hear(done());
    let pane = stage.pane("the saved reply", |pane| !pane.busy && pane.live.is_empty() && pane.turns.len() == 2).await;
    assert!(pane.turns[1].parts.contains(&Part::Words("All done.".into())), "{:?}", pane.turns[1]);
    assert_eq!(pane.branch, "main");
    stage.until("a better name", |world| world.chats.lock().unwrap().iter().find(|chat| chat["title"] == "Fix the cart").cloned()).await;
    // The next turn goes on in the agent's own session.
    stage.send("Thanks").await;
    assert_eq!(stage.turn(1).await.0.session.as_deref(), Some("s1"));
}

#[tokio::test]
async fn another_agent_is_told_what_happened_without_the_secrets() {
    let stage = Stage::open("ours").await;
    stage.send("Use sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA please").await;
    let (turn, hear, _) = stage.turn(0).await;
    assert!(turn.history.is_empty() && turn.remembers);
    hear(Heard::Text("Used it.".into()));
    hear(done());
    let pane = stage.pane("the reply", |pane| !pane.busy && pane.turns.len() == 2).await;
    stage.act(Do::PickModel { pane: pane.id, model: CLAUDE.into() });
    stage.send("Go on").await;
    let (turn, ..) = stage.turn(1).await;
    assert!(turn.text.contains("Used it.") && turn.text.contains("cart.ts") && turn.text.ends_with("## New message\nGo on"), "{}", turn.text);
    assert!(!turn.text.contains("AAAAAAAA"), "{}", turn.text);
}

#[tokio::test]
async fn what_you_type_meanwhile_waits_or_joins() {
    let stage = Stage::open(CLAUDE).await;
    stage.send("One").await;
    let (_, hear, running) = stage.turn(0).await;
    hear(Heard::Session("s1".into()));
    hear(Heard::Text("Half.".into()));
    stage.send("Two").await;
    stage.send("Three").await;
    let pane = stage.pane("the queue", |pane| pane.queued.len() == 2).await;
    stage.act(Do::SendNow(pane.id));
    stage.pane("it joining", |pane| pane.joining.len() == 1 && pane.queued.is_empty()).await;
    let (id, said) = running.said.lock().unwrap()[0].clone();
    assert!(said.starts_with("(The user sent this while") && said.ends_with("Two\n\nThree"));
    hear(Heard::Picked(id));
    hear(Heard::Text("Whole.".into()));
    stage.send("Four").await;
    stage.pane("one waiting", |pane| pane.queued.len() == 1).await;
    hear(done());
    let (turn, ..) = stage.turn(1).await;
    assert_eq!(turn.text, "Four");
    let saved: Vec<String> = stage.saved_all(5).await.into_iter().map(|(_, text)| text).collect();
    assert_eq!(saved, ["One", "Half.", "Two\n\nThree", "Whole.", "Four"]);
}

#[tokio::test]
async fn a_stopped_chat_stays_stopped() {
    let stage = Stage::open(CLAUDE).await;
    stage.send("One").await;
    let (_, hear, running) = stage.turn(0).await;
    hear(Heard::Session("s1".into()));
    stage.send("Two").await;
    let pane = stage.pane("the queue", |pane| pane.queued.len() == 1).await;
    stage.act(Do::Stop(pane.id.clone()));
    stage.until("the stop", |_| running.stopped.lock().unwrap().then_some(())).await;
    hear(Heard::Ended(End { stopped: true, ..End::default() }));
    stage.saved_all(2).await;
    stage.pane("it at rest", |pane| !pane.busy && pane.queued == ["Two"]).await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert_eq!(stage.world.turns.lock().unwrap().len(), 1);
    // The sub-agents of that chat were told as well.
    assert_eq!(stage.world.helpers.lock().unwrap().len(), 1);
    stage.act(Do::SendNow(pane.id));
    assert_eq!(stage.turn(1).await.0.text, "Two");
}

#[tokio::test]
async fn an_agent_that_cannot_listen_hands_over_between_steps() {
    let stage = Stage::open("deaf").await;
    stage.send("One").await;
    let (_, hear, running) = stage.turn(0).await;
    hear(Heard::Step(did("1", "edit_file", "running")));
    stage.send("Two").await;
    let pane = stage.pane("the queue", |pane| pane.queued.len() == 1).await;
    stage.act(Do::SendNow(pane.id));
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(!*running.stopped.lock().unwrap());
    hear(Heard::Step(did("1", "edit_file", "done")));
    stage.until("the stop", |_| running.stopped.lock().unwrap().then_some(())).await;
    hear(Heard::Ended(End { stopped: true, ..End::default() }));
    let (turn, ..) = stage.turn(1).await;
    assert!(turn.text.starts_with("(The user sent this while you were still working on their previous request"));
    assert_eq!(stage.saved_all(3).await[2].1, "Two");
}

#[tokio::test]
async fn it_asks_before_it_edits_and_can_be_allowed_to_go_on() {
    let stage = Stage::open("ours").await;
    stage.send("Fix it").await;
    let (_, hear, running) = stage.turn(0).await;
    let ask = |id: &str| {
        let (reply, answer) = oneshot::channel();
        hear(Heard::Approve(did(id, "edit_file", "pending_approval"), reply));
        answer
    };
    let first = ask("1");
    let pane = stage.pane("the question", |pane| pane.asked.len() == 1).await;
    assert_eq!((pane.asked[0].title.as_str(), pane.asked[0].edit), ("Edit cart.ts?", true));
    stage.act(Do::Decide { pane: pane.id.clone(), id: pane.asked[0].id.clone(), yes: false, always: false });
    assert!(!first.await.unwrap());
    let second = ask("2");
    let pane = stage.pane("the second question", |pane| pane.asked.first().is_some_and(|card| card.id == "2")).await;
    stage.act(Do::AllowEdits { pane: pane.id.clone(), id: pane.asked[0].id.clone() });
    assert!(second.await.unwrap() && ask("3").await.unwrap());
    let fourth = ask("4");
    drop(fourth);
    stage.act(Do::PickMode { pane: pane.id.clone(), mode: "plan".into() });
    stage.act(Do::Stop(pane.id));
    stage.until("the stop", |_| running.stopped.lock().unwrap().then_some(())).await;
    assert_eq!(*running.mode.lock().unwrap(), "plan");
    hear(Heard::Text("late words".into()));
    hear(Heard::Ended(End { stopped: true, ..End::default() }));
    assert_eq!(stage.saved_all(2).await[1].1, "_Stopped._");
}

#[tokio::test]
async fn a_limit_keeps_the_work_and_offers_to_go_on() {
    let stage = Stage::open(CLAUDE).await;
    stage.send("One").await;
    let (_, hear, _) = stage.turn(0).await;
    hear(Heard::Text("Half.".into()));
    let lifts = when::now() + 3_600_000.0;
    hear(Heard::Ended(End { error: Some("You've hit your usage limit".into()), resets_at: Some(lifts), ..End::default() }));
    let pane = stage.pane("the limit", |pane| pane.limit.is_some() && pane.turns.len() == 2 && pane.live.is_empty()).await;
    assert_eq!(pane.limit.unwrap().lifts, Some(lifts));
    assert!(stage.saved()[1].1.starts_with("Half.\n\n> **This turn stopped before finishing.** You reached a usage limit."));
    stage.act(Do::Later { pane: pane.id.clone(), at: lifts });
    let pane = stage.pane("the wait", |pane| pane.limit.is_none() && pane.scheduled.len() == 1).await;
    assert!(pane.scheduled[0].at == lifts && pane.scheduled[0].said.ends_with(turns::GO_ON));
    // The time has come.
    stage.world.queue.lock().unwrap()[0]["fireAt"] = json!(1.0);
    stage.event(Event::Engine("schedule-due".into(), Json::Null));
    assert_eq!(stage.turn(1).await.0.text.lines().last(), Some(turns::GO_ON));
    assert!(stage.pane("the next turn", |pane| pane.scheduled.is_empty()).await.busy);
    assert!(stage.world.queue.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_edit_replaces_what_came_after_and_a_fork_leaves_it() {
    let stage = Stage::open("ours").await;
    for (at, (said, reply)) in [("One", "1"), ("Two", "2")].into_iter().enumerate() {
        stage.send(said).await;
        let (_, hear, _) = stage.turn(at).await;
        hear(Heard::Text(reply.into()));
        hear(done());
        stage.pane("the reply", |pane| !pane.busy && pane.turns.len() == at * 2 + 2).await;
    }
    let pane = stage.pane("the thread", |pane| !pane.chat.is_empty()).await;
    stage.act(Do::Fork { chat: pane.chat.clone(), message: pane.turns[1].id.clone() });
    let fork = stage.pane("the fork", |other| other.chat != pane.chat && other.turns.len() == 2).await;
    assert_eq!((fork.project.as_str(), fork.composer.model.as_str()), (pane.project.as_str(), "ours"));
    stage.act(Do::Open(pane.chat.clone()));
    stage.pane("the first thread", |one| one.chat == pane.chat).await;
    stage.act(Do::Edit { chat: pane.chat.clone(), message: pane.turns[2].id.clone(), text: "Three".into() });
    let (turn, ..) = stage.turn(2).await;
    assert_eq!((turn.text.as_str(), turn.history), ("Three", vec![(true, "One".into()), (false, "1".into())]));
    stage.pane("only the new one", |one| one.busy && one.turns.len() + one.live.len() == 4).await;
}

#[tokio::test]
async fn what_could_not_be_saved_stays_and_goes_with_the_next_message() {
    let stage = Stage::open("ours").await;
    stage.send("One").await;
    let (_, hear, _) = stage.turn(0).await;
    stage.saved_all(1).await;
    *stage.world.offline.lock().unwrap() = true;
    hear(Heard::Step(did("1", "edit_file", "done")));
    hear(Heard::Text("Lost?".into()));
    hear(done());
    let pane = stage.pane("the problem", |pane| !pane.busy && !pane.problem.is_empty()).await;
    assert_eq!(pane.live.len(), 1);
    *stage.world.offline.lock().unwrap() = false;
    stage.send("Two").await;
    stage.turn(1).await;
    let saved = stage.saved_all(3).await;
    assert!(saved[1].1.ends_with("Lost?") && saved[2].1 == "Two");
}

#[tokio::test]
async fn nothing_goes_out_without_a_model_and_your_words_stay() {
    let stage = Stage::open("cli:gone:x").await;
    stage.send("Hello").await;
    let pane = stage.pane("the problem", |pane| !pane.problem.is_empty()).await;
    assert_eq!((pane.composer.draft.as_str(), pane.composer.draft_at), ("Hello", 1));
    assert!(stage.world.changes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn words_you_did_not_send_wait_in_their_own_thread() {
    let stage = Stage::open("cli:gone:x").await;
    // These come back, and leave once they are sent.
    stage.send("Hello").await;
    let pane = stage.pane("the words", |pane| pane.composer.draft == "Hello").await.id;
    stage.act(Do::PickModel { pane: pane.clone(), model: "ours".into() });
    stage.send("Hello there").await;
    let first = stage.pane("the thread", |pane| !pane.chat.is_empty() && pane.composer.draft.is_empty()).await.chat;
    stage.act(Do::Typed { pane: pane.clone(), text: "And then".into() });
    stage.act(Do::Start("-".into()));
    stage.pane("a new thread", |pane| pane.chat.is_empty() && pane.composer.draft.is_empty()).await;
    stage.act(Do::Open(first));
    stage.pane("the words again", |pane| pane.composer.draft == "And then").await;
}

#[tokio::test]
async fn git_looks_once_at_a_time_however_much_changes() {
    let stage = Stage::open("ours").await;
    let root = stage.folder.to_string_lossy().to_string();
    stage.until("the first look", |world| (world.looks.load(Ordering::Relaxed) > 0).then_some(())).await;
    let before = stage.world.looks.load(Ordering::Relaxed);
    for _ in 0..50 { stage.event(Event::Engine("project-changed".into(), json!({ "root": root, "paths": ["cart.ts"] }))); }
    tokio::time::sleep(GIT_REST * 3).await;
    // One more when the pause is over, for whatever changed meanwhile.
    assert_eq!(stage.world.looks.load(Ordering::Relaxed), before + 1);
}

#[tokio::test]
async fn a_thread_opens_from_its_copy_before_your_account_answers() {
    let store = crate::storage::Store::in_memory().unwrap();
    let copies = |user: &str| Copies { store: store.clone(), user: user.into() };
    {
        let stage = Stage::open("ours").await;
        stage.event(Event::SignedIn(copies("sam")));
        stage.send("One").await;
        let (_, hear, _) = stage.turn(0).await;
        hear(Heard::Text("First.".into()));
        hear(done());
        stage.pane("the reply", |pane| !pane.busy && pane.live.is_empty() && pane.turns.len() == 2).await;
    }
    let chat = store.copy::<Vec<crate::backend::Chat>>("sam", KEPT_THREADS).unwrap()[0].id.clone();
    // No account answers here.
    let world = Arc::new(World::default());
    let (work, tell, events) = Work::new(Arc::new(Window(world.clone())), Shelf::open(Arc::new(Memory::default())), Arc::new(|_| unreachable!()));
    tokio::spawn(work.run(events));
    tell.send(Event::SignedIn(copies("sam"))).ok().unwrap();
    tell.send(Event::Do(Do::Open(chat))).ok().unwrap();
    let stage = Stage { world, tell, folder: std::env::temp_dir().join(format!("kontinue-copy-{:x}", rand::random::<u64>())) };
    let pane = stage.pane("the copy", |pane| !pane.loading && pane.turns.len() == 2).await;
    assert!(pane.turns[1].parts.contains(&Part::Words("First.".into())));
}

#[tokio::test]
async fn your_phone_starts_a_thread_answers_it_and_stops_it() {
    let stage = Stage::open("ours").await;
    let project = stage.until("the project", |world| world.sidebar.lock().unwrap().rows.iter().find(|row| row.kind == RowKind::Project).map(|row| row.id.clone())).await;
    stage.world.chats.lock().unwrap().push(json!({ "_id": "far", "title": "From my phone", "updatedAt": when::now() }));
    stage.world.tell();
    stage.event(Event::Remote(remote::News::On(true)));
    let told = |what: &'static str, wanted: fn(&Json) -> bool| move |world: &World| world.remote.lock().unwrap().iter().rev().find(|(name, fields)| name == what && wanted(fields)).map(|(_, fields)| fields.clone());
    let me = stage.until("this computer", told("registerDevice", |_| true)).await;
    assert_eq!((&me["enabled"], &me["name"]), (&json!(true), &json!("Test")));
    stage.until("the threads", told("syncWorkspace", |fields| fields["chats"][0]["chatId"] == "far")).await;

    let soon = when::now() + 60_000.0;
    let ask = |commands: Json| {
        *stage.world.host.lock().unwrap() = json!({ "enabled": true, "commands": commands, "watchers": [{ "chatId": "far", "until": soon }] });
        stage.world.tell();
    };
    // Full access can't be asked for from afar.
    ask(json!([
        { "id": "late", "kind": "send", "chatId": "far", "text": "Too late", "expiresAt": 1.0 },
        { "id": "one", "kind": "send", "chatId": "far", "newChat": true, "projectKey": project, "text": "Fix the cart", "modelId": "ours", "mode": "full_access", "expiresAt": soon },
    ]));
    let (turn, hear, running) = stage.turn(0).await;
    assert!(turn.text.contains("Fix the cart") && turn.mode == "supervised" && turn.root.is_some());
    let done = |id: &str| { let id = id.to_string(); move |world: &World| world.remote.lock().unwrap().iter().find(|(name, fields)| name == "completeCommand" && fields["commandId"] == id.as_str()).map(|(_, fields)| fields.clone()) };
    assert_eq!(stage.until("the late one", done("late")).await["error"], "It reached your computer too late.");
    assert_eq!(stage.until("the first one", done("one")).await["ok"], true);

    hear(Heard::Text("Looking at the cart".into()));
    let (reply, answer) = oneshot::channel();
    hear(Heard::Approve(did("7", "edit_file", "pending_approval"), reply));
    let waits = stage.until("the question", told("publishRun", |fields| fields["status"] == "awaiting")).await;
    assert_eq!((&waits["pending"][0]["title"], &waits["text"]), (&json!("Kode wants to edit cart.ts"), &json!("Looking at the cart")));
    assert_eq!(waits["notify"]["title"], "Kode needs your OK");

    // The same list comes again, and nothing in it is done twice.
    ask(json!([{ "id": "one", "kind": "send", "chatId": "far", "text": "Fix the cart", "expiresAt": soon }, { "id": "yes", "kind": "approve", "chatId": "far", "stepId": "7", "approved": true, "expiresAt": soon }]));
    assert!(answer.await.unwrap());
    ask(json!([{ "id": "again", "kind": "approve", "chatId": "far", "stepId": "7", "approved": true, "expiresAt": soon }]));
    assert_eq!(stage.until("the second yes", done("again")).await["error"], "That request isn't waiting anymore.");
    assert_eq!(stage.world.turns.lock().unwrap().len(), 1);

    ask(json!([{ "id": "stop", "kind": "stop", "chatId": "far", "expiresAt": soon }]));
    stage.until("the stop", |_| running.stopped.lock().unwrap().then_some(())).await;
    hear(Heard::Ended(End { stopped: true, ..End::default() }));
    let over = stage.until("the end", told("publishRun", |fields| fields["status"] == "idle")).await;
    assert_eq!((&over["pending"], &over["notify"]["title"]), (&json!([]), &json!("Kode finished")));
}

#[tokio::test]
async fn nothing_leaves_this_computer_while_remote_control_is_off() {
    let stage = Stage::open("ours").await;
    stage.event(Event::Remote(remote::News::On(false)));
    stage.send("Fix it").await;
    let (_, hear, _) = stage.turn(0).await;
    hear(Heard::Text("Working".into()));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    hear(done());
    assert!(stage.world.remote.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_reply_says_what_it_changed_and_can_be_taken_back_with_the_code() {
    let stage = Stage::open(CLAUDE).await;
    let change = around::Change { path: "cart.ts".into(), additions: 3, deletions: 1 };
    *stage.world.changed.lock().unwrap() = vec![change.clone()];
    stage.send("Fix it").await;
    let (_, hear, _) = stage.turn(0).await;
    hear(Heard::Step(did("1", "edit_file", "done")));
    hear(Heard::Text("Fixed.".into()));
    hear(done());
    let pane = stage.pane("what changed", |pane| !pane.busy && pane.turns.len() == 2 && !pane.turns[1].changes.is_empty()).await;
    assert_eq!((pane.turns[0].changes.len(), &pane.turns[1].changes[0]), (0, &change));
    assert_eq!(*stage.world.touched.lock().unwrap(), [stage.folder.to_string_lossy()]);
    assert_eq!(*stage.world.linked.lock().unwrap(), [(CLAUDE.to_string(), 1, stage.saved()[1].1.clone())]);
    // Your own agents run your hooks themselves.
    assert!(stage.world.hooks.lock().unwrap().is_empty());

    *stage.world.plan.lock().unwrap() = around::Restore { restored: vec!["cart.ts".into()], removed: vec!["new.ts".into()] };
    stage.act(Do::Rewind { chat: pane.chat.clone(), message: pane.turns[1].id.clone() });
    let asked = stage.until("the question", |world| world.asked.lock().unwrap().first().cloned()).await;
    assert_eq!(asked.files, [("cart.ts".to_string(), false), ("new.ts".to_string(), true)]);
    assert_eq!((stage.saved().len(), stage.world.restored.lock().unwrap().clone()), (2, vec![false]));
    stage.act(Do::GoBack { code: true });
    stage.until("it going back", |world| world.told.lock().unwrap().iter().any(|said| said == "Put 2 files back as they were before that message.").then_some(())).await;
    assert!(stage.saved().is_empty() && stage.world.restored.lock().unwrap().last() == Some(&true));
}

#[tokio::test]
async fn going_back_asks_nothing_when_no_file_changed() {
    let stage = Stage::open("ours").await;
    stage.send("One").await;
    let (_, hear, _) = stage.turn(0).await;
    hear(Heard::Text("Two.".into()));
    hear(done());
    let pane = stage.pane("the reply", |pane| !pane.busy && pane.turns.len() == 2).await;
    stage.act(Do::Rewind { chat: pane.chat.clone(), message: pane.turns[0].id.clone() });
    stage.until("an empty thread", |_| stage.saved().is_empty().then_some(())).await;
    assert!(stage.world.asked.lock().unwrap().is_empty() && !stage.world.restored.lock().unwrap().contains(&true));
}

#[tokio::test]
async fn plugins_hooks_run_around_our_own_models() {
    let stage = Stage::open("ours").await;
    stage.send("Hello").await;
    let (turn, hear, _) = stage.turn(0).await;
    assert!(turn.personal.contains("Say hi first."), "{}", turn.personal);
    hear(Heard::Text("Hi.".into()));
    hear(done());
    stage.pane("the reply", |pane| !pane.busy && pane.turns.len() == 2).await;
    assert_eq!(*stage.world.hooks.lock().unwrap(), ["SessionStart", "UserPromptSubmit", "Stop"]);
    *stage.world.blocked.lock().unwrap() = Some("no secrets".into());
    stage.send("My password is").await;
    stage.until("why it stopped", |_| stage.saved().last().filter(|(_, text)| text.contains("no secrets")).map(drop)).await;
    assert_eq!(stage.world.turns.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_thread_can_start_with_its_first_message() {
    let stage = Stage::open(CLAUDE).await;
    stage.pane("a new thread", |pane| pane.chat.is_empty()).await;
    stage.act(Do::StartNow { text: "Look at this".into(), files: vec![], model: Some("ours".into()), mode: "auto".into() });
    let (turn, hear, _) = stage.turn(0).await;
    assert_eq!((turn.model.as_str(), turn.mode.as_str(), turn.text.as_str()), ("ours", "auto", "Look at this"));
    hear(done());
    // The next new thread starts as you had it.
    let chat = stage.pane("the thread", |pane| !pane.busy && !pane.chat.is_empty()).await.chat;
    stage.act(Do::Start(String::new()));
    stage.act(Do::Tell { chat, text: "And this".into() });
    assert_eq!(stage.turn(1).await.0.text, "And this");
    stage.pane("where you were", |pane| pane.chat.is_empty()).await;
}

#[tokio::test]
async fn only_threads_you_left_alone_are_archived() {
    let world = Arc::new(World::default());
    let crew = world.clone();
    let (mut work, ..) = Work::new(Arc::new(Window(world.clone())), Shelf::open(Arc::new(Memory::default())), Arc::new(move |_| Arc::new(Crew(crew.clone()))));
    work.chats = serde_json::from_value(json!([
        { "_id": "old", "title": "Old", "updatedAt": 5.0 }, { "_id": "pinned", "title": "Pinned", "updatedAt": 5.0, "pinnedAt": 1.0 },
        { "_id": "gone", "title": "Gone", "updatedAt": 5.0, "archived": true }, { "_id": "open", "title": "Open", "updatedAt": 5.0 }, { "_id": "new", "title": "New", "updatedAt": 50.0 },
    ])).unwrap();
    work.panes.show_thread("open", |_| false);
    assert_eq!(work.left_alone_since(10.0), ["old"]);
}
