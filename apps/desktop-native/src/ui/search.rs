// Search: threads, chats, what was said in them, files, code and commands from
// one box, with a look at each before it opens. What is in memory answers at
// once; the disk and your account answer a moment later, into the same list.

use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

use kontinue_ui::{Find, FindCode, FindFact, FindKind, FindLook, FindRow, FindSaid, FindScope};
use serde_json::Value;
use slint::{ComponentHandle, Global as _, Image, Timer, TimerMode};

use super::{App, Icons, MainWindow, Over, Page, SHOWN, kept, model, places, quick, shortcuts, styled, work::DESK};
use crate::core::Command;
use crate::side::tree;
use crate::storage::Store;
use crate::work::Do;
use crate::{highlight, prefs, when};

const RECENT: &str = "search-recent";
/// Rows of a kind among all kinds, and when it is the only one.
const FEW: usize = 5;
const MANY: usize = 60;
/// Lines of code before and after the one that was found.
const AROUND: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope { All, Threads, Chats, Said, Files, Code, Commands }
const SCOPES: [(Scope, &str); 7] = [(Scope::All, "All"), (Scope::Threads, "Threads"), (Scope::Chats, "Chats"), (Scope::Said, "Messages"), (Scope::Files, "Files"), (Scope::Code, "Code"), (Scope::Commands, "Commands")];

#[derive(Debug, Clone, PartialEq)]
enum Act {
    Thread { id: String, beside: bool },
    Chat(String),
    NewIn(String),
    File { root: String, path: String, line: usize, beside: bool },
    Go(Page),
    Open(Over),
    Settings(&'static str),
    Theme(i32),
    /// One of the shortcuts' commands.
    Run(&'static str),
    Browse(String),
    Ask(String),
    AskChat(String),
    /// One that is open.
    Tab(String),
    Words(String),
}

/// What the side shows of a hit.
#[derive(Debug, Clone, PartialEq)]
enum Subject { Nothing, Words { about: String }, Thread { id: String, chat: bool }, File { root: String, path: String, line: usize } }

#[derive(Debug, Clone)]
struct Hit {
    score: f64,
    title: String,
    /// Under it: where it was said, or the line of code.
    line: String,
    code: bool,
    note: String,
    keys: String,
    /// A logo's name, or an icon's.
    logo: String,
    icon: &'static str,
    mood: kontinue_ui::Mood,
    act: Act,
    too: Option<Act>,
    does: (&'static str, &'static str),
    look: Subject,
}

impl Default for Hit {
    fn default() -> Self {
        Self { score: 0.0, title: String::new(), line: String::new(), code: false, note: String::new(), keys: String::new(), logo: String::new(), icon: "command", mood: kontinue_ui::Mood::None, act: Act::Go(Page::Work), too: None, does: ("Open", ""), look: Subject::Nothing }
    }
}

#[derive(Default)]
struct State {
    store: Option<Store>,
    user: String,
    words: String,
    scope: usize,
    /// What each row is; a heading is None.
    rows: Vec<Option<Hit>>,
    said: Vec<Hit>,
    code: Vec<Hit>,
    online: Vec<Hit>,
    /// The search, and the look, that answers are still for.
    asked: u64,
    looked: u64,
    waiting: usize,
    /// You chose a row yourself, so new results leave it alone.
    chosen: Option<Act>,
    /// What the menu behind the plus shows.
    few: Vec<Hit>,
    send: Option<std::rc::Rc<dyn Fn(Command)>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static SOON: Timer = Timer::default();
    static LOOK: Timer = Timer::default();
}

/// How well a title fits; None when it doesn't have every word.
fn fit(title: &str, words: &str) -> Option<f64> {
    let (title, words) = (title.to_lowercase(), words.trim().to_lowercase());
    if words.is_empty() { return Some(0.0) }
    let starts = |part: &str| title.split(|letter: char| !letter.is_alphanumeric()).any(|word| word.starts_with(part));
    let score = if title == words { 100.0 }
        else if title.starts_with(&words) { 84.0 }
        else if title.contains(&words) { if starts(words.split_whitespace().next().unwrap_or_default()) { 66.0 } else { 44.0 } }
        else if words.split_whitespace().all(&starts) { 40.0 }
        else if words.split_whitespace().all(|word| title.contains(word)) { 24.0 }
        else { return None };
    Some(score - title.chars().count().min(200) as f64 * 0.04)
}

/// Where `part` is in `text`, whatever the case.
fn place(text: &str, part: &str) -> Option<(usize, usize)> {
    let part: Vec<char> = part.chars().flat_map(char::to_lowercase).collect();
    if part.is_empty() { return None }
    let letters: Vec<(usize, char)> = text.char_indices().flat_map(|(at, letter)| letter.to_lowercase().map(move |low| (at, low))).collect();
    let at = letters.windows(part.len()).position(|some| some.iter().map(|one| one.1).eq(part.iter().copied()))?;
    let end = letters.get(at + part.len()).map_or(text.len(), |one| one.0);
    Some((letters[at].0, end)).filter(|(from, to)| to > from)
}

/// The text in three parts: before what you typed, that, and after it.
fn cut(text: &str, words: &str, before: usize) -> [String; 3] {
    let words = words.trim();
    let hit = place(text, words).or_else(|| words.split_whitespace().max_by_key(|word| word.len()).and_then(|word| place(text, word)));
    let Some((from, to)) = hit else { return [String::new(), String::new(), text.into()] };
    let mut start = text[..from].to_string();
    if start.chars().count() > before {
        let keep: String = start.chars().skip(start.chars().count() - before).collect();
        start = format!("…{}", keep.split_once(' ').map_or(keep.as_str(), |(_, rest)| rest));
    }
    [start, text[from..to].into(), text[to..].into()]
}

fn one_line(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ") }

/// An address someone typed: a site, or a server on this computer.
fn address(words: &str) -> Option<String> {
    let words = words.trim();
    if words.contains(char::is_whitespace) { return None }
    if words.starts_with("http://") || words.starts_with("https://") { return Some(words.into()) }
    let host = words.split(['/', '?']).next()?;
    let (name, port) = host.split_once(':').map_or((host, None), |(name, port)| (name, Some(port)));
    if name == "localhost" || name.parse::<std::net::Ipv4Addr>().is_ok() || (name.is_empty() && port.is_some_and(|port| port.len() > 1 && port.parse::<u16>().is_ok())) {
        return Some(format!("http://{}", if name.is_empty() { format!("localhost{words}") } else { words.into() }));
    }
    let end = name.rsplit('.').next()?;
    let known = ["com", "org", "net", "dev", "app", "io", "ai", "co", "so", "sh", "me"].contains(&end);
    (known && name.contains('.') && port.is_none_or(|port| port.parse::<u16>().is_ok())).then(|| format!("https://{words}"))
}

fn now_words() -> String { STATE.with_borrow(|state| state.words.clone()) }

// ── What is known already ───────────────────────────────────────────────────

fn threads(words: &str) -> Vec<Hit> {
    DESK.with_borrow(|desk| {
        let at = |id: &str| desk.lists.recent.iter().find(|one| one.0 == id).map_or(0.0, |one| one.1);
        let now = when::now();
        desk.lists.chats.iter().filter(|one| !one.4).filter_map(|(id, title, project, ..)| {
            let folder = desk.lists.projects.iter().find(|one| one.id == *project).map(|one| one.name.clone()).unwrap_or_default();
            let score = fit(title, words).or_else(|| fit(&format!("{title} {folder}"), words).map(|score| score - 14.0))?;
            let (mood, line) = desk.lists.busy.iter().find(|one| one.0 == *id).map_or((kontinue_ui::Mood::None, String::new()), |one| (super::work::mood(one.1), one.2.clone()));
            let at = at(id);
            Some(Hit {
                score: score + 6.0 - ((now - at) / 86_400_000.0).clamp(0.0, 6.0), title: title.clone(),
                line: if words.trim().is_empty() { line } else { String::new() },
                note: [folder, if at > 0.0 { when::age(at, now) } else { String::new() }].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", "),
                icon: "thread", mood, act: Act::Thread { id: id.clone(), beside: false }, too: Some(Act::Thread { id: id.clone(), beside: true }),
                does: ("Open", "Open beside"), look: Subject::Thread { id: id.clone(), chat: false }, ..Hit::default()
            })
        }).collect()
    })
}

fn chats(words: &str) -> Vec<Hit> {
    let now = when::now();
    SHOWN.with_borrow(|shown| shown.list.iter().filter(|chat| !chat.archived).filter_map(|chat| {
        let project = shown.projects.iter().find(|project| Some(&project.id) == chat.project_id.as_ref()).map(|project| project.name.clone()).unwrap_or_default();
        let score = fit(&chat.title, words)?;
        Some(Hit {
            score: score + 4.0 - ((now - chat.active_at()) / 86_400_000.0).clamp(0.0, 4.0), title: chat.title.clone(),
            note: [project, when::age(chat.active_at(), now)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", "),
            icon: "chat", act: Act::Chat(chat.id.clone()), look: Subject::Thread { id: chat.id.clone(), chat: true }, ..Hit::default()
        })
    }).collect())
}

/// Files that have the words in their name or path. Only when none does, the few
/// whose letters come in that order.
fn likely(found: Vec<String>, words: &str) -> Vec<String> {
    let words = words.trim().to_lowercase();
    let real: Vec<String> = found.iter().filter(|path| fit(&tree::name(path), &words).is_some() || path.to_lowercase().contains(&words)).cloned().collect();
    if real.is_empty() { found.into_iter().take(3).collect() } else { real }
}

fn files(window: &MainWindow, words: &str) -> Vec<Hit> {
    let root = super::work::front_root();
    if root.is_empty() || words.trim().is_empty() { return Vec::new() }
    let Some(all) = quick::of(window, &root, |window| { match window.global::<App>().get_over() { Over::Palette => draw(window), _ => {} } }) else { return Vec::new() };
    likely(quick::best(&all, words, MANY), words).into_iter().enumerate().map(|(at, path)| Hit {
        score: fit(&tree::name(&path), words).unwrap_or(8.0 - at as f64 * 0.1), title: tree::name(&path).into(), note: tree::parent(&path).into(), icon: "file",
        act: Act::File { root: root.clone(), path: path.clone(), line: 0, beside: false }, too: Some(Act::File { root: root.clone(), path: path.clone(), line: 0, beside: true }),
        does: ("Open", "Open beside"), look: Subject::File { root: root.clone(), path, line: 0 }, ..Hit::default()
    }).collect()
}

fn commands(window: &MainWindow, words: &str) -> Vec<Hit> {
    let app = window.global::<App>();
    let mut all: Vec<(String, String, Hit)> = Vec::new();
    let mut add = |label: &str, more: &str, about: &str, icon: &'static str, keys: String, act: Act| {
        all.push((label.into(), more.into(), Hit { title: label.into(), icon, keys, act, look: Subject::Words { about: about.into() }, does: ("Do it", ""), ..Hit::default() }));
    };
    add("New chat", "", "A plain chat, outside any project.", "chat", String::new(), Act::NewIn(String::new()));
    add("Import a session or chat", "bring continue claude code codex cursor chatgpt gemini link", "Carry on from work you began in another app.", "import", shortcuts::hint("kode.importSession"), Act::Open(Over::Import));
    add("New chat project", "folder", "Keeps chats about one thing together.", "folder-new", String::new(), Act::Open(Over::EditProject));
    for one in shortcuts::COMMANDS.iter().filter(|one| !one.id.starts_with("thread.jump") && !["app.commandPalette", "kode.importSession", "nav.back", "nav.forward"].contains(&one.id)) {
        add(one.label, one.group, command_about(one.id), command_icon(one.id), shortcuts::hint(one.id), Act::Run(one.id));
    }
    for (page, label, icon) in [(Page::Work, "Workspaces", "workspaces"), (Page::Chat, "Chat", "chat"), (Page::Notifications, "Notifications", "bell"), (Page::Tasks, "Tasks", "tasks"), (Page::Automations, "Automations", "due"), (Page::Plugins, "Plugins", "plugins"), (Page::Assistant, "Assistant", "assistant"), (Page::Canvas, "Canvas", "picture"), (Page::Design, "Design", "design")] {
        if app.get_page() != page { add(&format!("Go to {label}"), "open page", "", icon, String::new(), Act::Go(page)); }
    }
    for page in prefs::all_pages() { add(&format!("{} settings", page.label), page.words, "", "settings", String::new(), Act::Settings(page.id)); }
    for (mode, label, icon) in [(0, "Use system theme", "system"), (1, "Use light theme", "sun"), (2, "Use dark theme", "moon")] { add(label, "appearance", "", icon, String::new(), Act::Theme(mode)); }
    SHOWN.with_borrow(|shown| for project in &shown.projects { add(&format!("New chat in {}", project.name), "project", "", "folder", String::new(), Act::NewIn(project.id.clone())); });
    let plain = words.trim().trim_start_matches('>');
    all.into_iter().filter_map(|(label, more, hit)| {
        let score = fit(&label, plain).or_else(|| fit(&format!("{label} {more}"), plain).map(|score| score - 20.0))?;
        Some(Hit { score, ..hit })
    }).collect()
}

fn command_about(id: &str) -> &'static str {
    match id {
        "file.goTo" => "Opens any file of the project by a part of its name.", "app.settings" => "Models, agents, editor, privacy and everything else you can change.",
        "app.sidebar" => "Hides the list of threads, for more room.", "app.panel" => "Files, changes, review and pull requests, beside your thread.", "app.terminal" => "A terminal below your thread, in the project's folder.",
        "pane.splitRight" => "Puts a second pane to the right of this one. You can also drag a tab there.", "pane.splitDown" => "Puts a second pane below this one. You can also drag a tab there.",
        "tab.next" | "tab.previous" => "Steps through the tabs of this pane.", "tab.back" | "tab.forward" => "Steps through the tabs you looked at, in the order you did.", "pane.next" | "pane.previous" => "Moves the keyboard to another pane.",
        "pane.terminal" => "A terminal as a tab, in the project's folder.", "pane.browser" => "A real browser as a tab, for your own site or any other. Agents can use it too.",
        "kode.newChat" => "Starts an agent on something new in this project.", "kode.snapshot" => "Takes a picture of the screen and starts a thread with it.", "kode.reopenTab" => "Brings back the tab you closed last.", "kode.closeTab" => "Closes the tab in front.",
        "thread.next" | "thread.previous" => "Goes to the thread beside this one in the sidebar.", "thread.pin" => "Keeps the thread at the top of the sidebar.", "composer.modelPicker" => "Chooses the agent, model and how hard it thinks.",
        "composer.dictate" => "Writes what you say into the message.", "usage.open" => "What each agent has used, and when its limit resets.", "appearance.cycle" => "System, light or dark.", _ => "",
    }
}

fn command_icon(id: &str) -> &'static str {
    match id {
        "file.goTo" => "file", "app.settings" => "settings", "app.sidebar" => "sidebar", "app.panel" => "panel-right", "app.terminal" => "panel-bottom",
        "pane.splitRight" => "split-right", "pane.splitDown" => "split-down", "pane.terminal" => "terminal", "pane.browser" => "web",
        "kode.newChat" => "new", "kode.snapshot" => "snapshot", "kode.reopenTab" | "tab.back" => "history", "kode.closeTab" => "close",
        "composer.modelPicker" => "sliders", "composer.dictate" => "mic", "usage.open" => "usage", "appearance.cycle" => "moon", "thread.pin" => "pin",
        _ => "command",
    }
}

// ── What takes a moment ─────────────────────────────────────────────────────

/// The words of a kept conversation: whose, and what.
fn spoken(value: &str) -> Vec<(bool, String)> {
    let all: Value = serde_json::from_str(value).unwrap_or_default();
    all.as_array().or_else(|| all["messages"].as_array()).into_iter().flatten()
        .filter_map(|one| Some((one["role"] == "user", one["content"].as_str().filter(|text| !text.trim().is_empty())?.to_string()))).collect()
}

fn said_in(store: &Store, user: &str, words: &str) -> Vec<(String, bool, bool, String)> {
    let parts: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_string).collect();
    store.copies_with(user, "messages:", &parts).into_iter().filter_map(|(kind, value)| {
        let (id, chat) = kind.strip_prefix("messages:work:").map(|id| (id, false)).or_else(|| kind.strip_prefix("messages:").map(|id| (id, true)))?;
        let (yours, text) = spoken(&value).into_iter().rev().find(|(_, text)| { let low = text.to_lowercase(); parts.iter().all(|part| low.contains(part)) })?;
        Some((id.to_string(), chat, yours, one_line(&text)))
    }).take(MANY).collect()
}

/// path, line number, and the line.
fn grep(root: &str, words: &str) -> Vec<(String, usize, String)> {
    let mut git = engine::system::command("git");
    git.args(["-C", root, "--no-optional-locks", "grep", "-n", "-I", "-i", "-F", "--untracked", "--no-color", "-m", "4", "-e", words]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::piped());
    let Ok(mut running) = git.spawn() else { return Vec::new() };
    let mut found = Vec::new();
    if let Some(out) = running.stdout.take() {
        use std::io::BufRead;
        for line in std::io::BufReader::new(out).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).into_owned();
            let mut parts = line.splitn(3, ':');
            if let (Some(path), Some(at), Some(text)) = (parts.next(), parts.next().and_then(|at| at.parse().ok()), parts.next()) {
                found.push((path.to_string(), at, text.trim().chars().take(240).collect()));
            }
            if found.len() == MANY { break }
        }
    }
    let _ = running.kill();
    let _ = running.wait();
    found
}

fn title_of(id: &str, chat: bool) -> Option<(String, String)> {
    if chat { return SHOWN.with_borrow(|shown| shown.list.iter().find(|one| one.id == id).map(|one| (one.title.clone(), when::age(one.active_at(), when::now())))) }
    DESK.with_borrow(|desk| {
        let (_, title, project, ..) = desk.lists.chats.iter().find(|one| one.0 == id)?;
        Some((title.clone(), desk.lists.projects.iter().find(|one| one.id == *project).map(|one| one.name.clone()).unwrap_or_default()))
    })
}

fn dig(window: &MainWindow) {
    let (asked, words, store, user) = STATE.with_borrow_mut(|state| {
        state.asked += 1;
        state.waiting = 0;
        (state.asked, state.words.trim().to_string(), state.store.clone(), state.user.clone())
    });
    if words.chars().count() < 2 { return STATE.with_borrow_mut(|state| { state.said.clear(); state.code.clear(); state.online.clear(); }) }
    let mut jobs = 1;
    let root = super::work::front_root();
    let weak = window.as_weak();
    let begin = {
        let (words, weak) = (words.clone(), weak.clone());
        move || {
            std::thread::spawn(move || {
                let said = store.map(|store| said_in(&store, &user, &words)).unwrap_or_default();
                let _ = weak.upgrade_in_event_loop(move |window| landed(&window, asked, |state| {
                    state.said = said.into_iter().filter_map(|(id, chat, yours, text)| {
                        let (title, note) = title_of(&id, chat)?;
                        let act = if chat { Act::Chat(id.clone()) } else { Act::Thread { id: id.clone(), beside: false } };
                        let too = (!chat).then(|| Act::Thread { id: id.clone(), beside: true });
                        Some(Hit { score: 10.0, title, line: format!("{}{text}", if yours { "You: " } else { "" }), note, icon: "comment", act, does: ("Open", if too.is_some() { "Open beside" } else { "" }), too, look: Subject::Thread { id, chat }, ..Hit::default() })
                    }).collect();
                }));
            });
        }
    };
    begin();
    if !root.is_empty() {
        jobs += 1;
        let (words, weak) = (words.clone(), weak.clone());
        std::thread::spawn(move || {
            let found = grep(&root, &words);
            let _ = weak.upgrade_in_event_loop(move |window| landed(&window, asked, |state| {
                state.code = found.into_iter().map(|(path, line, text)| Hit {
                    score: 9.0, title: tree::name(&path).to_string(), line: text, code: true, note: format!("line {line}"), icon: "code",
                    act: Act::File { root: root.clone(), path: path.clone(), line, beside: false }, too: Some(Act::File { root: root.clone(), path: path.clone(), line, beside: true }),
                    does: ("Open there", "Open beside"), look: Subject::File { root: root.clone(), path, line }, ..Hit::default()
                }).collect();
            }));
        });
    }
    if let Some(data) = super::settings::data() {
        jobs += 1;
        super::settings::later(window, async move {
            crate::work::once(&data, "chats:searchChats", crate::backend::args([("query", crate::backend::text(&words))])).await.unwrap_or_default()
        }, move |window, all: Value| landed(window, asked, |state| {
            state.online = all.as_array().into_iter().flatten().filter_map(|chat| {
                let id = chat["_id"].as_str()?.to_string();
                Some(Hit { score: 8.0, title: chat["title"].as_str().unwrap_or("Chat").into(), note: when::age(chat["lastMessageAt"].as_f64().or(chat["updatedAt"].as_f64()).unwrap_or_default(), when::now()), icon: "chat", act: Act::Chat(id.clone()), look: Subject::Thread { id, chat: true }, ..Hit::default() })
            }).collect();
        }));
    }
    STATE.with_borrow_mut(|state| state.waiting = jobs);
    window.global::<Find>().set_busy(true);
}

fn landed(window: &MainWindow, asked: u64, take: impl FnOnce(&mut State)) {
    let current = STATE.with_borrow_mut(|state| {
        if state.asked != asked { return false }
        take(state);
        state.waiting = state.waiting.saturating_sub(1);
        true
    });
    if !current { return }
    window.global::<Find>().set_busy(STATE.with_borrow(|state| state.waiting > 0));
    draw(window);
}

// ── The list ────────────────────────────────────────────────────────────────

/// What there is for these words, in groups with their headings.
fn groups(window: &MainWindow, words: &str, scope: Scope) -> (Vec<(&'static str, Vec<Hit>)>, [usize; 7]) {
    let mut counts = [0; 7];
    if words.trim().is_empty() {
        let mut last = threads("");
        last.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut chat = chats("");
        chat.sort_by(|a, b| b.score.total_cmp(&a.score));
        let all = match scope {
            Scope::Threads => vec![("Threads", last)],
            Scope::Chats => vec![("Chats", chat)],
            Scope::Commands => vec![("Commands", commands(window, ""))],
            Scope::Said => vec![("Type to look in what was said", Vec::new())],
            Scope::Files => vec![("Type part of a file's name", Vec::new())],
            Scope::Code => vec![("Type to look in the project's code", Vec::new())],
            Scope::All => {
                last.sort_by_key(|hit| hit.mood == kontinue_ui::Mood::None);
                last.truncate(5);
                chat.truncate(2);
                let mut begin = commands(window, "");
                let first = ["kode.newChat", "file.goTo", "pane.terminal", "pane.browser"];
                begin.retain(|hit| matches!(&hit.act, Act::Run(id) if first.contains(id)) || matches!(&hit.act, Act::Open(Over::Import)));
                begin.sort_by_key(|hit| match &hit.act { Act::Run(id) => first.iter().position(|one| one == id).unwrap_or(9), _ => 9 });
                let words: Vec<String> = recent();
                let again = words.into_iter().take(4).map(|words| Hit { title: words.clone(), icon: "history", act: Act::Words(words), does: ("Search again", ""), ..Hit::default() }).collect();
                vec![("Jump back in", last), ("Chats", chat), ("Start", begin), ("Searched before", again)]
            }
        };
        return (all, counts);
    }
    let sort = |mut all: Vec<Hit>| { all.sort_by(|a, b| b.score.total_cmp(&a.score)); all };
    let (threads, chats, files, commands) = (sort(threads(words)), sort(chats(words)), sort(files(window, words)), sort(commands(window, words)));
    let (said, code) = STATE.with_borrow(|state| {
        let mut said = state.said.clone();
        for one in &state.online { if !chats.iter().chain(&said).any(|known| known.act == one.act) { said.push(one.clone()); } }
        (said, state.code.clone())
    });
    for (scope, all) in [(Scope::Threads, &threads), (Scope::Chats, &chats), (Scope::Said, &said), (Scope::Files, &files), (Scope::Code, &code), (Scope::Commands, &commands)] { counts[scope as usize] = all.len(); }
    let mut asks = Vec::new();
    if matches!(scope, Scope::All) {
        let short = one_line(words);
        asks.push(Hit { title: format!("Ask “{short}”"), icon: "thread", note: "New thread".into(), act: Act::Ask(short.clone()), too: Some(Act::AskChat(short.clone())), does: ("Start a thread", "Ask in Chat"), look: Subject::Words { about: "Sends these words to your agent in the project you are in. Or ask in Chat, outside any project.".into() }, ..Hit::default() });
    }
    let all = match scope {
        Scope::Threads => vec![("Threads", threads)],
        Scope::Chats => vec![("Chats", chats)],
        Scope::Said => vec![("Messages", said)],
        Scope::Files => vec![("Files", files)],
        Scope::Code => vec![("Code", code)],
        Scope::Commands => vec![("Commands", commands)],
        Scope::All => {
            let mut groups = [("Threads", threads), ("Chats", chats), ("Files", files), ("Commands", commands), ("Messages", said), ("Code", code)];
            let mut top = Vec::new();
            if let Some(url) = address(words) {
                top.push(Hit { title: url.clone(), icon: "web", note: "Open the page".into(), act: Act::Browse(url), look: Subject::Words { about: "Opens in a tab beside your thread.".into() }, ..Hit::default() });
            } else if let Some(best) = groups.iter_mut().filter(|group| group.1.first().is_some_and(|hit| hit.score > 60.0)).max_by(|a, b| a.1[0].score.total_cmp(&b.1[0].score)) {
                top.push(best.1.remove(0));
            }
            // With a clear best match the question waits at the end; without, it comes first.
            let ask_first = top.is_empty() && groups.iter().all(|group| group.1.first().is_none_or(|hit| hit.score < 20.0));
            let mut all = vec![("Best match", top)];
            if ask_first { all.push(("Ask", std::mem::take(&mut asks))); }
            all.extend(groups.into_iter().map(|(name, mut hits)| { hits.truncate(FEW); (name, hits) }));
            all.push(("Ask", asks));
            all
        }
    };
    (all, counts)
}

fn picture(icons: &Icons, name: &str) -> Image {
    match name {
        "thread" => icons.get_code(), "chat" => icons.get_chat(), "comment" => icons.get_comment(), "file" => icons.get_file(), "code" => icons.get_file_search(), "import" => icons.get_import(), "folder-new" => icons.get_folder_new(), "folder" => icons.get_folder(),
        "settings" => icons.get_settings(), "sidebar" => icons.get_sidebar(), "panel-right" => icons.get_panel_right(), "panel-bottom" => icons.get_panel_bottom(), "split-right" => icons.get_split_right(), "split-down" => icons.get_split_down(),
        "terminal" => icons.get_terminal(), "web" => icons.get_web(), "new" => icons.get_new(), "snapshot" => icons.get_snapshot(), "history" => icons.get_history(), "close" => icons.get_close(), "sliders" => icons.get_sliders(), "mic" => icons.get_mic(),
        "usage" => icons.get_usage(), "moon" => icons.get_moon(), "sun" => icons.get_sun(), "system" => icons.get_system(), "pin" => icons.get_pin(), "workspaces" => icons.get_workspaces(), "bell" => icons.get_bell(), "tasks" => icons.get_tasks(),
        "due" => icons.get_due(), "plugins" => icons.get_plugins(), "assistant" => icons.get_assistant(), "picture" => icons.get_picture(), "design" => icons.get_design(), "clock" => icons.get_clock(), "all" => icons.get_search(),
        _ => icons.get_command(),
    }
}

fn draw(window: &MainWindow) {
    let find = window.global::<Find>();
    let icons = Icons::get(window);
    let (words, scope) = STATE.with_borrow(|state| (state.words.clone(), state.scope));
    let (groups, counts) = groups(window, &words, SCOPES[scope].0);
    let icon_of = |scope: Scope| picture(&icons, match scope { Scope::All => "all", Scope::Threads => "thread", Scope::Chats => "chat", Scope::Said => "comment", Scope::Files => "file", Scope::Code => "code", Scope::Commands => "command" });
    find.set_scopes(kept(find.get_scopes(), SCOPES.iter().map(|(scope, name)| FindScope {
        id: (*name).into(), name: (*name).into(), icon: icon_of(*scope),
        count: match counts[*scope as usize] { 0 => String::new(), many if many >= MANY => format!("{MANY}+"), many => many.to_string() }.into(),
    })));
    find.set_scope(scope as i32);
    let (mut rows, mut hits) = (Vec::new(), Vec::new());
    for (heading, all) in groups {
        if all.is_empty() && !heading.starts_with("Type") { continue }
        rows.push(FindRow { kind: FindKind::Heading, heading: heading.into(), ..FindRow::default() });
        hits.push(None);
        for hit in all {
            let title = cut(&hit.title, &words, 44);
            let line = cut(&hit.line, &words, 26);
            rows.push(FindRow {
                kind: FindKind::Row, heading: "".into(), before: (&title[0]).into(), hit: (&title[1]).into(), after: (&title[2]).into(),
                line_before: (&line[0]).into(), line_hit: (&line[1]).into(), line_after: (&line[2]).into(), code: hit.code,
                note: (&hit.note).into(), keys: (&hit.keys).into(), logo: (&hit.logo).into(), icon: picture(&icons, hit.icon), mood: hit.mood,
                does: hit.does.0.into(), does_too: hit.does.1.into(),
            });
            hits.push(Some(hit));
        }
    }
    let first = hits.iter().position(Option::is_some);
    let at = STATE.with_borrow_mut(|state| {
        let same = state.chosen.as_ref().and_then(|act| hits.iter().position(|hit| hit.as_ref().is_some_and(|hit| hit.act == *act)));
        state.rows = hits;
        same.or(first)
    });
    find.set_rows(kept(find.get_rows(), rows));
    let at = at.map_or(-1, |at| at as i32);
    find.set_active(at);
    look_soon(window);
}

fn step(window: &MainWindow, by: i32) {
    let find = window.global::<Find>();
    let next = STATE.with_borrow_mut(|state| {
        let mut at = find.get_active();
        loop {
            at += by;
            let row = state.rows.get(usize::try_from(at).ok()?)?;
            if let Some(hit) = row { state.chosen = Some(hit.act.clone()); return Some(at) }
        }
    });
    if let Some(at) = next {
        find.set_pointing(false);
        find.set_active(at);
        look_soon(window);
    }
}

// ── The look at the side ────────────────────────────────────────────────────

/// What the disk says about a hit; the rest is known here.
enum Seen { Said(Vec<(bool, String)>, String), Code(Vec<(usize, String, bool)>), Nothing(&'static str) }

fn see(subject: &Subject, words: &str, store: Option<&Store>, user: &str, dark: bool) -> Seen {
    match subject {
        Subject::Thread { id, chat } => {
            let kind = if *chat { format!("messages:{id}") } else { format!("messages:work:{id}") };
            let Some(value) = store.and_then(|store| store.copy::<Value>(user, &kind)) else { return Seen::Nothing("Open it to read it. Conversations you opened on this computer can be read here.") };
            let list = value.as_array().or_else(|| value["messages"].as_array());
            let model = list.into_iter().flatten().rev().find_map(|one| one["model"].as_str().or(one["metadata"]["model"].as_str())).unwrap_or_default().to_string();
            let all = spoken(&value.to_string());
            let parts: Vec<String> = words.to_lowercase().split_whitespace().map(str::to_string).collect();
            let hit = if parts.is_empty() { None } else { all.iter().rposition(|(_, text)| { let low = text.to_lowercase(); parts.iter().all(|part| low.contains(part)) }) };
            let from = hit.map_or(all.len().saturating_sub(3), |at| at.saturating_sub(1));
            let short = |text: &str| {
                let text = one_line(text);
                let at = hit.and_then(|_| place(&text, words.trim())).map_or(0, |(at, _)| text[..at].chars().count().saturating_sub(90));
                let part: String = text.chars().skip(at).take(300).collect();
                format!("{}{part}{}", if at > 0 { "…" } else { "" }, if text.chars().count() > at + 300 { "…" } else { "" })
            };
            if all.is_empty() { return Seen::Nothing("Nothing was said here yet.") }
            Seen::Said(all[from..].iter().take(4).map(|(yours, text)| (*yours, short(text))).collect(), model)
        }
        Subject::File { root, path, line } => {
            let full = Path::new(root).join(path);
            if full.metadata().is_ok_and(|about| about.len() > 1_500_000) { return Seen::Nothing("Too big to show here.") }
            let Ok(bytes) = std::fs::read(&full) else { return Seen::Nothing("It can't be read.") };
            if bytes.iter().take(4000).any(|byte| *byte == 0) { return Seen::Nothing("Not a text file.") }
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            let from = line.saturating_sub(AROUND + 1);
            let some: Vec<&str> = lines.iter().skip(from).take(AROUND * 2 + 1).copied().collect();
            if some.is_empty() { return Seen::Nothing("This file is empty.") }
            let least = some.iter().filter(|line| !line.trim().is_empty()).map(|line| line.len() - line.trim_start().len()).min().unwrap_or(0);
            let some: Vec<String> = some.iter().map(|line| line.get(least..).unwrap_or(line.trim_start()).chars().take(120).collect()).collect();
            let parts: Vec<&str> = some.iter().map(String::as_str).collect();
            let painted = highlight::lines(&parts, highlight::language(path, lines.first().copied().unwrap_or_default()));
            Seen::Code(parts.iter().enumerate().map(|(at, text)| (from + at + 1, highlight::line(text, painted.get(at), dark, 4), from + at + 1 == *line)).collect())
        }
        _ => Seen::Nothing(""),
    }
}

fn look_soon(window: &MainWindow) {
    let weak = window.as_weak();
    LOOK.with(|timer| timer.start(TimerMode::SingleShot, Duration::from_millis(35), move || if let Some(window) = weak.upgrade() { look(&window) }));
}

fn look(window: &MainWindow) {
    let find = window.global::<Find>();
    let at = find.get_active();
    let Some((hit, number, words, store, user)) = STATE.with_borrow_mut(|state| {
        state.looked += 1;
        let hit = usize::try_from(at).ok().and_then(|at| state.rows.get(at)).cloned().flatten()?;
        Some((hit, state.looked, state.words.clone(), state.store.clone(), state.user.clone()))
    }) else { return find.set_look(FindLook::default()) };
    if hit.look == Subject::Nothing { return find.set_look(FindLook::default()) }
    let dark = window.global::<kontinue_ui::Theme>().get_dark();
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let seen = see(&hit.look, &words, store.as_ref(), &user, dark);
        let _ = weak.upgrade_in_event_loop(move |window| {
            if STATE.with_borrow(|state| state.looked != number) { return }
            let icons = Icons::get(&window);
            let mut look = FindLook { known: true, title: (&hit.title).into(), logo: (&hit.logo).into(), icon: picture(&icons, hit.icon), ..FindLook::default() };
            let mut facts = Vec::new();
            let mut fact = |icon: &str, text: &str| if !text.is_empty() { facts.push(FindFact { icon: picture(&icons, icon), text: text.into() }); };
            match &hit.look {
                Subject::Words { about } => look.about = about.into(),
                Subject::File { path, line, .. } => { fact("folder", tree::parent(path)); if *line > 0 { fact("code", &format!("Line {line}")); } }
                Subject::Thread { id, chat } => {
                    fact("folder", &title_of(id, *chat).filter(|_| !chat).map(|one| one.1).unwrap_or_default());
                    let at = if *chat { SHOWN.with_borrow(|shown| shown.list.iter().find(|one| one.id == *id).map(|one| one.active_at())) } else { DESK.with_borrow(|desk| desk.lists.recent.iter().find(|one| one.0 == *id).map(|one| one.1)) };
                    fact("clock", &at.filter(|at| *at > 0.0).map(|at| when::stamp(at, when::now())).unwrap_or_default());
                }
                Subject::Nothing => {}
            }
            match seen {
                Seen::Said(all, model_used) => {
                    if !model_used.is_empty() { fact("sliders", &DESK.with_borrow(|desk| desk.lists.models.iter().find(|one| one.id == model_used).map(|one| one.name.clone())).unwrap_or(model_used)); }
                    look.said = model(all.into_iter().map(|(you, text)| { let [before, hit, after] = cut(&text, &words, 400); FindSaid { you, before: before.into(), hit: hit.into(), after: after.into() } }));
                }
                Seen::Code(lines) => look.code = model(lines.into_iter().map(|(number, text, hit)| FindCode { number: number.to_string().into(), text: styled(if text.is_empty() { "&nbsp;" } else { &text }), hit })),
                Seen::Nothing(why) => look.empty = why.into(),
            }
            look.facts = model(facts);
            window.global::<Find>().set_look(look);
        });
    });
}

// ── Choosing ────────────────────────────────────────────────────────────────

fn recent() -> Vec<String> { STATE.with_borrow(|state| state.store.as_ref().and_then(|store| store.preference(RECENT))).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default() }

fn remember(words: &str) {
    let words = one_line(words);
    if words.chars().count() < 3 { return }
    let mut all = recent();
    all.retain(|one| !one.eq_ignore_ascii_case(&words));
    all.insert(0, words);
    all.truncate(8);
    STATE.with_borrow(|state| if let (Some(store), Ok(text)) = (&state.store, serde_json::to_string(&all)) { store.set_preference(RECENT, &text) });
}

fn choose(window: &MainWindow, at: i32, too: bool) {
    let Some(hit) = STATE.with_borrow(|state| usize::try_from(at).ok().and_then(|at| state.rows.get(at)).cloned().flatten()) else { return };
    let act = if too { hit.too.unwrap_or(hit.act) } else { hit.act };
    if let Act::Words(words) = act { return type_in(window, &words) }
    remember(&now_words());
    window.global::<App>().set_over(Over::None);
    go(window, act);
}

fn go(window: &MainWindow, act: Act) {
    let app = window.global::<App>();
    let send = |command: Command| if let Some(send) = STATE.with_borrow(|state| state.send.clone()) { send(command) };
    let work = |what: Do| { app.set_page(Page::Work); places::tell(what); };
    match act {
        Act::Thread { id, beside } => work(if beside { Do::OpenBeside(id) } else { Do::Open(id) }),
        Act::Chat(id) => { app.set_page(Page::Chat); send(Command::Open(id)); }
        Act::NewIn(project) => { app.set_page(Page::Chat); app.invoke_new_chat(project.into()); }
        Act::File { root, path, line, beside } => { app.set_page(Page::Work); super::files::open_at(window, root, path, line, beside); }
        Act::Go(page) => app.set_page(page),
        Act::Open(Over::EditProject) => app.invoke_edit_project("".into()),
        Act::Open(over) => app.set_over(over),
        Act::Settings(page) => { app.set_section(page.into()); app.set_page(Page::Settings); }
        Act::Theme(mode) => app.invoke_set_theme(mode),
        Act::Run(id) => { shortcuts::run(window, id); }
        Act::Browse(url) => { app.set_page(Page::Work); super::web::show(window, &url); }
        Act::Ask(text) => work(Do::StartNow { text, files: Vec::new(), model: None, mode: String::new() }),
        Act::AskChat(text) => { app.set_page(Page::Chat); app.invoke_new_chat("".into()); send(Command::Send { text, web: false }); }
        Act::Tab(id) => work(Do::PickTab(id)),
        Act::Words(_) => {}
    }
}

/// The best few for the menu behind the plus: open tabs, threads, files, a page.
pub fn few(window: &MainWindow, words: &str) -> Vec<kontinue_ui::NewHit> {
    let icons = Icons::get(window);
    let mut all: Vec<Hit> = Vec::new();
    if !words.trim().is_empty() {
        if let Some(url) = address(words) { all.push(Hit { score: 1000.0, title: url.clone(), icon: "web", note: "Open".into(), act: Act::Browse(url), ..Hit::default() }); }
        let mut rest = threads(words);
        DESK.with_borrow(|desk| for tab in desk.panes.iter().flat_map(|pane| &pane.tabs) {
            let Some(score) = fit(&tab.title, words) else { continue };
            rest.retain(|hit| !matches!(&hit.act, Act::Thread { id, .. } if *id == tab.id));
            rest.push(Hit { score: score + 12.0, title: tab.title.clone(), note: "Open tab".into(), icon: if tab.kind == crate::work::view::TabKind::Browser { "web" } else { "thread" }, act: Act::Tab(tab.id.clone()), ..Hit::default() });
        });
        rest.extend(files(window, words));
        rest.extend(commands(window, words).into_iter().map(|hit| Hit { score: hit.score - 25.0, ..hit }));
        rest.sort_by(|a, b| b.score.total_cmp(&a.score));
        rest.truncate(8 - all.len());
        all.extend(rest);
        all.push(Hit { title: format!("Ask “{}”", one_line(words)), icon: "thread", note: "New thread".into(), act: Act::Ask(one_line(words)), ..Hit::default() });
    }
    let rows = all.iter().map(|hit| kontinue_ui::NewHit { title: (&hit.title).into(), note: (&hit.note).into(), logo: (&hit.logo).into(), icon: picture(&icons, hit.icon) }).collect();
    STATE.with_borrow_mut(|state| state.few = all);
    rows
}

pub fn take(window: &MainWindow, at: usize) {
    if let Some(hit) = STATE.with_borrow(|state| state.few.get(at).cloned()) { go(window, hit.act) }
}

fn type_in(window: &MainWindow, words: &str) {
    window.global::<Find>().set_words(words.into());
    typed(window, words);
}

fn typed(window: &MainWindow, words: &str) {
    STATE.with_borrow_mut(|state| { state.words = words.into(); state.chosen = None; });
    draw(window);
    let weak = window.as_weak();
    SOON.with(|timer| timer.start(TimerMode::SingleShot, Duration::from_millis(110), move || if let Some(window) = weak.upgrade() { dig(&window) }));
}

/// Whose conversations may be looked through.
pub fn you(id: &str) { STATE.with_borrow_mut(|state| state.user = id.into()); }

pub fn wire(window: &MainWindow, store: Store, send: impl Fn(Command) + 'static) {
    STATE.with_borrow_mut(|state| { state.store = Some(store); state.send = Some(std::rc::Rc::new(send)); });
    let find = window.global::<Find>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            find.$callback(move |$($given),*| { if let Some($window) = weak.upgrade() { $body } });
        }};
    }
    on!(on_open, |window| {
        STATE.with_borrow_mut(|state| { state.scope = 0; state.chosen = None; state.words.clear(); state.said.clear(); state.code.clear(); state.online.clear(); });
        window.global::<Find>().set_words("".into());
        window.global::<Find>().set_look(FindLook::default());
        draw(&window);
    });
    on!(on_typed, |window, words| typed(&window, &words));
    on!(on_narrow, |window, scope| { STATE.with_borrow_mut(|state| { state.scope = scope.clamp(0, SCOPES.len() as i32 - 1) as usize; state.chosen = None; }); draw(&window); });
    on!(on_step, |window, by| step(&window, by));
    on!(on_point, |window, at| {
        STATE.with_borrow_mut(|state| state.chosen = state.rows.get(at.max(0) as usize).cloned().flatten().map(|hit| hit.act));
        window.global::<Find>().set_pointing(true);
        window.global::<Find>().set_active(at);
        look_soon(&window);
    });
    on!(on_choose, |window, at, too| choose(&window, at, too));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_fits_by_how_it_starts_and_wants_every_word() {
        let all = ["Orders page", "Fix the orders page", "Reorder tabs", "Page of orders"];
        let mut found: Vec<_> = all.iter().filter_map(|title| Some((fit(title, "orders page")?, *title))).collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        assert_eq!(found.iter().map(|one| one.1).collect::<Vec<_>>(), ["Orders page", "Fix the orders page", "Page of orders"]);
        assert!(fit("Trip to Lisbon", "lisbon food").is_none());
    }

    #[test]
    fn files_have_what_you_typed_in_them() {
        let all: Vec<String> = ["apps/order/list.ts", "src/Orders.tsx", "apps/other/index.ts", "a/b.ts", "c/d.ts"].map(String::from).to_vec();
        assert_eq!(likely(all.clone(), "order"), ["apps/order/list.ts", "src/Orders.tsx"]);
        assert_eq!(likely(all, "zzz").len(), 3);
    }

    #[test]
    fn what_you_typed_stands_out_in_any_case() {
        assert_eq!(cut("Fix the Orders page", "orders", 40), ["Fix the ", "Orders", " page"]);
        assert_eq!(cut("İstanbul Çay", "çay", 40), ["İstanbul ", "Çay", ""]);
        assert_eq!(cut("nothing here", "zz", 40), ["", "", "nothing here"]);
        assert_eq!(cut("a long way before the word", "word", 10)[1], "word");
        assert!(cut("a long way before the word", "word", 10)[0].starts_with('…'));
    }

    #[test]
    fn addresses_are_told_from_words() {
        assert_eq!(address("localhost:3000/a").as_deref(), Some("http://localhost:3000/a"));
        assert_eq!(address(":5173").as_deref(), Some("http://localhost:5173"));
        assert_eq!(address("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(address("main.rs"), None);
        assert_eq!(address("fix example.com"), None);
        assert_eq!(address(":"), None);
    }

    #[test]
    fn finds_what_was_said_in_kept_conversations() {
        let store = Store::in_memory().unwrap();
        store.keep_copy("a", "messages:work:t1", &serde_json::json!({ "messages": [{ "role": "user", "content": "Make the totals bold" }, { "role": "assistant", "content": "The totals\nare bold now." }] }));
        store.keep_copy("a", "messages:c1", &serde_json::json!([{ "role": "user", "content": "Bold colours for a flat" }]));
        store.keep_copy("b", "messages:c2", &serde_json::json!([{ "role": "user", "content": "bold totals of someone else" }]));
        assert_eq!(said_in(&store, "a", "BOLD totals"), [("t1".to_string(), false, false, "The totals are bold now.".to_string())]);
        assert_eq!(said_in(&store, "a", "bold").len(), 2);
    }
}
