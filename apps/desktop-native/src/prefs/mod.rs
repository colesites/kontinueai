// Settings: what each page shows. The pages are lists of cards and rows made
// from the settings and what is known about this computer; the window draws
// them (src/ui/settings.rs) and says which row you touched.
//
// A row that changes one setting has that setting's key as its id, so a
// switch, a menu and a field need no code of their own.

pub mod agents;
pub mod facts;
mod pages;
pub mod usage;

use engine::device::settings::Settings;
use serde_json::{Value, json};

pub use facts::{Ask, Fact, Facts, Task};
pub use pages::{SPECIALISTS, page, remote_link, restored};

/// One of the specialists by its id.
pub fn specialist(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> { SPECIALISTS.iter().find(|one| one.0 == id) }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind { #[default] Row, Words, Area, Group, Add, Meter, Part, Shares, Memory, Variable, Key, Task, Scan, Week, Bar, Person, Themes, Opens, Head, History, Spent, Update, Plugins, Servers }

/// `Stuck`: shown, but not yours to turn right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Toggle { #[default] None, Off, On, StuckOff, StuckOn }

impl Toggle {
    pub fn of(on: bool) -> Self { if on { Self::On } else { Self::Off } }
    pub fn stuck(on: bool, stuck: bool) -> Self {
        match (on, stuck) { (true, true) => Self::StuckOn, (false, true) => Self::StuckOff, (on, false) => Self::of(on) }
    }
}

/// The colour of a word: plain, careful, good, bad, faint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone { #[default] Plain, Careful, Good, Bad, Faint }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Button { pub id: String, pub text: String, pub icon: &'static str, pub danger: bool, pub primary: bool, pub off: bool, pub hint: String }

impl Button {
    pub fn new(id: &str, text: &str) -> Self { Self { id: id.into(), text: text.into(), ..Self::default() } }
    pub fn icon(mut self, icon: &'static str) -> Self { self.icon = icon; self }
    pub fn danger(mut self) -> Self { self.danger = true; self }
    pub fn primary(mut self) -> Self { self.primary = true; self }
    pub fn off(mut self, off: bool) -> Self { self.off = off; self }
    pub fn hint(mut self, hint: impl Into<String>) -> Self { self.hint = hint.into(); self }
}

/// A piece of the disk usage bar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part { pub name: String, pub said: String, pub from: f32, pub share: f32, pub ink: u32 }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub id: String,
    pub kind: Kind,
    pub label: String,
    /// After the label, small.
    pub note: String,
    pub mono_label: bool,
    pub mono_note: bool,
    pub tag: String,
    pub tag_tone: Tone,
    pub tag2: String,
    pub about: String,
    pub about_tone: Tone,
    pub mono_about: bool,
    /// One line, cut off where it ends.
    pub short: bool,
    pub icon: &'static str,
    pub logo: String,
    pub bare: bool,
    /// The icon sits in a frame, like an app's.
    pub framed: bool,
    pub accent: Option<u32>,
    pub dot: Option<Tone>,
    pub folds: bool,
    pub open: bool,
    pub opens: bool,
    pub busy: bool,
    pub said: String,
    pub said_tone: Tone,
    pub mono_said: bool,
    /// What a menu button says; "" for none.
    pub select: String,
    pub select_wide: f32,
    pub quiet: bool,
    pub options: Vec<String>,
    pub at: usize,
    pub field: bool,
    pub value: String,
    pub extra: String,
    pub hint: String,
    pub wide: f32,
    pub mono: bool,
    pub secret: bool,
    pub toggle: Toggle,
    pub toggle_label: String,
    pub buttons: Vec<Button>,
    pub share: f32,
    pub ink: u32,
    pub parts: Vec<Part>,
    pub numbers: Vec<f32>,
    pub top: f32,
    /// What the picture is of: a link to scan, or a web address.
    pub picture: String,
}

impl Row {
    pub fn new(id: &str, label: &str, about: &str) -> Self { Self { id: id.into(), label: label.into(), about: about.into(), ..Self::default() } }
    pub fn of(kind: Kind, id: &str) -> Self { Self { id: id.into(), kind, ..Self::default() } }
    /// Words on their own in a card.
    pub fn words(about: impl Into<String>) -> Self { Self { kind: Kind::Words, about: about.into(), ..Self::default() } }
    pub fn empty(title: &str, about: &str) -> Self { Self { kind: Kind::Words, label: title.into(), about: about.into(), ..Self::default() } }
    pub fn problem(said: &str) -> Self { Self { kind: Kind::Words, about: said.into(), about_tone: Tone::Bad, ..Self::default() } }
    /// Turns the setting it is named after.
    pub fn flag(self, settings: &Settings) -> Self { let on = settings.flag(&self.id); self.toggle(Toggle::of(on)) }
    pub fn toggle(mut self, toggle: Toggle) -> Self { self.toggle = toggle; self }
    /// A menu with the setting's choices.
    pub fn menu(mut self, settings: &Settings, wide: f32) -> Self {
        self.select = chosen(&self.id, settings);
        self.select_wide = wide;
        self
    }
    pub fn segments(mut self, settings: &Settings) -> Self {
        let now = settings.value(&self.id);
        let all = choices(&self.id);
        self.at = all.iter().position(|one| one.value == *now).unwrap_or(0);
        self.options = all.iter().map(|one| one.label.clone()).collect();
        self
    }
    pub fn typed(mut self, value: &str, hint: &str, wide: f32) -> Self {
        (self.field, self.value, self.hint, self.wide) = (true, value.into(), hint.into(), wide);
        self
    }
    pub fn mono(mut self) -> Self { self.mono = true; self }
    pub fn button(mut self, button: Button) -> Self { self.buttons.push(button); self }
    pub fn icon(mut self, icon: &'static str) -> Self { self.icon = icon; self }
    pub fn logo(mut self, logo: impl Into<String>) -> Self { self.logo = logo.into(); self }
    pub fn tag(mut self, tag: impl Into<String>, tone: Tone) -> Self { (self.tag, self.tag_tone) = (tag.into(), tone); self }
    pub fn note(mut self, note: impl Into<String>) -> Self { self.note = note.into(); self }
    pub fn said(mut self, said: impl Into<String>) -> Self { self.said = said.into(); self }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card { pub title: String, pub count: String, pub actions: Vec<Button>, pub rows: Vec<Row>, pub plain: bool, pub wide_gap: bool }

impl Card {
    pub fn new(title: &str, rows: Vec<Row>) -> Self { Self { title: title.into(), rows, ..Self::default() } }
    pub fn count(mut self, count: impl Into<String>) -> Self { self.count = count.into(); self }
    pub fn action(mut self, action: Button) -> Self { self.actions.push(action); self }
}

// ── What a setting can be ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct Choice { pub value: Value, pub label: String, pub about: &'static str }

fn choice(value: Value, label: &str) -> Choice { Choice { value, label: label.into(), about: "" } }
fn told(value: &str, label: &str, about: &'static str) -> Choice { Choice { value: value.into(), label: label.into(), about } }
fn words(all: &[(&str, &str)]) -> Vec<Choice> { all.iter().map(|(value, label)| choice(json!(value), label)).collect() }
fn numbers(all: &[(u32, &str)]) -> Vec<Choice> { all.iter().map(|(value, label)| choice(json!(value), label)).collect() }

/// Every value a setting's menu or buttons offer, by the setting's key.
pub fn choices(key: &str) -> Vec<Choice> {
    let sizes = || (10..=20).map(|size: u32| choice(json!(size), &format!("{size} px"))).collect();
    match key {
        "sendOnEnter" => vec![choice(json!(true), "Enter"), choice(json!(false), if cfg!(target_os = "macos") { "⌘ Enter" } else { "Ctrl Enter" })],
        "projectOrder" => words(&[("added", "Order added"), ("recent", "Recent activity"), ("name", "Name")]),
        "autoArchiveInactiveDays" => numbers(&[(0, "Never"), (3, "After 3 days"), (7, "After 7 days"), (14, "After 14 days"), (30, "After 30 days")]),
        "threadNotifications" => vec![told("background", "When in the background", "Only while Kontinue isn't focused"), told("always", "Always", ""), told("off", "Off", "")],
        "diffDefaultCollapsed" => vec![choice(json!(false), "Expanded"), choice(json!(true), "Collapsed")],
        "diffLayout" => words(&[("stacked", "Stacked"), ("split", "Side by side")]),
        "responseStyle" => vec![
            told("default", "Default", "Kode's usual answers"), told("concise", "Concise", "Short and direct"), told("explanatory", "Explanatory", "Explains the why"),
            told("learning", "Learning", "Teaches as it goes"), told("formal", "Formal", "Clear and professional"),
        ],
        "terminalFontSize" | "editor.fontSize" => sizes(),
        "terminalCursor" => words(&[("block", "Block"), ("bar", "Bar"), ("underline", "Underline")]),
        "terminalScrollback" => numbers(&[(1_000, "1,000"), (5_000, "5,000"), (20_000, "20,000"), (100_000, "100,000")]),
        "snapshotDelay" => numbers(&[(0, "None"), (3, "3s"), (5, "5s"), (10, "10s")]),
        "newThreadWorkspace" => words(&[("local", "Current checkout"), ("worktree", "New worktree")]),
        "prPollSeconds" => {
            let mut all = numbers(&[(60, "Every minute"), (120, "Every 2 minutes"), (300, "Every 5 minutes"), (0, "Paused")]);
            all[3].about = "No background checks or Auto-fix";
            all
        }
        "prMergeMethod" => words(&[("squash", "Squash and merge"), ("merge", "Create a merge commit"), ("rebase", "Rebase and merge")]),
        "cleanupInactiveDays" | "cleanupAttachmentsDays" => numbers(&[(0, "Off"), (3, "3 days"), (7, "7 days"), (14, "14 days"), (30, "30 days")]),
        "cleanupKeep" => vec![
            told("uncommitted", "Uncommitted changes", ""), told("unpushed", "Uncommitted or unpushed", "Also keep commits not on a remote"), told("none", "Never keep", "Delete local changes too"),
        ],
        "interfaceFont" => words(&[("system", "System"), ("figtree", "Figtree")]),
        "textSize" => words(&[("small", "Small"), ("default", "Default"), ("large", "Large")]),
        "updates" => words(&[("off", "Off"), ("check", "Tell me"), ("install", "Install")]),
        "automationsLateHours" => numbers(&[(0, "Skip it"), (1, "Within an hour"), (6, "Within 6 hours"), (24, "Within a day")]),
        "automationMode" => crate::work::models::MODES.iter().filter(|one| ["supervised", "auto_edits", "auto", "full_access"].contains(&one.0)).map(|(mode, name, about)| told(mode, name, about)).collect(),
        "openAgentsAs" => words(&[("chat", "Chat"), ("terminal", "Terminal")]),
        "kodeCliHealthInterval" => numbers(&[(0, "Never"), (60, "Every minute"), (300, "Every 5 minutes"), (900, "Every 15 minutes"), (3600, "Every hour")]),
        "defaultKodeMode" | "snapshotMode" => crate::work::models::MODES.iter().map(|(mode, name, about)| told(mode, name, about)).collect(),
        _ => Vec::new(),
    }
}

/// What a setting's menu button says now.
pub fn chosen(key: &str, settings: &Settings) -> String {
    let now = settings.value(key);
    let same = |one: &Choice| one.value == *now || one.value.as_f64().is_some_and(|n| now.as_f64() == Some(n));
    match choices(key).into_iter().find(same) {
        Some(one) => one.label,
        None if key == "kodeCliHealthInterval" => format!("Every {} seconds", settings.number(key)),
        None => now.as_str().map(str::to_string).unwrap_or_else(|| now.to_string()),
    }
}

// ── The list of pages ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page { pub id: &'static str, pub label: &'static str, pub icon: &'static str, /** More words the search finds it by. */ pub words: &'static str }

const fn here(id: &'static str, label: &'static str, icon: &'static str, words: &'static str) -> Page { Page { id, label, icon, words } }

pub const GROUPS: &[(&str, &[Page])] = &[
    ("", &[here("general", "General", "home", "send enter navigator delete version about privacy update install release notes")]),
    ("Agents", &[
        here("providers", "Agents", "bot", "accounts model mode permissions reasoning fast default chat terminal providers claude codex cursor gemini opencode api key byok cli models subscription sign in"),
        here("personalization", "Personalization", "personal", "about me name custom instructions style concise memory remember forget agents.md claude.md kode.md permissions always allow"),
        here("agents", "Chat agents", "research", "research code marketing planner specialist"),
        here("skills", "Plugins and skills", "puzzle", "plugin skill marketplace hooks install slash commands"),
        here("automations", "Automations", "due", "schedule scheduled repeat pause missed webhook run"),
    ]),
    ("Connections", &[
        here("remote", "Remote control", "devices", "phone mobile web remote away anywhere qr pair approve"),
        here("mcp", "Apps and MCP servers", "plug", "connectors github notion vercel gmail calendar drive todoist tools server mcp"),
    ]),
    ("Workspace", &[
        here("source-control", "Git and review", "branch", "git github gitlab bitbucket pull request pr merge auto-fix ci diff whitespace source control"),
        here("terminal", "Terminal and editor", "terminal", "shell font size cursor scrollback copy format on save wrap minimap tags"),
        here("storage", "Worktrees and storage", "hard-drive", "worktrees disk space cleanup delete"),
        here("snapshots", "Snapshots", "snapshot", "screenshot screen capture accessibility"),
    ]),
    ("App", &[
        here("appearance", "Appearance", "looks", "dark light theme font zoom animation text size motion"),
        here("notifications", "Notifications", "bell", "alerts sound toast reminders limit resume"),
        here("shortcuts", "Keyboard shortcuts", "keyboard", "keybindings hotkeys keys"),
        here("data", "Data", "archive", "archive archived clear"),
    ]),
];

/// Under the list, always in reach.
pub const FOOT: &[Page] = &[here("usage", "Usage", "usage", "limits credits billing plan"), here("account", "Account", "account", "sign out plan billing profile")];

pub fn all_pages() -> impl Iterator<Item = &'static Page> { GROUPS.iter().flat_map(|(_, pages)| pages.iter()).chain(FOOT) }

/// Pages as the list shows them for what is typed above it.
pub fn found(words: &str) -> Vec<(&'static str, Vec<Page>)> {
    let words = words.trim().to_lowercase();
    if words.is_empty() { return GROUPS.iter().map(|(label, pages)| (*label, pages.to_vec())).collect() }
    let hits: Vec<Page> = all_pages().filter(|page| format!("{} {}", page.label, page.words).to_lowercase().contains(&words)).copied().collect();
    if hits.is_empty() { Vec::new() } else { vec![("", hits)] }
}

/// The page an id means; older names still work.
pub fn page_id(id: &str) -> &'static str {
    let id = match id {
        "byok" | "models" => "providers",
        "keybindings" => "shortcuts",
        "archive" => "data",
        "plugins" => "skills",
        "scheduled" => "automations",
        "connectors" => "mcp",
        "git" => "source-control",
        "worktrees" => "storage",
        "memory" | "permissions" => "personalization",
        id => id,
    };
    all_pages().find(|page| page.id == id).map_or("general", |page| page.id)
}

pub fn title(id: &str) -> &'static str { all_pages().find(|page| page.id == id).map_or("", |page| page.label) }

/// "1.2 GB"
pub fn bytes(count: f64) -> String {
    if count < 1024.0 { return format!("{count:.0} B") }
    let (mut size, mut unit) = (count / 1024.0, 0);
    while size >= 1024.0 && unit < 3 { size /= 1024.0; unit += 1; }
    let unit = ["KB", "MB", "GB", "TB"][unit];
    if size >= 100.0 { format!("{size:.0} {unit}") } else { format!("{size:.1} {unit}") }
}

/// "~/work" for a folder at home.
pub fn at_home(path: &str) -> String {
    match dirs::home_dir().and_then(|home| path.strip_prefix(home.to_str()?).filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\'])).map(|rest| format!("~{rest}"))) { Some(short) => short, None => path.into() }
}

pub const THIS: &str = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };

/// "3 items", "1 item".
pub fn many(count: usize, one: &str) -> String { format!("{count} {one}{}", if count == 1 { "" } else { "s" }) }

#[cfg(test)]
mod tests;
