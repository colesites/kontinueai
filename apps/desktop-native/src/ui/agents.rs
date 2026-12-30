// Adding an agent: pick one (a second account of an agent you have, a known
// one, anything in the registry, or your own command), then give it a name and
// whatever it needs to start.

use std::cell::RefCell;

use engine::cli_agents::CliProvider;
use engine::device::settings::{self, Provider, RegistryRef, Variable};
use kontinue_ui::{AgentPick, NewAgent};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::menus::{List, chosen as marked, plain};
use super::{App, MainWindow, MenuLineItem, Over, model, open_link};
use crate::prefs::{Ask, Fact, agents, facts};

/// Where the engine puts the agents it downloads.
const FOLDER: &str = "~/.kontinue/acp-agents";
const KNOWN: [(CliProvider, &str); 8] = [
    (CliProvider::Claude, ""), (CliProvider::Codex, ""), (CliProvider::Cursor, ""), (CliProvider::Acp, "gemini"), (CliProvider::Acp, "antigravity"), (CliProvider::Acp, "opencode"), (CliProvider::Acp, "copilot"),
    (CliProvider::Acp, "qwen"),
];
/// Registry entries that are one of the above.
const KNOWN_THERE: [&str; 6] = ["gemini", "antigravity-acp", "opencode", "github-copilot-cli", "qwen-code", "cursor"];

#[derive(Default)]
struct Adding { agent: Option<Provider>, registry: Option<Value>, problem: String }

thread_local!(static ADDING: RefCell<Adding> = RefCell::default());

fn blank(kind: CliProvider, preset: &str) -> Provider {
    let mut one: Provider = serde_json::from_value(json!({ "id": "", "kind": kind, "enabled": true })).expect("an agent needs only an id and a kind");
    if kind == CliProvider::Acp { one.preset = Some(if preset.is_empty() { "custom" } else { preset }.into()) }
    one.config.command = crate::work::models::about(&one)["command"].as_str().unwrap_or_default().into();
    one
}

/// Accounts of the same agent that are already there.
fn same(agent: &Provider) -> usize {
    let registry = |one: &Provider| one.registry.as_ref().map(|one| one.id.clone());
    settings::read().providers().iter().filter(|one| one.kind == agent.kind && one.preset == agent.preset && registry(one) == registry(agent)).count()
}

fn quoted(words: Vec<String>) -> String {
    let odd = |c: char| c.is_whitespace() || c == '"' || c == '\'';
    words.into_iter().map(|word| if !word.contains(odd) { word } else { format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\"")) }).collect::<Vec<_>>().join(" ")
}

/// How one from the registry starts on this computer, if it can.
pub fn launch(agent: &Value, platform: &str) -> Option<(String, RegistryRef)> {
    let text = |key: &str| agent[key].as_str().unwrap_or_default().to_string();
    let extra = |of: &Value| of["args"].as_array().into_iter().flatten().filter_map(|one| one.as_str().map(str::to_string)).collect::<Vec<_>>();
    let about = |binary| RegistryRef { id: text("id"), name: text("name"), icon: agent["icon"].as_str().map(str::to_string), binary };
    let ways = &agent["distribution"];
    let own = &ways["binary"][platform];
    if let Some(command) = own["cmd"].as_str() {
        let program = format!("{FOLDER}/{}/{}", text("id"), command.trim_start_matches("./"));
        return Some((quoted([vec![program], extra(own)].concat()), about(true)));
    }
    for (way, start) in [("npx", vec!["npx", "-y"]), ("uvx", vec!["uvx"])] {
        if let Some(package) = ways[way]["package"].as_str() {
            let start = start.into_iter().chain([package]).map(str::to_string).collect();
            return Some((quoted([start, extra(&ways[way])].concat()), about(false)));
        }
    }
    None
}

fn others(registry: &Value) -> Vec<&Value> {
    let mut all: Vec<&Value> = registry["agents"].as_array().into_iter().flatten().filter(|one| !KNOWN_THERE.contains(&one["id"].as_str().unwrap_or_default())).collect();
    all.sort_by_key(|one| one["name"].as_str().unwrap_or_default().to_lowercase());
    all
}

fn show(window: &MainWindow) {
    let page = window.global::<NewAgent>();
    let words = page.get_words().trim().to_lowercase();
    let has = |text: String| text.to_lowercase().contains(&words);
    ADDING.with_borrow(|adding| {
        let mut rows = Vec::new();
        for (kind, preset) in KNOWN {
            let one = blank(kind, preset);
            let name = agents::kind_name(&one);
            let about = crate::work::models::about(&one)["description"].as_str().unwrap_or_default().to_string();
            let about = if same(&one) > 0 { "Another account".into() } else if kind == CliProvider::Acp { about } else { "Runs with your own plan".into() };
            if has(format!("{name} {about}")) {
                let id = if preset.is_empty() { crate::work::models::kind_name(kind) } else { preset };
                rows.push(AgentPick { id: id.into(), logo: crate::work::models::logo(&one).into(), name: name.into(), about: about.into(), ..AgentPick::default() });
            }
        }
        let own = crate::work::models::about(&blank(CliProvider::Acp, "custom"))["description"].as_str().unwrap_or_default().to_string();
        if has(format!("your own command {own}")) { rows.push(AgentPick { id: "custom".into(), name: "Your own command".into(), about: own.into(), ..AgentPick::default() }) }
        if let Some(registry) = &adding.registry {
            let platform = registry["platform"].as_str().unwrap_or_default();
            let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
            let found: Vec<AgentPick> = others(registry).into_iter().filter(|one| has(format!("{} {}", text(one, "name"), text(one, "description")))).map(|one| {
                let off = launch(one, platform).is_none();
                let link = Some(text(one, "website")).filter(|link| !link.is_empty()).unwrap_or_else(|| text(one, "repository"));
                AgentPick {
                    id: format!("registry:{}", text(one, "id")).into(), logo: text(one, "icon").into(), name: text(one, "name").into(),
                    about: if off { "Not available for this computer".into() } else { text(one, "description").into() }, link: link.into(), off, ..AgentPick::default()
                }
            }).collect();
            if !found.is_empty() {
                rows.push(AgentPick { heading: "More agents".into(), ..AgentPick::default() });
                rows.extend(found);
            }
        }
        page.set_empty(if rows.is_empty() && adding.registry.is_some() { format!("No agents match \"{}\".", page.get_words().trim()).into() } else { "".into() });
        page.set_all(model(rows));
        page.set_problem(adding.problem.as_str().into());
        page.set_loading(adding.registry.is_none() && adding.problem.is_empty());
    });
}

fn load(window: &MainWindow) {
    ADDING.with_borrow_mut(|adding| adding.problem.clear());
    show(window);
    super::settings::later(window, facts::find(Ask::Registry), |window, fact| {
        let Fact::Registry(said) = fact else { return };
        ADDING.with_borrow_mut(|adding| match said { Ok(registry) => adding.registry = Some(registry), Err(error) => adding.problem = error });
        show(window);
    });
}

/// `like`: another account of this agent, so there is nothing to pick.
pub fn open(window: &MainWindow, like: Option<&str>) {
    let page = window.global::<NewAgent>();
    page.set_words("".into());
    page.set_title("Add an agent".into());
    page.set_picked(false);
    page.set_only(like.is_some());
    if let Some(like) = like.and_then(|id| settings::read().providers().into_iter().find(|one| one.id == id)) {
        let mut one = blank(like.kind, like.preset.as_deref().unwrap_or_default());
        one.registry = like.registry;
        if one.kind == CliProvider::Acp && !like.config.command.is_empty() { one.config.command = like.config.command }
        begin(window, one);
    }
    if ADDING.with_borrow(|adding| adding.registry.is_none()) { load(window) } else { show(window) }
    window.global::<App>().set_over(Over::Agent);
}

fn pick(window: &MainWindow, id: &str) {
    let agent = if let Some(id) = id.strip_prefix("registry:") {
        ADDING.with_borrow(|adding| {
            let registry = adding.registry.as_ref()?;
            let entry = registry["agents"].as_array()?.iter().find(|one| one["id"] == id)?;
            let (command, about) = launch(entry, registry["platform"].as_str()?)?;
            let mut one = blank(CliProvider::Acp, "custom");
            (one.config.command, one.registry) = (command, Some(about));
            Some(one)
        })
    } else {
        let known = KNOWN.iter().find(|(kind, preset)| if preset.is_empty() { crate::work::models::kind_name(*kind) == id } else { *preset == id });
        Some(known.map_or_else(|| blank(CliProvider::Acp, "custom"), |(kind, preset)| blank(*kind, preset)))
    };
    if let Some(agent) = agent { begin(window, agent) }
}

/// A second Claude or Codex account needs its own folder, or it would share the first one's sign-in.
fn own_folder(agent: &Provider) -> Option<&'static str> { match agent.kind { CliProvider::Claude => Some("~/.claude"), CliProvider::Codex => Some("~/.codex"), _ => None } }

fn cloud(agent: &Provider) -> bool { matches!(agent.config.auth_method.as_str(), "vertex-ai" | "agent-platform") }

/// Opens the form for one, with what is known filled in.
fn begin(window: &MainWindow, mut agent: Provider) {
    let page = window.global::<NewAgent>();
    let (count, name) = (same(&agent), agents::kind_name(&agent));
    // One the app downloads starts with the registry's command for this computer.
    if agent.registry.is_none() && let Some(id) = agents::managed(&agent) {
        let known = ADDING.with_borrow(|adding| {
            let registry = adding.registry.as_ref()?;
            launch(registry["agents"].as_array()?.iter().find(|one| one["id"] == id.as_str())?, registry["platform"].as_str()?)
        });
        if let Some((command, _)) = known { agent.config.command = command }
    }
    agent.config.auth_method = agents::methods(&agent).first().map(|one| one.0.clone()).unwrap_or_default();
    let base = agent.registry.as_ref().map(|one| one.id.trim_end_matches("-acp").to_string())
        .unwrap_or_else(|| agent.preset.clone().unwrap_or_else(|| crate::work::models::kind_name(agent.kind).into()));
    page.set_title(if page.get_only() || count > 0 { format!("Add a {name} account") } else { format!("Add {name}") }.into());
    page.set_name(if count > 0 { format!("{name} {}", count + 1) } else { name }.into());
    page.set_agent_id(agents::free_id(&settings::read(), &base).into());
    page.set_folder(own_folder(&agent).filter(|_| count > 0).map(|base| format!("{base}-{}", count + 1)).unwrap_or_default().into());
    page.set_command(agent.config.command.as_str().into());
    for empty in [NewAgent::set_key, NewAgent::set_project, NewAgent::set_region, NewAgent::set_program, NewAgent::set_arguments, NewAgent::set_failed] { empty(&page, "".into()) }
    page.set_more(false);
    page.set_saving(false);
    ADDING.with_borrow_mut(|adding| adding.agent = Some(agent));
    form(window);
    page.set_picked(true);
}

/// What the form asks for and whether it is ready.
fn form(window: &MainWindow) {
    let page = window.global::<NewAgent>();
    ADDING.with_borrow(|adding| {
        let Some(agent) = &adding.agent else { return };
        let acp = agent.kind == CliProvider::Acp;
        let methods = agents::methods(agent);
        page.set_method(methods.iter().find(|one| one.0 == agent.config.auth_method).map(|one| one.1.as_str()).unwrap_or_default().into());
        page.set_has_key(!methods.is_empty() && !agent.config.auth_method.starts_with("oauth"));
        page.set_key_about(format!("{}Saved in your keychain.", if cloud(agent) { "Only for a Vertex AI express key. " } else { "" }).into());
        page.set_has_region(cloud(agent));
        let (label, about, hint) = match own_folder(agent) {
            Some(base) => ("Config folder", "Its own folder keeps this account's sign-in apart from your other one.", base),
            None => agents::folder(agent).filter(|_| agent.registry.is_none()).unwrap_or_default(),
        };
        page.set_folder_label(label.into());
        page.set_folder_about(about.into());
        page.set_folder_hint(hint.into());
        page.set_has_command(acp && (page.get_more() || agent.registry.is_none()));
        page.set_has_program(!acp);
        let id = page.get_agent_id();
        let taken = settings::read().providers().iter().any(|one| one.id == id.as_str());
        let good = id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        let problem = if id.is_empty() { "Needed." } else if !good { "Use letters, digits, - or _." } else if taken { "Another agent uses this id." } else { "" };
        page.set_id_problem(problem.into());
        page.set_ready(problem.is_empty() && !page.get_name().trim().is_empty() && (!acp || !page.get_command().trim().is_empty()));
    });
}

fn save(window: &MainWindow) {
    let page = window.global::<NewAgent>();
    form(window);
    if !page.get_ready() || page.get_saving() { return }
    let Some(mut agent) = ADDING.with_borrow(|adding| adding.agent.clone()) else { return };
    let given = |text: slint::SharedString| text.trim().to_string();
    (agent.id, agent.label) = (given(page.get_agent_id()), given(page.get_name()));
    let config = &mut agent.config;
    (config.home_dir, config.binary_path, config.command, config.launch_args) = (given(page.get_folder()), given(page.get_program()), given(page.get_command()), given(page.get_arguments()));
    let mut secret = None;
    if !agents::methods(&agent).is_empty() {
        let cloud = cloud(&agent);
        let mut add = |name: &str, value: String, secret| agent.variables.push(Variable { name: name.into(), value, secret });
        if page.get_has_key() && !page.get_key().trim().is_empty() {
            let name = if cloud { "GOOGLE_API_KEY" } else { "GEMINI_API_KEY" };
            secret = Some((name.to_string(), given(page.get_key())));
            add(name, String::new(), true);
        }
        for (name, value) in [("GOOGLE_CLOUD_PROJECT", given(page.get_project())), ("GOOGLE_CLOUD_LOCATION", given(page.get_region()))] { if !value.is_empty() { add(name, value, false) } }
        if cloud { add("GOOGLE_GENAI_USE_VERTEXAI", "true".into(), false) }
    }
    page.set_saving(true);
    page.set_failed("".into());
    let id = agent.id.clone();
    let work = async move { match secret { Some((name, value)) => facts::save_secret(id, name, value).await, None => Ok(()) } };
    super::settings::later(window, work, move |window, done| {
        let page = window.global::<NewAgent>();
        page.set_saving(false);
        if let Err(error) = done { return page.set_failed(error.into()) }
        // A key isn't kept anywhere but the keychain.
        page.set_key("".into());
        window.global::<App>().set_over(Over::None);
        let id = agent.id.clone();
        super::settings::change(window, agents::added(&settings::read(), agent));
        super::settings::agent_added(window, &id);
    });
}

pub fn list(name: &str) -> Option<List> {
    if name != "new-agent" { return None }
    let items = ADDING.with_borrow(|adding| adding.agent.as_ref().map(|agent| {
        agents::methods(agent).into_iter().map(|(id, label, about)| {
            let on = id == agent.config.auth_method;
            marked(MenuLineItem { id: id.into(), label: label.into(), about: about.into(), ..plain() }, on)
        }).collect()
    })).unwrap_or_default();
    Some(List { items, wide: 300.0, ..List::default() })
}

pub fn choose(window: &MainWindow, menu: &str, id: &str) -> bool {
    if menu != "new-agent" { return false }
    ADDING.with_borrow_mut(|adding| if let Some(agent) = &mut adding.agent { agent.config.auth_method = id.into() });
    form(window);
    true
}

pub fn wire(window: &MainWindow) {
    let page = window.global::<NewAgent>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            page.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_search, |window| show(&window));
    on!(on_pick, |window, id| pick(&window, &id));
    page.on_open(|link| open_link(&link));
    on!(on_again, |window| load(&window));
    on!(on_back, |window| {
        let page = window.global::<NewAgent>();
        page.set_picked(false);
        page.set_title("Add an agent".into());
    });
    on!(on_typed, |window| form(&window));
    on!(on_save, |window| save(&window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_from_the_registry_starts_its_own_way() {
        let one = |ways: Value| json!({ "id": "goose", "name": "Goose", "distribution": ways });
        let started = |ways: Value| launch(&one(ways), "darwin-x86_64").map(|(command, about)| (command, about.binary));
        assert_eq!(started(json!({ "binary": { "darwin-x86_64": { "cmd": "./bin/goose", "args": ["acp"] } } })), Some(("~/.kontinue/acp-agents/goose/bin/goose acp".into(), true)));
        assert_eq!(started(json!({ "npx": { "package": "goose@1.2.0", "args": ["--name", "two words"] } })), Some(("npx -y goose@1.2.0 --name \"two words\"".into(), false)));
        assert_eq!(started(json!({ "uvx": { "package": "goose" } })), Some(("uvx goose".into(), false)));
        assert_eq!(started(json!({ "binary": { "linux-x86_64": { "cmd": "goose" } } })), None);
    }
}
