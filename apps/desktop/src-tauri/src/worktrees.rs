// New worktrees: where they go, which project they belong to, and the setup
// command that runs there first, so an agent starts with everything installed.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Map, Value};
use tauri::ipc::Channel;
use tauri::{AppHandle, WebviewWindow};
use tokio::sync::watch;

use crate::agent::Step;
use crate::device::{self, settings};
use crate::schedule::now_ms;
use crate::session::Session;
use crate::{bg_tasks, panel};

const ENVIRONMENTS: &str = "kontinue.kode.environments";
const HOMES: &str = "kontinue.worktree-homes";
const SETUP_LIMIT: Duration = Duration::from_secs(15 * 60);
const LOOK_EVERY: Duration = Duration::from_millis(300);

type Saved = Map<String, Value>;

struct Setup {
    command: String,
    stop: watch::Sender<bool>,
    /// Whether it worked, and what it printed.
    result: tauri::async_runtime::JoinHandle<(bool, String)>,
}

/// Several worktrees can be made at once; their notes are read and written back whole.
static ADOPTING: Mutex<()> = Mutex::new(());
/// Setups no agent has waited for yet, by worktree.
static WAITING: LazyLock<Mutex<HashMap<String, Setup>>> = LazyLock::new(Default::default);

fn variables(environments: &Saved, root: &str) -> HashMap<String, String> {
    let list = environments.get(root).and_then(|env| env.get("variables")).and_then(Value::as_array);
    let text = |item: &Value, key: &str| item.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    list.into_iter()
        .flatten()
        .map(|item| (text(item, "name").trim().to_string(), text(item, "value")))
        .filter(|(name, _)| !name.is_empty())
        .collect()
}

/// The variables set for a folder (Edit environment).
pub fn env_vars(root: &str) -> HashMap<String, String> {
    variables(&device::store().json(ENVIRONMENTS), root)
}

/// A new worktree gets its project's variables, scripts and settings. None
/// when the project has none, or the worktree has its own already.
fn inherit(environments: &mut Saved, project: &str, worktree: &str) -> Option<Option<String>> {
    if worktree == project || environments.contains_key(worktree) {
        return None;
    }
    let mut environment = environments.get(project)?.as_object()?.clone();
    environment.remove("name");
    let setup = environment.get("setup").and_then(Value::as_str).map(str::trim).filter(|command| !command.is_empty()).map(str::to_string);
    environments.insert(worktree.into(), environment.into());
    Some(setup)
}

async fn run_setup(root: String, command: String, env: HashMap<String, String>, mut stop: watch::Receiver<bool>) -> (bool, String) {
    let task = match bg_tasks::kode_bg_start(root, command, Some("Worktree setup".into()), None, Some(env)).await {
        Ok(task) => task.id().to_string(),
        Err(error) => return (false, error),
    };
    let ended = async {
        loop {
            match bg_tasks::status(&task).as_deref() {
                Some("running") => tokio::time::sleep(LOOK_EVERY).await,
                status => return status == Some("exited"),
            }
        }
    };
    let (ok, note) = tokio::select! {
        ok = ended => (ok, ""),
        _ = stop.wait_for(|stop| *stop) => (false, ""),
        () = tokio::time::sleep(SETUP_LIMIT) => (false, "\nStopped after 15 minutes."),
    };
    if !ok {
        let _ = bg_tasks::kode_bg_stop(task.clone());
    }
    let output = bg_tasks::kode_bg_output(task, Some(4_000)).unwrap_or_default();
    (ok, format!("{output}{note}").trim().to_string())
}

fn start_setup(project: &str, worktree: &str, command: String, mut env: HashMap<String, String>) {
    env.insert("KONTINUE_PROJECT".into(), project.into());
    let stop = watch::Sender::new(false);
    let result = tauri::async_runtime::spawn(run_setup(worktree.into(), command.clone(), env, stop.subscribe()));
    WAITING.lock().unwrap().insert(worktree.into(), Setup { command, stop, result });
}

/// Create a worktree (~/.kontinue/worktrees/<repo>/<branch>) and start its
/// setup. Returns its project folder.
pub async fn create(app: &AppHandle, root: String, branch: String, base: Option<String>) -> Result<String, String> {
    let settings = settings::read();
    let place = Some(settings.text("worktreeLocation").trim().to_string()).filter(|place| !place.is_empty());
    let from_origin = settings.flag("worktreeFromOrigin");
    let project = root.clone();
    let path = tokio::task::spawn_blocking(move || panel::panel_git_worktree_add(root, branch, Some(from_origin), place, base))
        .await
        .map_err(|error| error.to_string())??;
    adopt(app, &project, &path);
    Ok(path)
}

fn adopt(app: &AppHandle, project: &str, worktree: &str) {
    if worktree == project {
        return;
    }
    let _one = ADOPTING.lock().unwrap();
    let mut homes: Saved = device::store().json(HOMES);
    // Made from inside another worktree: same project.
    let home = homes.get(project).cloned().unwrap_or_else(|| project.into());
    homes.insert(worktree.into(), home);
    device::put(app, HOMES, Some(Value::Object(homes).to_string()));

    let mut environments: Saved = device::store().json(ENVIRONMENTS);
    let Some(setup) = inherit(&mut environments, project, worktree) else { return };
    let env = variables(&environments, worktree);
    device::put(app, ENVIRONMENTS, Some(Value::Object(environments).to_string()));
    if let Some(command) = setup {
        start_setup(project, worktree, command, env);
    }
}

/// Wait for this folder's setup, if one is running. Shows it as a step and
/// returns what the agent should know: nothing, or how it failed.
pub async fn finish_setup(root: &str, on_step: impl Fn(Step), stopped: impl Future<Output = ()>) -> String {
    let Some(mut setup) = WAITING.lock().unwrap().remove(root) else { return String::new() };
    let args = json!({ "command": setup.command }).as_object().cloned().unwrap_or_default();
    let step = Step {
        id: format!("setup-{}", now_ms()),
        name: "run_command".into(),
        args,
        description: setup.command.clone(),
        state: "running",
        result: None, remember: None,
    };
    on_step(step.clone());
    let result = tokio::select! {
        result = &mut setup.result => result,
        () = stopped => {
            setup.stop.send_replace(true);
            (&mut setup.result).await
        }
    };
    let (ok, output) = result.unwrap_or_else(|error| (false, error.to_string()));
    let shown = match (output.is_empty(), ok) {
        (false, _) => output.clone(),
        (true, true) => "Done".into(),
        (true, false) => "Failed".into(),
    };
    on_step(Step { state: if ok { "done" } else { "error" }, result: Some(shown), ..step });
    if ok {
        return String::new();
    }
    let tail: String = output.chars().skip(output.chars().count().saturating_sub(1_500)).collect();
    format!("[This is a new worktree and its setup command failed. Fix that first if you need it.\n$ {}\n{tail}]\n\n", setup.command)
}

#[tauri::command]
pub async fn worktree_create(app: AppHandle, root: String, branch: String, base: Option<String>) -> Result<String, String> {
    create(&app, root, branch, base).await
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SetupEvent {
    Step { step: Step },
    Done { note: String },
}

#[tauri::command]
pub async fn worktree_finish_setup(window: WebviewWindow, run_id: String, root: String, on_event: Channel<SetupEvent>) {
    let session = Session::start(&window, &run_id, on_event);
    let note = finish_setup(&root, |step| session.emit(SetupEvent::Step { step }), session.until_stopped()).await;
    session.emit(SetupEvent::Done { note });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(value: Value) -> Saved {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn a_new_worktree_gets_its_projects_environment_once() {
        let mut all = saved(json!({
            "/app": { "name": "App", "variables": [{ "name": " PORT ", "value": "4000" }, { "name": "", "value": "x" }], "setup": " bun install " },
            "/plain": { "variables": [] },
        }));
        assert_eq!(inherit(&mut all, "/app", "/trees/one"), Some(Some("bun install".into())));
        assert_eq!(inherit(&mut all, "/app", "/trees/one"), None);
        assert_eq!(variables(&all, "/trees/one"), HashMap::from([("PORT".to_string(), "4000".to_string())]));
        assert!(all["/trees/one"].get("name").is_none() && all["/app"]["name"] == "App");
        assert_eq!(inherit(&mut all, "/plain", "/trees/two"), Some(None));
        assert_eq!(inherit(&mut all, "/unknown", "/trees/three"), None);
    }

    async fn finish(root: &str, stopped: impl Future<Output = ()>) -> (String, Vec<&'static str>) {
        let states = Mutex::new(Vec::new());
        let note = finish_setup(root, |step| states.lock().unwrap().push(step.state), stopped).await;
        (note, states.into_inner().unwrap())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_agent_waits_for_the_setup_and_hears_how_it_failed() {
        let root = std::env::temp_dir().join(format!("kontinue-setup-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.to_string_lossy().into_owned();
        let never = std::future::pending::<()>;

        start_setup("/app", &root, "echo \"for $KONTINUE_PROJECT\" > made".into(), HashMap::new());
        assert_eq!(finish(&root, never()).await, (String::new(), vec!["running", "done"]));
        assert_eq!(std::fs::read_to_string(format!("{root}/made")).unwrap(), "for /app\n");
        // Waited for once.
        assert_eq!(finish(&root, never()).await, (String::new(), vec![]));

        start_setup("/app", &root, "echo no compiler; exit 3".into(), HashMap::new());
        let (note, states) = finish(&root, never()).await;
        assert_eq!(states, ["running", "error"]);
        assert!(note.contains("$ echo no compiler; exit 3\nno compiler]"), "{note}");

        start_setup("/app", &root, "sleep 30".into(), HashMap::new());
        let began = std::time::Instant::now();
        assert_eq!(finish(&root, std::future::ready(())).await.1, ["running", "error"]);
        assert!(began.elapsed() < Duration::from_secs(10));
        std::fs::remove_dir_all(root).unwrap();
    }
}
