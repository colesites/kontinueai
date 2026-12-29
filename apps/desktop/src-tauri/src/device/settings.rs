// The app's settings: defaults, checks, and carrying over older formats.
//
// The defaults live in src/lib/settings-defaults.json, which the window reads
// too. A saved value that doesn't fit its setting falls back to the default,
// so a damaged or hand-edited file can't break a screen.

use std::sync::{Arc, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::Emitter;

use crate::cli_agents::CliProvider;

const KEY: &str = "kontinue.settings.v1";
/// Told to the window when Rust changed a setting itself.
const CHANGED: &str = "settings-changed";

static DEFAULTS: LazyLock<Map<String, Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../src/lib/settings-defaults.json")).expect("settings defaults"));

const MODES: &[&str] = &["supervised", "auto_edits", "auto", "full_access", "design", "ask", "plan"];

/// Settings that take one of a few words.
const CHOICES: &[(&str, &[&str])] = &[
    ("defaultKodeMode", MODES),
    ("snapshotMode", MODES),
    ("textSize", &["small", "default", "large"]),
    ("kodeReasoning", &["off", "low", "medium", "high", "xhigh", "max"]),
    ("responseStyle", &["default", "concise", "explanatory", "learning", "formal"]),
    ("sidebarGroup", &["project", "recent"]),
    ("interfaceFont", &["system", "figtree"]),
    ("prMergeMethod", &["squash", "merge", "rebase"]),
    ("threadNotifications", &["off", "background", "always"]),
    ("newThreadWorkspace", &["local", "worktree"]),
    ("openAgentsAs", &["chat", "terminal"]),
    ("terminalCursor", &["block", "bar", "underline"]),
    ("diffLayout", &["stacked", "split"]),
    ("projectOrder", &["recent", "added", "name"]),
    ("updates", &["off", "check", "install"]),
    ("automationMode", &["supervised", "auto_edits", "auto", "full_access"]),
    ("cleanupKeep", &["uncommitted", "unpushed", "none"]),
];

/// The first format kept these three instead of one list of agents.
const LEGACY: [&str; 3] = ["kodeCliProviders", "kodeCliConfig", "kodeCliModels"];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderConfig {
    pub binary_path: String,
    pub home_dir: String,
    pub launch_args: String,
    pub command: String,
    pub auth_method: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    /// Empty for a secret: its value is in the keychain.
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomModel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderModels {
    pub disabled: Vec<String>,
    pub custom: Vec<CustomModel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegistryRef {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    #[serde(default)]
    pub binary: bool,
}

/// One agent in Settings → Providers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub kind: CliProvider,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<RegistryRef>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_as: Option<String>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub built_in: bool,
    #[serde(default)]
    pub config: ProviderConfig,
    #[serde(default)]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub models: ProviderModels,
}

/// Cheap to copy: they are read many times a second and seldom change.
#[derive(Clone)]
pub struct Settings(Arc<Map<String, Value>>);

impl Settings {
    pub fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or_default()
    }

    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn number(&self, key: &str) -> f64 {
        self.0.get(key).and_then(Value::as_f64).unwrap_or_default()
    }

    pub fn list<T: serde::de::DeserializeOwned>(&self, key: &str) -> Vec<T> {
        let items = self.0.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        items.into_iter().filter_map(|item| serde_json::from_value(item).ok()).collect()
    }

    pub fn words(&self, key: &str) -> Vec<String> {
        self.list(key)
    }

    pub fn value(&self, key: &str) -> &Value {
        self.0.get(key).unwrap_or(&Value::Null)
    }

    /// Settings as saved, checked like any others.
    pub fn from_value(saved: Value) -> Self {
        Self(Arc::new(normalize(saved.as_object().unwrap_or(&Map::new()))))
    }

    pub fn providers(&self) -> Vec<Provider> {
        self.list("kodeProviders")
    }
}

fn fits(key: &str, value: &Value, default: &Value) -> bool {
    if let Some((_, words)) = CHOICES.iter().find(|(name, _)| *name == key) {
        return value.as_str().is_some_and(|word| words.contains(&word));
    }
    match (value, default) {
        // Unset by default: a model id, or a number of tokens.
        (Value::Null, Value::Null) => true,
        (Value::Number(n), Value::Null) => key == "kodeContextWindow" && n.as_f64().is_some_and(|n| n > 0.0),
        (Value::String(_), Value::Null) => key != "kodeContextWindow",
        (Value::Number(n), Value::Number(_)) => n.as_f64().is_some_and(|n| n >= 0.0),
        (Value::Bool(_), Value::Bool(_))
        | (Value::String(_), Value::String(_))
        | (Value::Array(_), Value::Array(_))
        | (Value::Object(_), Value::Object(_)) => true,
        _ => false,
    }
}

/// Every agent with all its fields; Claude Code, Codex and Cursor always there and first.
fn providers(saved: &Map<String, Value>) -> Vec<Provider> {
    let built_in: Vec<Provider> = Settings(Arc::new(DEFAULTS.clone())).providers();
    let mut list: Vec<Provider> = Vec::new();
    for provider in Settings(Arc::new(saved.clone())).providers() {
        if !list.iter().any(|known| known.id == provider.id) {
            list.push(provider);
        }
    }
    let legacy = |name: &str, id: &str| saved.get(name).and_then(|all| all.get(id)).cloned();
    for base in &built_in {
        if list.iter().any(|provider| provider.id == base.id) {
            continue;
        }
        list.push(Provider {
            enabled: legacy("kodeCliProviders", &base.id) == Some(Value::Bool(true)),
            config: legacy("kodeCliConfig", &base.id).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(),
            models: legacy("kodeCliModels", &base.id).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default(),
            ..base.clone()
        });
    }
    list.sort_by_key(|p| built_in.iter().position(|b| p.built_in && b.id == p.id).unwrap_or(built_in.len()));
    list
}

fn normalize(saved: &Map<String, Value>) -> Map<String, Value> {
    let mut out = DEFAULTS.clone();
    for (key, value) in saved {
        if LEGACY.contains(&key.as_str()) {
            continue;
        }
        // One this version doesn't know stays, for the newer version that does.
        if DEFAULTS.get(key).is_none_or(|default| fits(key, value, default)) {
            out.insert(key.clone(), value.clone());
        }
    }
    out.insert("kodeProviders".into(), serde_json::to_value(providers(saved)).unwrap_or_default());
    out
}

/// Changes read and write back the whole set: one at a time.
static CHANGING: Mutex<()> = Mutex::new(());

pub fn read() -> Settings {
    /// The entry as it was last read, and what it said.
    static READ: Mutex<Option<(String, Settings)>> = Mutex::new(None);
    let now = super::store().get(KEY).unwrap_or_default();
    let mut read = READ.lock().unwrap();
    match &*read {
        Some((text, settings)) if *text == now => settings.clone(),
        _ => {
            let settings = Settings(Arc::new(normalize(&serde_json::from_str(&now).unwrap_or_default())));
            *read = Some((now, settings.clone()));
            settings
        }
    }
}

/// The settings with some of them different, as in one project.
pub fn with(patch: Map<String, Value>) -> Settings {
    let read = read();
    if patch.is_empty() {
        return read;
    }
    let mut all = (*read.0).clone();
    all.extend(patch);
    Settings(Arc::new(normalize(&all)))
}

pub fn get() -> Value {
    Value::Object((*read().0).clone())
}

fn change(patch: impl FnOnce(&Settings) -> Option<Map<String, Value>>) -> Option<Value> {
    let _one = CHANGING.lock().unwrap();
    let current = read();
    let patch = patch(&current)?;
    let mut next = (*current.0).clone();
    next.extend(patch);
    let next = Value::Object(normalize(&next));
    super::store().set(KEY, next.to_string());
    Some(next)
}

/// Rust changing a setting itself; the window hears about it.
pub fn update(app: &tauri::AppHandle, patch: impl FnOnce(&Settings) -> Option<Map<String, Value>>) {
    if let Some(settings) = change(patch) {
        let _ = app.emit(CHANGED, settings);
    }
}

/// The window changing settings; answers with what they are now.
#[tauri::command(async)]
pub fn settings_update(patch: Map<String, Value>) -> Value {
    change(|_| Some(patch)).unwrap_or_default()
}

#[cfg(test)]
pub fn from(saved: Value) -> Settings {
    Settings(Arc::new(normalize(saved.as_object().unwrap())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nothing_saved_means_the_defaults() {
        assert_eq!(*from(json!({})).0, *DEFAULTS);
        assert!(CHOICES.iter().all(|(key, words)| words.contains(&DEFAULTS[*key].as_str().unwrap())));
    }

    #[test]
    fn values_that_do_not_fit_fall_back() {
        let settings = from(json!({
            "textSize": "huge", "sendOnEnter": "yes", "terminalFontSize": -3, "railHidden": {}, "diffLayout": "split",
            "kodeContextWindow": 200000, "defaultKodeModel": "a/b", "snapshotModel": 4, "fromTheFuture": [1],
        }));
        assert_eq!(settings.text("textSize"), "default");
        assert!(settings.flag("sendOnEnter"));
        assert_eq!(settings.number("terminalFontSize"), 12.0);
        assert!(settings.words("railHidden").is_empty());
        assert_eq!((settings.text("diffLayout"), settings.text("defaultKodeModel")), ("split", "a/b"));
        assert_eq!(settings.number("kodeContextWindow"), 200000.0);
        assert_eq!((&settings.0["snapshotModel"], &settings.0["fromTheFuture"]), (&Value::Null, &json!([1])));
    }

    #[test]
    fn built_in_agents_are_always_there_and_first() {
        let settings = from(json!({ "kodeProviders": [
            { "id": "work", "kind": "claude", "label": "Work", "enabled": true, "config": { "homeDir": "~/.claude-work" } },
            { "id": "work", "kind": "codex" }, { "broken": true },
            { "id": "codex", "kind": "codex", "label": "Codex", "enabled": true, "builtIn": true },
        ] }));
        let list = settings.providers();
        assert_eq!(list.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["claude", "codex", "cursor", "work"]);
        assert_eq!(list.iter().filter(|p| p.enabled).count(), 2);
        assert_eq!((list[3].config.home_dir.as_str(), &list[3].accent), ("~/.claude-work", &None));
        // The window reads these fields without checking for them.
        assert_eq!(settings.0["kodeProviders"][3]["models"], json!({ "disabled": [], "custom": [] }));
    }

    #[test]
    fn the_first_format_is_carried_over() {
        let settings = from(json!({
            "kodeCliProviders": { "claude": true },
            "kodeCliConfig": { "claude": { "homeDir": "~/c" } },
            "kodeCliModels": { "codex": { "disabled": ["x"] } },
        }));
        let list = settings.providers();
        assert!(list[0].enabled && !list[1].enabled);
        assert_eq!((list[0].config.home_dir.as_str(), &list[1].models.disabled), ("~/c", &vec!["x".to_string()]));
        assert!(LEGACY.iter().all(|key| !settings.0.contains_key(*key)));
    }

    #[test]
    fn a_change_keeps_everything_else() {
        settings_update(json!({ "branchPrefix": "me/" }).as_object().unwrap().clone());
        let after = settings_update(json!({ "autoReview": true, "textSize": "nope" }).as_object().unwrap().clone());
        assert_eq!((&after["branchPrefix"], &after["autoReview"], &after["textSize"]), (&json!("me/"), &json!(true), &json!("default")));
        assert_eq!(get(), after);
    }
}
