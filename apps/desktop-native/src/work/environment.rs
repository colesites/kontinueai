// What a project is run with: its name, variables, scripts and setup.
// Kept on this device under the same key as the original app.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use engine::device::settings::{self, Settings};
use serde_json::{Map, Value};

const KEY: &str = "kontinue.kode.environments";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Variable { pub name: String, pub value: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Script { pub name: String, pub command: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub variables: Vec<Variable>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<Script>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<String>,
    /// Settings that stand in for the general ones here, kept as they are.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Value>,
}

impl Environment {
    /// For what runs in the project.
    pub fn variables(&self) -> HashMap<String, String> {
        self.variables.iter().filter(|one| !one.name.trim().is_empty()).map(|one| (one.name.trim().into(), one.value.clone())).collect()
    }
}

fn all() -> BTreeMap<String, Value> { engine::device::store().json(KEY) }

pub fn of(path: &str) -> Environment { all().remove(path).and_then(|one| serde_json::from_value(one).ok()).unwrap_or_default() }

pub fn save(path: &str, environment: &Environment) {
    let mut kept = all();
    let Ok(value) = serde_json::to_value(environment) else { return };
    kept.insert(path.into(), value);
    if let Ok(text) = serde_json::to_string(&kept) { engine::device::store().set(KEY, text); }
}

// ── Settings of one project ─────────────────────────────────────────────────
//
// Last wins: Settings, then the project's .kode/settings.json, which a team can
// share, then what this computer keeps for the folder.

const FILE: &str = ".kode/settings.json";

/// Each project's file, read once and again when it is saved.
static FILES: std::sync::Mutex<BTreeMap<String, Map<String, Value>>> = std::sync::Mutex::new(BTreeMap::new());

/// Only the settings a project can have, when they make sense.
pub fn sanitized(raw: Option<&Value>) -> Map<String, Value> {
    let Some(raw) = raw.and_then(Value::as_object) else { return Map::new() };
    let fits = |key: &str, value: &Value| match key {
        "defaultKodeModel" => value.is_string() || value.is_null(),
        "defaultKodeMode" => value.as_str().is_some_and(|mode| ["supervised", "auto_edits", "auto", "full_access", "plan"].contains(&mode)),
        "kodeReasoning" => value.as_str().is_some_and(|effort| ["off", "low", "medium", "high", "xhigh", "max"].contains(&effort)),
        "kodeFastMode" | "sendOnEnter" => value.is_boolean(),
        "kodeContextWindow" => value.is_null() || value.as_f64().is_some_and(|size| size > 0.0),
        _ => false,
    };
    raw.iter().filter(|(key, value)| fits(key, value)).map(|(key, value)| (key.clone(), value.clone())).collect()
}

pub fn in_project(root: &str, fresh: bool) -> Map<String, Value> {
    let mut files = FILES.lock().unwrap_or_else(|broken| broken.into_inner());
    if let Some(known) = files.get(root).filter(|_| !fresh) { return known.clone() }
    let read = std::fs::read_to_string(std::path::Path::new(root).join(FILE)).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let found = sanitized(read.as_ref());
    files.insert(root.into(), found.clone());
    found
}

pub fn save_in_project(root: &str, settings: &Map<String, Value>) -> Result<(), String> {
    let clean = sanitized(Some(&Value::Object(settings.clone())));
    let text = serde_json::to_string_pretty(&clean).map_err(|error| error.to_string())?;
    engine::api::write_file(root.into(), FILE.into(), text + "\n")?;
    FILES.lock().unwrap_or_else(|broken| broken.into_inner()).insert(root.into(), clean);
    Ok(())
}

/// The settings that count in a project.
pub fn settings(root: Option<&str>) -> Settings {
    let Some(root) = root else { return settings::read() };
    let mut own = in_project(root, false);
    own.extend(sanitized(of(root).settings.as_ref()));
    settings::with(own)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_settings_that_make_sense_count() {
        let kept = sanitized(Some(&json!({ "defaultKodeMode": "yolo", "kodeFastMode": "yes", "textSize": "large", "kodeContextWindow": 128000, "kodeReasoning": "high" })));
        assert_eq!(Value::Object(kept), json!({ "kodeContextWindow": 128000, "kodeReasoning": "high" }));
    }
}
