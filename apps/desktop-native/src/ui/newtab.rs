// The menu behind the plus beside the tabs: finds things, opens a terminal, a
// page, a file or a design, and starts any agent with a first message.

use std::cell::RefCell;
use std::collections::HashMap;

use kontinue_ui::{NewAgentRow, NewHit, NewModelRow, NewTab};
use slint::{ComponentHandle, Model};

use super::{App, MainWindow, Page, Side, kept, model, places, work::DESK};
use crate::storage::Store;
use crate::work::Do;
use crate::work::models::Choice;

const MODELS: &str = "new-tab-models";

#[derive(Debug, Clone, Default, PartialEq)]
struct Agent {
    name: String,
    logo: String,
    /// Starts its own interface; "" when it has none on this computer.
    command: String,
    /// The models a chat can run on.
    models: Vec<(String, String)>,
    model: String,
}

#[derive(Default)]
struct State { store: Option<Store>, agents: Vec<Agent>, chosen: HashMap<String, String> }

thread_local! { static STATE: RefCell<State> = RefCell::default(); }

/// Kontinue's own models first, then each agent with what it can run.
fn agents(models: &[Choice], shells: &[(String, String, String)], front: &str, chosen: &HashMap<String, String>) -> Vec<Agent> {
    let mut all: Vec<Agent> = Vec::new();
    for one in models.iter().filter(|one| one.included && one.issue.is_empty() && !one.older) {
        let name = if one.agent.is_empty() { "Kontinue" } else { &one.group };
        let at = all.iter().position(|agent| agent.name == name).unwrap_or_else(|| {
            all.push(Agent { name: name.into(), logo: if one.agent.is_empty() { "kontinue".into() } else { one.logo.clone() }, ..Agent::default() });
            all.len() - 1
        });
        all[at].models.push((one.id.clone(), one.name.clone()));
    }
    for (name, command, logo) in shells {
        match all.iter_mut().find(|agent| agent.name == *name) {
            Some(agent) => { agent.command = command.clone(); agent.logo = logo.clone(); }
            None => all.push(Agent { name: name.clone(), logo: logo.clone(), command: command.clone(), ..Agent::default() }),
        }
    }
    for agent in &mut all {
        let has = |id: &String| agent.models.iter().any(|one| one.0 == *id);
        agent.model = chosen.get(&agent.name).filter(|id| has(id)).cloned()
            .or_else(|| Some(front.to_string()).filter(has))
            .or_else(|| agent.models.first().map(|one| one.0.clone())).unwrap_or_default();
    }
    all.sort_by_key(|agent| agent.name != "Kontinue");
    all
}

/// The command that starts an agent with this as its first message; None when
/// that agent has no way to be told.
fn with_words(command: &str, words: &str, windows: bool) -> Option<String> {
    let words = words.trim();
    if words.is_empty() { return Some(command.into()) }
    let words = if windows { format!("'{}'", words.replace('\'', "''").replace(['\r', '\n'], " ")) } else { format!("'{}'", words.replace('\'', "'\\''").replace('\n', "'$'\\n''")) };
    let named = |name: &str| command.split(['/', '\\', ' ', '\'', '"']).any(|part| part.trim_end_matches(".exe") == name);
    let flag = if named("claude") || named("codex") || named("cursor-agent") { "" }
        else if named("gemini") || named("qwen") || named("copilot") { "-i " }
        else if named("opencode") { "--prompt " }
        else { return None };
    Some(format!("{command} {flag}{words}"))
}

fn draw(window: &MainWindow) {
    let ui = window.global::<NewTab>();
    STATE.with_borrow(|state| ui.set_agents(model(state.agents.iter().enumerate().map(|(at, one)| NewAgentRow {
        name: one.name.as_str().into(), logo: one.logo.as_str().into(),
        keys: if at > 8 { String::new() } else if cfg!(target_os = "macos") { format!("⌘{}", at + 1) } else { format!("Ctrl+{}", at + 1) }.into(),
        model: one.models.iter().find(|model| model.0 == one.model).map(|model| model.1.as_str()).unwrap_or_default().into(),
        model_id: one.model.as_str().into(), chat: !one.models.is_empty(), terminal: !one.command.is_empty(),
    }))));
}

fn agent(at: i32) -> Option<Agent> { STATE.with_borrow(|state| usize::try_from(at).ok().and_then(|at| state.agents.get(at).cloned())) }

pub fn wire(window: &MainWindow, store: Store) {
    let chosen = store.preference(MODELS).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    STATE.with_borrow_mut(|state| { state.store = Some(store); state.chosen = chosen; });
    let ui = window.global::<NewTab>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            ui.$callback(move |$($given),*| { if let Some($window) = weak.upgrade() { $body } });
        }};
    }
    on!(on_open, |window, pane| {
        let all = DESK.with_borrow(|desk| {
            let front = desk.panes.iter().find(|one| one.id == pane.as_str()).map(|one| one.composer.model_id.clone()).unwrap_or_default();
            STATE.with_borrow(|state| agents(&desk.lists.models, &desk.lists.shells, &front, &state.chosen))
        });
        STATE.with_borrow_mut(|state| state.agents = all);
        window.global::<NewTab>().set_hits(model(Vec::new()));
        draw(&window);
    });
    on!(on_typed, |window, words| {
        let icons = window.global::<super::Icons>();
        let mut hits = super::search::few(&window, &words);
        // Agents by name, before what only happens to have the word in it.
        let words = words.trim().to_lowercase();
        let named: Vec<NewHit> = STATE.with_borrow(|state| state.agents.iter().filter(|one| !words.is_empty() && one.name.to_lowercase().starts_with(&words))
            .map(|one| NewHit { title: format!("Start {}", one.name).into(), note: one.name.as_str().into(), logo: one.logo.as_str().into(), icon: icons.get_add() }).collect());
        hits.splice(0..0, named);
        let ui = window.global::<NewTab>();
        ui.set_hits(kept(ui.get_hits(), hits));
    });
    on!(on_choose, |window, at| {
        let ui = window.global::<NewTab>();
        let Some(hit) = usize::try_from(at).ok().and_then(|at| ui.get_hits().row_data(at)) else { return };
        let named = |hit: &NewHit| STATE.with_borrow(|state| hit.title.starts_with("Start ").then(|| state.agents.iter().position(|one| one.name == hit.note.as_str())).flatten());
        if let Some(agent) = named(&hit) { return ui.invoke_chat(agent as i32, "".into()) }
        let before = ui.get_hits().iter().take_while(|hit| named(hit).is_some()).count();
        places::tell(Do::Focus(ui.get_pane().into()));
        super::search::take(&window, at as usize - before);
    });
    on!(on_look, |window, at| {
        let Some(one) = agent(at) else { return };
        window.global::<NewTab>().set_models(model(one.models.iter().map(|(id, name)| NewModelRow { id: id.as_str().into(), name: name.as_str().into(), on: *id == one.model })));
    });
    on!(on_set_model, |window, at, id| {
        STATE.with_borrow_mut(|state| {
            let Some(one) = usize::try_from(at).ok().and_then(|at| state.agents.get_mut(at)) else { return };
            one.model = id.into();
            state.chosen.insert(one.name.clone(), one.model.clone());
            if let (Some(store), Ok(text)) = (&state.store, serde_json::to_string(&state.chosen)) { store.set_preference(MODELS, &text) }
        });
        draw(&window);
    });
    on!(on_chat, |window, at, words| {
        let Some(one) = agent(at) else { return };
        window.global::<App>().set_page(Page::Work);
        places::tell(Do::Focus(window.global::<NewTab>().get_pane().into()));
        let model = Some(one.model).filter(|model| !model.is_empty());
        places::tell(if words.trim().is_empty() { Do::StartWith(model) } else { Do::StartNow { text: words.trim().into(), files: Vec::new(), model, mode: String::new() } });
    });
    on!(on_shell, |window, at, words| {
        let Some(one) = agent(at).filter(|one| !one.command.is_empty()) else { return };
        let command = with_words(&one.command, &words, cfg!(windows));
        if command.is_none() { window.global::<App>().set_notice(format!("{} takes its first message in its own window. Write it there.", one.name).into()) }
        places::tell(Do::Terminal { pane: window.global::<NewTab>().get_pane().into(), name: one.name, command: Some(command.unwrap_or(one.command)), logo: Some(one.logo) });
    });
    on!(on_go, |window, what| {
        let (app, pane) = (window.global::<App>(), window.global::<NewTab>().get_pane());
        match what.as_str() {
            "terminal" => places::tell(Do::Terminal { pane: pane.into(), name: "Terminal".into(), command: None, logo: None }),
            "browser" => super::web::new_page(&window, &pane),
            "file" => { places::tell(Do::Focus(pane.into())); window.global::<super::Work>().invoke_open_panel(super::PanelTab::Files); window.global::<Side>().invoke_new(false); }
            "design" => { places::tell(Do::Design(Some(pane.into()))); window.global::<super::Work>().set_panel(false) }
            "phone" => { places::tell(Do::Focus(pane.into())); super::phone::new_tab(&window); window.global::<super::Work>().set_panel(false) }
            "settings" => { app.set_section("providers".into()); app.set_page(Page::Settings); }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(agent: &str, group: &str, id: &str) -> Choice { Choice { id: id.into(), name: id.into(), agent: agent.into(), group: group.into(), logo: agent.into(), included: true, ..Choice::default() } }

    #[test]
    fn every_agent_is_there_once_with_its_models() {
        let models = [choice("claude", "Claude Code", "cli:claude:opus"), choice("claude", "Claude Code", "cli:claude:haiku"), choice("", "Kontinue", "kode")];
        let shells = [("Claude Code".to_string(), "claude".to_string(), "claude".to_string()), ("Goose".into(), "goose session".into(), "goose".into())];
        let all = agents(&models, &shells, "cli:claude:haiku", &HashMap::new());
        assert_eq!(all.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["Kontinue", "Claude Code", "Goose"]);
        assert_eq!((all[1].model.as_str(), all[1].command.as_str(), all[1].models.len()), ("cli:claude:haiku", "claude", 2));
        assert!(all[0].command.is_empty() && all[2].models.is_empty());
        let chosen = HashMap::from([("Claude Code".to_string(), "cli:claude:opus".to_string())]);
        assert_eq!(agents(&models, &shells, "cli:claude:haiku", &chosen)[1].model, "cli:claude:opus", "what you chose here stays");
    }

    #[test]
    fn a_first_message_goes_along_safely() {
        assert_eq!(with_words("claude", "it's\nhere; rm -rf x", false).unwrap(), "claude 'it'\\''s'$'\\n''here; rm -rf x'");
        assert_eq!(with_words("GEMINI_CLI_HOME='~/x' gemini", "hi", false).unwrap(), "GEMINI_CLI_HOME='~/x' gemini -i 'hi'");
        assert_eq!(with_words("& 'C:\\a\\codex.exe'", "it's", true).unwrap(), "& 'C:\\a\\codex.exe' 'it''s'");
        assert_eq!(with_words("goose session", "hi", false), None);
        assert_eq!(with_words("goose session", " ", false).unwrap(), "goose session");
    }
}
