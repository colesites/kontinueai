// Connectors and MCP on the Plugins screen: apps on your account, the servers
// agents can use, and how other agents reach this app.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use engine::mcp::{self, McpManager};
use engine::{mcp_auth, mcp_import};
use kontinue_ui::{ConnectorRow, McpServerRow, Plug};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use slint::ComponentHandle;
use tauri::Manager;
use tokio::task::JoinHandle;

use super::menus::{List, item, off, plain, rule, say, Mark};
use super::plugins::{app, aside, keep};
use super::settings::later;
use super::work::DESK;
use super::{App, MainWindow, MenuLineItem, Over, Question, confirm, model, open_link};
use crate::backend::{Data, to_convex};
use crate::when;

const SERVERS: &str = "kode.mcpServers.v1";
const PLUGINS_OFF: &str = "kode.plugin-mcp-disabled";
const ALLOWED: &str = "kode.mcpPermissions.v1";

const APPS: [(&str, &str, &str); 7] = [
    ("github", "GitHub", "Repositories, issues and pull requests"),
    ("gmail", "Gmail", "Read, search and draft email"),
    ("google_calendar", "Google Calendar", "Events and availability"),
    ("google_drive", "Google Drive", "Docs, Sheets and files"),
    ("notion", "Notion", "Pages and databases"),
    ("vercel", "Vercel", "Projects and deployments"),
    ("todoist", "Todoist", "Tasks and projects"),
];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Server {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    args: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    env: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    enabled: bool,
    /// The plugin that brings it.
    #[serde(skip)]
    plugin: String,
}

impl Server {
    fn address(&self) -> String { self.url.clone().unwrap_or_else(|| self.command.iter().chain(self.args.iter().flatten()).cloned().collect::<Vec<_>>().join(" ")) }
    fn same(&self, other: &Self) -> bool { if other.url.is_some() { self.url == other.url } else { self.command == other.command && self.args.clone().unwrap_or_default() == other.args.clone().unwrap_or_default() } }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Access { #[default] Open, In, Out, Waiting }

#[derive(Default)]
struct State {
    data: Option<Arc<dyn Data>>,
    follow: Option<JoinHandle<()>>,
    /// Apps that are connected, once that is known.
    connected: Option<HashSet<String>>,
    web: String,
    open: HashSet<String>,
    loading: HashSet<String>,
    tools: HashMap<String, Vec<String>>,
    errors: HashMap<String, String>,
    access: HashMap<String, Access>,
    /// Servers set up in other programs, and where.
    found: Option<Vec<(String, Server)>>,
    outside: Option<(String, Vec<String>)>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn yours() -> Vec<Server> { engine::device::store().json(SERVERS) }

fn from_plugins() -> Vec<Server> {
    let off: Vec<String> = engine::device::store().json(PLUGINS_OFF);
    let all = engine::plugins::plugin_list().unwrap_or_default();
    all.iter().filter(|plugin| plugin.entry.enabled).flat_map(|plugin| plugin.mcp_servers.as_object().into_iter().flatten().filter_map(|(name, server)| {
        let id: String = format!("plugin-{}-{name}", plugin.entry.name).chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' }).collect();
        let read: Server = serde_json::from_value(server.clone()).ok()?;
        Some(Server { enabled: !off.contains(&id), id, name: name.clone(), plugin: plugin.entry.name.clone(), ..read })
    }).collect::<Vec<_>>()).collect()
}

fn all() -> Vec<Server> { yours().into_iter().chain(from_plugins()).collect() }
fn one(id: &str) -> Option<Server> { all().into_iter().find(|one| one.id == id) }

pub(super) fn draw(window: &MainWindow) {
    let plug = window.global::<Plug>();
    STATE.with_borrow(|state| {
        plug.set_connectors(model(APPS.iter().map(|(id, name, about)| ConnectorRow { provider: (*id).into(), name: (*name).into(), description: (*about).into(), connected: state.connected.as_ref().is_some_and(|all| all.contains(*id)), known: state.connected.is_some() }).collect::<Vec<_>>()));
        plug.set_mcp_servers(model(all().iter().map(|one| McpServerRow {
            id: one.id.as_str().into(), name: one.name.as_str().into(), address: one.address().into(), plugin: one.plugin.as_str().into(), enabled: one.enabled,
            expanded: state.open.contains(&one.id), loading: state.loading.contains(&one.id), error: state.errors.get(&one.id).map(String::as_str).unwrap_or_default().into(),
            tools: model(state.tools.get(&one.id).into_iter().flatten().map(|tool| tool.as_str().into()).collect::<Vec<slint::SharedString>>()),
            access: match state.access.get(&one.id).copied().unwrap_or_default() { Access::Open => 0, Access::In => 1, Access::Out => 2, Access::Waiting => 3 },
        }).collect::<Vec<_>>()));
        plug.set_has_outside(state.outside.is_some());
        if let Some((command, args)) = &state.outside { plug.set_outside_snippet(snippet(plug.get_outside_client(), command, args).into()) }
    });
}

pub(super) fn shown(window: &MainWindow) {
    STATE.with_borrow_mut(|state| if state.outside.is_none() {
        let ours = engine::kode_mcp_server::kode_mcp_server_command().unwrap_or_default();
        state.outside = ours["command"].as_str().map(|command| (command.to_string(), ours["args"].as_array().into_iter().flatten().filter_map(|one| one.as_str().map(str::to_string)).collect()));
    });
    follow(window);
    draw(window);
    for server in all() { check(window, server) }
    let roots: Vec<String> = DESK.with(|desk| desk.try_borrow().map(|desk| desk.lists.projects.iter().map(|one| one.path.clone()).collect()).unwrap_or_default());
    aside(window, move || discover(roots), |_, all| STATE.with_borrow_mut(|state| state.found = Some(all)));
}

// ── Apps ────────────────────────────────────────────────────────────────────

fn follow(window: &MainWindow) {
    STATE.with_borrow_mut(|state| {
        let (None, Some(data)) = (&state.follow, &state.data) else { return };
        let weak = window.as_weak();
        state.follow = Some(data.follow("connectors:listConnectors", Default::default(), Box::new(move |came| {
            let Ok(came) = came else { return };
            let on: HashSet<String> = came.as_array().into_iter().flatten().filter(|one| one["connected"] == true).filter_map(|one| one["provider"].as_str().map(str::to_string)).collect();
            let _ = weak.upgrade_in_event_loop(move |window| {
                window.global::<kontinue_ui::Side>().set_apps(if on.is_empty() { "None".into() } else { slint::format!("{} connected", on.len()) });
                STATE.with_borrow_mut(|state| state.connected = Some(on));
                draw(&window)
            });
        })));
    });
}

/// Signed in, or out again.
pub fn account(window: &MainWindow, data: Option<Arc<dyn Data>>) {
    STATE.with_borrow_mut(|state| {
        if let Some(follow) = state.follow.take() { follow.abort() }
        (state.data, state.connected) = (data, None);
    });
    window.global::<kontinue_ui::Side>().set_apps("".into());
    follow(window);
    if window.global::<App>().get_page() == super::Page::Plugins { draw(window) }
}

fn disconnect(window: &MainWindow, provider: &str) {
    let name = APPS.iter().find(|one| one.0 == provider).map_or(provider, |one| one.1).to_string();
    let (weak, provider) = (window.as_weak(), provider.to_string());
    confirm(window, Question { title: format!("Disconnect {name}?"), about: "Chats can't use it until you connect it again.".into(), action: "Disconnect".into(), danger: true, ..Question::default() }, move |_| {
        let (Some(window), Some(data)) = (weak.upgrade(), STATE.with_borrow(|state| state.data.clone())) else { return };
        let fields = [("provider".to_string(), to_convex(json!(provider)))].into_iter().collect();
        later(&window, data.change("connectors:disconnect", fields), |window, came| if let Err(error) = came { window.global::<App>().set_notice(format!("That didn't work. {error}").into()) });
    });
}

// ── Servers ─────────────────────────────────────────────────────────────────

async fn start(app: &tauri::AppHandle, id: String, one: &Server) -> Result<(), String> {
    mcp::mcp_start(app.state::<McpManager>(), id, one.command.clone(), one.args.clone(), one.env.clone(), one.url.clone()).await.map(drop)
}

fn stop(id: String) {
    let Some(app) = app() else { return };
    drop(tauri::async_runtime::spawn(async move { let _ = mcp::mcp_stop(app.state::<McpManager>(), id).await; }));
}

/// Whether a server on the web wants you to sign in: connects once to see.
fn check(window: &MainWindow, one: Server) {
    let (Some(app), Some(url)) = (app(), one.url.clone()) else { return };
    let id = one.id.clone();
    if STATE.with_borrow(|state| state.access.contains_key(&id)) { return }
    let look = async move {
        let there = url.clone();
        if tokio::task::spawn_blocking(move || mcp_auth::mcp_oauth_status(there)).await.unwrap_or_default() { return Access::In }
        let probe = format!("probe-{}", one.id);
        match tokio::time::timeout(Duration::from_secs(20), start(&app, probe.clone(), &one)).await {
            Ok(Err(error)) if error.contains(mcp_auth::AUTH_REQUIRED) => Access::Out,
            _ => { let _ = mcp::mcp_stop(app.state::<McpManager>(), probe).await; Access::Open }
        }
    };
    later(window, look, move |window, access| { STATE.with_borrow_mut(|state| state.access.insert(id, access)); draw(window) });
}

fn sign(window: &MainWindow, id: &str) {
    let (Some(app), Some(server)) = (app(), one(id)) else { return };
    let Some(url) = server.url.clone() else { return };
    let id = id.to_string();
    if STATE.with_borrow(|state| state.access.get(&id) == Some(&Access::In)) {
        if let Err(error) = mcp_auth::mcp_oauth_logout(url) { return window.global::<Plug>().set_mcp_error(error.into()) }
        stop(id.clone());
        STATE.with_borrow_mut(|state| { state.access.insert(id.clone(), Access::Out); state.tools.remove(&id); });
        return draw(window);
    }
    STATE.with_borrow_mut(|state| { state.access.insert(id.clone(), Access::Waiting); state.errors.remove(&id); });
    draw(window);
    later(window, mcp_auth::mcp_oauth_login(app, url), move |window, came| {
        STATE.with_borrow_mut(|state| match &came { Ok(()) => { state.access.insert(id.clone(), Access::In); } Err(error) => { state.access.insert(id.clone(), Access::Out); state.errors.insert(id.clone(), error.clone()); } });
        if came.is_ok() && !server.enabled { toggle(&id, !server.plugin.is_empty(), true) }
        draw(window);
    });
}

fn expand(window: &MainWindow, id: &str) {
    let id = id.to_string();
    let load = STATE.with_borrow_mut(|state| {
        if state.open.remove(&id) { return false }
        state.open.insert(id.clone());
        let load = !state.tools.contains_key(&id) && state.access.get(&id) != Some(&Access::Out);
        if load { state.loading.insert(id.clone()); state.errors.remove(&id); }
        load
    });
    draw(window);
    let (true, Some(app), Some(server)) = (load, app(), one(&id)) else { return };
    let asked = id.clone();
    let work = async move {
        let ask = async {
            start(&app, asked.clone(), &server).await?;
            mcp::mcp_list_tools(app.state::<McpManager>(), asked.clone()).await
        };
        let came = tokio::time::timeout(Duration::from_secs(60), ask).await.unwrap_or_else(|_| Err("It didn't answer within a minute.".into()));
        // One that is off only ran so that you could look.
        if !server.enabled { let _ = mcp::mcp_stop(app.state::<McpManager>(), asked).await; }
        came
    };
    later(window, work, move |window, came: Result<Value, String>| {
        STATE.with_borrow_mut(|state| {
            state.loading.remove(&id);
            match came {
                Ok(answer) => { state.tools.insert(id.clone(), answer["tools"].as_array().into_iter().flatten().filter_map(|one| one["name"].as_str().map(str::to_string)).collect()); }
                Err(error) if error.contains(mcp_auth::AUTH_REQUIRED) => { state.access.insert(id.clone(), Access::Out); }
                Err(error) => { state.errors.insert(id.clone(), error); }
            }
        });
        draw(window);
    });
}

fn toggle(id: &str, plugin: bool, on: bool) {
    if !on { stop(id.into()) }
    if plugin {
        let mut off: Vec<String> = engine::device::store().json(PLUGINS_OFF);
        off.retain(|one| one != id);
        if !on { off.push(id.into()) }
        return keep(PLUGINS_OFF, &off);
    }
    let mut all = yours();
    if let Some(one) = all.iter_mut().find(|one| one.id == id) { one.enabled = on }
    keep(SERVERS, &all);
}

fn forget(id: &str) {
    stop(id.into());
    STATE.with_borrow_mut(|state| { state.access.remove(id); state.tools.remove(id); state.errors.remove(id); state.open.remove(id); });
}

/// "npx -y server" in words; quotes keep a path with spaces together.
fn words(typed: &str) -> Vec<String> {
    let (mut all, mut word, mut quote, mut any) = (Vec::new(), String::new(), None, false);
    for c in typed.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            None if matches!(c, '"' | '\'') => (quote, any) = (Some(c), true),
            None if c.is_whitespace() => if any || !word.is_empty() { all.push(std::mem::take(&mut word)); any = false },
            _ => word.push(c),
        }
    }
    if any || !word.is_empty() { all.push(word) }
    all
}

fn quoted(word: &str) -> String { if word.is_empty() || word.contains(char::is_whitespace) { format!("\"{word}\"") } else { word.into() } }

fn edit(window: &MainWindow, server: Option<Server>) {
    let plug = window.global::<Plug>();
    let one = server.unwrap_or_default();
    let mut env: Vec<String> = one.env.iter().flatten().map(|(key, value)| format!("{key}={value}")).collect();
    env.sort();
    plug.set_mcp_edit_id(one.id.as_str().into());
    plug.set_mcp_edit_name(one.name.as_str().into());
    plug.set_mcp_edit_kind(one.url.is_some() as i32);
    plug.set_mcp_edit_command(one.command.as_deref().map(quoted).unwrap_or_default().into());
    plug.set_mcp_edit_args(one.args.iter().flatten().map(|one| quoted(one)).collect::<Vec<_>>().join(" ").into());
    plug.set_mcp_edit_url(one.url.as_deref().unwrap_or_default().into());
    plug.set_mcp_edit_env(env.join("\n").into());
    plug.set_mcp_edit_error("".into());
}

fn save(window: &MainWindow) {
    let plug = window.global::<Plug>();
    let (id, name, remote) = (plug.get_mcp_edit_id().to_string(), plug.get_mcp_edit_name().trim().to_string(), plug.get_mcp_edit_kind() == 1);
    let mut all = yours();
    let url = plug.get_mcp_edit_url().trim().to_string();
    let mut parts = words(&plug.get_mcp_edit_command()).into_iter();
    let command = parts.next();
    let wrong = if name.is_empty() { "Give it a name." } else if all.iter().any(|one| one.name == name && one.id != id) { "Another server has this name." }
        else if remote && !url.starts_with("https://") && !url.starts_with("http://") { "Its address starts with https://." } else if !remote && command.is_none() { "Type the command that starts it." } else { "" };
    if !wrong.is_empty() { return plug.set_mcp_edit_error(wrong.into()) }
    let env = plug.get_mcp_edit_env().lines().filter_map(|line| line.split_once('=')).map(|(key, value)| (key.trim().to_string(), value.trim().to_string())).filter(|one| !one.0.is_empty()).collect();
    let args = parts.chain(words(&plug.get_mcp_edit_args())).collect();
    let mut made = Server { id: format!("mcp-{}", when::now() as u64), name, enabled: true, ..Server::default() };
    if remote { made.url = Some(url) } else { (made.command, made.args, made.env) = (command, Some(args), Some(env)) }
    match all.iter_mut().find(|one| one.id == id) {
        Some(one) => { forget(&id); (made.id, made.enabled) = (id, one.enabled); *one = made.clone() }
        None => all.push(made.clone()),
    }
    keep(SERVERS, &all);
    window.global::<App>().set_over(Over::None);
    draw(window);
    check(window, made);
}

fn remove(window: &MainWindow, id: &str) {
    let Some(server) = one(id) else { return };
    let (weak, id) = (window.as_weak(), id.to_string());
    confirm(window, Question { title: format!("Remove {}?", server.name), about: "Agents can't use its tools any more.".into(), action: "Remove".into(), danger: true, ..Question::default() }, move |_| if let Some(window) = weak.upgrade() {
        forget(&id);
        keep(SERVERS, &yours().into_iter().filter(|one| one.id != id).collect::<Vec<_>>());
        draw(&window);
    });
}

// ── From other programs ─────────────────────────────────────────────────────

fn discover(roots: Vec<String>) -> Vec<(String, Server)> {
    let all = mcp_import::kode_mcp_discover(Some(roots)).ok().and_then(|all| serde_json::to_value(all).ok()).unwrap_or_default();
    all.as_array().into_iter().flatten().filter_map(|one| Some((one["source"].as_str()?.to_string(), serde_json::from_value::<Server>(one.clone()).ok()?))).collect()
}

pub(super) fn found() -> List {
    let have = yours();
    let mut items = STATE.with_borrow(|state| match state.found.as_deref() {
        None => vec![say("Looking in your other programs")],
        Some([]) => vec![say("Claude Code, Cursor and Codex have none on this computer")],
        Some(all) => all.iter().enumerate().map(|(at, (source, one))| {
            let here = have.iter().any(|mine| mine.same(one));
            off(MenuLineItem { id: at.to_string().as_str().into(), label: one.name.as_str().into(), about: if here { format!("{source}, already here") } else { source.clone() }.into(), ..plain() }, here)
        }).collect(),
    });
    let new = items.iter().filter(|one| !one.off).count();
    if new > 1 { items.insert(0, item("all", &format!("Bring over all {new}"), Mark::Add)); items.insert(1, rule()) }
    List { items, wide: 300.0, ..List::default() }
}

pub(super) fn bring(window: &MainWindow, id: &str) {
    let found = STATE.with_borrow(|state| state.found.clone()).unwrap_or_default();
    let mut all = yours();
    for (at, (source, one)) in found.into_iter().enumerate() {
        if (id != "all" && id != at.to_string()) || all.iter().any(|mine| mine.same(&one)) { continue }
        let name = if all.iter().any(|mine| mine.name == one.name) { format!("{} ({source})", one.name) } else { one.name.clone() };
        let made = Server { id: format!("mcp-{}-{at}", when::now() as u64), name, enabled: true, ..one };
        all.push(made.clone());
        check(window, made);
    }
    keep(SERVERS, &all);
    draw(window);
}

// ── Other agents ────────────────────────────────────────────────────────────

fn snippet(client: i32, command: &str, args: &[String]) -> String {
    match client {
        0 => format!("claude mcp add --scope user kontinue -- {} {}", if command.contains([' ', '\'', '$', '"']) { format!("\"{}\"", command.replace('"', "\\\"")) } else { command.into() }, args.join(" ")),
        1 => format!("# ~/.codex/config.toml\n[mcp_servers.kontinue]\ncommand = {}\nargs = {}", json!(command), json!(args)),
        _ => serde_json::to_string_pretty(&json!({ "mcpServers": { "kontinue": { "command": command, "args": args } } })).unwrap_or_default(),
    }
}

pub(super) fn wire(window: &MainWindow, web: &str) {
    STATE.with_borrow_mut(|state| state.web = web.trim_end_matches('/').into());
    let plug = window.global::<Plug>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            plug.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    plug.on_connector_connect(|provider| if APPS.iter().any(|one| one.0 == provider.as_str()) { open_link(&format!("{}/api/connectors/{provider}/start", STATE.with_borrow(|state| state.web.clone()))) });
    on!(on_connector_disconnect, |window, provider| disconnect(&window, &provider));
    on!(on_mcp_add_open, |window| edit(&window, None));
    on!(on_mcp_edit_open, |window, id| edit(&window, one(&id)));
    on!(on_mcp_save, |window| save(&window));
    on!(on_mcp_toggle, |window, id, plugin, on| { toggle(&id, !plugin.is_empty(), on); draw(&window) });
    on!(on_mcp_expand, |window, id| expand(&window, &id));
    on!(on_mcp_remove, |window, id| remove(&window, &id));
    on!(on_mcp_sign, |window, id| sign(&window, &id));
    on!(on_mcp_forget, |window| { if let Some(app) = app() { engine::device::put(&app, ALLOWED, None) } window.global::<App>().set_notice("Agents ask again before they use a server's tool.".into()) });
    on!(on_outside_picked, |window, _at| draw(&window));
    on!(on_outside_copy, |window| {
        let plug = window.global::<Plug>();
        window.global::<App>().invoke_copy(plug.get_outside_snippet());
        plug.set_outside_copied(true);
        let weak = window.as_weak();
        slint::Timer::single_shot(Duration::from_millis(1600), move || if let Some(window) = weak.upgrade() { window.global::<Plug>().set_outside_copied(false) });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_in_words() {
        assert_eq!(words("npx -y  server-x"), ["npx", "-y", "server-x"]);
        assert_eq!(words(r#""/My Apps/run it" --name '' x"#), ["/My Apps/run it", "--name", "", "x"]);
        assert!(words("  ").is_empty());
        for word in ["plain", "with space", ""] { assert_eq!(words(&quoted(word)), [word]); }
    }

    #[test]
    fn what_is_saved_is_what_the_other_app_reads() {
        let one = Server { id: "mcp-1".into(), name: "files".into(), command: Some("npx".into()), args: Some(vec!["-y".into()]), enabled: true, plugin: "p".into(), ..Server::default() };
        assert_eq!(serde_json::to_value(&one).unwrap(), json!({ "id": "mcp-1", "name": "files", "command": "npx", "args": ["-y"], "enabled": true }));
        // Found ones leave out what they don't have.
        let found: Server = serde_json::from_value(json!({ "source": "Cursor", "name": "files", "command": "npx", "args": ["-y"], "env": {}, "url": null, "hasHeaders": false })).unwrap();
        assert!(one.same(&found));
    }

    #[test]
    fn other_agents_get_a_line_to_paste() {
        let args = ["--kode-mcp".to_string()];
        assert_eq!(snippet(0, "/Applications/Kontinue AI.app/x", &args), "claude mcp add --scope user kontinue -- \"/Applications/Kontinue AI.app/x\" --kode-mcp");
        assert!(snippet(1, "/x", &args).ends_with("args = [\"--kode-mcp\"]"));
        assert!(snippet(2, "/x", &args).contains("\"mcpServers\""));
    }
}
