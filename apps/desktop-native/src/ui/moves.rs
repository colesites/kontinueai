// Moving a project to another computer of yours: what goes along, and setting
// up what arrives. Git and the changes are in the engine's project_move.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use engine::project_move::{self, ProjectBundle};
use kontinue_ui::{Arrival, Moves, Moving};
use serde::Deserialize;
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::settings::{data, later};
use super::work::DESK;
use super::{App, MainWindow, Over, kept};
use crate::backend::{Args, Data, args, text, to_convex};
use crate::when;
use crate::work::Do;

/// One that waits for a computer to take it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Waiting { id: String, name: String, branch: Option<String>, chats: f64, from_device: String, created_at: f64 }

#[derive(Default)]
struct State {
    tell: Option<Box<dyn Fn(Do)>>,
    follow: Option<tokio::task::JoinHandle<()>>,
    waiting: Vec<Waiting>,
    busy: Option<String>,
    bundle: Option<ProjectBundle>,
    threads: Vec<String>,
    /// Sent from here while the app was open: not offered here again.
    sent: Vec<String>,
    turn: u64,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn some(n: usize, one: &str) -> String { format!("{n} {one}{}", if n == 1 { "" } else { "s" }) }

fn fields(of: Value) -> Args { match to_convex(of) { convex::Value::Object(all) => all, _ => Args::new() } }

/// What of the project won't be on the other computer.
fn careful(bundle: &ProjectBundle) -> &'static str {
    match (&bundle.remote_url, bundle.head_pushed) {
        (None, _) => "It has no git remote, so the other computer needs its own copy already.",
        (_, false) => "Your latest commits aren't pushed, so they won't be there. Push first to bring them.",
        _ => "",
    }
}

fn message(bundle: &ProjectBundle, threads: &[String], from: &str) -> Args {
    let mut all = json!({ "name": bundle.name, "headPushed": bundle.head_pushed, "patch": bundle.patch, "changedFiles": bundle.changed_files, "chatIds": threads, "fromDevice": from });
    // The server takes a field that is left out, not an empty one.
    for (key, value) in [("remoteUrl", &bundle.remote_url), ("branch", &bundle.branch), ("headSha", &bundle.head_sha)] { if let Some(value) = value { all[key] = json!(value) } }
    fields(all)
}

/// The dialog for a project of the sidebar.
pub fn open(window: &MainWindow, project: &str) {
    let found = DESK.with_borrow(|desk| {
        let folder = desk.lists.projects.iter().find(|one| one.id == project)?;
        let threads: Vec<String> = desk.lists.chats.iter().filter(|chat| chat.2 == project && !chat.4).map(|chat| chat.0.clone()).collect();
        Some((folder.name.clone(), folder.path.clone(), threads))
    });
    let Some((name, path, threads)) = found else { return };
    let ui = window.global::<Moves>();
    (ui.set_name(name.as_str().into()), ui.set_standing(Moving::Looking), ui.set_careful("".into()), ui.set_problem("".into()));
    ui.set_threads(threads.len().to_string().into());
    let turn = STATE.with_borrow_mut(|state| { state.turn += 1; (state.bundle, state.threads) = (None, threads); state.turn });
    window.global::<App>().set_over(Over::MoveProject);
    later(window, project_move::kode_project_bundle(path), move |window, came| {
        if STATE.with_borrow(|state| state.turn) != turn { return }
        let ui = window.global::<Moves>();
        match came {
            Ok(mut bundle) => {
                bundle.name = name;
                ui.set_branch(bundle.branch.as_deref().unwrap_or("None").into());
                ui.set_files(if bundle.changed_files.is_empty() { "None".into() } else { bundle.changed_files.len().to_string().into() });
                ui.set_careful(careful(&bundle).into());
                ui.set_standing(Moving::Ready);
                STATE.with_borrow_mut(|state| state.bundle = Some(bundle));
            }
            Err(problem) => { ui.set_problem(problem.into()); ui.set_standing(Moving::Failed); }
        }
    });
}

fn send(window: &MainWindow) {
    let ui = window.global::<Moves>();
    let Some((bundle, threads)) = STATE.with_borrow(|state| Some((state.bundle.clone()?, state.threads.clone()))) else { return };
    let Some(data) = data() else { return ui.set_problem("Sign in first.".into()) };
    (ui.set_standing(Moving::Sending), ui.set_problem("".into()));
    let work = async move {
        let from = tokio::task::spawn_blocking(project_move::kode_device_name).await.unwrap_or_else(|_| "another computer".into());
        data.change("kodeProjectMoves:sendProjectMove", message(&bundle, &threads, &from)).await.map_err(|error| error.to_string())
    };
    later(window, work, |window, came| {
        let ui = window.global::<Moves>();
        match came {
            Ok(id) => {
                STATE.with_borrow_mut(|state| if let Some(id) = id.as_str() { state.sent.push(id.into()) });
                ui.set_standing(Moving::Sent);
                draw(window);
            }
            Err(problem) => { ui.set_problem(problem.into()); ui.set_standing(Moving::Ready); }
        }
    });
}

fn draw(window: &MainWindow) {
    let ui = window.global::<Moves>();
    let all: Vec<Arrival> = STATE.with_borrow(|state| state.waiting.iter().filter(|one| !state.sent.contains(&one.id)).take(3).map(|one| Arrival {
        id: one.id.as_str().into(), title: format!("{} from {}", one.name, one.from_device).into(), busy: state.busy.as_deref() == Some(&one.id),
        about: format!("{}, {}, sent {}", one.branch.as_deref().unwrap_or("No branch"), some(one.chats as usize, "thread"), when::ago(one.created_at, when::now())).into(),
    }).collect());
    ui.set_arrivals(kept(ui.get_arrivals(), all));
}

/// Where it goes: a checkout you already have, or a new folder in the one you chose.
fn target(picked: &Path, name: &str) -> PathBuf {
    let its_own = picked.join(".git").exists() || picked.file_name().is_some_and(|last| last.to_string_lossy() == name);
    // The name comes from another computer: it names one folder, not a way to one.
    let safe: String = name.chars().map(|letter| if matches!(letter, '/' | '\\' | ':') { '-' } else { letter }).collect();
    let safe = safe.trim_matches(['.', ' ']);
    if its_own { picked.into() } else { picked.join(if safe.is_empty() { "project" } else { safe }) }
}

async fn arrive(data: Arc<dyn Data>, one: Waiting) -> Result<Option<(String, Vec<String>, String)>, String> {
    let picked = rfd::AsyncFileDialog::new().set_title(format!("Where should {} go? Choose the copy you have, or the folder to put it in.", one.name)).pick_folder().await;
    let Some(picked) = picked else { return Ok(None) };
    let to = target(picked.path(), &one.name);
    let taken = data.change("kodeProjectMoves:claimProjectMove", args([("id", text(&one.id)), ("deviceId", text(&crate::work::desk::device()))])).await.map_err(|error| error.to_string())?;
    if taken.is_null() { return Err("Another computer has already set this project up.".into()) }
    let threads: Vec<String> = taken["chatIds"].as_array().into_iter().flatten().filter_map(|id| Some(id.as_str()?.to_string())).collect();
    let done = match serde_json::from_value::<ProjectBundle>(taken) {
        Ok(bundle) => project_move::kode_project_restore(to.to_string_lossy().into_owned(), bundle).await,
        Err(_) => Err("What arrived couldn't be read.".into()),
    };
    match done {
        Ok(done) => Ok(Some((done.path, threads, done.warnings.join(" ")))),
        // It waits again, here and on your other computers.
        Err(problem) => { let _ = data.change("kodeProjectMoves:releaseProjectMove", args([("id", text(&one.id))])).await; Err(problem) }
    }
}

fn set_up(window: &MainWindow, id: &str) {
    let one = STATE.with_borrow_mut(|state| { if state.busy.is_some() { return None } let one = state.waiting.iter().find(|one| one.id == id)?.clone(); state.busy = Some(one.id.clone()); Some(one) });
    let (Some(one), Some(data)) = (one, data()) else { return };
    draw(window);
    let name = one.name.clone();
    later(window, arrive(data, one), move |window, came| {
        STATE.with_borrow_mut(|state| state.busy = None);
        let app = window.global::<App>();
        match came {
            Ok(Some((path, threads, warnings))) => {
                app.set_notice(format!("{name} is set up here.{}{warnings}", if warnings.is_empty() { "" } else { " " }).into());
                STATE.with_borrow(|state| if let Some(tell) = &state.tell { tell(Do::Arrived { path, threads }) });
            }
            Ok(None) => {}
            Err(problem) => app.set_notice(problem.into()),
        }
        draw(window);
    });
}

fn dismiss(window: &MainWindow, id: &str) {
    let Some(data) = data() else { return };
    STATE.with_borrow_mut(|state| state.waiting.retain(|one| one.id != id));
    draw(window);
    later(window, data.change("kodeProjectMoves:releaseProjectMove", args([("id", text(id)), ("cancel", true.into())])), |window, came| if let Err(error) = came { window.global::<App>().set_notice(error.to_string().into()) });
}

/// Somebody signed in or out.
pub fn account(window: &MainWindow, data: Option<Arc<dyn Data>>) {
    let weak = window.as_weak();
    STATE.with_borrow_mut(|state| {
        if let Some(old) = state.follow.take() { old.abort() }
        state.waiting.clear();
        state.follow = data.map(|data| data.follow("kodeProjectMoves:listProjectMoves", Args::new(), Box::new(move |came| {
            let Ok(all) = came else { return };
            let all: Vec<Waiting> = serde_json::from_value(all).unwrap_or_default();
            let _ = weak.upgrade_in_event_loop(move |window| { STATE.with_borrow_mut(|state| state.waiting = all); draw(&window); });
        })));
    });
    draw(window);
}

pub fn wire(window: &MainWindow, tell: impl Fn(Do) + 'static) {
    STATE.with_borrow_mut(|state| state.tell = Some(Box::new(tell)));
    let ui = window.global::<Moves>();
    let weak = window.as_weak();
    ui.on_send(move || if let Some(window) = weak.upgrade() { send(&window) });
    let weak = window.as_weak();
    ui.on_set_up(move |id| if let Some(window) = weak.upgrade() { set_up(&window, &id) });
    let weak = window.as_weak();
    ui.on_dismiss(move |id| if let Some(window) = weak.upgrade() { dismiss(&window, &id) });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle(remote: Option<&str>, pushed: bool) -> ProjectBundle { ProjectBundle { name: "shop".into(), remote_url: remote.map(Into::into), branch: None, head_sha: None, patch: String::new(), changed_files: Vec::new(), head_pushed: pushed } }

    #[test]
    fn it_says_what_stays_behind() {
        assert!(careful(&bundle(None, false)).contains("no git remote"));
        assert!(careful(&bundle(Some("x"), false)).contains("aren't pushed"));
        assert_eq!(careful(&bundle(Some("x"), true)), "");
        let sent = message(&bundle(None, true), &["c1".into()], "Studio");
        assert!(!sent.contains_key("remoteUrl") && !sent.contains_key("branch") && sent.contains_key("fromDevice"));
    }

    #[test]
    fn a_name_from_elsewhere_stays_inside_the_folder() {
        let picked = Path::new("/code");
        assert_eq!(target(picked, "shop"), Path::new("/code/shop"));
        assert_eq!(target(picked, "../../etc"), Path::new("/code/-..-etc"));
        assert_eq!(target(picked, ".."), Path::new("/code/project"));
        assert_eq!(target(Path::new("/code/shop"), "shop"), Path::new("/code/shop"));
    }
}
