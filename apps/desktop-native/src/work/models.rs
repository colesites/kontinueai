// The models a thread can run on: your own agents' (Claude Code, Codex, …),
// as they list them, and Kontinue's, as the server lists them.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use engine::cli_agents::CliProvider;
use engine::device::settings::{Provider, Settings};
use serde::Deserialize;
use serde_json::Value;

use super::shelf::Shelf;
use crate::models::CodeModel;

pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
const DEFAULT_CONTEXT: f64 = 256_000.0;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Listed { pub id: String, pub name: String, older: bool, efforts: Vec<String>, /** The agent was asked for its levels. */ asked: bool, /** Added by you. */ #[serde(skip)] pub custom: bool }

/// Names Claude Code takes, and Codex's until it has listed its own.
static BUILT_IN: LazyLock<HashMap<String, Vec<Listed>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../desktop/src/lib/agent-models.json")).expect("agent models"));
static AGENTS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../../desktop/src/lib/agent-catalog.json")).expect("agent catalog"));

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub logo: String,
    /// "Claude Code", or "Kontinue".
    pub group: String,
    pub older: bool,
    pub included: bool,
    pub needs: String,
    pub efforts: Vec<String>,
    /// The agent hasn't said its levels yet; the thread's goes along anyway.
    pub guess_effort: bool,
    pub can_disable: bool,
    pub window: Option<f64>,
    /// The agent's id; "" for Kontinue's.
    pub agent: String,
    pub about: String,
    /// "light", "standard", "frontier" or "ultra"; "" for agents' models.
    pub tier: String,
    /// What a request uses, next to the default model.
    pub uses: Option<f64>,
    pub fast: bool,
    /// The agent can be told to keep less in mind than the model has room for.
    pub trims: bool,
    /// Some agents list a model once for each level: which id is which.
    pub forms: Vec<Form>,
    /// What stands in the way: a version that is too old.
    pub issue: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form { pub model: String, /** "" for the model's own. */ pub level: String, pub thinks: bool, pub fast: bool }

/// The size of a window nobody has said yet: all there is.
pub const ALL: f64 = f64::MAX;

/// "gpt-5.3-codex-high-fast" is GPT-5.3 Codex, at high, fast. Models that come
/// in several forms become one, with levels to choose from.
fn gathered(all: Vec<Listed>) -> Vec<(Listed, Vec<Form>)> {
    const LEVELS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    let ids: HashSet<String> = all.iter().map(|one| one.id.clone()).collect();
    // "-max" ends some models' own names: those come with levels behind it.
    let own = |base: &str| LEVELS.iter().any(|level| ids.contains(&format!("{base}-{level}"))) || ids.contains(&format!("{base}-thinking"));
    let read = |id: &str| {
        let mut form = Form { model: id.into(), ..Form::default() };
        let mut base = id;
        if id.contains('[') { return (id.to_string(), form) }
        while let Some((rest, last)) = base.rsplit_once('-') {
            match last {
                "fast" if !form.fast => form.fast = true,
                "thinking" if !form.thinks => form.thinks = true,
                level if form.level.is_empty() && LEVELS.contains(&level) && !(level == "max" && own(base)) => form.level = level.into(),
                _ => break,
            }
            base = rest;
        }
        // "gpt-5-extra-high"
        if form.level == "high" && let Some(rest) = base.strip_suffix("-extra") { (form.level, base) = ("xhigh".into(), rest); }
        (base.to_string(), form)
    };
    let mut out: Vec<(String, Listed, Vec<Form>)> = Vec::new();
    for one in all {
        let (base, form) = read(&one.id);
        match out.iter_mut().find(|(known, first, _)| *known == base && !first.custom && !one.custom) {
            Some((_, _, forms)) => forms.push(form),
            None => out.push((base, one, vec![form])),
        }
    }
    out.into_iter().map(|(base, mut first, forms)| {
        if forms.len() < 2 { return (first, Vec::new()) }
        // The plainest one stands for all of them.
        let plain = forms.iter().min_by_key(|form| (form.fast, !form.level.is_empty() && form.level != "medium", form.thinks)).cloned().unwrap_or_default();
        let mut words: Vec<&str> = first.name.split_whitespace().collect();
        while words.len() > 1 && matches!(words[words.len() - 1].to_lowercase().trim_matches(['(', ')']), "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "extra" | "fast" | "thinking") || words.len() > 1 && words[words.len() - 1].eq_ignore_ascii_case("max") && !base.ends_with("-max") {
            words.pop();
        }
        first.name = words.join(" ");
        first.id = plain.model;
        (first, forms)
    }).collect()
}

/// Why an agent's models can't run, and what helps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Trouble { pub agent: String, pub said: String, pub action: String, pub copies: String }

/// "cli:claude:claude-opus-5-6" → ("claude", "claude-opus-5-6")
pub fn agent_model(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix("cli:")?.split_once(':').filter(|(agent, _)| !agent.is_empty())
}

pub fn kind_name(kind: CliProvider) -> &'static str {
    match kind {
        CliProvider::Claude => "claude",
        CliProvider::Codex => "codex",
        CliProvider::Cursor => "cursor",
        CliProvider::Acp => "acp",
    }
}

/// What agent-catalog.json says of an agent: name, logo, plan, sign-in command.
pub fn about(provider: &Provider) -> &'static Value {
    match provider.kind {
        CliProvider::Acp => &AGENTS["presets"][provider.preset.as_deref().unwrap_or("custom")],
        kind => &AGENTS["kinds"][kind_name(kind)],
    }
}

pub fn logo(provider: &Provider) -> String {
    logo_named(about(provider)["logo"].as_str().unwrap_or_default())
}

pub fn logo_named(name: &str) -> String {
    if name == "anthropic" { "claude" } else { name }.to_string()
}

/// Accounts with one agent have this in common.
pub fn account(provider: &Provider) -> String {
    match (provider.kind, provider.preset.as_deref().unwrap_or("custom"), &provider.registry) {
        (CliProvider::Acp, "custom", Some(registry)) => format!("acp:registry:{}", registry.id),
        (CliProvider::Acp, preset, _) => format!("acp:{preset}"),
        (kind, ..) => kind_name(kind).into(),
    }
}

/// Of several accounts with one agent, only the active one is offered.
pub fn active(provider: &Provider, settings: &Settings) -> bool {
    let key = account(provider);
    if key == "acp:custom" {
        return true;
    }
    let all: Vec<Provider> = settings.providers().into_iter().filter(|one| account(one) == key).collect();
    let chosen = settings.value("kodeActiveAccounts")[&key].as_str().map(str::to_string);
    let on = |id: &str| all.iter().any(|one| one.enabled && one.id == id);
    let first = all.iter().find(|one| one.enabled).or(all.first()).map(|one| one.id.clone());
    chosen.filter(|id| on(id)).or(first).as_deref() == Some(&provider.id)
}

/// Signed-in accounts with the same agent as this one: id and name.
pub fn other_accounts(settings: &Settings, state: &Value, agent: &str) -> Vec<(String, String)> {
    let all = settings.providers();
    let Some(key) = all.iter().find(|one| one.id == agent).map(account).filter(|key| key != "acp:custom") else { return Vec::new() };
    let fits = |one: &&Provider| one.id != agent && one.enabled && account(one) == key && status(state, &one.id)["loggedIn"] != false;
    all.iter().filter(fits).map(|one| (one.id.clone(), one.label.clone())).collect()
}

/// An agent you have more than one account with: its name, and the accounts
/// that are on, by id and label.
pub struct Group { pub agent: String, pub accounts: Vec<(String, String)> }

pub fn account_groups(settings: &Settings) -> Vec<Group> {
    let all = settings.providers();
    let mut keys: Vec<String> = Vec::new();
    for key in all.iter().map(account) {
        if key != "acp:custom" && !keys.contains(&key) { keys.push(key); }
    }
    keys.into_iter().filter_map(|key| {
        let mine: Vec<&Provider> = all.iter().filter(|one| account(one) == key).collect();
        let agent = about(mine.first()?)["name"].as_str().unwrap_or_default().to_string();
        (mine.len() > 1).then(|| Group { agent, accounts: mine.iter().filter(|one| one.enabled).map(|one| (one.id.clone(), one.label.clone())).collect() })
    }).collect()
}

/// Those accounts for `/switch-<account>`: id, label, and the agent's name.
pub fn accounts(settings: &Settings) -> Vec<(String, String, String)> {
    account_groups(settings).into_iter().flat_map(|group| group.accounts.into_iter().map(move |(id, label)| (id, label, group.agent.clone()))).collect()
}

/// A Claude Code or Codex that is signed in but turned off: id and label.
pub fn ready_but_off(settings: &Settings, state: &Value) -> Option<(String, String)> {
    let fits = |one: &&Provider| !one.enabled && matches!(one.kind, CliProvider::Claude | CliProvider::Codex) && status(state, &one.id)["installed"] == true && status(state, &one.id)["loggedIn"] != false;
    settings.providers().iter().find(fits).map(|one| (one.id.clone(), one.label.clone()))
}

pub fn turn_on(agent: &str) {
    let mut all = engine::device::settings::read().value("kodeProviders").clone();
    if let Some(one) = all.as_array_mut().into_iter().flatten().find(|one| one["id"] == agent) {
        one["enabled"] = true.into();
        engine::device::settings::settings_update([("kodeProviders".to_string(), all)].into_iter().collect());
    }
}

/// Makes this account the one its agent's models run on.
pub fn activate(settings: &Settings, agent: &str) {
    let Some(provider) = settings.providers().into_iter().find(|one| one.id == agent) else { return };
    let mut active = settings.value("kodeActiveAccounts").clone();
    if !active.is_object() {
        active = serde_json::json!({});
    }
    active[account(&provider)] = agent.into();
    engine::device::settings::settings_update([("kodeActiveAccounts".to_string(), active)].into_iter().collect());
}

/// "GPT 5.3 High", "Opus 5 Thinking": the level is part of the model.
fn level_in_name(name: &str) -> bool {
    let words = ["minimal", "low", "medium", "high", "xhigh", "extra high", "max", "thinking", "reasoning", "non-thinking"];
    let name = format!(" {} ", name.to_lowercase().replace(['-', '_', '.', '/', '(', ')'], " "));
    words.iter().any(|word| name.contains(&format!(" {} ", word.replace('-', " "))))
}

/// "gpt-6-sol[context=272k,reasoning=medium]"
fn parameter(model: &str, names: &[&str]) -> Option<String> {
    let inside = model.strip_suffix(']')?.rsplit_once('[')?.1;
    inside.split(',').find_map(|part| part.split_once('=').filter(|(key, _)| names.contains(&key.trim())).map(|(_, value)| value.trim().to_lowercase()))
}

fn sized(text: &str) -> Option<f64> {
    let (number, by) = text.strip_suffix('m').map(|n| (n, 1e6)).or_else(|| text.strip_suffix('k').map(|n| (n, 1e3)))?;
    number.parse::<f64>().ok().map(|n| n * by).filter(|n| *n >= 32_000.0)
}

fn efforts(provider: &Provider, model: &Listed, shelf: &Shelf) -> (Vec<String>, bool) {
    let words = |list: &[&str]| list.iter().map(|word| word.to_string()).collect::<Vec<_>>();
    if let Some(level) = parameter(&model.id, &["reasoning_effort", "effort", "reasoning"]) {
        let mut list = words(&EFFORTS[..3]);
        if matches!(level.as_str(), "xhigh" | "max") {
            list.push(level);
        }
        return (list, false);
    }
    if level_in_name(&model.id) || level_in_name(&model.name) {
        return (Vec::new(), false);
    }
    if model.asked {
        return (model.efforts.iter().filter(|level| *level != "off" && *level != "minimal").cloned().collect(), false);
    }
    match provider.kind {
        // Haiku 4.5 thinks or not; it has no levels.
        CliProvider::Claude if model.id.contains("haiku-4") => (Vec::new(), false),
        CliProvider::Claude => (words(&EFFORTS), false),
        CliProvider::Codex if model.efforts.is_empty() => (words(&EFFORTS[..3]), false),
        CliProvider::Codex => (model.efforts.clone(), false),
        CliProvider::Cursor => (Vec::new(), false),
        CliProvider::Acp => {
            let id = format!("cli:{}:{}", provider.id, model.id);
            let known = [id, format!("cli:{}:*", provider.id)].iter().map(|key| shelf.efforts(key)).find(|list| !list.is_empty()).unwrap_or_default();
            let guess = known.is_empty();
            (known, guess)
        }
    }
}

/// How an agent stands on this computer, from the engine's `providers_state`.
pub fn status<'a>(state: &'a Value, agent: &str) -> &'a Value {
    state["statuses"].as_array().into_iter().flatten().find(|status| status["instance"] == agent).unwrap_or(&Value::Null)
}

/// The oldest version of the agent that knows a model.
fn since(model: &str, kind: CliProvider) -> Option<&'static str> {
    let any = |names: &[&str]| names.iter().any(|name| model.starts_with(name));
    match kind {
        CliProvider::Claude if any(&["claude-opus-5-6", "claude-sonnet-5-6"]) => Some("2.1.354"),
        CliProvider::Claude if any(&["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "claude-fable-5-1"]) => Some("2.1.293"),
        CliProvider::Codex if model == "gpt-6.3-astra" => Some("0.177.3"),
        _ => None,
    }
}

/// What stands between an agent's version and a model.
pub fn issue(model: &str, kind: CliProvider, version: Option<&str>) -> Option<String> {
    let (version, least) = (version?, since(model, kind)?);
    let parts = |text: &str| -> Vec<u32> { text.split(['.', '-']).map(|part| part.parse().unwrap_or(0)).collect() };
    let name = if kind == CliProvider::Claude { "Claude Code" } else { "Codex" };
    (parts(version) < parts(least)).then(|| format!("Needs {name} {least} or newer. You have {version}."))
}

/// Quoted for the shell, except a leading ~/, which it has to expand.
fn quoted(value: &str, windows: bool) -> String {
    let (home, rest) = value.strip_prefix("~/").map_or((false, value), |rest| (true, rest));
    // The terminal on Windows is PowerShell.
    if windows { return if home { format!("\"$HOME/{rest}\"") } else { format!("'{}'", value.replace('\'', "''")) } }
    if !value.is_empty() && value.chars().all(|c| c.is_alphanumeric() || "_@%+=:,./~-".contains(c)) { return value.into() }
    format!("{}'{}'", if home { "~/" } else { "" }, rest.replace('\'', "'\\''"))
}

/// `command` with one variable set for it.
pub fn with_variable(name: &str, value: &str, command: &str) -> String {
    if cfg!(windows) { format!("$env:{name}={}; {command}", quoted(value, true)) } else { format!("{name}={} {command}", quoted(value, false)) }
}

/// What to type in a terminal to start an agent's own interface.
pub fn shell_command(provider: &Provider, windows: bool) -> Option<String> {
    let home = provider.config.home_dir.trim();
    let at = |name: &str, command: String| if home.is_empty() { command } else if windows { format!("$env:{name}={}; {command}", quoted(home, true)) } else { format!("{name}={} {command}", quoted(home, false)) };
    let custom = provider.config.binary_path.trim();
    let binary = |name: &str| if custom.is_empty() { name.to_string() } else { format!("{}{}", if windows { "& " } else { "" }, quoted(custom, windows)) };
    Some(match (provider.kind, provider.preset.as_deref().unwrap_or("custom")) {
        (CliProvider::Claude, _) => at("CLAUDE_CONFIG_DIR", binary("claude")),
        (CliProvider::Codex, _) => at("CODEX_HOME", binary("codex")),
        (CliProvider::Cursor, _) => binary("cursor-agent"),
        (_, "gemini") => at("GEMINI_CLI_HOME", "gemini".into()),
        (_, "opencode") => at("XDG_DATA_HOME", "opencode".into()),
        (_, "goose") => "goose session".into(),
        (_, preset @ ("copilot" | "amp" | "qwen" | "auggie" | "kimi")) => preset.into(),
        _ => return None,
    })
}

/// An agent's own interface, when it is on and on this computer: name, command, logo.
fn in_terminal(one: &Provider, state: &Value) -> Option<(String, String, String)> {
    (one.enabled && status(state, &one.id)["installed"] == true).then_some(())?;
    Some((one.label.clone(), shell_command(one, cfg!(windows))?, logo(one)))
}

/// Every agent that can run in a terminal.
pub fn terminals(settings: &Settings, state: &Value) -> Vec<(String, String, String)> {
    settings.providers().iter().filter_map(|one| in_terminal(one, state)).collect()
}

/// Whether you want this agent in a terminal instead of a chat.
pub fn opens_in_terminal(agent: &Provider, settings: &Settings) -> bool {
    agent.open_as.as_deref().unwrap_or(settings.text("openAgentsAs")) == "terminal"
}

/// What a new thread runs when your default agent opens in a terminal.
pub fn default_terminal(settings: &Settings, state: &Value) -> Option<(String, String, String)> {
    let (agent, _) = agent_model(settings.text("defaultKodeModel"))?;
    let one = settings.providers().into_iter().find(|one| one.id == agent)?;
    opens_in_terminal(&one, settings).then(|| in_terminal(&one, state))?
}

/// Above an agent's models when something stands in the way: signed out, out
/// of date, or it didn't answer.
pub fn troubles(settings: &Settings, state: &Value, choices: &[Choice]) -> Vec<Trouble> {
    settings.providers().iter().filter(|provider| provider.enabled).filter_map(|provider| {
        let status = status(state, &provider.id);
        let trouble = |said: String, action: &str, copies: &str| Some(Trouble { agent: provider.id.clone(), said, action: action.into(), copies: copies.into() });
        if status["loggedIn"] == false {
            return trouble(format!("{} isn't signed in.", provider.label), "Sign in", "");
        }
        if let Some(error) = state["modelErrors"][&provider.id].as_str() {
            return trouble(error.into(), "Set up", "");
        }
        let old: Vec<&str> = choices.iter().filter(|one| one.agent == provider.id && !one.issue.is_empty()).map(|one| one.name.trim_start_matches("Claude ")).collect();
        if old.is_empty() {
            return None;
        }
        // Homebrew's stable Claude Code gets new versions late; replacing it is yours to do.
        if status["stableChannel"] == true {
            return trouble("Switch to claude-code@latest".into(), "Copy", "brew uninstall --cask claude-code && brew install --cask claude-code@latest");
        }
        trouble(format!("Update {} to use {}", provider.label, old.join(" and ")), "Update", "")
    }).collect()
}

/// Every model an agent offers: known names, what it says your account has, and yours.
pub fn catalog(provider: &Provider, state: &Value) -> Vec<Listed> {
    let from_account: Vec<Listed> = serde_json::from_value(state["accountModels"][&provider.id].clone()).unwrap_or_default();
    let mut ours = BUILT_IN.get(kind_name(provider.kind)).cloned().unwrap_or_default();
    // What Codex says this account has beats our list of names, except for what a newer Codex would add.
    if provider.kind == CliProvider::Codex && !from_account.is_empty() {
        let version = status(state, &provider.id)["version"].as_str();
        ours.retain(|model| issue(&model.id, provider.kind, version).is_some());
    }
    let custom = provider.models.custom.iter().map(|model| Listed { id: model.id.clone(), name: model.name.clone(), custom: true, ..Default::default() });
    let mut seen = HashSet::new();
    let mut listed: Vec<Listed> = ours.into_iter().chain(from_account).chain(custom).filter(|model| seen.insert(model.id.clone())).collect();
    if listed.is_empty() && provider.kind == CliProvider::Acp {
        listed.push(Listed { id: "default".into(), name: "Default model".into(), ..Default::default() });
    }
    listed
}

/// Every model of every agent that is switched on and on this computer, then
/// Kontinue's. `state` is the engine's `providers_state`.
pub fn choices(settings: &Settings, state: &Value, server: &[CodeModel], shelf: &Shelf) -> Vec<Choice> {
    let mut out = Vec::new();
    for provider in settings.providers() {
        let status = status(state, &provider.id);
        let here = status["installed"] == true;
        if !provider.enabled || !here || !active(&provider, settings) {
            continue;
        }
        let listed = catalog(&provider, state).into_iter().filter(|model| !provider.models.disabled.contains(&model.id)).collect();
        for (model, forms) in gathered(listed) {
            let (mut efforts, guess_effort) = efforts(&provider, &model, shelf);
            if !forms.is_empty() {
                let has = |level: &str| forms.iter().any(|form| form.level == level || (level == "medium" && form.level.is_empty() && forms.iter().any(|other| !other.level.is_empty())));
                efforts = EFFORTS.iter().filter(|level| has(level)).map(|level| level.to_string()).collect();
                // On or off is all it has.
                if efforts.is_empty() && forms.iter().any(|form| form.thinks) { efforts.push("high".into()); }
            }
            let id = format!("cli:{}:{}", provider.id, model.id);
            let named = || model.name.to_lowercase().split_whitespace().find_map(sized);
            out.push(Choice {
                window: shelf.window(&id).or_else(|| parameter(&model.id, &["context"]).as_deref().and_then(sized)).or_else(named),
                id,
                name: model.name,
                logo: logo(&provider),
                group: provider.label.clone(),
                older: model.older,
                included: true,
                needs: String::new(),
                efforts,
                guess_effort,
                can_disable: model.efforts.iter().any(|level| level == "off") || forms.iter().any(|form| form.level == "none" || !form.thinks && forms.iter().any(|other| other.thinks && other.level == form.level)),
                fast: forms.iter().any(|form| form.fast) && forms.iter().any(|form| !form.fast),
                trims: matches!(provider.kind, CliProvider::Claude | CliProvider::Codex),
                forms,
                agent: provider.id.clone(),
                issue: issue(&model.id, provider.kind, status["version"].as_str()).unwrap_or_default(),
                ..Choice::default()
            });
        }
    }
    out.extend(server.iter().map(|model| Choice {
        id: model.id.clone(),
        name: model.name.clone(),
        logo: logo_named(&model.provider),
        group: "Kontinue".into(),
        older: false,
        included: model.included,
        needs: model.needs.clone(),
        efforts: model.efforts.clone(),
        guess_effort: false,
        can_disable: model.can_disable,
        window: Some(model.context_window),
        agent: String::new(),
        about: model.description.clone(),
        tier: model.tier.clone(),
        uses: model.uses,
        fast: model.fast,
        ..Choice::default()
    }));
    out
}

impl Choice {
    /// The level it runs at for the one asked for: the nearest it has.
    pub fn effort(&self, asked: &str) -> Option<String> {
        if asked == "off" {
            return None;
        }
        if self.efforts.is_empty() {
            return self.guess_effort.then(|| asked.to_string());
        }
        let at = |level: &str| EFFORTS.iter().position(|one| *one == level).unwrap_or(2) as i32;
        self.efforts.iter().min_by_key(|level| (at(level) - at(asked)).abs()).cloned()
    }

    /// The stop of the slider for the level asked for, thinking off included.
    pub fn level(&self, asked: &str) -> Option<String> {
        if asked == "off" { if self.can_disable { Some("off".into()) } else { self.effort("high") } } else { self.effort(asked) }
    }

    pub fn highest(&self) -> Option<String> {
        self.effort("max")
    }

    /// The model to run for a level, where each has an id of its own.
    pub fn runs(&self, level: Option<&str>, fast: bool) -> Option<&str> {
        let level = level.unwrap_or("off");
        let far = |form: &Form| {
            let at = |level: &str| EFFORTS.iter().position(|one| *one == level).unwrap_or(1) as i32;
            let off = level == "off";
            let thinking = if off { i32::from(form.thinks || !matches!(form.level.as_str(), "" | "none")) } else { i32::from(!form.thinks && self.forms.iter().any(|other| other.thinks)) };
            (thinking * 10 + if off { 0 } else { (at(level) - at(&form.level)).abs() }, i32::from(form.fast != (fast && self.fast)))
        };
        self.forms.iter().min_by_key(|form| far(form)).map(|form| form.model.as_str())
    }

    /// Whether this is the model with that id, whichever form it is in.
    pub fn is(&self, id: &str) -> bool {
        self.id == id || !self.forms.is_empty() && agent_model(id).is_some_and(|(agent, model)| agent == self.agent && self.forms.iter().any(|form| form.model == model))
    }

    /// Sizes to choose from; none when the window is fixed.
    pub fn sizes(&self) -> Vec<f64> {
        if !self.agent.is_empty() && !self.trims { return Vec::new() }
        let Some(window) = self.window.or(self.trims.then_some(ALL)) else { return Vec::new() };
        let smaller = [128_000.0, 256_000.0, 512_000.0].into_iter().filter(|size| *size < window * 0.95);
        smaller.chain([window]).collect()
    }

    /// The size you have chosen, the nearest there is. An agent of your own
    /// uses all it has until you say otherwise.
    pub fn size(&self, chosen: Option<f64>) -> Option<f64> {
        let sizes = self.sizes();
        let wanted = chosen.unwrap_or(if self.agent.is_empty() { DEFAULT_CONTEXT } else { ALL });
        sizes.iter().rfind(|size| **size <= wanted).or(sizes.first()).copied()
    }

    /// The window to measure against, given the size you chose.
    pub fn budget(&self, chosen: Option<f64>) -> Option<f64> {
        self.size(chosen).or(self.window).filter(|size| *size < ALL)
    }

    /// What to tell an agent to keep to; None for all it has.
    pub fn keeps(&self, chosen: Option<f64>) -> Option<f64> {
        self.size(chosen).filter(|size| self.trims && *size < self.window.unwrap_or(ALL))
    }
}

/// "256k", "1M", "1.5M".
pub fn sizes_name(tokens: f64) -> String {
    if tokens >= ALL { return "All".into() }
    if tokens >= 1e6 { format!("{}M", (tokens / 1e5).round() / 10.0) } else { format!("{}k", (tokens / 1e3).round()) }
}

pub fn effort_name(level: &str) -> &'static str {
    match level {
        "off" => "No thinking",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra high",
        "max" => "Max",
        _ => "",
    }
}

/// id, name and what it does, in the order of the mode menu.
pub const MODES: [(&str, &str, &str); 5] = [
    ("plan", "Plan", "Explores read-only, then proposes a plan"),
    ("supervised", "Ask first", "Asks before edits and commands"),
    ("auto_edits", "Edit files", "Edits freely, asks before commands"),
    ("auto", "Auto", "Approves routine actions, asks for risky ones"),
    ("full_access", "Full access", "Never asks. Use in trusted projects"),
];

/// What a model is called while the lists don't have it.
pub fn bare_name(id: &str) -> &str {
    if id == engine::api::KODE_MODEL { "Kode 1.0" } else { agent_model(id).map_or(id, |(_, model)| model) }
}

pub fn mode_name(mode: &str) -> &'static str {
    match mode {
        "design" => "Design",
        "ask" => "Ask first",
        _ => MODES.iter().find(|(id, ..)| *id == mode).map_or("Ask first", |(_, name, _)| name),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::work::shelf::tests::Memory;
    use serde_json::json;

    #[test]
    fn your_default_agent_opens_in_a_terminal_when_you_want_it_to() {
        let state = json!({ "statuses": [{ "instance": "claude", "installed": true }] });
        let with = |default: &str, all: &str, own: Value| {
            let claude = json!({ "id": "claude", "kind": "claude", "label": "Claude Code", "enabled": true, "builtIn": true, "openAs": own });
            Settings::from_value(json!({ "defaultKodeModel": default, "openAgentsAs": all, "kodeProviders": [claude] }))
        };
        let opens = |settings: Settings| default_terminal(&settings, &state).map(|(name, command, _)| (name, command));
        let claude = Some(("Claude Code".to_string(), "claude".to_string()));
        assert_eq!(opens(with("cli:claude:claude-opus-5-6", "terminal", Value::Null)), claude);
        assert_eq!(opens(with("cli:claude:claude-opus-5-6", "chat", json!("terminal"))), claude);
        assert_eq!(opens(with("cli:claude:claude-opus-5-6", "terminal", json!("chat"))), None);
        assert_eq!(opens(with("kontinue/kode-1.0", "terminal", Value::Null)), None);
        assert_eq!(default_terminal(&with("cli:claude:claude-opus-5-6", "terminal", Value::Null), &json!({})), None);
    }

    #[test]
    fn an_agent_shows_its_models_once_it_is_on_and_installed() {
        let shelf = Shelf::open(Arc::new(Memory::default()));
        shelf.save_window("cli:claude:claude-opus-5-6", 1_000_000);
        let settings = Settings::from_value(json!({ "kodeProviders": [{ "id": "claude", "kind": "claude", "label": "Claude Code", "enabled": true, "builtIn": true }] }));
        assert!(choices(&settings, &json!({}), &[], &shelf).is_empty());
        let state = json!({ "statuses": [{ "instance": "claude", "installed": true }] });
        let list = choices(&settings, &state, &[], &shelf);
        let opus = list.iter().find(|model| model.id == "cli:claude:claude-opus-5-6").unwrap();
        assert_eq!((opus.name.as_str(), opus.logo.as_str(), opus.window), ("Claude Opus 5.6", "claude", Some(1e6)));
        assert_eq!(opus.effort("xhigh").as_deref(), Some("xhigh"));
        assert!(list.iter().find(|model| model.id.ends_with("haiku-4-5")).unwrap().efforts.is_empty());
    }

    #[test]
    fn a_model_newer_than_its_agent_says_so() {
        assert_eq!(issue("claude-opus-5-6", CliProvider::Claude, Some("2.1.300")).as_deref(), Some("Needs Claude Code 2.1.354 or newer. You have 2.1.300."));
        assert!(issue("claude-opus-5-6", CliProvider::Claude, Some("2.2.0")).is_none() && issue("claude-opus-4", CliProvider::Claude, Some("1.0")).is_none());
    }

    #[test]
    fn a_model_listed_once_for_each_level_is_one_model() {
        let listed = |id: &str, name: &str| Listed { id: id.into(), name: name.into(), ..Listed::default() };
        let all = gathered(vec![
            listed("composer-2", "Composer 2"), listed("composer-2-fast", "Composer 2 Fast"),
            listed("gpt-5.3-codex", "GPT-5.3 Codex"), listed("gpt-5.3-codex-low", "GPT-5.3 Codex Low"), listed("gpt-5.3-codex-high-fast", "GPT-5.3 Codex High Fast"), listed("gpt-5.3-codex-xhigh", "GPT-5.3 Codex Extra High"),
            listed("gpt-5.1-codex-max", "GPT-5.1 Codex Max"), listed("gpt-5.1-codex-max-high", "GPT-5.1 Codex Max High"),
            listed("opus-5", "Opus 5"), listed("opus-5-thinking", "Opus 5 Thinking"), listed("grok", "Grok"),
        ]);
        let names: Vec<(&str, usize)> = all.iter().map(|(one, forms)| (one.name.as_str(), forms.len())).collect();
        assert_eq!(names, [("Composer 2", 2), ("GPT-5.3 Codex", 4), ("GPT-5.1 Codex Max", 2), ("Opus 5", 2), ("Grok", 0)]);
        let of = |at: usize, fast| Choice { id: format!("cli:cursor:{}", all[at].0.id), agent: "cursor".into(), forms: all[at].1.clone(), fast, ..Choice::default() };
        let codex = of(1, true);
        assert_eq!((codex.runs(Some("low"), false), codex.runs(Some("medium"), false), codex.runs(Some("high"), true), codex.runs(Some("max"), false)), (Some("gpt-5.3-codex-low"), Some("gpt-5.3-codex"), Some("gpt-5.3-codex-high-fast"), Some("gpt-5.3-codex-xhigh")));
        assert!(codex.is("cli:cursor:gpt-5.3-codex-xhigh") && !codex.is("cli:cursor:grok"));
        let opus = of(3, false);
        assert_eq!((opus.runs(None, false), opus.runs(Some("high"), false)), (Some("opus-5"), Some("opus-5-thinking")));
        assert_eq!(of(4, false).runs(Some("high"), false), None);
    }

    #[test]
    fn an_agent_keeps_all_it_has_until_you_say_less() {
        let known = Choice { agent: "claude".into(), trims: true, window: Some(1e6), ..Choice::default() };
        assert_eq!((known.budget(None), known.keeps(None), known.keeps(Some(256_000.0)), known.sizes().len()), (Some(1e6), None, Some(256_000.0), 4));
        let unknown = Choice { window: None, ..known.clone() };
        assert_eq!((unknown.budget(None), unknown.keeps(None), unknown.budget(Some(128_000.0)), sizes_name(unknown.sizes()[3])), (None, None, Some(128_000.0), "All".to_string()));
        let other = Choice { trims: false, ..known };
        assert_eq!((other.sizes().len(), other.budget(Some(128_000.0)), other.keeps(Some(128_000.0))), (0, Some(1e6), None));
    }

    #[test]
    fn levels_and_sizes_go_to_the_nearest_a_model_has() {
        let model = Choice { id: "k".into(), efforts: vec!["low".into(), "high".into(), "max".into()], window: Some(1_048_576.0), ..Default::default() };
        assert_eq!((model.effort("xhigh").as_deref(), model.effort("off")), (Some("high"), None));
        assert_eq!((model.budget(None), model.budget(Some(9e9)), model.budget(Some(1.0))), (Some(256_000.0), Some(1_048_576.0), Some(128_000.0)));
        assert_eq!(parameter("gpt-6-sol[context=272k,reasoning=medium]", &["context"]).as_deref().and_then(sized), Some(272_000.0));
        assert!(level_in_name("Codex 5.3 High") && !level_in_name("claude-opus-5-6"));
    }
}
