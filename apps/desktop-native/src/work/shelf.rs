// What Workspaces keeps on this computer: project folders, which thread is in
// which, how each thread is set, bots, and agents' sessions. The entries are
// the ones the current desktop app writes, so both read the same state.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};

use super::panes::{self, Panes};
use super::rest::Rest;

const FOLDERS: &str = "kontinue:kode-folders:v1";
const PLACES: &str = "kontinue:kode-chat-folder:v1";
/// "1" once this computer's own list is in the shared one.
const SHARED: &str = "kontinue:kode-shared-workspace:v1";
const PREFS: &str = "kontinue.kode.chat-prefs";
const HOMES: &str = "kontinue.worktree-homes";
const BOTS: &str = "kontinue.bots";
const AUTOMATIONS: &str = "kontinue.automations";
const HELPERS: &str = "kontinue:kode-subagents:v1";
const TOKENS: &str = "kontinue.kode.context-tokens";
const WINDOWS: &str = "kontinue.kode.model-windows";
const EFFORTS: &str = "kontinue.kode.model-efforts";
const STARRED: &str = "kontinue.favorite-models";
const RESTS: &str = "kontinue.kode.thread-rests";
const FOLDED: &str = "kontinue.kode.folded-sections";
const PARENTS: &str = "kontinue.kode.thread-parents";
const INFLIGHT: &str = "kontinue.kode.inflight";
/// Threads whose settings are kept; the oldest fall back to the defaults.
const MAX_PREFS: usize = 400;

/// Where entries are kept: files under ~/.kontinue, or memory in tests.
pub trait Disk: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    fn put(&self, key: &str, value: Option<String>);
    /// The project list every copy of the app reads, the one this replaces too.
    fn shared(&self) -> Option<Value> { None }
    fn share(&self, _: Value) {}
}

pub struct Device;

impl Disk for Device {
    fn get(&self, key: &str) -> Option<String> { engine::device::store().get(key) }
    fn put(&self, key: &str, value: Option<String>) { engine::device::store().apply([(key.to_string(), value)]) }
    fn shared(&self) -> Option<Value> { engine::kode_hooks::kode_shared_workspace_read() }
    fn share(&self, workspace: Value) {
        if let Err(error) = engine::kode_hooks::kode_shared_workspace_write(workspace) { tracing::warn!(%error, "could not share the project list") }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Workspace { folders: Vec<Folder>, chat_folder: BTreeMap<String, String> }

impl Workspace {
    /// Both lists as one, by folder path. Ours keeps its ids and its threads' places.
    fn with(mut self, other: Workspace) -> Self {
        let mut ids: HashMap<String, String> = self.folders.iter().map(|folder| (folder.id.clone(), folder.id.clone())).collect();
        for folder in other.folders {
            let known = self.folders.iter().find(|one| parts(&one.path) == parts(&folder.path)).map(|one| one.id.clone());
            let id = known.clone().unwrap_or_else(|| if self.folders.iter().any(|one| one.id == folder.id) { format!("{}-{}", folder.id, self.folders.len()) } else { folder.id.clone() });
            ids.insert(folder.id.clone(), id.clone());
            if known.is_none() { self.folders.push(Folder { id, ..folder }) }
        }
        self.chat_folder.retain(|_, folder| self.folders.iter().any(|one| one.id == *folder));
        for (chat, folder) in other.chat_folder {
            if let Some(id) = ids.get(&folder) { self.chat_folder.entry(chat).or_insert_with(|| id.clone()); }
        }
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Folder { pub id: String, pub name: String, pub path: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Bot {
    pub id: String,
    pub name: String,
    pub face: i32,
    pub job: String,
    pub project_path: Option<String>,
    pub model_id: String,
    pub mode: String,
    pub webhooks: Vec<String>,
    /// What it starts for on GitHub (watch.rs).
    pub watches: Vec<String>,
    pub chat_id: Option<String>,
    pub created_at: f64,
}

/// Work that starts by itself, as the engine keeps it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub project_path: Option<String>,
    pub model_id: Option<String>,
    pub mode: String,
    pub bot_id: Option<String>,
    /// "hourly", "daily", "weekdays" or "weekly"
    pub repeat: String,
    /// "HH:MM"; hourly uses the minutes.
    pub time: String,
    /// 0 is Sunday.
    pub day: u32,
    pub enabled: bool,
    pub last_run_at: Option<f64>,
    pub last_chat_id: Option<String>,
    pub next_run_at: f64,
}

impl Automation {
    /// "Weekdays at 8:30 AM"
    pub fn when(&self) -> String {
        let at = crate::when::of_day(&self.time);
        match self.repeat.as_str() {
            "hourly" => match self.time.split_once(':') { Some((_, minutes)) if minutes != "00" => format!("Every hour at :{minutes}"), _ => "Every hour".into() },
            "weekdays" => format!("Weekdays at {at}"),
            "weekly" => format!("{}s at {at}", DAYS[self.day.min(6) as usize]),
            _ => format!("Every day at {at}"),
        }
    }
}

pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// What a thread was set to; empty fields follow the defaults.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_window: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ultra: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temporary: Option<bool>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// A reply that was still being written, in case the app goes away.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Unfinished {
    pub chat_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_text: Option<String>,
    pub reply: String,
    pub todos: Vec<super::steps::Todo>,
    pub model_id: Option<String>,
    pub at: f64,
}

pub struct Shelf {
    disk: Arc<dyn Disk>,
    pub folders: Vec<Folder>,
    /// Thread → folder.
    places: BTreeMap<String, String>,
    /// Least recently changed first.
    prefs: Vec<(String, Prefs)>,
    pub bots: Vec<Bot>,
    pub automations: Vec<Automation>,
    homes: HashMap<String, String>,
    helpers: HashMap<String, Value>,
    /// Threads you settled, snoozed or brought back.
    rests: BTreeMap<String, Rest>,
    /// Thread → the thread whose agent started it.
    parents: BTreeMap<String, String>,
}

fn parts(path: &str) -> Vec<&str> {
    path.trim_end_matches(['/', '\\']).split(['/', '\\']).collect()
}

/// The id the current app makes for a folder it adds by path.
fn folder_id(path: &str) -> String {
    let units: Vec<u16> = path.encode_utf16().collect();
    let hash = units.iter().fold(0i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(i32::from(*unit)));
    let base36 = |mut n: u64| {
        let mut out = Vec::new();
        loop {
            out.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
            n /= 36;
            if n == 0 { break out.iter().rev().collect::<String>() }
        }
    };
    format!("folder-{}-{}", base36(u64::from(hash.unsigned_abs())), base36(units.len() as u64))
}

impl Shelf {
    pub fn open(disk: Arc<dyn Disk>) -> Self {
        let mut shelf = Self { disk, folders: Vec::new(), places: BTreeMap::new(), prefs: Vec::new(), bots: Vec::new(), automations: Vec::new(), homes: HashMap::new(), helpers: HashMap::new(), rests: BTreeMap::new(), parents: BTreeMap::new() };
        shelf.read_all();
        shelf.join();
        shelf
    }

    /// This list goes into the shared one once. From then on the shared one is right,
    /// so a project removed in another copy of the app stays removed.
    fn join(&mut self) {
        let shared = self.disk.shared().and_then(|value| serde_json::from_value::<Workspace>(value).ok());
        if let Some(shared) = shared {
            let ours = Workspace { folders: std::mem::take(&mut self.folders), chat_folder: std::mem::take(&mut self.places) };
            let joined = self.disk.get(SHARED).as_deref() == Some("1");
            let all = shared.with(if joined { Workspace::default() } else { ours });
            (self.folders, self.places) = (all.folders, all.chat_folder);
            self.write(FOLDERS, &self.folders);
            self.write(PLACES, &self.places);
        }
        self.disk.put(SHARED, Some("1".into()));
        self.share();
    }

    fn share(&self) {
        self.disk.share(serde_json::json!({ "folders": self.folders, "chatFolder": self.places }));
    }

    /// The engine writes some of these itself: worktrees it makes, bots' threads.
    pub fn reload(&mut self) {
        let before = (self.folders.clone(), self.places.clone());
        self.read_all();
        if before != (self.folders.clone(), self.places.clone()) { self.share() }
    }

    fn read_all(&mut self) {
        self.folders = self.read(FOLDERS);
        self.places = self.read(PLACES);
        self.prefs = self.read(PREFS);
        self.bots = self.read(BOTS);
        self.automations = self.read(AUTOMATIONS);
        self.homes = self.read(HOMES);
        self.helpers = self.read(HELPERS);
        self.rests = self.read(RESTS);
        self.parents = self.read(PARENTS);
    }

    fn read<T: DeserializeOwned + Default>(&self, key: &str) -> T {
        self.disk.get(key).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    fn write(&self, key: &str, value: &impl Serialize) {
        self.disk.put(key, serde_json::to_string(value).ok());
    }

    pub fn panes(&self) -> Panes {
        self.disk.get(panes::KEY).map(|saved| Panes::from_disk(&saved)).unwrap_or_default()
    }

    pub fn save_panes(&self, panes: &Panes) {
        self.disk.put(panes::KEY, Some(panes.to_disk()));
    }

    // ── Folders ─────────────────────────────────────────────────────────────

    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    /// The folder for a path, added if it isn't there.
    pub fn add_folder(&mut self, path: &str) -> String {
        if let Some(known) = self.folders.iter().find(|folder| folder.path == path) {
            return known.id.clone();
        }
        let name = parts(path).last().filter(|name| !name.is_empty()).map_or(path, |name| *name).to_string();
        let folder = Folder { id: folder_id(path), name, path: path.into() };
        let id = folder.id.clone();
        self.folders.push(folder);
        self.write(FOLDERS, &self.folders);
        self.share();
        id
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) {
        if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) {
            folder.name = name.into();
            self.write(FOLDERS, &self.folders);
            self.share();
        }
    }

    /// Its files stay where they are, and its threads move to "No project".
    pub fn remove_folder(&mut self, id: &str) {
        let gone: Vec<String> = self.places_of(id);
        self.folders.retain(|folder| !gone.contains(&folder.id));
        self.places.retain(|_, folder| !gone.contains(folder));
        self.write(FOLDERS, &self.folders);
        self.write(PLACES, &self.places);
        self.share();
    }

    pub fn is_worktree(path: &str) -> bool {
        let settings = engine::device::settings::read();
        let custom = settings.text("worktreeLocation").trim().trim_end_matches('/').to_string();
        let tail = custom.strip_prefix('~').unwrap_or(&custom);
        path.contains("/.kontinue/worktrees/") || (!tail.is_empty() && path.contains(&format!("{tail}/")))
    }

    /// The project a worktree belongs to, or the folder itself.
    pub fn home_of<'a>(&'a self, folder: &'a Folder) -> &'a Folder {
        if !Self::is_worktree(&folder.path) {
            return folder;
        }
        let known = self.homes.get(&folder.path).and_then(|home| self.folders.iter().find(|one| one.path == *home));
        // Laid out as <base>/<repo>/<branch>.
        let repo = parts(&folder.path).iter().rev().nth(1).map(|name| name.to_string());
        let named = || self.folders.iter().find(|one| !Self::is_worktree(&one.path) && parts(&one.path).last().map(|name| name.to_string()) == repo);
        known.or_else(named).unwrap_or(folder)
    }

    pub fn projects(&self) -> Vec<&Folder> {
        self.folders.iter().filter(|folder| self.home_of(folder).id == folder.id && !self.helper_folder(folder)).collect()
    }

    /// A project's folder and its worktrees.
    pub fn places_of(&self, project: &str) -> Vec<String> {
        self.folders.iter().filter(|folder| self.home_of(folder).id == project).map(|folder| folder.id.clone()).collect()
    }

    /// The branch of a worktree, short enough for a sidebar card.
    pub fn worktree_label(path: &str) -> Option<String> {
        if !Self::is_worktree(path) {
            return None;
        }
        let leaf = parts(path).last()?.to_string();
        let prefix = engine::device::settings::read().text("branchPrefix").replace('/', "-");
        Some(leaf.strip_prefix(&prefix).filter(|_| !prefix.is_empty()).map_or(leaf.clone(), str::to_string))
    }

    // ── Threads ─────────────────────────────────────────────────────────────

    pub fn place(&self, chat: &str) -> Option<&Folder> {
        self.folder(self.places.get(chat)?)
    }

    pub fn put_in(&mut self, chat: &str, folder: Option<&str>) {
        match folder {
            Some(folder) => drop(self.places.insert(chat.into(), folder.into())),
            None => drop(self.places.remove(chat)),
        }
        self.write(PLACES, &self.places);
        self.share();
    }

    pub fn folders(&self) -> &[Folder] { &self.folders }

    pub fn rest(&self, chat: &str) -> Option<&Rest> { self.rests.get(chat) }

    pub fn rests(&self) -> &BTreeMap<String, Rest> { &self.rests }

    pub fn set_rest(&mut self, chat: &str, rest: Option<Rest>) {
        let changed = match rest {
            Some(rest) => self.rests.insert(chat.into(), rest.clone()) != Some(rest),
            None => self.rests.remove(chat).is_some(),
        };
        if changed { self.write(RESTS, &self.rests); }
    }

    /// Sections of the sidebar you closed.
    pub fn folded_sections(&self) -> Vec<String> { self.read(FOLDED) }

    pub fn fold_section(&self, id: &str, folded: bool) {
        let mut all = self.folded_sections();
        all.retain(|one| one != id);
        if folded { all.push(id.into()); }
        self.write(FOLDED, &all);
    }

    /// The thread whose agent started this one.
    pub fn parent(&self, chat: &str) -> Option<&str> { self.parents.get(chat).map(String::as_str) }

    /// The threads its agent started.
    pub fn children(&self, chat: &str) -> Vec<String> {
        self.parents.iter().filter(|(_, parent)| *parent == chat).map(|(child, _)| child.clone()).collect()
    }

    pub fn set_parent(&mut self, chat: &str, parent: &str) {
        // One level: a child's own threads stand beside it.
        let parent = self.parent(parent).unwrap_or(parent).to_string();
        self.parents.insert(chat.into(), parent);
        self.write(PARENTS, &self.parents);
    }

    pub fn link_helper(&mut self, chat: &str, link: Value) {
        self.helpers.insert(chat.into(), link);
        self.write(HELPERS, &self.helpers);
    }

    /// A thread a sub-agent works in. It shows in the thread that started it.
    pub fn is_helper(&self, chat: &str) -> bool {
        self.helpers.contains_key(chat)
    }

    /// A worktree only sub-agents work in is not a project you opened.
    fn helper_folder(&self, folder: &Folder) -> bool {
        Self::is_worktree(&folder.path) && self.helpers.values().any(|link| link["root"].as_str() == Some(&folder.path))
    }

    pub fn prefs(&self, chat: &str) -> Prefs {
        self.prefs.iter().find(|(id, _)| id == chat).map(|(_, prefs)| prefs.clone()).unwrap_or_default()
    }

    pub fn set_prefs(&mut self, chat: &str, change: impl FnOnce(&mut Prefs)) {
        let mut prefs = self.prefs(chat);
        let before = prefs.clone();
        change(&mut prefs);
        if prefs == before {
            return;
        }
        self.prefs.retain(|(id, _)| id != chat);
        self.prefs.push((chat.into(), prefs));
        let extra = self.prefs.len().saturating_sub(MAX_PREFS);
        self.prefs.drain(..extra);
        self.write(PREFS, &self.prefs);
    }

    /// A draft became a real thread: it keeps what the draft was set to.
    pub fn move_prefs(&mut self, from: &str, to: &str) {
        let mut prefs = self.prefs(from);
        prefs.more.remove("root");
        self.prefs.retain(|(id, _)| id != from && id != to);
        self.prefs.push((to.into(), prefs));
        self.write(PREFS, &self.prefs);
    }

    pub fn session(&self, chat: &str, provider: &str) -> Option<String> {
        let saved: Value = self.read(&format!("kode.cli-session.{chat}"));
        (saved["provider"].as_str() == Some(provider)).then(|| saved["sessionId"].as_str().map(str::to_string)).flatten()
    }

    pub fn save_session(&self, chat: &str, provider: &str, session: Option<&str>) {
        let value = session.map(|session| json!({ "provider": provider, "sessionId": session }).to_string());
        self.disk.put(&format!("kode.cli-session.{chat}"), value);
    }

    /// Nothing about a deleted thread stays behind.
    pub fn forget(&mut self, chat: &str) {
        self.put_in(chat, None);
        self.set_rest(chat, None);
        self.parents.retain(|child, parent| child != chat && parent != chat);
        self.write(PARENTS, &self.parents);
        self.prefs.retain(|(id, _)| id != chat);
        self.write(PREFS, &self.prefs);
        self.save_session(chat, "", None);
        self.save_unfinished(chat, None);
    }

    /// Tokens the provider counted for the last turn, by who counted.
    pub fn tokens(&self, chat: &str, by_agent: bool) -> Option<f64> {
        let all: HashMap<String, Value> = self.read(TOKENS);
        let saved = all.get(chat)?;
        let source = saved["source"].as_str();
        let count = saved.as_f64().or(saved["reported"].as_f64())?;
        source.is_none_or(|source| (source == "cli") == by_agent).then_some(count)
    }

    pub fn save_tokens(&self, chat: &str, by_agent: bool, count: f64) {
        self.patch(TOKENS, chat, Some(json!({ "reported": count, "source": if by_agent { "cli" } else { "api" } })));
    }

    fn patch(&self, key: &str, name: &str, value: Option<Value>) {
        let mut all: Map<String, Value> = self.read(key);
        match value {
            Some(value) if all.get(name) == Some(&value) => return,
            Some(value) => drop(all.insert(name.into(), value)),
            None if all.remove(name).is_none() => return,
            None => {}
        }
        self.write(key, &all);
    }

    /// A model's context window and levels, as its agent reported them.
    pub fn window(&self, model: &str) -> Option<f64> {
        self.read::<HashMap<String, f64>>(WINDOWS).get(model).copied().filter(|size| *size > 0.0)
    }

    pub fn starred(&self) -> Vec<String> { self.read(STARRED) }

    /// Stars a model, or takes the star away.
    pub fn star(&self, model: &str) {
        let mut all = self.starred();
        let before = all.len();
        all.retain(|one| one != model);
        if all.len() == before {
            all.push(model.into());
        }
        self.disk.put(STARRED, Some(json!(all).to_string()));
    }

    pub fn save_window(&self, model: &str, size: u64) {
        self.patch(WINDOWS, model, Some(size.into()));
    }

    pub fn efforts(&self, model: &str) -> Vec<String> {
        self.read::<HashMap<String, Vec<String>>>(EFFORTS).remove(model).unwrap_or_default()
    }

    pub fn save_efforts(&self, model: &str, levels: &[String]) {
        self.patch(EFFORTS, model, Some(json!(levels)));
    }

    pub fn unfinished(&self) -> Vec<Unfinished> {
        self.read::<BTreeMap<String, Unfinished>>(INFLIGHT).into_values().collect()
    }

    pub fn save_unfinished(&self, chat: &str, turn: Option<&Unfinished>) {
        self.patch(INFLIGHT, chat, turn.and_then(|turn| serde_json::to_value(turn).ok()));
    }

    // ── Bots ────────────────────────────────────────────────────────────────

    pub fn bot_of(&self, chat: &str) -> Option<&Bot> {
        self.bots.iter().find(|bot| bot.chat_id.as_deref() == Some(chat))
    }

    pub fn bot(&self, id: &str) -> Option<&Bot> { self.bots.iter().find(|bot| bot.id == id) }

    /// What a bot does by itself.
    pub fn work_of(&self, bot: &str) -> Vec<&Automation> { self.automations.iter().filter(|one| one.bot_id.as_deref() == Some(bot)).collect() }

    /// Adds a bot, or changes the one with its id.
    pub fn save_bot(&mut self, bot: Bot) {
        if let Some(chat) = &bot.chat_id {
            self.set_prefs(chat, |prefs| {
                prefs.model_id = Some(bot.model_id.clone());
                prefs.mode = Some(bot.mode.clone());
            });
        }
        match self.bots.iter_mut().find(|known| known.id == bot.id) {
            Some(known) => *known = bot,
            None => self.bots.push(bot),
        }
        self.write(BOTS, &self.bots);
    }

    pub fn remove_bot(&mut self, id: &str) {
        self.bots.retain(|bot| bot.id != id);
        self.write(BOTS, &self.bots);
    }
}

impl Bot {
    /// The part of its prompt that tells the model who it is.
    pub fn prompt(&self) -> String {
        let job = self.job.trim();
        let mut lines = vec![format!("YOU ARE {}: a bot the user keeps for standing work. This thread is yours and stays open; what you did in it before is what you remember.", self.name.to_uppercase())];
        if !job.is_empty() {
            lines.push(format!("Your job: {job}"));
        }
        lines.push("Work also reaches you on a schedule or from a webhook, when nobody is watching. Do it without asking for things you can find out yourself, and open your reply with the result in one plain sentence.".into());
        lines.join("\n")
    }
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    pub struct Memory(Mutex<HashMap<String, String>>, Arc<Mutex<Option<Value>>>);

    impl Disk for Memory {
        fn get(&self, key: &str) -> Option<String> { self.0.lock().unwrap().get(key).cloned() }
        fn put(&self, key: &str, value: Option<String>) {
            let mut all = self.0.lock().unwrap();
            match value {
                Some(value) => drop(all.insert(key.into(), value)),
                None => drop(all.remove(key)),
            }
        }
        fn shared(&self) -> Option<Value> { self.1.lock().unwrap().clone() }
        fn share(&self, workspace: Value) { *self.1.lock().unwrap() = Some(workspace) }
    }

    #[test]
    fn projects_come_over_from_the_app_this_replaces() {
        let file = Arc::new(Mutex::new(Some(json!({ "folders": [{ "id": "a", "name": "Shop", "path": "/code/shop" }], "chatFolder": { "c": "a", "lost": "gone" } }))));
        // First start on a computer that has only the other app.
        let new = Arc::new(Memory(Mutex::default(), file.clone()));
        let mut shelf = Shelf::open(new.clone());
        assert_eq!((shelf.folders[0].name.as_str(), shelf.place("c").map(|folder| folder.id.as_str()), shelf.place("lost").is_none()), ("Shop", Some("a"), true));
        let blog = shelf.add_folder("/code/blog");
        assert_eq!(file.lock().unwrap().as_ref().unwrap()["folders"][1]["path"], "/code/blog");
        // The other app takes one out: it stays out here.
        *file.lock().unwrap() = Some(json!({ "folders": [{ "id": blog, "name": "blog", "path": "/code/blog" }], "chatFolder": {} }));
        assert_eq!(Shelf::open(new).folders.len(), 1);

        // A copy with its own list adds to the shared one, and the same folder is not there twice.
        let own = Memory(Mutex::default(), file.clone());
        own.put(FOLDERS, Some(json!([{ "id": "x", "name": "blog", "path": "/code/blog/" }, { "id": "y", "name": "Notes", "path": "/code/notes" }]).to_string()));
        own.put(PLACES, Some(json!({ "d": "x", "e": "y" }).to_string()));
        let shelf = Shelf::open(Arc::new(own));
        assert_eq!(shelf.folders.iter().map(|folder| folder.id.as_str()).collect::<Vec<_>>(), [blog.as_str(), "y"]);
        assert_eq!((shelf.place("d").unwrap().id.as_str(), shelf.place("e").unwrap().id.as_str()), (blog.as_str(), "y"));
    }

    #[test]
    fn folder_ids_match_the_current_app() {
        // hashPath("/Users/me/shop") in kode-workspace.tsx
        assert_eq!(folder_id("/Users/me/shop"), "folder-xih5gp-e");
    }

    #[test]
    fn a_worktree_is_a_place_in_its_project() {
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        let shop = shelf.add_folder("/code/shop");
        let tree = shelf.add_folder("/home/.kontinue/worktrees/shop/kode-fix-cart");
        assert_eq!(shelf.projects().len(), 1);
        assert_eq!(shelf.places_of(&shop), [shop.clone(), tree.clone()]);
        assert_eq!(Shelf::worktree_label("/home/.kontinue/worktrees/shop/kode-fix-cart").as_deref(), Some("fix-cart"));
        shelf.put_in("c", Some(&tree));
        shelf.remove_folder(&shop);
        assert!(shelf.folders.is_empty() && shelf.place("c").is_none());
    }

    #[test]
    fn a_thread_keeps_its_settings_and_a_newer_versions_too() {
        let disk = Arc::new(Memory::default());
        disk.put(PREFS, Some(r#"[["draft",{"modelId":"m","mode":"plan","root":"/x","later":1}]]"#.into()));
        let mut shelf = Shelf::open(disk.clone());
        shelf.move_prefs("draft", "c");
        shelf.set_prefs("c", |prefs| prefs.ultra = Some(true));
        assert_eq!(disk.get(PREFS).unwrap(), r#"[["c",{"modelId":"m","mode":"plan","ultra":true,"later":1}]]"#);
    }

    #[test]
    fn sessions_belong_to_one_agent_and_go_with_the_thread() {
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        shelf.save_session("c", "claude", Some("s1"));
        assert_eq!((shelf.session("c", "claude").as_deref(), shelf.session("c", "codex")), (Some("s1"), None));
        shelf.save_tokens("c", true, 900.0);
        assert_eq!((shelf.tokens("c", true), shelf.tokens("c", false)), (Some(900.0), None));
        shelf.forget("c");
        assert_eq!(shelf.session("c", "claude"), None);
    }
}
