// A project's variables, setup, scripts and own settings: the rows in the
// Environment panel and the dialog behind "Variables and settings".

use std::cell::RefCell;
use std::rc::Rc;

use kontinue_ui::{Env, EnvScript, EnvSetting, EnvVar};
use serde_json::{Map, Value, json};
use slint::{ComponentHandle, Model, VecModel};
use tokio::sync::mpsc::UnboundedSender;

use super::menus::{List, chosen, plain};
use super::work::Desk;
use super::{App, MainWindow, MenuLineItem, Over, Work, model};
use crate::side::tree;
use crate::work::environment::{self, Environment, Script, Variable};
use crate::work::{self, Do};

const MAC: bool = cfg!(target_os = "macos");
const ROWS: [(&str, &str); 5] = [("defaultKodeModel", "Model"), ("defaultKodeMode", "Permissions"), ("kodeReasoning", "Reasoning"), ("kodeFastMode", "Fast mode"), ("sendOnEnter", "Send with")];

#[derive(Default)]
struct Open {
    root: String,
    variables: Rc<VecModel<EnvVar>>,
    scoped: Map<String, Value>,
    /// Names of models, from their ids.
    models: Vec<(String, String)>,
}

thread_local! {
    static OPEN: RefCell<Open> = RefCell::default();
    /// The project in front, for its scripts.
    static FRONT: RefCell<String> = RefCell::default();
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

fn tell(what: Do) { WORK.with_borrow(|work| if let Some(work) = work { drop(work.send(work::Event::Do(what))) }) }

fn named(name: &str) -> bool {
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && name.chars().next().is_some_and(|c| !c.is_ascii_digit())
}

/// What a setting can be: what is kept, and how it reads.
fn options(id: &str, models: &[(String, String)]) -> Vec<(Value, String)> {
    let words = |all: &[(&str, &str)]| all.iter().map(|(id, name)| (json!(id), name.to_string())).collect();
    match id {
        "defaultKodeModel" => models.iter().map(|(id, name)| (json!(id), name.clone())).collect(),
        "defaultKodeMode" => ["plan", "supervised", "auto_edits", "auto", "full_access"].iter().map(|id| (json!(id), work::models::mode_name(id).to_string())).collect(),
        "kodeReasoning" => words(&[("off", "Off"), ("low", "Low"), ("medium", "Medium"), ("high", "High"), ("xhigh", "Extra high"), ("max", "Max")]),
        "kodeFastMode" => vec![(json!(true), "On".into()), (json!(false), "Off".into())],
        _ => vec![(json!(true), "Enter".into()), (json!(false), if MAC { "⌘ Enter" } else { "Ctrl+Enter" }.into())],
    }
}

fn show(window: &MainWindow) {
    let env = window.global::<Env>();
    OPEN.with_borrow(|open| {
        env.set_count(open.variables.iter().filter(|one| !one.name.trim().is_empty()).count() as i32);
        env.set_changed_settings(open.scoped.len() as i32);
        env.set_settings(model(ROWS.map(|(id, label)| {
            let value = open.scoped.get(id).map(|value| options(id, &open.models).into_iter().find(|(one, _)| one == value).map_or_else(|| value.as_str().unwrap_or_default().to_string(), |(_, name)| name));
            EnvSetting { id: id.into(), label: label.into(), value: value.unwrap_or_default().into() }
        })));
    });
}

fn scripts(window: &MainWindow, all: &[Script]) {
    window.global::<Env>().set_scripts(model(all.iter().map(|one| EnvScript { name: one.name.as_str().into(), command: one.command.as_str().into() }).collect::<Vec<_>>()));
}

/// Another project is in front.
pub fn front(window: &MainWindow, root: &str) {
    if FRONT.with_borrow(|front| front == root) { return }
    FRONT.set(root.into());
    let env = window.global::<Env>();
    env.set_adding(false);
    env.set_offers(model(Vec::<EnvScript>::new()));
    scripts(window, &environment::of(root).scripts);
}

fn change_scripts(window: &MainWindow, change: impl FnOnce(&mut Vec<Script>)) {
    let root = FRONT.with_borrow(Clone::clone);
    let mut kept = environment::of(&root);
    change(&mut kept.scripts);
    environment::save(&root, &kept);
    scripts(window, &kept.scripts);
}

/// What package.json offers, as this project's package manager would run it.
fn offered(root: &str) -> Vec<Script> {
    let Some(package) = engine::api::read_file(root.into(), "package.json".into()).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) else { return Vec::new() };
    let has = |name: &str| std::path::Path::new(root).join(name).exists();
    let manager = if has("bun.lock") || has("bun.lockb") { "bun" } else if has("pnpm-lock.yaml") { "pnpm" } else if has("yarn.lock") { "yarn" } else { "npm" };
    package["scripts"].as_object().map(|all| all.keys().map(|name| Script { name: name.clone(), command: format!("{manager} run {name}") }).collect()).unwrap_or_default()
}

/// Opens the dialog for the project in front.
fn open(window: &MainWindow, desk: &Desk) {
    let (env, work) = (window.global::<Env>(), window.global::<Work>());
    let root = work.get_root().to_string();
    if root.is_empty() { return }
    let kept = environment::of(&root);
    let mut scoped = environment::sanitized(kept.settings.as_ref());
    let shared = environment::in_project(&root, true);
    // The project's own file, when this computer has nothing else to say.
    env.set_target(i32::from(scoped.is_empty() && !shared.is_empty()));
    if scoped.is_empty() { scoped = shared; }
    let variables = Rc::new(VecModel::from_iter(kept.variables.iter().map(|one| EnvVar { name: one.name.as_str().into(), value: one.value.as_str().into(), bad: false })));
    let project = desk.lists.projects.iter().find(|one| one.path == root).map(|one| one.name.clone());
    env.set_name(kept.name.or(project).unwrap_or_else(|| tree::name(&root).into()).into());
    env.set_folder(tree::name(&root).into());
    env.set_setup(kept.setup.unwrap_or_default().into());
    env.set_worktree(false);
    env.set_worktree_branch("".into());
    env.set_problem("".into());
    env.set_saving(false);
    env.set_variables(variables.clone().into());
    let models = desk.lists.models.iter().map(|one| (one.id.clone(), one.name.clone())).collect();
    OPEN.set(Open { root, variables, scoped, models });
    show(window);
    window.global::<App>().set_over(Over::Environment);
}

fn save(window: &MainWindow) {
    let env = window.global::<Env>();
    let result = OPEN.with_borrow(|open| {
        let variables: Vec<Variable> = open.variables.iter().filter(|one| !one.name.trim().is_empty()).map(|one| Variable { name: one.name.trim().into(), value: one.value.into() }).collect();
        if let Some(wrong) = variables.iter().find(|one| !named(&one.name)) { return Err(format!("\"{}\" isn't a valid variable name. Use letters, digits and _.", wrong.name)) }
        let branch = env.get_worktree_branch().trim().to_string();
        if env.get_worktree() && branch.is_empty() { return Err("Enter a branch name for the worktree.".into()) }
        let in_project = env.get_target() == 1;
        if in_project { environment::save_in_project(&open.root, &open.scoped)?; }
        let some = |text: slint::SharedString| Some(text.trim().to_string()).filter(|text| !text.is_empty());
        let kept = environment::of(&open.root);
        let settings = if in_project { Map::new() } else { open.scoped.clone() };
        environment::save(&open.root, &Environment { name: some(env.get_name()), variables, setup: some(env.get_setup()), settings: Some(Value::Object(settings)), ..kept });
        Ok(env.get_worktree().then(|| Do::Worktree { root: open.root.clone(), branch }))
    });
    match result {
        Ok(then) => {
            window.global::<App>().set_over(Over::None);
            // Threads here may run on something else now.
            tell(Do::Settings);
            if let Some(then) = then { tell(then); }
        }
        Err(problem) => env.set_problem(problem.into()),
    }
}

pub fn list(name: &str, subject: &str) -> Option<List> {
    if name != "scoped" { return None }
    OPEN.with_borrow(|open| {
        let now = open.scoped.get(subject);
        let mut items = vec![chosen(MenuLineItem { id: "same".into(), label: "Same as Settings".into(), ..plain() }, now.is_none())];
        items.extend(options(subject, &open.models).into_iter().enumerate().map(|(at, (value, label))| chosen(MenuLineItem { id: at.to_string().into(), label: label.into(), ..plain() }, now == Some(&value))));
        Some(List { items, wide: 288.0, ..List::default() })
    })
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    if menu != "scoped" { return false }
    OPEN.with_borrow_mut(|open| match id.parse::<usize>().ok().and_then(|at| options(subject, &open.models).into_iter().nth(at)) {
        Some((value, _)) => { open.scoped.insert(subject.into(), value); }
        None => { open.scoped.remove(subject); }
    });
    show(window);
    true
}

pub fn wire(window: &MainWindow, to_work: UnboundedSender<work::Event>) {
    WORK.set(Some(to_work));
    let env = window.global::<Env>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            env.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_open, |window| super::work::DESK.with_borrow(|desk| open(&window, desk)));
    on!(on_save, |window| save(&window));
    on!(on_add_variable, |window| { OPEN.with_borrow(|open| open.variables.push(EnvVar::default())); show(&window) });
    on!(on_drop_variable, |window, at| { OPEN.with_borrow(|open| if (at as usize) < open.variables.row_count() { open.variables.remove(at as usize); }); show(&window) });
    on!(on_type_variable, |window, at, name, value| {
        let bad = !name.trim().is_empty() && !named(name.trim());
        OPEN.with_borrow(|open| if (at as usize) < open.variables.row_count() { open.variables.set_row_data(at as usize, EnvVar { name, value, bad }) });
        show(&window)
    });
    on!(on_ask_offers, |window| {
        let root = FRONT.with_borrow(Clone::clone);
        let weak = window.as_weak();
        std::thread::spawn(move || {
            let offers = offered(&root);
            let taken = environment::of(&root).scripts;
            let _ = weak.upgrade_in_event_loop(move |window| if FRONT.with_borrow(|front| *front == root) {
                window.global::<Env>().set_offers(model(offers.into_iter().filter(|one| !taken.iter().any(|own| own.command == one.command)).take(8).map(|one| EnvScript { name: one.name.into(), command: one.command.into() }).collect::<Vec<_>>()));
            });
        });
    });
    on!(on_add_script, |window, name, command| {
        let command = command.trim().to_string();
        if !command.is_empty() {
            let name = Some(name.trim().to_string()).filter(|name| !name.is_empty()).unwrap_or_else(|| command.clone());
            change_scripts(&window, |all| all.push(Script { name, command }));
            window.global::<Env>().set_adding(false);
        }
    });
    on!(on_drop_script, |window, at| change_scripts(&window, |all| if (at as usize) < all.len() { all.remove(at as usize); }));
    on!(on_run_script, |window, at| {
        let root = FRONT.with_borrow(Clone::clone);
        if let Some(script) = environment::of(&root).scripts.into_iter().nth(at as usize) { super::terminals::run_here(&window, script.name, script.command); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_choices() {
        assert!(named("API_KEY2") && !named("2KEY") && !named("A-B") && !named(""));
        assert_eq!(options("kodeReasoning", &[]).len(), 6);
        assert_eq!(options("defaultKodeModel", &[("a".into(), "A".into())]), [(json!("a"), "A".to_string())]);
    }
}
