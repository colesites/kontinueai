// The whole app without a window: a pretend database and web server, and the
// things the window was told to show.

use std::sync::Mutex;

use convex::Value;
use serde_json::{Value as Json, json};

use super::*;
use crate::backend::Heard;
use crate::test_server::Server;

#[derive(Default)]
struct Seen(Mutex<Vec<Update>>);

impl View for Seen {
    fn show(&self, update: Update) {
        self.0.lock().unwrap().push(update);
    }
}

type Listener = (&'static str, Option<String>, Heard);

/// Keeps messages in memory and tells its listeners, like Convex does.
#[derive(Default, Clone)]
struct Pretend {
    messages: Arc<Mutex<Vec<(String, Json)>>>,
    chats: Arc<Mutex<Vec<Json>>>,
    changes: Arc<Mutex<Vec<String>>>,
    listeners: Arc<Mutex<Vec<Listener>>>,
    research: Arc<Mutex<Json>>,
    refuse_messages: bool,
    acted: Arc<Mutex<Vec<Args>>>,
}

fn text(fields: &Args, key: &str) -> String {
    match fields.get(key) {
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

impl Pretend {
    fn answer(&self, query: &str, chat: Option<&String>) -> Json {
        match query {
            "users:getCurrentUser" => json!({ "_id": "u" }),
            "webResearch:getUsage" => json!({ "searches": { "used": 3.0, "limit": 20.0 }, "credits": { "used": 1.0, "limit": 9.0 } }),
            "projects:listProjects" => json!([{ "_id": "p", "name": "Trip" }]),
            "tasks:listTasks" => json!([]),
            "users:getPersonalization" => json!({ "name": "Amy", "about": "", "instructions": "", "style": "default", "updatedAt": 1.0 }),
            "memories:listKodeMemories" => json!([{ "_id": "m", "content": "Likes tea", "type": "preference", "scope": null, "pinned": false, "manuallySaved": true, "savedBy": "user", "updatedAt": 1.0 }]),
            "webResearchRuns:forChat" => self.research.lock().unwrap().clone(),
            "chats:getUserChats" => Json::Array(self.chats.lock().unwrap().clone()),
            _ => self.messages.lock().unwrap().iter().filter(|(of, _)| Some(of) == chat).map(|(_, message)| message.clone()).collect(),
        }
    }

    fn tell(&self) {
        for (query, chat, heard) in self.listeners.lock().unwrap().iter() {
            heard(Ok(self.answer(query, chat.as_ref())));
        }
    }
}

impl Data for Pretend {
    fn follow(&self, query: &'static str, args: Args, heard: Heard) -> JoinHandle<()> {
        let chat = args.contains_key("chatId").then(|| text(&args, "chatId"));
        heard(Ok(self.answer(query, chat.as_ref())));
        self.listeners.lock().unwrap().push((query, chat, heard));
        tokio::spawn(async {})
    }

    fn change(&self, mutation: &'static str, args: Args) -> BoxFuture<'static, Result<Json>> {
        self.changes.lock().unwrap().push(mutation.to_string());
        if self.refuse_messages && mutation == "messages:addMessage" {
            return Box::pin(async { Err(anyhow::anyhow!("Not allowed.")) });
        }
        match mutation {
            "chats:createChat" => self.chats.lock().unwrap().push(json!({ "_id": "new", "title": text(&args, "title"), "updatedAt": 9.0 })),
            "chats:deleteChat" => self.chats.lock().unwrap().retain(|chat| chat["_id"] != text(&args, "chatId").as_str()),
            "messages:addMessage" => {
                let mut messages = self.messages.lock().unwrap();
                let id = format!("m{}", messages.len());
                let sources = if args.contains_key("sources") { json!([{ "title": "T", "url": "https://t.dev" }]) } else { json!([]) };
                let message = json!({ "_id": id, "role": text(&args, "role"), "content": text(&args, "content"), "metadata": { "sources": sources } });
                messages.push((text(&args, "chatId"), message));
            }
            "messages:deleteMessagesAfter" => {
                let mut messages = self.messages.lock().unwrap();
                let at = messages.iter().position(|(_, message)| message["_id"] == text(&args, "messageId").as_str()).unwrap();
                messages.truncate(at + usize::from(args["inclusive"] != Value::Boolean(true)));
            }
            "webResearchRuns:cancel" => self.research.lock().unwrap()["status"] = json!("cancelled"),
            _ => {}
        }
        self.tell();
        Box::pin(async { Ok(json!("new")) })
    }

    fn act(&self, _: &'static str, args: Args) -> BoxFuture<'static, Result<Json>> {
        self.acted.lock().unwrap().push(args);
        Box::pin(async { Ok(json!(null)) })
    }
}

fn message(chat: &str, id: &str, role: &str, content: &str) -> (String, Json) {
    (chat.into(), json!({ "_id": id, "role": role, "content": content }))
}

const SAID: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\" you\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";

struct Stage {
    seen: Arc<Seen>,
    tell: UnboundedSender<Event>,
    data: Pretend,
    server: Server,
    store: Store,
}

impl Stage {
    async fn open(data: Pretend, chat: (u16, &'static str)) -> Self {
        let server = Server::with(move |request| {
            let body = |body: Json| (200, "", body.to_string());
            Some(if request.starts_with("GET /v1/client") {
                body(json!({ "response": { "sessions": [{ "id": "s", "status": "active", "user": { "id": "u", "first_name": "Amy", "email_addresses": [] } }] } }))
            } else if request.contains("/tokens") {
                body(json!({ "jwt": "h.eyJleHAiOjk5OTk5OTk5OTl9.s" }))
            } else if request.starts_with("GET /api/desktop/models") {
                body(json!({ "plan": "free", "defaultModel": "k/base", "models": [{ "id": "k/base", "name": "Base", "provider": "k", "included": true }, { "id": "k/big", "name": "Big", "provider": "k" }] }))
            } else if request.starts_with("POST /api/research/search") {
                let forced = request.contains("forced");
                body(if forced { json!({ "searched": true, "kind": "search", "context": "WEB RESULTS", "sources": [{ "title": "T", "url": "https://t.dev" }] }) } else { json!({ "searched": false }) })
            } else if request.starts_with("POST /api/desktop/chat") {
                (chat.0, "", chat.1.to_string())
            } else {
                body(json!({}))
            })
        })
        .await;
        let http = reqwest::Client::new();
        let clerk = Arc::new(Clerk::for_tests(http.clone(), &server.url).await);
        let api = Api::new(http, &server.url, clerk.clone());
        let seen = Arc::new(Seen::default());
        let store = Store::in_memory().unwrap();
        let shared: Arc<dyn Data> = Arc::new(data.clone());
        let connect: Connect = Arc::new(move || {
            let shared = shared.clone();
            Box::pin(async move { Ok(shared) })
        });
        let (core, tell, events) = Core::new(seen.clone(), store.clone(), clerk, api, &server.url, connect);
        tokio::spawn(core.run(events));
        let stage = Self { seen, tell, data, server, store };
        stage.until("the models", |update| matches!(update, Update::Models(models) if models.chosen.is_some())).await;
        stage.until("the chats", |update| matches!(update, Update::Chats { loading: false, .. })).await;
        // Models and the database arrive apart; a question needs both.
        tokio::time::sleep(Duration::from_millis(50)).await;
        stage
    }

    fn send(&self, command: Command) {
        self.tell.send(Event::Do(command)).ok().unwrap();
    }

    async fn until(&self, what: &str, wanted: impl Fn(&Update) -> bool) -> Update {
        for _ in 0..500 {
            if let Some(update) = self.seen.0.lock().unwrap().iter().rev().find(|update| wanted(update)) {
                return update.clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never saw {what}; last was {:?}", self.seen.0.lock().unwrap().last());
    }

    fn forget(&self) {
        self.seen.0.lock().unwrap().clear();
    }

    /// The thread once the reply is done.
    async fn answered(&self, turns: usize) -> Thread {
        match self.until("the answer", |update| matches!(update, Update::Thread(thread) if !thread.busy && thread.turns.len() == turns)).await {
            Update::Thread(thread) => thread,
            _ => unreachable!(),
        }
    }

    fn asked(&self, path: &str) -> Vec<Json> {
        let requests = self.server.requests();
        requests.iter().filter(|request| request.starts_with(path)).map(|request| serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()).collect()
    }
}

#[tokio::test]
async fn a_first_message_makes_a_chat_and_both_sides_are_saved() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.forget();
    stage.send(Command::Send { text: " Hi there ".into(), web: true });
    let thread = stage.answered(2).await;
    assert_eq!((thread.chat.as_str(), thread.title.as_str()), ("new", "Hi there"));
    assert_eq!((thread.turns[0].text.as_str(), thread.turns[1].text.as_str()), ("Hi there", "Hello you"));
    assert_eq!(thread.turns[1].sources.len(), 1);
    let sent = &stage.asked("POST /api/desktop/chat")[0];
    assert!(sent["messages"][0]["content"].as_str().unwrap().contains("WEB RESULTS"));
    assert_eq!(sent["messages"].as_array().unwrap().len(), 2);
    // Your message shows at once, and never twice.
    for update in stage.seen.0.lock().unwrap().iter() {
        if let Update::Thread(thread) = update {
            assert!(thread.turns.iter().filter(|turn| turn.yours).count() <= 1);
        }
    }
}

#[tokio::test]
async fn a_failed_reply_says_so_in_the_chat() {
    let stage = Stage::open(Pretend::default(), (429, r#"{"error":{"code":"limit","message":"You've reached your plan's usage limit."}}"#)).await;
    stage.send(Command::Send { text: "Hi".into(), web: false });
    let thread = stage.answered(2).await;
    assert_eq!(thread.turns[1].text, "> Couldn't finish the reply from Base: You've reached your plan's usage limit.");
}

#[tokio::test]
async fn a_message_that_never_arrived_comes_back() {
    let stage = Stage::open(Pretend { refuse_messages: true, ..Pretend::default() }, (200, SAID)).await;
    stage.send(Command::Send { text: "Hi".into(), web: false });
    assert_eq!(stage.until("the text again", |update| matches!(update, Update::Restore(_))).await, Update::Restore("Hi".into()));
    assert!(stage.asked("POST /api/desktop/chat").is_empty());
    // And no empty chat stays behind.
    assert_eq!(stage.data.changes.lock().unwrap().last().unwrap(), "chats:deleteChat");
}

fn a_chat() -> Pretend {
    let data = Pretend::default();
    data.chats.lock().unwrap().push(json!({ "_id": "c", "title": "Old", "updatedAt": 1.0 }));
    data.messages.lock().unwrap().extend([message("c", "a", "user", "one"), message("c", "b", "assistant", "1"), message("c", "c", "user", "two"), message("c", "d", "assistant", "2")]);
    data
}

#[tokio::test]
async fn answering_again_replaces_only_the_last_reply() {
    let stage = Stage::open(a_chat(), (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    stage.answered(4).await;
    stage.forget();
    stage.send(Command::Regenerate);
    let thread = stage.answered(4).await;
    let said: Vec<&str> = thread.turns.iter().map(|turn| turn.text.as_str()).collect();
    assert_eq!(said, ["one", "1", "two", "Hello you"]);
    let sent = &stage.asked("POST /api/desktop/chat")[0]["messages"];
    assert_eq!((sent.as_array().unwrap().len(), &sent[3]["content"]), (4, &json!("two")));
}

#[tokio::test]
async fn editing_a_message_asks_again_from_there() {
    let stage = Stage::open(a_chat(), (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    stage.answered(4).await;
    stage.send(Command::Edit { message: "a".into(), text: "uno".into() });
    let thread = stage.answered(2).await;
    assert_eq!((thread.turns[0].text.as_str(), thread.turns[1].text.as_str()), ("uno", "Hello you"));
}

#[tokio::test]
async fn long_chats_open_at_the_end() {
    let data = a_chat();
    data.messages.lock().unwrap().extend((0..PAGE).map(|n| message("c", &format!("x{n}"), "user", "more")));
    let stage = Stage::open(data, (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    assert!(stage.answered(PAGE).await.earlier);
    stage.send(Command::Earlier);
    assert!(!stage.answered(PAGE + 4).await.earlier);
}

#[tokio::test]
async fn models_outside_the_plan_cannot_be_picked() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::PickModel("k/big".into()));
    stage.send(Command::Send { text: "Hi".into(), web: false });
    stage.answered(2).await;
    assert_eq!(stage.asked("POST /api/desktop/chat")[0]["model"], "k/base");
}

#[tokio::test]
async fn signing_out_leaves_nothing_behind() {
    let stage = Stage::open(a_chat(), (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    stage.answered(4).await;
    assert!(stage.store.copy::<Json>("u", "messages:c").is_some());
    stage.forget();
    stage.send(Command::SignOut);
    stage.until("the sign-in screen", |update| matches!(update, Update::Gate(Gate::Out { .. }))).await;
    stage.data.tell();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(stage.store.copy::<Json>("u", "messages:c").is_none() && stage.store.copy::<Json>("u", "chats").is_none());
    let last_chats = stage.seen.0.lock().unwrap().iter().rev().find_map(|update| if let Update::Chats { list, .. } = update { Some(list.len()) } else { None });
    assert_eq!(last_chats, Some(0));
}

#[tokio::test]
async fn research_is_followed_and_can_be_stopped() {
    let stage = Stage::open(a_chat(), (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    stage.answered(4).await;
    stage.send(Command::Research("Why?".into()));
    stage.until("the start", |update| matches!(update, Update::Live(Some(turn)) if turn.status.starts_with("Starting"))).await;
    *stage.data.research.lock().unwrap() = json!({ "_id": "r", "query": "Why?", "status": "running", "searches": 4.0, "createdAt": 1.0 });
    stage.data.tell();
    stage.until("the progress", |update| matches!(update, Update::Live(Some(turn)) if turn.status.contains("4 searches"))).await;
    assert_eq!(stage.asked("POST /api/research/runs")[0]["chatId"], "c");
    stage.forget();
    stage.send(Command::Stop);
    stage.until("the stop", |update| matches!(update, Update::Live(Some(turn)) if turn.text.contains("stopped"))).await;
    assert!(!stage.answered(4).await.busy);
}

#[tokio::test]
async fn attached_files_go_to_the_model_and_only_their_names_are_saved() {
    let file = std::env::temp_dir().join(format!("kontinue-core-{}.txt", std::process::id()));
    std::fs::write(&file, "SECRET PLAN").unwrap();
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::Attach(vec![file.clone()]));
    stage.until("the file", |update| matches!(update, Update::Attachments(files) if files.len() == 1)).await;
    stage.send(Command::Send { text: "Read this".into(), web: false });
    let thread = stage.answered(2).await;
    assert!(thread.turns[0].text.contains("[Attached: kontinue-core-") && !thread.turns[0].text.contains("SECRET"));
    assert!(stage.asked("POST /api/desktop/chat")[0]["messages"][1]["content"].as_str().unwrap().contains("SECRET PLAN"));
    stage.until("no files left", |update| matches!(update, Update::Attachments(files) if files.is_empty())).await;
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn pictures_stay_when_the_model_cannot_see() {
    let file = std::env::temp_dir().join(format!("kontinue-core-{}.png", std::process::id()));
    std::fs::write(&file, attachments::dot()).unwrap();
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::Attach(vec![file.clone()]));
    stage.until("the picture", |update| matches!(update, Update::Attachments(files) if files.len() == 1)).await;
    stage.send(Command::Send { text: "Look".into(), web: false });
    stage.until("the reason", |update| matches!(update, Update::Notice(text) if text.contains("can't see pictures"))).await;
    stage.until("the text again", |update| *update == Update::Restore("Look".into())).await;
    std::fs::remove_file(file).unwrap();
}

#[tokio::test]
async fn a_shared_link_opens_at_once_and_the_server_fills_it() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::Import("not a link".into()));
    stage.until("the reason", |update| *update == Update::Import("That isn't a link.".into())).await;
    stage.send(Command::Import("chatgpt.com/share/1".into()));
    let thread = stage.until("the import", |update| matches!(update, Update::Thread(thread) if thread.importing.is_some())).await;
    assert!(matches!(thread, Update::Thread(thread) if thread.chat == "new"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let acted = stage.data.acted.lock().unwrap();
    assert_eq!((text(&acted[0], "chatId"), text(&acted[0], "url")), ("new".into(), "https://chatgpt.com/share/1".into()));
}

#[tokio::test]
async fn rewinding_puts_the_message_back_in_the_composer() {
    let stage = Stage::open(a_chat(), (200, SAID)).await;
    stage.send(Command::Open("c".into()));
    stage.answered(4).await;
    stage.forget();
    stage.send(Command::Rewind("c".into()));
    stage.until("the text", |update| *update == Update::Restore("two".into())).await;
    assert_eq!(stage.answered(2).await.turns[1].text, "1");
}

#[tokio::test]
async fn a_chat_begun_in_a_project_is_filed_there() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::NewChat(Some("p".into())));
    stage.send(Command::Send { text: "Hi".into(), web: false });
    stage.answered(2).await;
    assert!(stage.data.changes.lock().unwrap().contains(&"projects:assignChatToProject".to_string()));
}

#[tokio::test]
async fn the_model_is_told_who_you_are_and_memory_can_be_left_out() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    stage.send(Command::Send { text: "Hi".into(), web: false });
    stage.answered(2).await;
    stage.send(Command::UseMemory(false));
    stage.send(Command::Send { text: "Again".into(), web: false });
    stage.answered(4).await;
    let told: Vec<_> = stage.asked("POST /api/desktop/chat").iter().map(|sent| sent["messages"][0]["content"].as_str().unwrap().to_string()).collect();
    assert!(told[0].contains("The user's name: Amy") && told[0].contains("- Likes tea"));
    assert!(told[1].contains("The user's name: Amy") && !told[1].contains("Likes tea"));
}

#[tokio::test]
async fn only_real_changes_to_personalization_are_saved() {
    let stage = Stage::open(Pretend::default(), (200, SAID)).await;
    let same = Personal { name: "Amy".into(), ..Personal::default() };
    stage.send(Command::SavePersonal(same.clone()));
    stage.send(Command::AddMemory("  likes TEA ".into()));
    stage.send(Command::SavePersonal(Personal { about: "Bakes".into(), ..same }));
    stage.send(Command::AddMemory("Bakes\nbread".into()));
    tokio::time::sleep(Duration::from_millis(100)).await;
    let saves = stage.data.changes.lock().unwrap().iter().filter(|change| *change == "users:setPersonalization").count();
    let acted = stage.data.acted.lock().unwrap();
    assert_eq!((saves, acted.len()), (1, 1));
    assert_eq!(text(&acted[0], "content"), "Bakes bread");
}
