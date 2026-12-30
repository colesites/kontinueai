// Development only: `KONTINUE_PREVIEW=folder cargo run` fills the window with
// example content, saves a picture of each screen, and quits. No account needed.

pub mod drive;
mod local;
mod work;

use std::path::PathBuf;
use std::time::Duration;

use slint::{ComponentHandle, Timer};

use crate::api::Source;
use crate::auth::Profile;
use crate::backend::{Allowance, Chat, Project, Usage};
use crate::core::{Gate, Models, Thread, Turn, Update};
use crate::models::{Catalogue, Model};
use crate::personal::{Memory, Personal};
use crate::tasks::Task;
use crate::ui::{App, MainWindow, Over, Page, Theme, apply};
use crate::when;

const REPLY: &str = "Use a **bounded channel**, so a slow reader slows the writer instead of filling memory. The [Tokio guide](https://tokio.rs) covers `mpsc` well.\n\n## The change\n\n1. Give the channel a size\n2. Await `send`\n   - it waits when the channel is full\n\n```rust\n// Holds 32 messages at most\nlet (tx, mut rx) = mpsc::channel::<String>(32);\n\nwhile let Some(line) = rx.recv().await {\n    println!(\"{line}\");\n}\n```\n\n| Channel | When full |\n|---|---|\n| `channel(32)` | the sender waits |\n| `unbounded_channel()` | memory grows |\n\n> A size of 32 is a guess. Measure it.";

fn chat(id: &str, title: &str, hours: f64, pinned: bool, project: Option<&str>, archived: bool) -> Chat {
    let at = when::now() - hours * 3_600_000.0;
    Chat { id: id.into(), title: title.into(), archived, pinned_at: pinned.then_some(1.0), last_message_at: Some(at), project_id: project.map(Into::into), updated_at: at, created_at: None, import_source: Default::default() }
}

fn fill(window: &MainWindow) {
    let profile = Profile { id: "u".into(), email: "sam@example.com".into(), name: "Sam Example".into(), image_url: String::new() };
    apply(window, Update::Gate(Gate::In(profile)));
    let list = vec![
        chat("0", "Channels in Tokio", 0.1, false, None, false),
        chat("1", "Trip to Lisbon", 50.0, true, None, false),
        chat("2", "A very long title that does not fit in the sidebar at all", 5.0, false, None, false),
        chat("3", "Tax questions", 200.0, false, None, false),
        chat("4", "Launch checklist", 3.0, false, Some("p"), false),
        chat("5", "Names we liked", 30.0, false, Some("p"), false),
        chat("6", "Old ideas", 900.0, false, None, true),
    ];
    let projects = vec![Project { id: "p".into(), name: "Launch".into(), description: None }, Project { id: "q".into(), name: "Home".into(), description: None }];
    apply(window, Update::Chats { list, projects, loading: false });
    let day = 86_400_000.0;
    let task = |id: &str, title: &str, due: Option<f64>, priority: &str, status: &str| Task { id: id.into(), title: title.into(), due_date: due.map(|days| when::day_start(when::now(), 0) + days * day), priority: priority.into(), status: status.into(), created_at: when::now(), ..Task::default() };
    let tasks = vec![
        task("a", "Send the invoice", Some(-1.0), "urgent", "todo"),
        task("b", "Book the train", Some(0.6), "medium", "in_progress"),
        Task { recurring: true, recurrence_rule: Some("FREQ=WEEKLY".into()), reminder_minutes_before: Some(15.0), description: Some("Ask about the invoice too.".into()), ..task("c", "Call Ada", Some(2.4), "high", "todo") },
        task("d", "Read about channels", None, "low", "todo"),
        task("e", "Water the plants", Some(-2.0), "medium", "done"),
    ];
    apply(window, Update::Tasks(Some(tasks)));
    let allowance = |used, limit| Allowance { used, limit };
    apply(window, Update::Usage(Usage { searches: allowance(3.0, 20.0), credits: allowance(41.0, 50.0), configured: true, capabilities: vec![crate::backend::Capability { id: "agent".into(), included: true, remaining: 4.0, ..Default::default() }] }));
    let model = |id: &str, name: &str, provider: &str, included| Model { id: id.into(), name: name.into(), provider: provider.into(), included, reasoning: true, ..Model::default() };
    let models = vec![model("k", "Example Base", "kontinue", true), model("a", "Claude Example", "anthropic", true), model("b", "Claude Example Large", "anthropic", false), model("c", "Example Fast", "openai", true), model("d", "Example Pro", "google", true), model("e", "Example Chat", "deepseek", true), model("f", "Example Reasoner", "deepseek", false), model("g", "Example Search", "perplexity", true)];
    apply(window, Update::Models(Models { chosen: Some(models[1].clone()), list: Catalogue { canvas: Vec::new(), plan: "free".into(), default_model: "a".into(), models, coding: Vec::new() }, reasoning: true, problem: String::new(), starred: vec!["a".into()] }));
    let at = when::now() - 400_000.0;
    let question = Turn { id: "1".into(), yours: true, at, text: "My Rust service runs out of memory when the log reader is slow. How do I fix the channel between them?".into(), ..Turn::default() };
    let source = |title: &str, url: &str| Source { title: title.into(), url: url.into(), snippet: None };
    let sources = vec![source("Channels | Tokio", "https://tokio.rs/tokio/tutorial/channels"), source("mpsc in tokio::sync", "https://docs.rs/tokio")];
    let answer = Turn { id: "2".into(), at, text: REPLY.into(), thinking: "The reader is slower than the writer.".into(), sources, ..Turn::default() };
    apply(window, Update::Thread(Thread { chat: "0".into(), title: "Channels in Tokio".into(), turns: vec![question, answer], ..Thread::default() }));
}

fn save(window: &MainWindow, file: PathBuf) -> anyhow::Result<()> {
    let picture = window.window().take_snapshot()?;
    let mut out = format!("P6\n{} {}\n255\n", picture.width(), picture.height()).into_bytes();
    out.extend(picture.as_slice().iter().flat_map(|pixel| [pixel.r, pixel.g, pixel.b]));
    Ok(std::fs::write(file, out)?)
}

type Step = (&'static str, fn(&MainWindow, &App));

fn at(app: &App, over: Over, x: f32, y: f32) {
    app.set_over_x(x);
    app.set_over_y(y);
    app.set_over(over);
}

/// Each picture is taken after its step, and the next step starts from there.
const STEPS: [Step; 22] = [
    ("sign-in", |window, _| apply(window, Update::Gate(Gate::Out { error: String::new() }))),
    ("start-dark", |window, app| {
        app.set_page(Page::Chat);
        app.global_theme(window, 2);
        fill(window);
        apply(window, Update::Thread(Thread::default()));
    }),
    ("work-dark", |window, app| {
        app.global_theme(window, 2);
        fill(window);
        work::fill(window);
        app.set_over_actions(true);
        app.set_page(Page::Work);
    }),
    ("work-light", |window, app| app.global_theme(window, 1)),
    ("work-changes", |window, app| {
        app.global_theme(window, 2);
        window.global::<crate::ui::Work>().set_panel_tab(crate::ui::PanelTab::Changes);
    }),
    ("chat-dark", |_, app| {
        app.set_over_actions(false);
        app.set_page(Page::Chat);
    }),
    ("chat-light", |window, app| app.global_theme(window, 1)),
    ("writing", |window, app| {
        apply(window, Update::Attachments(vec![("error-log.txt".into(), false, String::new()), ("screenshot.png".into(), true, String::new())]));
        app.set_draft("And what if the reader stops for good?\nA second line".into());
        app.set_web(true);
        apply(window, Update::Live(Some(Turn { status: "Searching the web".into(), live: true, ..Turn::default() })));
        apply(window, Update::Notice("Answered without the web. You've used all your searches for today.".into()));
    }),
    ("models", |window, app| {
        app.set_notice("".into());
        app.global_theme(window, 2);
        at(app, Over::Models, 1200.0, 780.0);
    }),
    ("account", |_, app| at(app, Over::Account, 50.0, 820.0)),
    ("row-menu", |_, app| {
        app.set_about_title("Trip to Lisbon".into());
        at(app, Over::Row, 320.0, 420.0);
    }),
    ("palette", |_, app| app.set_over(Over::Palette)),
    ("import", |_, app| app.set_over(Over::Import)),
    ("share", |_, app| app.set_over(Over::Share)),
    ("importing", |window, app| {
        app.set_over(Over::None);
        apply(window, Update::Live(None));
        apply(window, Update::Thread(Thread { chat: "9".into(), title: "Importing 42% · Fetching shared page".into(), importing: Some((42, "Fetching shared page".into())), ..Thread::default() }));
    }),
    ("settings", |_, app| app.set_page(Page::Settings)),
    ("personalization", |window, app| {
        let memory = |id: &str, content: &str, saved_by: Option<&str>| Memory { id: id.into(), content: content.into(), saved_by: saved_by.map(Into::into), ..Memory::default() };
        apply(window, Update::Personal(Personal { name: "Sam".into(), about: "I run a small bakery.".into(), style: "concise".into(), ..Personal::default() }));
        apply(window, Update::Memories(vec![memory("1", "Prefers metric units", Some("user")), memory("2", "Is planning a trip to Lisbon in May", None)], true));
        app.set_section("personalization".into());
    }),
    ("appearance", |_, app| app.set_section("appearance".into())),
    ("usage", |_, app| app.set_section("usage".into())),
    ("account-page", |_, app| app.set_section("account".into())),
    ("tasks", |_, app| app.set_page(Page::Tasks)),
    ("task", |window, app| {
        app.global_theme(window, 1);
        window.global::<kontinue_ui::Tasks>().set_tab(0);
        window.global::<kontinue_ui::Tasks>().invoke_select("c".into());
    }),
];

/// `github.json` in the test folder: `{ "pulls": [], "issues": [] }`.
pub fn github(_root: &str) -> Option<(Result<serde_json::Value, String>, Result<serde_json::Value, String>)> {
    let file = std::path::Path::new(&std::env::var_os("KONTINUE_DRIVE")?).join("github.json");
    let all: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    Some((Ok(all["pulls"].clone()), Ok(all["issues"].clone())))
}

trait Themed {
    fn global_theme(&self, window: &MainWindow, mode: i32);
}

impl Themed for App<'_> {
    fn global_theme(&self, window: &MainWindow, mode: i32) {
        window.global::<Theme>().set_mode(mode);
    }
}

pub fn start(window: &MainWindow, folder: PathBuf) {
    let weak = window.as_weak();
    let mut step = 0usize;
    let timer = Box::leak(Box::new(Timer::default()));
    timer.start(slint::TimerMode::Repeated, Duration::from_millis(600), move || {
        let Some(window) = weak.upgrade() else { return };
        if let Some((name, _)) = step.checked_sub(1).and_then(|done| STEPS.get(done))
            && let Err(error) = save(&window, folder.join(format!("{name}.ppm")))
        {
            tracing::error!(%error, "no picture");
        }
        match STEPS.get(step) {
            Some((_, go)) => go(&window, &window.global::<App>()),
            None => drop(slint::quit_event_loop()),
        }
        step += 1;
    });
}
