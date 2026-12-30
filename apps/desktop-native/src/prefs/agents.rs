// Settings, Agents: every agent on this computer, and the page of each one.

use engine::cli_agents::CliProvider;
use engine::device::settings::{Provider, Settings, Variable};
use serde_json::{Map, Value, json};

use super::pages::{mode, picker};
use super::{Button, Card, Facts, Kind, Row, Task, Toggle, Tone};
use crate::work::models::{self, about, account, logo};

/// Homebrew's slower Claude Code, moved to the one that gets every release.
pub const LATEST_CLAUDE: &str = "brew uninstall --cask claude-code && brew install --cask claude-code@latest";
/// The keys you can bring: id, name, what for, how one starts.
pub const KEYS: [(&str, &str, &str, &str); 3] = [
    ("anthropic", "Anthropic", "Claude models, billed to your Anthropic account.", "sk-ant-…"), ("openai", "OpenAI", "GPT models, billed to your OpenAI account.", "sk-…"),
    ("agent_router", "Agent Router", "Claude and GPT models through an Agent Router address of your choice.", "Key"),
];

pub fn kind_name(agent: &Provider) -> String {
    agent.registry.as_ref().map(|one| one.name.clone()).filter(|name| !name.is_empty()).unwrap_or_else(|| about(agent)["name"].as_str().unwrap_or("Agent").into())
}

/// The registry's id when the app installs this agent itself, instead of you.
pub fn managed(agent: &Provider) -> Option<String> {
    if agent.kind != CliProvider::Acp { return None }
    match &agent.registry { Some(registry) => registry.binary.then(|| registry.id.clone()), None => about(agent)["registryId"].as_str().map(str::to_string) }
}

fn install_url(agent: &Provider) -> String {
    let url = if agent.registry.is_some() { None } else { about(agent)["install"].as_str() };
    url.filter(|url| !url.is_empty()).unwrap_or("https://agentclientprotocol.com/registry").into()
}

fn ink(accent: &Option<String>) -> Option<u32> { u32::from_str_radix(accent.as_deref()?.strip_prefix('#')?, 16).ok() }

fn standing(status: &Value, checking: bool) -> (String, Tone) {
    if status.is_null() { return (if checking { "Checking" } else { "Not checked" }.into(), Tone::Plain) }
    if status["installed"] != true { return match status["error"].as_str() { Some(error) => (error.into(), Tone::Bad), None => ("Not installed".into(), Tone::Plain) } }
    if status["loggedIn"] == false { return ("Not signed in".into(), Tone::Careful) }
    (if status["loggedIn"] == true { "Signed in" } else { "Installed" }.into(), Tone::Good)
}

fn numbers(version: &str) -> Vec<u64> { version.trim_start_matches(|c: char| !c.is_ascii_digit()).split(['.', '-']).map_while(|part| part.parse().ok()).collect() }

/// A newer version its own update can reach.
pub fn newer(agent: &Provider, facts: &Facts) -> Option<String> {
    let status = facts.status(&agent.id);
    let key = if agent.kind == CliProvider::Acp { agent.preset.as_deref().unwrap_or_default() } else { models::kind_name(agent.kind) };
    let newest = facts.newer.get(key)?;
    if status["stableChannel"] == true || !status["updateCommand"].is_string() { return None }
    (numbers(newest) > numbers(status["version"].as_str()?)).then(|| newest.clone())
}

fn task_row(id: &str, task: &Task) -> Row {
    let mut row = Row { label: task.label.clone(), busy: task.running, dot: Some(if task.ok { Tone::Good } else { Tone::Bad }), open: task.open, value: task.lines.join("\n"), ..Row::of(Kind::Task, &format!("task:{id}")) }.said(&*task.said);
    if task.running {
        if let Some(link) = task.link() { row = row.button(Button::new(&format!("web:{link}"), "Open link").icon("outside")) }
        return row.button(Button::new("stop", "Stop"));
    }
    if !task.lines.is_empty() { row = row.button(Button::new("output", if task.open { "Hide output" } else { "Show output" })) }
    row.button(Button::new("dismiss", "").icon("close").hint("Close"))
}

pub fn page(settings: &Settings, facts: &Facts) -> Vec<Card> {
    if let Some(agent) = settings.providers().iter().find(|one| one.id == facts.open) { return detail(agent, settings, facts) }
    let known = facts.agents["statuses"].is_array();
    let checking = facts.agents["checking"] == true;
    let all = settings.providers();
    let (here, missing): (Vec<&Provider>, Vec<&Provider>) = all.iter().partition(|one| facts.status(&one.id)["installed"] == true);
    let running = facts.tasks.values().any(|task| task.running);

    let chosen = models::agent_model(settings.text("defaultKodeModel")).map(|(agent, _)| agent);
    let mut rows = Vec::new();
    if !known { rows.push(Row { busy: true, ..Row::words("Looking for agents on this computer") }) }
    else if here.is_empty() { rows.push(Row::words("None of your agents is installed on this computer yet.")) }
    for agent in &here {
        let status = facts.status(&agent.id);
        let (said, tone) = standing(status, checking);
        let command = models::shell_command(agent, cfg!(windows));
        let task = facts.tasks.get(&agent.id);
        let busy = task.is_some_and(|task| task.running);
        let mut row = Row { short: true, mono_about: true, opens: true, accent: ink(&agent.accent), ..Row::new(&format!("agent:{}", agent.id), &agent.label, command.as_deref().unwrap_or(&agent.config.command)) }.logo(logo(agent));
        if tone != Tone::Good { (row.said, row.said_tone) = (said, tone) }
        if chosen == Some(&agent.id) { row = row.tag("Default", Tone::Plain) }
        if let Some(newest) = newer(agent, facts) { row = row.button(Button::new("update", "Update").off(busy).hint(format!("{} to {newest}", status["version"].as_str().unwrap_or_default()))) }
        if status["loggedIn"] == false { row = row.button(Button::new("sign-in", "Sign in").off(busy)) }
        if command.is_some() { (row.options, row.at) = (vec!["Chat".into(), "Terminal".into()], models::opens_in_terminal(agent, settings) as usize) }
        row.toggle = Toggle::of(agent.enabled);
        row.extra = "more".into();
        rows.push(row);
        if let Some(task) = task { rows.push(task_row(&agent.id, task)) }
    }
    let mut installed = Card::new("Installed", rows).count(if known { here.len().to_string() } else { String::new() });
    if here.iter().filter(|one| newer(one, facts).is_some()).count() > 1 { installed = installed.action(Button::new("update-all", "Update all").off(running)) }
    installed = installed.action(Button::new("agents", if checking { "Checking" } else { "Refresh" }).icon("reload")).action(Button::new("add-agent", "Add agent").icon("add"));

    let mut cards = vec![
        Card::new("Open agents as", vec![Row { at: (settings.text("openAgentsAs") == "terminal") as usize, ..Row::of(Kind::Opens, "openAgentsAs") }]),
        fresh(settings, facts),
        installed,
    ];
    if known && !missing.is_empty() {
        let mut rows = Vec::new();
        for agent in missing {
            let task = facts.tasks.get(&agent.id);
            let get = if managed(agent).is_some() { Button::new("install", "Install").off(task.is_some_and(|task| task.running)) } else { Button::new(&format!("web:{}", install_url(agent)), "How to install") };
            rows.push(Row { opens: true, accent: ink(&agent.accent), ..Row::new(&format!("agent:{}", agent.id), &agent.label, "") }.logo(logo(agent)).button(get));
            if let Some(task) = task { rows.push(task_row(&agent.id, task)) }
        }
        cards.push(Card::new("Not installed", rows));
    }
    cards.push(keys(facts));
    cards.push(Card::new("", vec![Row::new("kodeCliHealthInterval", "Check agents", "Look for new versions, sign-ins and models while the app is open.").menu(settings, 170.0)]));
    cards
}

/// What a new thread starts with.
fn fresh(settings: &Settings, facts: &Facts) -> Card {
    let id = Some(settings.text("defaultKodeModel")).filter(|id| !id.is_empty()).unwrap_or(engine::api::KODE_MODEL);
    let model = facts.models.iter().find(|one| one.id == id);
    let has_fast = model.is_some_and(|one| one.fast && one.agent.is_empty());
    let may = has_fast && matches!(facts.plan.as_str(), "Pro" | "Max");
    let fast = if may { "Use the model's faster variant when it has one. Uses more of your plan." } else if has_fast { "Available on Pro and Max." } else { "The selected model has no fast variant." };
    let permissions = format!("How much the agent may do without asking. {} switches it in the composer.", if cfg!(target_os = "macos") { "⇧Tab" } else { "Shift Tab" });
    Card::new("New agents", vec![
        picker("defaultKodeModel", "Default agent", "What a new thread starts with. A project can set its own in .kode/settings.json.", settings, facts),
        mode("defaultKodeMode", &permissions, settings),
        Row::new("kodeFastMode", "Fast mode", fast).tag("Pro", Tone::Plain).toggle(Toggle::stuck(settings.flag("kodeFastMode") && may, !may)),
        Row::new("kodeTokenSaver", "Token saver", "Every Kode model and agent reads narrowly, replies briefly, and drops old tool output from long turns. Same results, fewer tokens.").flag(settings),
    ])
}

fn keys(facts: &Facts) -> Card {
    let mut rows = Vec::new();
    for (id, name, what, start) in KEYS {
        let (saved, open) = (facts.keys.contains(id), facts.key_open == id);
        let mut row = Row::new(&format!("key:{id}"), name, what);
        if saved { (row.said, row.said_tone) = ("Saved".into(), Tone::Good) }
        if !open {
            if saved { row = row.button(Button::new("remove", "Remove")) }
            row = row.button(Button::new("edit", if saved { "Change" } else { "Add key" }));
        }
        rows.push(row);
        if open {
            let system = if facts.keys.contains("agent_router_system_key") { "System access key (saved)" } else { "System access key, if your host gave you one" };
            rows.push(Row {
                open: id == "agent_router", value: facts.router.clone(), extra: system.into(), hint: if saved { "Paste a new key to replace the saved one" } else { start }.into(),
                about: facts.key_error.clone(), busy: facts.busy == format!("key:{id}"), ..Row::of(Kind::Key, &format!("key:{id}"))
            });
        }
    }
    if facts.key_open.is_empty() && !facts.key_error.is_empty() { rows.push(Row::problem(&facts.key_error)) }
    Card::new("Your API keys", rows)
}

// ── One agent ───────────────────────────────────────────────────────────────

/// The folder that keeps an agent's sign-in apart: label, what it is, an example.
pub fn folder(agent: &Provider) -> Option<(&'static str, &'static str, &'static str)> {
    match (agent.kind, agent.preset.as_deref()) {
        (CliProvider::Claude, _) => Some(("Config folder", "CLAUDE_CONFIG_DIR. Another folder keeps its own sign-in.", "~/.claude")),
        (CliProvider::Codex, _) => Some(("Config folder", "CODEX_HOME. Another folder keeps its own sign-in.", "~/.codex")),
        (CliProvider::Acp, Some("opencode")) => Some(("Data folder (XDG_DATA_HOME)", "Where this account's OpenCode sign-ins and sessions live. Use a different folder for each account.", "~/.local/share")),
        (CliProvider::Acp, Some("antigravity")) => Some(("Config folder (GEMINI_HOME)", "Where this account's Antigravity sign-in and sessions live. Leave empty for ~/.gemini.", "~/.gemini-work")),
        (CliProvider::Acp, Some("gemini")) => Some(("Home folder (GEMINI_CLI_HOME)", "Parent folder for this account's .gemini settings and sessions. Leave empty for your home folder.", "~/.gemini-work")),
        _ => None,
    }
}

/// How to sign in without this app; null when only its own window can.
fn sign_in_command(agent: &Provider) -> Option<String> {
    let command = about(agent)["loginCommand"].as_str()?;
    let data = agent.config.home_dir.trim();
    if agent.preset.as_deref() == Some("opencode") && !data.is_empty() { return Some(models::with_variable("XDG_DATA_HOME", data, command)) }
    Some(command.into())
}

/// Ways an agent can sign in: id, label, what it means.
pub fn methods(agent: &Provider) -> Vec<(String, String, String)> {
    if agent.kind != CliProvider::Acp || agent.registry.is_some() { return Vec::new() }
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
    about(agent)["authMethods"].as_array().into_iter().flatten().map(|one| (text(one, "id"), text(one, "label"), text(one, "description"))).collect()
}

fn detail(agent: &Provider, settings: &Settings, facts: &Facts) -> Vec<Card> {
    let status = facts.status(&agent.id);
    let (said, tone) = standing(status, facts.agents["checking"] == true);
    let installed = status["installed"] == true;
    let task = facts.tasks.get(&agent.id);
    let busy = task.is_some_and(|task| task.running);
    let name = kind_name(agent);
    let id = |part: &str| format!("one:{part}");
    let text = |key: &str| status[key].as_str().unwrap_or_default().to_string();

    let said = if agent.label == name { said } else { format!("{said}, {name}") };
    let mut head = Row {
        kind: Kind::Head, note: text("version"), about_tone: tone, extra: text("path"), accent: ink(&agent.accent), ..Row::new(&id("head"), &agent.label, &said)
    }.logo(logo(agent));
    if !installed {
        head = head.button(if managed(agent).is_some() { Button::new("install", "Install").primary().off(busy) } else { Button::new(&format!("web:{}", install_url(agent)), "How to install") });
    } else {
        if status["stableChannel"] == true {
            head = head.button(Button::new("latest", if facts.copied == "latest" { "Copied, run it in a terminal" } else { "Get latest" })
                .hint(format!("Homebrew's claude-code cask follows the stable channel and lags behind the latest release. Copies: {LATEST_CLAUDE}")));
        } else if status["updateCommand"].is_string() {
            head = head.button(Button::new("update", "Update").off(busy).hint(format!("Runs {}", text("updateCommand"))));
        }
        head = head.button(if status["loggedIn"] == true { Button::new("sign-out", "Sign out").off(busy) } else {
            let how = sign_in_command(agent).map_or("Opens your browser".to_string(), |command| format!("Opens your browser. You can also run {command} in a terminal."));
            let sign_in = Button::new("sign-in", "Sign in").off(busy).hint(how);
            if status["loggedIn"] == false { sign_in.primary() } else { sign_in }
        });
        head.toggle = Toggle::of(agent.enabled);
    }
    let mut cards = vec![Card { plain: true, wide_gap: true, ..Card::new("", vec![head]) }];
    if let Some(task) = task { cards.push(Card::new("", vec![Row { bare: true, ..task_row(&agent.id, task) }])) }
    cards.push(offered(agent, facts, installed));
    if let Some(card) = accounts(agent, settings, facts) { cards.push(card) }

    let mut here = vec![Row::new(&id("label"), "Name", "In the model picker and the agent list.").typed(&agent.label, &name, 288.0)];
    let mut color = Row { ink: ink(&agent.accent).unwrap_or(0x62aeff), extra: "color".into(), accent: ink(&agent.accent), ..Row::new(&id("accent"), "Color", "A small dot on its logo, to tell accounts apart.") };
    if agent.accent.is_some() { color = color.button(Button::new("clear", "Clear")) }
    here.push(color.button(Button::new("pick", "Choose")));
    if models::shell_command(agent, cfg!(windows)).is_some() {
        here.push(Row { options: vec!["Chat".into(), "Terminal".into()], at: models::opens_in_terminal(agent, settings) as usize, ..Row::new(&id("openAs"), "Opens as", "") });
    }
    cards.push(Card::new("In Kontinue", here));
    cards.push(variables(agent, facts));

    let acp = agent.kind == CliProvider::Acp;
    let config = &agent.config;
    let mut starts = Vec::new();
    if acp {
        let usual = about(agent)["command"].as_str().filter(|command| !command.is_empty()).unwrap_or("my-agent --acp");
        starts.push(Row::new(&id("command"), "Command", "Starts the agent in ACP mode.").typed(&config.command, usual, 288.0).mono());
        let ways = methods(agent);
        if let Some(first) = ways.first() {
            let now = ways.iter().find(|one| one.0 == config.auth_method).unwrap_or(first);
            starts.push(Row { select: now.1.clone(), select_wide: 170.0, ..Row::new(&id("authMethod"), "Sign-in method", "") });
        }
    }
    let program = if acp { "Used in place of the command's first word." } else { "A command or full path." };
    starts.push(Row::new(&id("binaryPath"), "Program", program).typed(&config.binary_path, "Found automatically", 288.0).mono());
    if let Some((label, what, example)) = folder(agent) { starts.push(Row::new(&id("homeDir"), label, what).typed(&config.home_dir, example, 288.0).mono()) }
    starts.push(Row::new(&id("launchArgs"), "Extra arguments", "Added every time it starts.").typed(&config.launch_args, "None", 288.0).mono());
    cards.push(Card::new("How it starts", starts));

    if !agent.built_in {
        let sure = facts.sure == "remove-agent";
        let mut row = Row::new(&id("remove"), &format!("Remove {}", agent.label), "Also removes its saved secrets. The agent itself stays on this computer.");
        if sure { row = row.button(Button::new("cancel", "Cancel")) }
        cards.push(Card::new("", vec![row.button(Button::new("remove", if sure { "Remove it" } else { "Remove" }).danger())]));
    }
    cards
}

fn offered(agent: &Provider, facts: &Facts, installed: bool) -> Card {
    if !installed { return Card::new("Models", vec![Row::words(format!("Install {} to see its models.", kind_name(agent)))]) }
    if !agent.enabled { return Card::new("Models", vec![Row::words(format!("Turn {} on to pick which of its models you see.", agent.label))]) }
    let all = models::catalog(agent, &facts.agents);
    let on = |id: &str| !agent.models.disabled.iter().any(|one| one == id);
    let count = all.iter().filter(|one| on(&one.id)).count();
    let words = facts.filter.trim().to_lowercase();
    let mut rows = Vec::new();
    if facts.adding_model { rows.push(Row { hint: "Model id".into(), extra: "Name (optional)".into(), mono: true, open: true, ..Row::of(Kind::Add, "model") }) }
    if let Some(error) = facts.agents["modelErrors"][&agent.id].as_str() { rows.push(Row { about_tone: Tone::Careful, ..Row::words(format!("Couldn't load the models. {error}")) }) }
    if all.len() > 8 { rows.push(Row { hint: "Filter models".into(), at: 1, value: facts.filter.clone(), ..Row::of(Kind::Add, "filter") }) }
    let shown: Vec<_> = all.iter().filter(|one| format!("{} {}", one.name, one.id).to_lowercase().contains(&words)).collect();
    if shown.is_empty() {
        let signed_out = facts.status(&agent.id)["loggedIn"] == false;
        rows.push(Row::words(if !words.is_empty() { format!("No models match \"{}\".", facts.filter) } else if agent.kind == CliProvider::Cursor && signed_out { "Sign in to see the models on your Cursor account.".into() } else { "No models found. Add one by its id.".into() }));
    }
    let version = facts.status(&agent.id)["version"].as_str();
    rows.extend(shown.into_iter().map(|model| {
        let mut row = Row { mono_note: true, bare: true, ..Row::new(&format!("model:{}", model.id), &model.name, "") }.toggle(Toggle::of(on(&model.id)));
        if model.name != model.id { row.note = model.id.clone() }
        if let Some(issue) = models::issue(&model.id, agent.kind, version) { (row.said, row.said_tone) = (issue, Tone::Careful) }
        if model.custom { row = row.button(Button::new("remove", "").icon("close").hint("Remove")) }
        row
    }));
    let mut card = Card::new("Models", rows).count(if all.is_empty() { String::new() } else { format!("{count} of {} on", all.len()) });
    if matches!(agent.kind, CliProvider::Acp | CliProvider::Cursor) { card = card.action(Button::new("models", "Reload").icon("reload")) }
    if !all.is_empty() { card = card.action(Button::new("all-models", if count == all.len() { "Turn all off" } else { "Turn all on" })) }
    card.action(Button::new("add-model", "Add by id").icon("add"))
}

fn accounts(agent: &Provider, settings: &Settings, facts: &Facts) -> Option<Card> {
    let key = account(agent);
    if key == "acp:custom" { return None }
    let all: Vec<Provider> = settings.providers().into_iter().filter(|one| account(one) == key).collect();
    let rows = all.iter().map(|one| {
        let (said, tone) = standing(facts.status(&one.id), false);
        let mut row = Row { about_tone: tone, ..Row::new(&format!("account:{}", one.id), &one.label, &said) };
        if one.id != agent.id { row = row.button(Button::new("open", "Open")) }
        if one.enabled && models::active(one, settings) { (row.said, row.said_tone) = ("In use".into(), Tone::Good) }
        else if all.len() > 1 { row = row.button(Button::new("use", "Use this one").off(!one.enabled)) }
        row
    }).collect();
    Some(Card::new("Accounts", rows).action(Button::new("add-account", "Add account").icon("add")))
}

fn variables(agent: &Provider, facts: &Facts) -> Card {
    let saved = facts.secrets.get(&agent.id);
    let mut rows: Vec<Row> = agent.variables.iter().map(|one| Row {
        value: one.name.clone(), extra: if one.secret { String::new() } else { one.value.clone() }, secret: one.secret,
        hint: if !one.secret { "Value" } else if saved.is_some_and(|all| all.get(&one.name) == Some(&true)) { "Saved in your keychain" } else { "Not saved yet" }.into(),
        ..Row::of(Kind::Variable, &format!("variable:{}", one.name))
    }).collect();
    rows.extend(facts.drafts.iter().map(|one| Row { open: true, value: one.name.clone(), extra: one.value.clone(), secret: one.secret, hint: "Value".into(), about: one.error.clone(), ..Row::of(Kind::Variable, &format!("draft:{}", one.key)) }));
    if rows.is_empty() { rows.push(Row::words("None. Add an API key or address this agent should start with.")) }
    Card::new("Variables", rows).action(Button::new("add-variable", "Add variable").icon("add"))
}

// ── Changing them ───────────────────────────────────────────────────────────

fn patch(all: Vec<Provider>) -> Map<String, Value> { Map::from_iter([("kodeProviders".to_string(), json!(all))]) }

/// The settings with one agent changed.
pub fn with(settings: &Settings, id: &str, change: impl FnOnce(&mut Provider)) -> Map<String, Value> {
    let mut all = settings.providers();
    if let Some(one) = all.iter_mut().find(|one| one.id == id) { change(one) }
    patch(all)
}

/// Without it. It is still installed, so it has to be known as seen or the next look brings it back.
pub fn without(settings: &Settings, id: &str) -> Map<String, Value> {
    let mut all = settings.providers();
    let mut seen = settings.words("kodeAgentsSeen");
    if let Some(one) = all.iter().find(|one| one.id == id) {
        let name = one.preset.clone().unwrap_or_else(|| id.into());
        if !seen.contains(&name) { seen.push(name) }
    }
    all.retain(|one| one.id != id || one.built_in);
    let mut all = patch(all);
    all.insert("kodeAgentsSeen".into(), json!(seen));
    all
}

pub fn added(settings: &Settings, agent: Provider) -> Map<String, Value> {
    let mut all = settings.providers();
    all.retain(|one| one.id != agent.id);
    all.push(agent);
    patch(all)
}

/// A free id: "claude-2".
pub fn free_id(settings: &Settings, base: &str) -> String {
    let mut slug: String = base.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect();
    while slug.contains("--") { slug = slug.replace("--", "-") }
    let slug = Some(slug.trim_matches('-')).filter(|slug| !slug.is_empty()).unwrap_or("agent").to_string();
    let taken: Vec<String> = settings.providers().into_iter().map(|one| one.id).collect();
    if !taken.contains(&slug) { return slug }
    (2..).map(|n| format!("{slug}-{n}")).find(|id| !taken.contains(id)).unwrap()
}

pub fn put_variable(agent: &mut Provider, variable: Variable) {
    match agent.variables.iter_mut().find(|one| one.name == variable.name) { Some(one) => *one = variable, None => agent.variables.push(variable) }
}

/// "api key" → "API_KEY"
pub fn variable_name(typed: &str) -> String { typed.to_uppercase().split_whitespace().collect::<Vec<_>>().join("_") }

pub fn good_name(name: &str) -> bool { name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') }

/// Names that usually hold something nobody else should read.
pub fn looks_secret(name: &str) -> bool { ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"].iter().any(|word| name.to_uppercase().contains(word)) }
