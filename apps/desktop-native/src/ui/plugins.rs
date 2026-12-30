// The Plugins screen: plugins and skills from marketplaces and GitHub, and the
// ones you have. Connectors and MCP servers are in connect.rs.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use kontinue_ui::{InstalledPluginRow, InstalledSkillRow, MarketChip, MarketPlugin, Plug, PlugGroup, PlugHolds, PlugLine, PluginLook, SkillOffer};
use serde_json::{Map, Value, json};
use slint::ComponentHandle;

use super::menus::{List, Mark, chosen, heading, item, plain, rule};
use super::settings::later;
use super::{App, MainWindow, Over, Page, Question, connect, confirm, kept, model};
use crate::market::{self, Bundle, Entry, Looked, Offer};
use crate::when;

const SAVED: &str = "kode.pluginMarketplaces.v1";
const OFF: &str = "kode.disabledSkills.v1";
const FROM: &str = "kode.installedSkills.v1";
/// The most skills drawn at once; searching reaches the rest.
const CARDS: usize = 120;
/// skills.sh is asked once you pause.
const PAUSE: Duration = Duration::from_millis(300);

#[derive(Clone, Default)]
struct Installed { name: String, about: String, version: String, source: String, on: bool, hooks_on: bool, hooks: Vec<String>, skills: usize, commands: usize, servers: usize }

struct Skill { name: String, about: String, source: String, folder: String, text: String, yours: bool }

#[derive(Default)]
struct State {
    app: Option<tauri::AppHandle>,
    installed: Vec<Installed>,
    /// What the marketplaces offer, and which reading of them it is: late
    /// answers are dropped.
    entries: Vec<Entry>,
    look: u32,
    /// The open plugin, and what was found in it.
    looked: Option<(String, Option<Result<Looked, String>>)>,
    busy: HashSet<String>,
    said: HashMap<String, String>,
    open: HashSet<String>,
    skills: Vec<Skill>,
    repo: String,
    offers: Vec<Offer>,
    /// What skills.sh found for the words in the field.
    found: Option<Vec<Offer>>,
    ask: u32,
    getting: HashSet<String>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static TYPED: slint::Timer = slint::Timer::default();
    /// What the catalogue is narrowed to, for the menu that chooses it.
    static GROUP: RefCell<String> = const { RefCell::new(String::new()) };
}

fn store() -> &'static engine::device::Store { engine::device::store() }

/// Keeps a value and tells the rest of the app, as every other setting does.
pub(super) fn keep(key: &str, value: &impl serde::Serialize) {
    let Some(app) = STATE.with_borrow(|state| state.app.clone()) else { return };
    engine::device::put(&app, key, serde_json::to_string(value).ok());
}

pub(super) fn app() -> Option<tauri::AppHandle> { STATE.with_borrow(|state| state.app.clone()) }

/// Runs something that reads the disk away from the window.
pub(super) fn aside<T: Send + 'static>(window: &MainWindow, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&MainWindow, T) + Send + 'static) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let came = work();
        let _ = weak.upgrade_in_event_loop(move |window| then(&window, came));
    });
}

fn has(words: &str, texts: &[&str]) -> bool {
    let words = words.trim().to_lowercase();
    words.is_empty() || words.split_whitespace().all(|word| texts.iter().any(|text| text.to_lowercase().contains(word)))
}

// ── Plugins ─────────────────────────────────────────────────────────────────

fn saved() -> Vec<(String, String)> {
    store().json::<Vec<Value>>(SAVED).iter().filter_map(|one| Some((one["source"].as_str()?.to_string(), one["label"].as_str().unwrap_or(one["source"].as_str()?).to_string()))).collect()
}

fn known(source: &str) -> bool { market::MARKETS.iter().any(|one| one.0.eq_ignore_ascii_case(source)) || saved().iter().any(|one| one.0.eq_ignore_ascii_case(source)) }

/// Every marketplace: those that are always offered, then yours.
fn markets() -> Vec<(String, String)> {
    let ours = market::MARKETS.iter().map(|one| (one.0.to_string(), one.1.to_string()));
    ours.chain(saved()).collect()
}

impl State {
    fn has(&self, one: &Entry) -> bool {
        let (named, whole) = (format!("#plugin={}", one.plugin.name), one.plugin.remote.as_deref());
        self.installed.iter().any(|mine| mine.name == one.plugin.name || mine.source.ends_with(&named) || (one.plugin.remote_path.is_none() && whole == Some(mine.source.as_str())))
    }

    fn card(&self, one: &Entry, rank: i32) -> MarketPlugin {
        MarketPlugin {
            key: one.key().into(), title: one.title.as_str().into(), about: (if one.plugin.about.is_empty() { "It has no description." } else { &one.plugin.about }).into(),
            maker: one.maker.as_str().into(), owner: one.owner.as_str().into(), group: label_of(one.group).into(), rank,
            installs: if one.installs > 0 { market::many(one.installs) } else { String::new() }.into(), installed: self.has(one), busy: self.busy.contains(&one.plugin.name),
        }
    }
}

fn label_of(group: &str) -> &'static str { market::GROUPS.iter().find(|one| one.0 == group).map_or("More", |one| one.1) }

/// How well a plugin fits what was typed: its name counts most.
fn fits(one: &Entry, words: &str) -> Option<u8> {
    let (name, title) = (one.plugin.name.to_lowercase(), one.title.to_lowercase());
    if name.starts_with(words) || title.starts_with(words) { return Some(0) }
    if name.contains(words) || title.contains(words) { return Some(1) }
    if one.maker.to_lowercase().contains(words) { return Some(2) }
    has(words, &[&one.plugin.name, &one.title, &one.plugin.about, &one.maker, label_of(one.group)]).then_some(3)
}

/// What the catalogue shows: its cards, and the rows they stand in.
fn catalogue(state: &State, words: &str, group: &str, view: i32, columns: usize) -> (Vec<MarketPlugin>, Vec<PlugLine>) {
    let words = words.trim().to_lowercase();
    let columns = columns.max(1);
    let mut all: Vec<&Entry> = state.entries.iter().filter(|one| view != 2 || !state.has(one)).collect();
    all.sort_by(|a, b| b.installs.cmp(&a.installs).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    let (mut cards, mut lines) = (Vec::new(), Vec::new());
    let mut rows = |these: &[&Entry], ranked: bool, lines: &mut Vec<PlugLine>| for part in these.chunks(columns) {
        lines.push(PlugLine { from: cards.len() as i32, many: part.len() as i32, ..PlugLine::default() });
        for one in part { cards.push(state.card(one, if ranked { cards.len() as i32 + 1 } else { 0 })); }
    };
    let heading = |text: &str, group: &str, count: usize| PlugLine { heading: text.into(), group: group.into(), count: count as i32, ..PlugLine::default() };
    if !words.is_empty() {
        let mut found: Vec<(u8, &Entry)> = all.iter().filter_map(|one| Some((fits(one, &words)?, *one))).collect();
        found.sort_by_key(|one| one.0);
        let found: Vec<&Entry> = found.into_iter().map(|one| one.1).collect();
        rows(&found, false, &mut lines);
    } else if group.is_empty() {
        let popular: Vec<&Entry> = all.iter().copied().filter(|one| one.installs > 0).take(columns * if columns == 1 { 6 } else { 3 }).collect();
        if !popular.is_empty() { lines.push(heading("Popular", "all", all.len())); rows(&popular, true, &mut lines); }
        for (id, label) in market::GROUPS {
            // What is already under Popular isn't told twice.
            let these: Vec<&Entry> = all.iter().copied().filter(|one| one.group == id).collect();
            let fresh: Vec<&Entry> = these.iter().copied().filter(|one| !popular.iter().any(|two| std::ptr::eq(*two, *one))).take(if columns == 1 { 3 } else { columns }).collect();
            if fresh.is_empty() { continue }
            lines.push(heading(label, id, these.len()));
            rows(&fresh, false, &mut lines);
        }
    } else {
        let market = group.strip_prefix("in:");
        let these: Vec<&Entry> = all.into_iter().filter(|one| group == "all" || market.map_or(one.group == group, |market| one.market.eq_ignore_ascii_case(market))).collect();
        rows(&these, false, &mut lines);
    }
    (cards, lines)
}

fn draw_plugins(window: &MainWindow) {
    let plug = window.global::<Plug>();
    let (words, group, view, columns) = (plug.get_plugin_filter(), plug.get_group(), plug.get_plugin_view(), plug.get_columns());
    STATE.with_borrow(|state| {
        plug.set_installed_count(state.installed.len() as i32);
        plug.set_plugin_total(state.entries.len() as i32);
        let all = markets();
        let within = |market: &str| state.entries.iter().filter(|one| one.market.eq_ignore_ascii_case(market)).count() as i32;
        plug.set_markets(model(all.iter().enumerate().map(|(at, (source, label))| MarketChip {
            source: source.as_str().into(), label: label.as_str().into(), built_in: at < market::MARKETS.len(), active: false, owner: market::wears("", source).into(), count: within(source),
        }).collect::<Vec<_>>()));
        let start = [("", "Discover", 0, 20), ("all", "All plugins", state.entries.len(), 22)].map(|(id, label, count, icon)| PlugGroup { id: id.into(), label: label.into(), count: count as i32, icon });
        let groups = market::GROUPS.iter().enumerate().map(|(at, (id, label))| PlugGroup { id: (*id).into(), label: (*label).into(), count: state.entries.iter().filter(|one| one.group == *id).count() as i32, icon: at as i32 }).filter(|one| one.count > 0);
        let groups: Vec<PlugGroup> = start.into_iter().chain(groups).collect();
        let source = group.strip_prefix("in:");
        let name = groups.iter().find(|one| one.id == group).map(|one| one.label.to_string()).or_else(|| all.iter().find(|one| Some(one.0.as_str()) == source).map(|one| one.1.clone())).unwrap_or_else(|| source.unwrap_or_default().to_string());
        plug.set_group_name(name.into());
        plug.set_plugin_can_save_market(source.is_some_and(|source| !known(source) && within(source) > 1));
        plug.set_groups(kept(plug.get_groups(), groups));
        GROUP.set(group.to_string());
        let (cards, lines) = catalogue(state, &words, &group, view, columns as usize);
        plug.set_cards(kept(plug.get_cards(), cards));
        plug.set_lines(kept(plug.get_lines(), lines));
        plug.set_installed_plugins(model(state.installed.iter().filter(|one| has(&words, &[&one.name, &one.about])).map(|one| {
            let part = |many: usize, what: &str| (many > 0).then(|| format!("{many} {what}{}", if many == 1 { "" } else { "s" }));
            let brings: Vec<String> = [part(one.skills, "skill"), part(one.commands, "command"), part(one.servers, "MCP server")].into_iter().flatten().collect();
            let status = state.said.get(&one.name).cloned().unwrap_or_else(|| if brings.is_empty() { String::new() } else { format!("Brings {}", brings.join(", ")) });
            InstalledPluginRow {
                owner: market::wears(&one.name, &one.source).into(),
                name: one.name.as_str().into(), description: one.about.as_str().into(), version: one.version.as_str().into(), source: one.source.as_str().into(),
                enabled: one.on, hooks_allowed: one.hooks_on, hook_count: one.hooks.len() as i32, hooks_text: one.hooks.join("\n").into(), expanded: state.open.contains(&one.name),
                skill_count: one.skills as i32, command_count: one.commands as i32, server_count: one.servers as i32, busy: state.busy.contains(&one.name), status: status.into(),
            }
        }).collect::<Vec<_>>()));
        if let Some((key, came)) = &state.looked && let Some(one) = state.entries.iter().find(|one| one.key() == *key) {
            let holds = came.as_ref().and_then(|came| came.as_ref().ok()).map(|looked| &looked.holds);
            let names = |list: &str| -> Vec<String> { holds.map(|holds| &holds[list]).and_then(Value::as_array).into_iter().flatten().filter_map(|one| one.as_str().or(one["name"].as_str()).map(str::to_string)).collect() };
            let servers: Vec<String> = holds.and_then(|holds| holds["mcpServers"].as_object()).map(|all| all.keys().cloned().collect()).unwrap_or_default();
            let parts = [("Skills", names("skills")), ("Commands", names("commands").into_iter().map(|one| format!("/{one}")).collect()), ("Agents", names("agents")), ("MCP servers", servers)];
            let card = state.card(one, 0);
            plug.set_look(PluginLook {
                key: card.key, name: one.plugin.name.as_str().into(), title: card.title, about: card.about, maker: card.maker, owner: card.owner, group: card.group, installs: card.installs, market: one.market.as_str().into(),
                home: if one.home.is_empty() || one.home == one.repository() { String::new() } else { one.home.clone() }.into(), repository: one.repository().into(), installed: card.installed, busy: card.busy, looking: came.is_none(),
                problem: came.as_ref().and_then(|came| came.as_ref().err()).cloned().unwrap_or_default().into(),
                holds: model(parts.into_iter().filter(|part| !part.1.is_empty()).map(|(label, names)| PlugHolds { label: label.into(), names: names.join(", ").into() }).collect::<Vec<_>>()),
                hooks: holds.map(|holds| market::hooks(holds).join("\n")).unwrap_or_default().into(),
            });
        }
    });
}

fn installed() -> Vec<Installed> {
    let all = engine::plugins::plugin_list().ok().and_then(|all| serde_json::to_value(all).ok()).unwrap_or_default();
    let count = |one: &Value, key: &str| one[key].as_array().map_or_else(|| one[key].as_object().map_or(0, Map::len), Vec::len);
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
    all.as_array().into_iter().flatten().map(|one| Installed {
        name: text(one, "name"), about: text(one, "description"), version: text(one, "version").trim_start_matches('v').into(), source: text(one, "source"),
        on: one["enabled"] == true, hooks_on: one["hooksAllowed"] == true, hooks: market::hooks(one),
        skills: count(one, "skills"), commands: count(one, "commands"), servers: count(one, "mcpServers"),
    }).collect()
}

/// Reads what is installed again; plugins bring skills and servers with them.
pub(super) fn reload(window: &MainWindow) {
    aside(window, installed, |window, all| {
        STATE.with_borrow_mut(|state| state.installed = all);
        draw_plugins(window);
        load_skills(window);
        connect::draw(window);
    });
}

/// Tells the message box that its commands changed, too.
fn changed(window: &MainWindow) {
    if let Some(app) = app() { use tauri::Emitter; let _ = app.emit("device-changed", json!({ "key": "kode.plugins", "value": null })); }
    reload(window);
}

/// Reads the lists of all marketplaces, and of the ones you opened yourself.
fn load(window: &MainWindow, again: bool) {
    let plug = window.global::<Plug>();
    let ask = STATE.with_borrow_mut(|state| { state.look += 1; state.look });
    (plug.set_plugin_loading(true), plug.set_plugin_error("".into()));
    draw_plugins(window);
    let sources: Vec<String> = markets().into_iter().map(|one| one.0).collect();
    later(window, market::catalogue(sources, again), move |window, (found, missing)| {
        if STATE.with_borrow(|state| state.look != ask) { return }
        let plug = window.global::<Plug>();
        plug.set_plugin_loading(false);
        let all = markets();
        let names: Vec<&str> = missing.iter().filter_map(|one| all.iter().find(|two| two.0 == *one)).map(|one| one.1.as_str()).collect();
        if !names.is_empty() { plug.set_plugin_error(format!("Couldn't read {}. Check your connection, then refresh.", names.join(", ")).into()) }
        STATE.with_borrow_mut(|state| {
            // One you opened by its address stays until the app closes.
            let typed = std::mem::take(&mut state.entries).into_iter().filter(|one| !all.iter().any(|two| two.0.eq_ignore_ascii_case(&one.market)));
            let typed: Vec<Entry> = typed.collect();
            state.entries = found;
            state.entries.extend(typed);
        });
        draw_plugins(window);
    });
}

/// Opens a marketplace or a plugin by its address or folder.
fn open_source(window: &MainWindow, source: &str) {
    let source = source.trim().trim_end_matches('/').to_string();
    let plug = window.global::<Plug>();
    if source.is_empty() { return }
    let known = markets().into_iter().find(|one| one.0.eq_ignore_ascii_case(&source));
    if let Some((source, _)) = known {
        (plug.set_group(format!("in:{source}").into()), plug.set_plugin_adding(false), plug.set_plugin_source_input("".into()), plug.set_plugin_filter("".into()));
        return draw_plugins(window);
    }
    (plug.set_plugin_loading(true), plug.set_plugin_error("".into()));
    later(window, market::typed(source.clone()), move |window, found| {
        let plug = window.global::<Plug>();
        plug.set_plugin_loading(false);
        match found {
            Err(error) => plug.set_plugin_error(error.into()),
            Ok(found) if found.is_empty() => plug.set_plugin_error(format!("There are no plugins in {source}.").into()),
            Ok(found) => {
                (plug.set_plugin_adding(false), plug.set_plugin_source_input("".into()), plug.set_plugin_filter("".into()), plug.set_plugin_view(0));
                plug.set_group(format!("in:{source}").into());
                // An address of one plugin is a wish for that one.
                let only = (found.len() == 1).then(|| found[0].key());
                STATE.with_borrow_mut(|state| { state.entries.retain(|one| !one.market.eq_ignore_ascii_case(&source)); state.entries.extend(found); });
                if let Some(only) = only { look_at(window, &only); }
            }
        }
        draw_plugins(window);
    });
}

/// Opens one plugin and looks inside it.
fn look_at(window: &MainWindow, key: &str) {
    let Some(one) = STATE.with_borrow(|state| state.entries.iter().find(|one| one.key() == key).cloned()) else { return };
    let key = key.to_string();
    STATE.with_borrow_mut(|state| state.looked = Some((key.clone(), None)));
    draw_plugins(window);
    window.global::<App>().set_over(Over::Plugin);
    later(window, market::look_at(one), move |window, came| {
        STATE.with_borrow_mut(|state| if let Some(looked) = state.looked.as_mut().filter(|looked| looked.0 == key) { looked.1 = Some(came); });
        draw_plugins(window);
    });
}

fn busy(window: &MainWindow, name: &str, on: bool) {
    STATE.with_borrow_mut(|state| if on { state.said.remove(name); state.busy.insert(name.into()); } else { state.busy.remove(name); });
    draw_plugins(window);
}

fn done(window: &MainWindow, name: &str, came: Result<Option<String>, String>) {
    busy(window, name, false);
    match came {
        Ok(said) => if let Some(said) = said { STATE.with_borrow_mut(|state| state.said.insert(name.into(), said)); },
        Err(error) => window.global::<Plug>().set_plugin_error(format!("{name}: {error}").into()),
    }
    changed(window);
}

/// Puts the open plugin on this computer.
fn install(window: &MainWindow, key: &str) {
    let took = STATE.with_borrow(|state| {
        let name = state.entries.iter().find(|one| one.key() == key)?.plugin.name.clone();
        let looked = state.looked.as_ref().filter(|looked| looked.0 == key)?.1.as_ref()?.as_ref().ok()?;
        Some((name, market::put_looked(looked)))
    });
    let Some((name, came)) = took else { return };
    window.global::<Plug>().set_plugin_error("".into());
    if came.is_ok() { window.global::<App>().set_notice(format!("{name} is installed. Every agent can use it from your next message.").into()); }
    done(window, &name, came.map(|()| None));
}

fn update(window: &MainWindow, name: &str) {
    let Some(one) = STATE.with_borrow(|state| state.installed.iter().find(|one| one.name == name).cloned()) else { return };
    busy(window, name, true);
    later(window, market::update(one.name.clone(), one.source, one.on, one.hooks_on), move |window, came| done(window, &one.name, came.map(|()| Some("Up to date.".into()))));
}

fn allow_hooks(window: &MainWindow, name: &str, on: bool) {
    let name = name.to_string();
    let go = { let name = name.clone(); move |window: &MainWindow| {
        busy(window, &name, true);
        let asked = name.clone();
        let work = async move {
            // Hook scripts often need their packages first.
            let said = if on { Some(engine::plugins::plugin_install_deps(asked.clone()).await?) } else { None };
            engine::plugins::plugin_set_hooks_allowed(asked, on).map(|()| said)
        };
        later(window, work, move |window, came| done(window, &name, came));
    }};
    if !on { return go(window) }
    let many = STATE.with_borrow(|state| state.installed.iter().find(|one| one.name == name).map_or(0, |one| one.hooks.len()));
    let weak = window.as_weak();
    let about = format!("Its {} on this computer without asking you while an agent works. Only allow plugins you trust.", if many == 1 { "command runs".to_string() } else { format!("{many} commands run") });
    confirm(window, Question { title: format!("Let {name} run commands?"), about, action: "Allow".into(), ..Question::default() }, move |_| if let Some(window) = weak.upgrade() { go(&window) });
}

fn remove(window: &MainWindow, name: &str) {
    let (weak, one) = (window.as_weak(), name.to_string());
    confirm(window, Question { title: format!("Remove {name}?"), about: "Its commands, skills and MCP servers go with it. You can install it again.".into(), action: "Remove".into(), danger: true, ..Question::default() }, move |_| if let Some(window) = weak.upgrade() {
        let came = engine::plugins::plugin_remove(one.clone());
        STATE.with_borrow_mut(|state| { state.said.remove(&one); state.open.remove(&one); });
        if let Err(error) = came { window.global::<Plug>().set_plugin_error(error.into()) }
        changed(&window);
    });
}

// ── Skills ──────────────────────────────────────────────────────────────────

fn read_skills(app: tauri::AppHandle) -> Vec<Skill> {
    let from: Map<String, Value> = store().json(FROM);
    let mut seen = HashSet::new();
    engine::api::your_skills(app).into_iter().filter(|one| seen.insert(engine::system::real_path(&one.1).unwrap_or_else(|_| one.1.clone().into()))).map(|(folder_name, folder, place, text)| {
        let (name, about) = engine::api::skill(&text).map_or_else(|| (folder_name, "Not used: its SKILL.md needs a name, a description and instructions.".to_string()), |one| (one.0, one.1));
        let plugin = place.strip_prefix("plugin:");
        let source = plugin.map_or_else(|| from.get(&name).and_then(|one| one["source"].as_str()).map_or(place.clone(), |source| source.rsplit(['/', '\\']).take(2).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("/")), str::to_string);
        Skill { name, about: about.split_whitespace().collect::<Vec<_>>().join(" "), source, folder, text, yours: plugin.is_none() }
    }).collect()
}

fn load_skills(window: &MainWindow) {
    let Some(app) = app() else { return };
    aside(window, move || read_skills(app), |window, all| { STATE.with_borrow_mut(|state| state.skills = all); draw_skills(window) });
}

fn draw_skills(window: &MainWindow) {
    let plug = window.global::<Plug>();
    let words = plug.get_skill_filter();
    let off: Vec<String> = store().json(OFF);
    STATE.with_borrow(|state| {
        plug.set_skill_count(state.skills.len() as i32);
        let label = |repo: &str| repo.trim_end_matches("/agent-skills").trim_end_matches("/skills").to_string();
        let mut repos: Vec<String> = market::REPOS.iter().map(|one| (*one).to_string()).collect();
        if !state.repo.is_empty() && !repos.iter().any(|one| one.eq_ignore_ascii_case(&state.repo)) { repos.push(state.repo.clone()) }
        plug.set_skill_repos(model(repos.iter().map(|repo| MarketChip { source: repo.as_str().into(), label: label(repo).as_str().into(), built_in: true, active: state.found.is_none() && repo.eq_ignore_ascii_case(&state.repo), owner: market::wears("", repo).into(), count: 0 }).collect::<Vec<_>>()));
        let have = |name: &str| state.skills.iter().any(|one| one.name == name);
        // What the open repository has first, then what skills.sh found.
        let here = state.offers.iter().filter(|one| has(&words, &[&one.name, &one.about]));
        let found = state.found.iter().flatten().filter(|one| !state.offers.iter().any(|two| two.name == one.name && two.from == one.from));
        plug.set_skill_offers(model(here.chain(found).take(CARDS).map(|one| SkillOffer {
            owner: market::wears("", &one.from).into(), key: one.key.as_str().into(), name: one.name.as_str().into(), description: one.about.split_whitespace().collect::<Vec<_>>().join(" ").into(), from: one.from.as_str().into(), detail: one.detail.as_str().into(),
            installed: have(&one.name), busy: state.getting.contains(&one.key),
        }).collect::<Vec<_>>()));
        plug.set_installed_skills(model(state.skills.iter().filter(|one| has(&words, &[&one.name, &one.about, &one.source])).map(|one| InstalledSkillRow {
            name: one.name.as_str().into(), description: one.about.as_str().into(), source: one.source.as_str().into(), path: one.folder.as_str().into(), enabled: !off.contains(&one.name), user_owned: one.yours,
        }).collect::<Vec<_>>()));
    });
}

fn open_repo(window: &MainWindow, typed: &str) {
    let plug = window.global::<Plug>();
    let Some(repo) = market::repo(typed) else { return plug.set_skill_error("Type a GitHub repository, like vercel-labs/agent-skills.".into()) };
    let ask = STATE.with_borrow_mut(|state| { (state.ask, state.found, state.repo) = (state.ask + 1, None, repo.clone()); state.offers.clear(); state.ask });
    (plug.set_skill_loading(true), plug.set_skill_error("".into()), plug.set_skill_view(0), plug.set_skill_filter("".into()));
    draw_skills(window);
    later(window, market::listed(repo.clone()), move |window, came| {
        if STATE.with_borrow(|state| state.ask != ask) { return }
        let plug = window.global::<Plug>();
        plug.set_skill_loading(false);
        match came {
            Ok(all) => { (plug.set_skill_adding(false), plug.set_skill_repo_input("".into())); STATE.with_borrow_mut(|state| state.offers = all) }
            Err(error) => plug.set_skill_error(error.into()),
        }
        draw_skills(window);
    });
}

/// Looks through what is on screen at once, and asks skills.sh after a pause.
fn filter(window: &MainWindow) {
    let plug = window.global::<Plug>();
    let words = plug.get_skill_filter().trim().to_string();
    let everywhere = plug.get_skill_view() == 0 && words.chars().count() >= 2;
    if !everywhere { STATE.with_borrow_mut(|state| state.found = None); TYPED.with(slint::Timer::stop); return draw_skills(window) }
    draw_skills(window);
    let weak = window.as_weak();
    TYPED.with(|timer| timer.start(slint::TimerMode::SingleShot, PAUSE, move || {
        let Some(window) = weak.upgrade() else { return };
        let words = words.clone();
        later(&window, market::search(words.clone()), move |window, came| {
            let plug = window.global::<Plug>();
            if plug.get_skill_filter().trim() != words { return }
            match came { Ok(all) => { plug.set_skill_error("".into()); STATE.with_borrow_mut(|state| state.found = Some(all)) } Err(error) => plug.set_skill_error(error.into()) }
            draw_skills(window);
        });
    }));
}

/// Puts a skill on this computer, after a question when it brings programs.
fn put_skill(window: &MainWindow, bundle: Bundle) {
    let scripts: Vec<String> = bundle.scripts().iter().map(|one| (*one).to_string()).collect();
    let write = move |window: &MainWindow| {
        let Some(app) = app() else { return };
        let name = bundle.name.clone();
        match engine::api::install_skill(app, name.clone(), bundle.files) {
            Err(error) => window.global::<Plug>().set_skill_error(error.into()),
            Ok(_) => {
                let mut from: Map<String, Value> = store().json(FROM);
                let link = if bundle.kind == "github" { format!("https://github.com/{}", bundle.source) } else { bundle.source.clone() };
                from.insert(name.clone(), json!({ "name": name, "source": bundle.source, "sourceType": bundle.kind, "installUrl": link, "installedAt": when::now() as u64 }));
                keep(FROM, &from);
                window.global::<App>().set_notice(format!("{name} is installed. Type / in a message to use it.").into());
                load_skills(window);
            }
        }
    };
    if scripts.is_empty() { return write(window) }
    let shown = scripts.iter().take(4).cloned().collect::<Vec<_>>().join(", ");
    let more = if scripts.len() > 4 { format!(" and {} more", scripts.len() - 4) } else { String::new() };
    let title = "Install a skill that brings programs?".to_string();
    let about = format!("An agent that uses it can run {shown}{more}. Only install it if you trust who made it.");
    let weak = window.as_weak();
    confirm(window, Question { title, about, action: "Install".into(), ..Question::default() }, move |_| if let Some(window) = weak.upgrade() { write(&window) });
}

fn get_skill(window: &MainWindow, key: &str) {
    if !STATE.with_borrow_mut(|state| state.getting.insert(key.into())) { return }
    window.global::<Plug>().set_skill_error("".into());
    draw_skills(window);
    let key = key.to_string();
    later(window, market::fetch(key.clone()), move |window, came| {
        STATE.with_borrow_mut(|state| state.getting.remove(&key));
        draw_skills(window);
        match came { Ok(bundle) => put_skill(window, bundle), Err(error) => window.global::<Plug>().set_skill_error(error.into()) }
    });
}

fn from_disk(window: &MainWindow, zip: bool) {
    let ask = async move {
        let ask = rfd::AsyncFileDialog::new();
        let picked = if zip { ask.set_title("Choose a skill's ZIP file").add_filter("ZIP", &["zip"]).pick_file().await } else { ask.set_title("Choose a skill's folder").pick_folder().await };
        picked.map(|one| market::from_disk(one.path()))
    };
    let weak = window.as_weak();
    // The dialog belongs to the window's own thread on macOS.
    let _ = slint::spawn_local(async move {
        let came = ask.await;
        let (Some(window), Some(came)) = (weak.upgrade(), came) else { return };
        match came { Ok(bundle) => put_skill(&window, bundle), Err(error) => window.global::<Plug>().set_skill_error(error.into()) }
    });
}

fn remove_skill(window: &MainWindow, folder: &str) {
    let Some(name) = STATE.with_borrow(|state| state.skills.iter().find(|one| one.folder == folder).map(|one| one.name.clone())) else { return };
    let (weak, folder) = (window.as_weak(), folder.to_string());
    confirm(window, Question { title: format!("Delete {name}?"), about: "Its folder is removed from this computer.".into(), action: "Delete".into(), danger: true, ..Question::default() }, move |_| {
        let (Some(window), Some(app)) = (weak.upgrade(), app()) else { return };
        if let Err(error) = engine::api::delete_skill(app, folder) { return window.global::<Plug>().set_skill_error(error.into()) }
        let mut from: Map<String, Value> = store().json(FROM);
        if from.remove(&name).is_some() { keep(FROM, &from) }
        load_skills(&window);
    });
}

fn save_new(window: &MainWindow) {
    let plug = window.global::<Plug>();
    let (name, about, text) = (market::folder_name(&plug.get_new_skill_name()), plug.get_new_skill_desc().trim().replace('\n', " "), plug.get_new_skill_body().trim().to_string());
    let wrong = if name.is_empty() { "Give it a name with letters or numbers." } else if about.is_empty() { "Say in a few words when to use it. Agents pick a skill by this." } else if text.is_empty() { "Write what the agent should do." }
        else if STATE.with_borrow(|state| state.skills.iter().any(|one| one.name == name)) { "You already have a skill with this name." } else { "" };
    if !wrong.is_empty() { return plug.set_new_skill_error(wrong.into()) }
    let Some(app) = app() else { return };
    // Quoted, so that a colon in it stays part of the text.
    let about = about.replace('"', "'");
    match engine::api::write_skill(app, name.clone(), format!("---\nname: {name}\ndescription: \"{about}\"\n---\n\n{text}\n")) {
        Err(error) => plug.set_new_skill_error(error.into()),
        Ok(_) => {
            window.global::<App>().set_over(Over::None);
            plug.set_skill_view(1);
            load_skills(window);
        }
    }
}

// ── The screen ──────────────────────────────────────────────────────────────

/// A tab came into view: reads it again, and the first time fetches its list.
pub(super) fn shown(window: &MainWindow, tab: i32) {
    match tab {
        0 => {
            reload(window);
            if STATE.with_borrow(|state| state.entries.is_empty()) { load(window, false) }
        }
        1 => {
            load_skills(window);
            if STATE.with_borrow(|state| state.repo.is_empty()) { open_repo(window, market::REPOS[0]) }
        }
        _ => connect::shown(window),
    }
}

pub fn open(window: &MainWindow, tab: i32) {
    window.global::<Plug>().set_tab(tab);
    let app = window.global::<App>();
    app.set_over(Over::None);
    if app.get_page() == Page::Plugins { shown(window, tab) } else { app.set_page(Page::Plugins) }
}

fn slint_line(id: &str, label: &str) -> kontinue_ui::MenuLineItem { kontinue_ui::MenuLineItem { id: id.into(), label: label.into(), ..plain() } }

pub fn list(name: &str) -> Option<List> {
    match name {
        "skill-import" => Some(List { items: vec![item("github", "From GitHub", Mark::Repository), item("folder", "From a folder", Mark::Folder), item("zip", "From a ZIP file", Mark::Archive)], wide: 200.0, ..List::default() }),
        "mcp-import" => Some(connect::found()),
        "plugin-groups" => {
            let named = |id: String, label: String, now: &str| chosen(slint_line(&id, &label), id == now);
            let now = GROUP.with_borrow(Clone::clone);
            let groups = STATE.with_borrow(|state| market::GROUPS.iter().filter(|one| state.entries.iter().any(|two| two.group == one.0)).map(|one| named(one.0.into(), one.1.into(), &now)).collect::<Vec<_>>());
            let mut items = vec![named(String::new(), "Discover".into(), &now), named("all".into(), "All plugins".into(), &now), rule()];
            items.extend(groups);
            items.push(heading("Marketplaces"));
            items.extend(markets().into_iter().map(|one| named(format!("in:{}", one.0), one.1, &now)));
            Some(List { items, wide: 230.0, ..List::default() })
        }
        "skill-repos" => STATE.with_borrow(|state| Some(List { items: market::REPOS.iter().map(|one| chosen(slint_line(one, one), one.eq_ignore_ascii_case(&state.repo))).collect(), wide: 260.0, ..List::default() })),
        _ => None,
    }
}

pub fn pick(window: &MainWindow, menu: &str, id: &str) -> bool {
    match menu {
        "skill-import" => match id { "github" => { let plug = window.global::<Plug>(); plug.set_skill_view(0); plug.set_skill_adding(true) } "folder" => from_disk(window, false), _ => from_disk(window, true) },
        "mcp-import" => connect::bring(window, id),
        "plugin-groups" => { let plug = window.global::<Plug>(); (plug.set_group(id.into()), plug.set_plugin_filter("".into())); draw_plugins(window) }
        "skill-repos" => open_repo(window, id),
        _ => return false,
    }
    true
}

pub fn wire(window: &MainWindow, app: tauri::AppHandle, web: &str) {
    STATE.with_borrow_mut(|state| state.app = Some(app));
    connect::wire(window, web);
    std::thread::spawn(market::tidy);
    let plug = window.global::<Plug>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            plug.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_tabbed, |window, at| shown(&window, at));
    on!(on_plugin_drawn, |window| draw_plugins(&window));
    on!(on_plugin_open, |window, key| look_at(&window, &key));
    on!(on_plugin_shut, |_window| STATE.with_borrow_mut(|state| state.looked = None));
    on!(on_plugin_refresh, |window| { reload(&window); load(&window, true) });
    on!(on_plugin_open_source, |window, source| open_source(&window, &source));
    on!(on_plugin_save_market, |window| {
        let source = window.global::<Plug>().get_group().trim_start_matches("in:").to_string();
        let label = source.trim_end_matches('/').rsplit(['/', '\\']).next().unwrap_or(&source).trim_end_matches(".git").to_string();
        if !known(&source) { let all: Vec<Value> = saved().into_iter().chain([(source, label)]).map(|one| json!({ "source": one.0, "label": one.1 })).collect(); keep(SAVED, &all) }
        draw_plugins(&window);
    });
    on!(on_plugin_remove_market, |window, source| {
        let all: Vec<Value> = saved().into_iter().filter(|one| !one.0.eq_ignore_ascii_case(&source)).map(|one| json!({ "source": one.0, "label": one.1 })).collect();
        keep(SAVED, &all);
        STATE.with_borrow_mut(|state| state.entries.retain(|one| !one.market.eq_ignore_ascii_case(&source)));
        window.global::<Plug>().set_group("".into());
        draw_plugins(&window);
    });
    on!(on_plugin_install, |window, key| install(&window, &key));
    on!(on_plugin_update, |window, name| update(&window, &name));
    on!(on_plugin_set_enabled, |window, name, on| { if let Err(error) = engine::plugins::plugin_set_enabled(name.to_string(), on) { window.global::<Plug>().set_plugin_error(error.into()) } changed(&window) });
    on!(on_plugin_toggle_hooks, |window, name| { STATE.with_borrow_mut(|state| if !state.open.remove(name.as_str()) { state.open.insert(name.to_string()); }); draw_plugins(&window) });
    on!(on_plugin_set_hooks_allowed, |window, name, on| allow_hooks(&window, &name, on));
    on!(on_plugin_remove, |window, name| remove(&window, &name));

    on!(on_skill_viewed, |window, _at| filter(&window));
    on!(on_skill_filtered, |window| filter(&window));
    on!(on_skill_refresh, |window| { market::look_again(); load_skills(&window); let repo = STATE.with_borrow(|state| state.repo.clone()); if window.global::<Plug>().get_skill_view() == 0 { open_repo(&window, &repo) } });
    on!(on_skill_open_repo, |window, repo| open_repo(&window, &repo));
    on!(on_skill_install, |window, key| get_skill(&window, &key));
    on!(on_skill_set_enabled, |window, name, on| {
        let mut off: Vec<String> = store().json(OFF);
        off.retain(|one| one != name.as_str());
        if !on { off.push(name.to_string()) }
        keep(OFF, &off);
        draw_skills(&window);
    });
    on!(on_skill_read, |window, path| STATE.with_borrow(|state| if let Some(one) = state.skills.iter().find(|one| one.folder == path.as_str()) {
        let plug = window.global::<Plug>();
        plug.set_view_skill_name(one.name.as_str().into());
        plug.set_view_skill_body(one.text.trim().into());
    }));
    on!(on_skill_remove, |window, path| remove_skill(&window, &path));
    on!(on_skill_new_open, |window| { let plug = window.global::<Plug>(); (plug.set_new_skill_name("".into()), plug.set_new_skill_desc("".into()), plug.set_new_skill_body("".into()), plug.set_new_skill_error("".into())); });
    on!(on_skill_new_save, |window| save_new(&window));
}
