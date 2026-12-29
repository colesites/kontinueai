// The Import window: finds the sessions other apps saved here, shows what is in
// one, and hands the ones you choose to Workspaces as threads.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};

use kontinue_ui::{Bring, BringLook, BringRow, BringSaid, BringSource};
use serde::Deserialize;
use slint::ComponentHandle;

use super::menus::{self, List};
use super::{App, MainWindow, Over, Page, kept, model, places, settings::later, work::DESK};
use crate::work::{Do, bring};
use crate::when;

/// What one app's folder says about a session, before it is read.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Found {
    provider: String, session_id: String, title: String, project_path: Option<String>, project_root: Option<String>, project_exists: bool, git_branch: Option<String>, model: Option<String>,
    last_activity: Option<f64>, source_path: String, limit_hit_at: Option<f64>, limit_resets_at: Option<f64>, limit_note: Option<String>,
}

const APPS: [(&str, &str, &str); 8] = [
    ("claude_code", "Claude Code", "claude"), ("codex", "Codex", "openai"), ("cursor", "Cursor", "cursor"), ("gemini_cli", "Gemini CLI", "google"),
    ("opencode", "OpenCode", "opencode"), ("antigravity", "Antigravity", "antigravity"), ("aider", "Aider", "aider"), ("file", "File", "kontinue"),
];

fn app_of(provider: &str) -> (&'static str, &'static str) { APPS.iter().find(|one| one.0 == provider).map_or(("Session", "kontinue"), |one| (one.1, one.2)) }

#[derive(Default)]
struct State {
    app: Option<tauri::AppHandle>,
    found: Vec<Found>,
    asked: u64,
    source: i32,
    words: String,
    /// Only the project in front.
    only: bool,
    picked: Vec<String>,
    active: String,
    read: HashMap<String, Result<bring::Session, String>>,
    /// Where they go; None is each in its own folder.
    place: Option<String>,
    resume: bool,
    rows: Vec<String>,
    /// The thread in front.
    front: String,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

/// "~/code/shop"
fn short_path(path: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    path.strip_prefix(&home).filter(|rest| !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\']))).map_or_else(|| path.into(), |rest| format!("~{rest}"))
}

/// Titles come as they were written, marks and all.
fn plain(title: &str) -> String {
    let clean = title.replace(['*', '`'], "");
    let clean = clean.trim_start().trim_start_matches('#').split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() { "Untitled session".into() } else { clean }
}

/// Which thread here came from which session.
fn here() -> HashMap<String, String> {
    let known: HashSet<String> = DESK.with_borrow(|desk| desk.lists.chats.iter().map(|one| one.0.clone()).collect());
    bring::kept().as_object().into_iter().flatten().filter(|(chat, _)| known.contains(*chat)).filter_map(|(chat, about)| Some((about["sessionId"].as_str()?.to_string(), chat.clone()))).collect()
}

impl State {
    fn fits(&self, one: &Found, root: &str) -> bool {
        let words = self.words.to_lowercase();
        let hay = [Some(&one.title), one.project_root.as_ref(), one.project_path.as_ref(), one.git_branch.as_ref()].into_iter().flatten().map(|text| text.to_lowercase()).collect::<Vec<_>>().join(" ");
        let inside = |path: &Option<String>| path.as_deref().is_some_and(|path| path == root || path.starts_with(&format!("{root}/")));
        words.split_whitespace().all(|word| hay.contains(word)) && (!self.only || root.is_empty() || inside(&one.project_root) || inside(&one.project_path))
    }

    /// The apps that have any, most first.
    fn sources(&self) -> Vec<(&'static str, usize)> {
        let mut counts: Vec<(&'static str, usize)> = APPS.iter().map(|app| (app.0, self.found.iter().filter(|one| one.provider == app.0).count())).filter(|one| one.1 > 0).collect();
        counts.sort_by_key(|one| std::cmp::Reverse(one.1));
        counts
    }
}

fn draw(window: &MainWindow) {
    let ui = window.global::<Bring>();
    let (root, here, now) = (super::work::front_root(), here(), when::now());
    let folder = root.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
    STATE.with_borrow_mut(|state| {
        let sources = state.sources();
        ui.set_sources(kept(ui.get_sources(), std::iter::once(BringSource { id: "all".into(), name: "Every app".into(), logo: "".into(), count: if state.found.is_empty() { String::new() } else { state.found.len().to_string() }.into() })
            .chain(sources.iter().map(|(id, count)| BringSource { id: (*id).into(), name: app_of(id).0.into(), logo: app_of(id).1.into(), count: count.to_string().into() }))));
        ui.set_source(state.source);
        ui.set_project(folder.as_str().into());
        ui.set_only_here(state.only);
        let wanted = usize::try_from(state.source - 1).ok().and_then(|at| sources.get(at)).map(|one| one.0);
        let mut groups: Vec<(String, Vec<&Found>)> = Vec::new();
        for one in state.found.iter().filter(|one| wanted.is_none_or(|id| one.provider == id) && state.fits(one, &root)) {
            let place = one.project_root.clone().or_else(|| one.project_path.clone()).unwrap_or_default();
            match groups.iter_mut().find(|group| group.0 == place) { Some(group) => group.1.push(one), None => groups.push((place, vec![one])) }
        }
        let (mut rows, mut ids) = (Vec::new(), Vec::new());
        for (place, all) in groups {
            let name = place.rsplit(['/', '\\']).next().filter(|name| !name.is_empty()).unwrap_or("No folder").to_string();
            let gone = !place.is_empty() && !all.iter().any(|one| one.project_exists);
            rows.push(BringRow { heading: name.into(), about: format!("{}{}", short_path(&place), if gone { ", no longer there" } else { "" }).into(), ..BringRow::default() });
            ids.push(String::new());
            for one in all {
                let limit = one.limit_hit_at.filter(|at| now - at < 7.0 * 86_400_000.0).map(|_| match (&one.limit_resets_at, &one.limit_note) {
                    (Some(at), _) if *at <= now => "Stopped at its limit, which has reset".into(),
                    (Some(at), _) => format!("Stopped at its limit until {}", when::stamp(*at, now)),
                    (_, Some(note)) => format!("Stopped at its limit, {note}"),
                    _ => "Stopped at its limit".to_string(),
                }).unwrap_or_default();
                let note = if limit.is_empty() { [Some(app_of(&one.provider).0.to_string()), one.git_branch.clone()].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ") } else { String::new() };
                rows.push(BringRow {
                    id: (&one.source_path).into(), title: plain(&one.title).into(), logo: app_of(&one.provider).1.into(), note: note.into(), limit: limit.into(),
                    at: one.last_activity.map(|at| when::age(at, now)).unwrap_or_default().into(), picked: state.picked.contains(&one.source_path), here: here.contains_key(&one.session_id), ..BringRow::default()
                });
                ids.push(one.source_path.clone());
            }
        }
        ui.set_active(ids.iter().position(|id| !id.is_empty() && *id == state.active).map_or(-1, |at| at as i32));
        ui.set_rows(kept(ui.get_rows(), rows));
        state.rows = ids;
        ui.set_empty(if state.found.is_empty() { "No sessions of Claude Code, Codex, Cursor, Gemini CLI, OpenCode, Antigravity or Aider are on this computer. A shared link or a file works too." } else { "Nothing matches." }.into());
        let chosen: Vec<&Found> = state.found.iter().filter(|one| state.picked.contains(&one.source_path)).collect();
        // What you look at counts as chosen while nothing is ticked.
        let one = state.found.iter().find(|one| one.source_path == state.active).filter(|one| !here.contains_key(&one.session_id));
        let all: Vec<&Found> = if chosen.is_empty() { one.into_iter().collect() } else { chosen };
        ui.set_picked(all.len() as i32);
        let agents: BTreeMap<&str, ()> = all.iter().filter_map(|one| bring::agent_of(&one.provider)).map(|agent| (agent, ())).collect();
        ui.set_can_resume(!agents.is_empty() && all.iter().all(|one| one.project_exists));
        ui.set_agent(match agents.keys().next() { Some(&"claude") if agents.len() == 1 => "Claude Code", Some(&"codex") if agents.len() == 1 => "Codex", _ => "agent's" }.into());
        ui.set_resume(state.resume);
        let own = all.first().and_then(|one| one.project_root.clone().or_else(|| one.project_path.clone())).filter(|_| all.iter().all(|one| one.project_exists));
        let name = |path: &str| path.rsplit(['/', '\\']).next().unwrap_or(path).to_string();
        ui.set_place(match (&state.place, own) { (Some(path), _) if path.is_empty() => "No project".into(), (Some(path), _) => name(path), (None, Some(own)) if all.len() == 1 => name(&own), (None, Some(_)) => "Each in its own folder".into(), (None, None) => "No project".into() }.into());
        ui.set_look(look(state, &here));
    });
}

fn look(state: &State, here: &HashMap<String, String>) -> BringLook {
    let Some(one) = state.found.iter().find(|one| one.source_path == state.active) else { return BringLook::default() };
    let (app, logo) = app_of(&one.provider);
    let mut facts = vec![format!("{app}{}", one.last_activity.map(|at| format!(", last used {}", when::stamp(at, when::now()))).unwrap_or_default())];
    let place = one.project_path.clone().or_else(|| one.project_root.clone()).unwrap_or_default();
    if !place.is_empty() { facts.push(format!("{}{}", short_path(&place), one.git_branch.as_ref().map(|branch| format!(" on {branch}")).unwrap_or_default())); }
    let base = BringLook { known: true, id: (&one.source_path).into(), title: plain(&one.title).into(), logo: logo.into(), app: app.into(), here: here.contains_key(&one.session_id), ..BringLook::default() };
    match state.read.get(&one.source_path) {
        None => BringLook { reading: true, facts: model(facts.into_iter().map(Into::into)), ..base },
        Some(Err(problem)) => BringLook { problem: problem.as_str().into(), facts: model(facts.into_iter().map(Into::into)), ..base },
        Some(Ok(session)) => {
            let some = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
            let mut counts = some(session.messages.len(), "message");
            if !session.files_changed.is_empty() { counts.push_str(&format!(", {} changed", some(session.files_changed.len(), "file"))); }
            if let Some(model) = one.model.as_ref().or(session.model.as_ref()) { counts.push_str(&format!(", {model}")); }
            facts.push(counts);
            if session.messages_dropped > 0 { facts.push(format!("The first {} stay behind: it is very long", some(session.messages_dropped as usize, "message"))); }
            let short = |text: &str, most: usize| { let text = crate::work::steps::condensed(text); let text = text.trim(); if text.chars().count() > most { format!("{}…", text.chars().take(most).collect::<String>().trim_end()) } else { text.to_string() } };
            let last = session.messages.len().saturating_sub(5);
            let said = session.messages[last..].iter().filter(|one| one.role != "system").map(|one| BringSaid { you: one.role == "user", text: short(&crate::markdown::bare(&one.content), 420).into() });
            BringLook { facts: model(facts.into_iter().map(Into::into)), said: model(said), secrets: session.redactions as i32, ..base }
        }
    }
}

fn scan(window: &MainWindow) {
    let Some((app, asked)) = STATE.with_borrow_mut(|state| { state.asked += 1; Some((state.app.clone()?, state.asked)) }) else { return };
    let roots: Vec<String> = DESK.with_borrow(|desk| desk.lists.projects.iter().map(|one| one.path.clone()).collect());
    window.global::<Bring>().set_busy(true);
    later(window, async move {
        let named = engine::kode_hooks::kode_codex_threads(None, Some(200));
        let files = tokio::task::spawn_blocking(move || {
            let all = engine::kode_import::kode_scan_coding_sessions(app, None, Some(roots)).ok()?;
            serde_json::from_value::<Vec<Found>>(serde_json::to_value(all).ok()?).ok()
        });
        let (named, files) = tokio::join!(async { tokio::time::timeout(std::time::Duration::from_secs(8), named).await.ok()?.ok() }, files);
        (files.ok().flatten().unwrap_or_default(), named.and_then(|all| serde_json::to_value(all).ok()).unwrap_or_default())
    }, move |window, (mut found, named)| {
        // Codex knows its threads' names, and threads outside its usual folder.
        for one in named.as_array().into_iter().flatten() {
            let (Some(id), title) = (one["id"].as_str(), one["title"].as_str().unwrap_or_default()) else { continue };
            if let Some(known) = found.iter_mut().find(|known| known.provider == "codex" && known.session_id == id) { if !title.is_empty() { known.title = title.into(); } }
        }
        STATE.with_borrow_mut(|state| if state.asked == asked { state.found = found; });
        window.global::<Bring>().set_busy(false);
        draw(window);
    });
}

fn read(window: &MainWindow, path: String) {
    let Some((app, provider)) = STATE.with_borrow(|state| {
        if state.read.contains_key(&path) { return None }
        Some((state.app.clone()?, state.found.iter().find(|one| one.source_path == path)?.provider.clone()))
    }) else { return };
    later(window, async move { (path.clone(), get(app, provider, path).await) }, |window, (path, session)| {
        STATE.with_borrow_mut(|state| state.read.insert(path, session));
        draw(window);
    });
}

async fn get(app: tauri::AppHandle, provider: String, path: String) -> Result<bring::Session, String> {
    let read = tokio::task::spawn_blocking(move || engine::kode_import::kode_read_coding_session(app, provider, path)).await.map_err(|error| error.to_string())??;
    serde_json::from_value(serde_json::to_value(read).map_err(|error| error.to_string())?).map_err(|error| error.to_string())
}

fn point(window: &MainWindow, at: i32) {
    let Some(id) = STATE.with_borrow_mut(|state| {
        let id = usize::try_from(at).ok().and_then(|at| state.rows.get(at)).filter(|id| !id.is_empty())?.clone();
        state.active = id.clone();
        Some(id)
    }) else { return };
    draw(window);
    read(window, id);
}

fn go(window: &MainWindow) {
    let ui = window.global::<Bring>();
    let known = here();
    let Some((app, all, place, resume)) = STATE.with_borrow(|state| {
        let mut all: Vec<Found> = state.found.iter().filter(|one| state.picked.contains(&one.source_path)).cloned().collect();
        if all.is_empty() { all.extend(state.found.iter().find(|one| one.source_path == state.active && !known.contains_key(&one.session_id)).cloned()); }
        let read: Vec<_> = all.into_iter().map(|one| { let read = state.read.get(&one.source_path).cloned().and_then(Result::ok); (one, read) }).collect();
        Some((state.app.clone()?, read, state.place.clone(), state.resume))
    }) else { return };
    let Some(data) = super::settings::data() else { return ui.set_problem("You are offline. Try again when you are connected.".into()) };
    ui.set_working(true);
    ui.set_problem("".into());
    later(window, async move {
        let (mut done, mut problems) = (Vec::new(), Vec::new());
        for (one, read) in all {
            let session = match read { Some(session) => Ok(session), None => get(app.clone(), one.provider.clone(), one.source_path.clone()).await };
            let mut session = match session { Ok(session) => session, Err(error) => { problems.push(error); continue } };
            session.title = plain(if one.title.is_empty() { &session.title } else { &one.title });
            let own = one.project_root.clone().or(one.project_path.clone()).filter(|path| std::path::Path::new(path).is_dir());
            let root = match &place { Some(path) if path.is_empty() => None, Some(path) => Some(path.clone()), None => own };
            // An agent finds its session from the folder it was in.
            let stays = resume && one.project_path.as_ref().is_some_and(|path| std::path::Path::new(path).is_dir());
            let carry = bring::agent_of(&one.provider).filter(|_| stays).map(|agent| (agent.to_string(), session.session_id.clone()));
            let agent = bring::agent_of(&one.provider).map(str::to_string);
            let model = session.model.clone();
            match bring::save(data.clone(), session, root.clone()).await {
                Ok(chat) => done.push(Do::Brought { chat, root, agent, model, session: carry }),
                Err(error) => problems.push(error.to_string()),
            }
        }
        (done, problems)
    }, |window, (done, problems)| {
        let (ui, app) = (window.global::<Bring>(), window.global::<App>());
        ui.set_working(false);
        let (count, last) = (done.len(), done.last().and_then(|one| if let Do::Brought { chat, .. } = one { Some(chat.clone()) } else { None }));
        if count > 0 { super::welcome::did(&window, "import") }
        done.into_iter().for_each(places::tell);
        STATE.with_borrow_mut(|state| state.picked.clear());
        if let Some(problem) = problems.first() { ui.set_problem(problem.as_str().into()); draw(window); }
        if problems.is_empty() && let Some(chat) = last {
            app.set_over(Over::None);
            app.set_page(Page::Work);
            places::tell(Do::Open(chat));
            if count > 1 { app.set_notice(format!("{count} sessions are in the sidebar now.").into()); }
        }
    });
}

fn from_file(window: &MainWindow) {
    later(window, async {
        let file = rfd::AsyncFileDialog::new().set_title("Open an exported conversation").add_filter("Conversations", &["json", "md", "markdown", "txt"]).pick_file().await?;
        let (name, bytes) = (file.file_name(), file.read().await);
        Some(bring::from_file(&String::from_utf8_lossy(&bytes), &name).map_err(|error| error.to_string()))
    }, |window, came| match came {
        None => {}
        Some(Err(problem)) => { window.global::<Bring>().set_problem(problem.into()); }
        Some(Ok(session)) => {
            STATE.with_borrow_mut(|state| {
                let found = Found { provider: "file".into(), session_id: session.session_id.clone(), title: session.title.clone(), last_activity: session.last_activity, source_path: session.source_path.clone(), ..Found::default() };
                state.found.retain(|one| one.source_path != found.source_path);
                (state.active, state.source, state.only) = (found.source_path.clone(), 0, false);
                state.words.clear();
                state.found.insert(0, found);
                state.read.insert(session.source_path.clone(), Ok(session));
            });
            draw(window);
        }
    });
}

/// A thread you open that came from another app takes in what was said there since.
pub fn follow(window: &MainWindow, chat: &str) {
    let fresh = STATE.with_borrow_mut(|state| if state.front == chat { false } else { state.front = chat.into(); !chat.is_empty() });
    if !fresh { return }
    let about = bring::kept()[chat].clone();
    if about["autoSync"] != true { return }
    let (Some(app), Some(data), Some(path)) = (STATE.with_borrow(|state| state.app.clone()), super::settings::data(), about["sourcePath"].as_str().map(str::to_string)) else { return };
    let (provider, chat) = (about["provider"].as_str().unwrap_or_default().to_string(), chat.to_string());
    later(window, async move {
        let session = get(app, provider, path).await.ok()?;
        // It fails when the thread went on here, and then nothing is missing.
        bring::follow(data, chat, about, session).await.ok()
    }, |window, new| if let Some(new) = new.filter(|new| *new > 0) {
        window.global::<App>().set_notice(if new == 1 { "1 new message came over from the other app.".into() } else { format!("{new} new messages came over from the other app.").into() });
    });
}

/// The menu of places it can go to.
pub fn list(name: &str) -> Option<List> {
    if name != "bring-place" { return None }
    let place = STATE.with_borrow(|state| state.place.clone());
    let mut items = vec![menus::chosen(menus::item("own", "The folder it was in", menus::Mark::Move), place.is_none()), menus::rule()];
    items.extend(DESK.with_borrow(|desk| desk.lists.projects.iter().map(|one| menus::chosen(menus::item(&format!("in:{}", one.path), &one.name, menus::Mark::Move), place.as_deref() == Some(&one.path))).collect::<Vec<_>>()));
    items.extend([menus::rule(), menus::chosen(menus::item("in:", "No project", menus::Mark::Move), place.as_deref() == Some(""))]);
    Some(List { items, wide: 240.0, ..List::default() })
}

pub fn pick(window: &MainWindow, menu: &str, id: &str) -> bool {
    if menu != "bring-place" { return false }
    STATE.with_borrow_mut(|state| state.place = id.strip_prefix("in:").map(str::to_string));
    draw(window);
    true
}

pub fn wire(window: &MainWindow, app: tauri::AppHandle) {
    STATE.with_borrow_mut(|state| { state.app = Some(app); state.resume = true; });
    let ui = window.global::<Bring>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            ui.$callback(move |$($given),*| { if let Some($window) = weak.upgrade() { $body } });
        }};
    }
    on!(on_open, |window| {
        // Coming back from a menu over it changes nothing.
        if window.global::<Bring>().get_working() { return }
        STATE.with_borrow_mut(|state| { state.words.clear(); state.picked.clear(); state.active.clear(); state.place = None; state.source = if window.global::<App>().get_page() == Page::Chat { -1 } else { state.source.max(0) }; });
        window.global::<Bring>().set_problem("".into());
        draw(&window);
        scan(&window);
    });
    on!(on_choose, |window, source| { STATE.with_borrow_mut(|state| state.source = source); draw(&window); });
    on!(on_typed, |window, words| { STATE.with_borrow_mut(|state| state.words = words.into()); draw(&window); });
    on!(on_point, |window, at| point(&window, at));
    on!(on_pick, |window, id| {
        let id = id.to_string();
        STATE.with_borrow_mut(|state| if state.picked.contains(&id) { state.picked.retain(|one| *one != id) } else { state.picked.push(id.clone()); state.active = id.clone(); });
        draw(&window);
        read(&window, id);
    });
    on!(on_again, |window| scan(&window));
    on!(on_here, |window, on| { STATE.with_borrow_mut(|state| state.only = on); draw(&window); });
    on!(on_carry, |window, on| { STATE.with_borrow_mut(|state| state.resume = on); draw(&window); });
    on!(on_file, |window| from_file(&window));
    on!(on_go, |window| go(&window));
    on!(on_show_thread, |window| {
        let chat = STATE.with_borrow(|state| state.found.iter().find(|one| one.source_path == state.active).map(|one| one.session_id.clone())).and_then(|id| here().get(&id).cloned());
        if let Some(chat) = chat { let app = window.global::<App>(); app.set_over(Over::None); app.set_page(Page::Work); places::tell(Do::Open(chat)); }
    });
}
