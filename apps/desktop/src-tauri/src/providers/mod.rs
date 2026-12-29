// The agents in Settings → Providers: which are on this computer, what they
// can run, and how each one is started.

mod health;
mod turn;
#[cfg(feature = "native")]
pub use turn::own_servers;

pub use health::*;
pub use turn::*;

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::cli_agents::{CliConfig, CliProvider, CliStatus};
use crate::device::settings::{Provider, ProviderConfig, Settings};

/// Names, links and commands per agent; the window shows the same file.
#[derive(Deserialize)]
struct Catalog {
    presets: HashMap<String, Preset>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preset {
    name: String,
    command: String,
    registry_id: Option<String>,
}

static CATALOG: LazyLock<Catalog> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../src/lib/agent-catalog.json")).expect("agent catalog"));

/// Agents worth looking for that aren't in your list. (`npx` ones always look installed.)
const LOOK_FOR: [&str; 8] = ["gemini", "antigravity", "opencode", "copilot", "qwen", "goose", "auggie", "kimi"];

/// Split typed arguments like a shell would (quotes group words).
fn words(text: &str) -> Vec<String> {
    static WORD: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r#""([^"]*)"|'([^']*)'|(\S+)"#).unwrap());
    WORD.captures_iter(text)
        .filter_map(|found| found.iter().skip(1).flatten().next().map(|word| word.as_str().to_string()))
        .collect()
}

pub fn launch_config(provider: &Provider) -> CliConfig {
    let named = |secret: bool| provider.variables.iter().filter(move |v| v.secret == secret && !v.name.trim().is_empty());
    CliConfig {
        instance: provider.id.clone(),
        binary_path: provider.config.binary_path.trim().into(),
        home_dir: provider.config.home_dir.trim().into(),
        launch_args: words(&provider.config.launch_args),
        command: words(&provider.config.command),
        preset: provider.preset.clone().unwrap_or_default(),
        auth_method: provider.config.auth_method.clone(),
        env: named(false).map(|v| (v.name.trim().to_string(), v.value.clone())).collect(),
        secret_env: named(true).map(|v| v.name.trim().to_string()).collect(),
    }
}

fn unlisted(settings: &Settings) -> Vec<Provider> {
    let (seen, listed) = (settings.words("kodeAgentsSeen"), settings.providers());
    LOOK_FOR
        .into_iter()
        .filter(|preset| !seen.iter().any(|id| id == preset))
        .filter_map(|preset| Some((preset, CATALOG.presets.get(preset)?)))
        .filter(|(id, preset)| {
            !listed.iter().any(|p| {
                p.preset.as_deref() == Some(id) || p.id == *id || p.registry.as_ref().is_some_and(|from| Some(&from.id) == preset.registry_id.as_ref())
            })
        })
        .map(|(id, preset)| Provider {
            id: id.into(),
            kind: CliProvider::Acp,
            preset: Some(id.into()),
            registry: None,
            label: preset.name.clone(),
            accent: None,
            open_as: None,
            enabled: true,
            built_in: false,
            config: ProviderConfig { command: preset.command.clone(), ..Default::default() },
            variables: Vec::new(),
            models: Default::default(),
        })
        .collect()
}

/// An agent found on this computer for the first time joins the list, switched
/// on. Only once: turn it off or remove it and it stays that way.
fn with_found(settings: &Settings, looked_for: &[Provider], statuses: &[CliStatus]) -> Option<(Vec<Provider>, Vec<String>)> {
    let (mut list, mut seen) = (settings.providers(), settings.words("kodeAgentsSeen"));
    let is_new = |p: &Provider| !seen.contains(&p.id) && statuses.iter().any(|s| s.installed && s.instance == p.id);
    let added: Vec<Provider> = looked_for.iter().filter(|p| is_new(p) && !list.iter().any(|known| known.id == p.id)).cloned().collect();
    let built_in: Vec<String> = list.iter().filter(|p| p.built_in && is_new(p)).map(|p| p.id.clone()).collect();
    if added.is_empty() && built_in.is_empty() {
        return None;
    }
    // Someone who already chose among Claude Code, Codex and Cursor keeps that choice.
    if !list.iter().any(|p| p.built_in && p.enabled) {
        list.iter_mut().filter(|p| built_in.contains(&p.id)).for_each(|p| p.enabled = true);
    }
    seen.extend(built_in);
    seen.extend(added.iter().map(|p| p.id.clone()));
    list.extend(added);
    Some((list, seen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::settings;
    use serde_json::{json, Value};

    fn installed(ids: &[&str]) -> Vec<CliStatus> {
        ids.iter().map(|id| CliStatus::found(id)).collect()
    }

    fn enabled(list: &[Provider]) -> Vec<&str> {
        list.iter().filter(|p| p.enabled).map(|p| p.id.as_str()).collect()
    }

    fn with(list: &[Provider], seen: &[String]) -> Settings {
        settings::from(json!({ "kodeProviders": list, "kodeAgentsSeen": seen }))
    }

    #[test]
    fn found_agents_join_once_switched_on() {
        let start = settings::from(json!({}));
        let looking = unlisted(&start);
        assert_eq!(looking.len(), LOOK_FOR.len());
        let (list, seen) = with_found(&start, &looking, &installed(&["claude", "gemini", "opencode"])).unwrap();
        assert_eq!(enabled(&list), ["claude", "gemini", "opencode"]);
        // Removed or switched off, it doesn't come back.
        let removed: Vec<Provider> = list.into_iter().filter(|p| p.id != "gemini").collect();
        let after = with(&removed, &seen);
        assert!(!unlisted(&after).iter().any(|p| p.id == "gemini"));
        assert!(with_found(&after, &unlisted(&after), &installed(&["claude", "gemini", "opencode"])).is_none());
    }

    #[test]
    fn a_choice_among_the_built_in_agents_is_kept() {
        let start = settings::from(json!({ "kodeProviders": [{ "id": "codex", "kind": "codex", "builtIn": true, "enabled": true }] }));
        let (list, _) = with_found(&start, &[], &installed(&["claude", "codex", "cursor"])).unwrap();
        assert_eq!(enabled(&list), ["codex"]);
    }

    #[test]
    fn an_agent_you_added_yourself_is_not_looked_for() {
        let own = settings::from(json!({ "kodeProviders": [
            { "id": "my-gemini", "kind": "acp", "preset": "gemini" },
            { "id": "agy", "kind": "acp", "registry": { "id": "antigravity-acp", "name": "A", "icon": null, "binary": true } },
        ] }));
        assert!(!unlisted(&own).iter().any(|p| p.id == "gemini" || p.id == "antigravity"));
    }

    #[test]
    fn launch_settings_become_a_command() {
        let provider: Provider = serde_json::from_value(json!({
            "id": "work", "kind": "acp", "preset": "custom",
            "config": { "homeDir": " ~/w ", "launchArgs": r#"--a "two words" 'x y' """#, "command": "npx -y agent" },
            "variables": [
                { "name": " A ", "value": "1", "secret": false }, { "name": "KEY", "value": "", "secret": true }, { "name": "", "value": "x" },
            ],
        }))
        .unwrap();
        let config = launch_config(&provider);
        assert_eq!(config.launch_args, ["--a", "two words", "x y", ""]);
        assert_eq!((config.command, config.home_dir.as_str()), (vec!["npx".to_string(), "-y".into(), "agent".into()], "~/w"));
        assert_eq!((config.env, config.secret_env), (HashMap::from([("A".to_string(), "1".to_string())]), vec!["KEY".to_string()]));
    }

    #[test]
    fn every_preset_has_what_settings_shows() {
        let file: Value = serde_json::from_str(include_str!("../../../src/lib/agent-catalog.json")).unwrap();
        for info in file["presets"].as_object().unwrap().values().chain(file["kinds"].as_object().unwrap().values()) {
            assert!(info["name"].is_string() && info["install"].as_str().unwrap().starts_with("https://"));
        }
    }
}
