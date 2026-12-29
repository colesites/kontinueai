// Whether each agent is installed, its version, sign-in and models: checked
// when the app asks, and again every so often (Settings → Health check).

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, Once};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use super::{launch_config, unlisted, with_found};
use crate::cli_agents::{self, CliModel, CliProvider, CliStatus};
use crate::device::{self, settings::{self, Provider}};

const CHANGED: &str = "providers-changed";
const REMEMBERED: &str = "kontinue.kode.agents-found";
/// Model lists rarely change, and an ACP agent only lists them from a test
/// session that can land in its own history: re-ask this often.
const MODELS_MAX_AGE: Duration = Duration::from_secs(6 * 60 * 60);
const TICK: Duration = Duration::from_secs(60);

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersState {
    statuses: Option<Vec<CliStatus>>,
    /// What each agent says its account may use.
    account_models: BTreeMap<String, Vec<CliModel>>,
    /// Why listing an agent's models failed, if it did.
    model_errors: BTreeMap<String, String>,
    checked_at: Option<u64>,
    checking: bool,
    /// When each agent last listed its models.
    #[serde(skip)]
    models_at: BTreeMap<String, u64>,
}

/// What the last check found, kept between starts: your models are there at
/// once, and the first check corrects what changed.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Found {
    statuses: Option<Vec<CliStatus>>,
    account_models: BTreeMap<String, Vec<CliModel>>,
    models_at: BTreeMap<String, u64>,
}

static STATE: LazyLock<Mutex<ProvidersState>> = LazyLock::new(|| {
    let Found { statuses, account_models, models_at } = device::store().json(REMEMBERED);
    Mutex::new(ProvidersState { statuses, account_models, models_at, ..Default::default() })
});

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |at| at.as_millis() as u64)
}

fn remember(state: &ProvidersState) {
    let found = Found { statuses: state.statuses.clone(), account_models: state.account_models.clone(), models_at: state.models_at.clone() };
    if let Ok(text) = serde_json::to_string(&found) {
        device::store().set(REMEMBERED, text);
    }
}

/// One check at a time; holds when the last one started.
static CHECK: LazyLock<tokio::sync::Mutex<Option<Instant>>> = LazyLock::new(Default::default);

fn change(app: &AppHandle, edit: impl FnOnce(&mut ProvidersState)) {
    let mut state = STATE.lock().unwrap();
    edit(&mut state);
    // Sent while still holding it, so the window gets them in order.
    let _ = app.emit(CHANGED, state.clone());
}

async fn load_models(app: &AppHandle, provider: &Provider) {
    let listed = cli_agents::list_models(provider.kind, &launch_config(provider)).await;
    change(app, |state| match listed {
        Ok(models) => {
            state.model_errors.remove(&provider.id);
            state.models_at.insert(provider.id.clone(), now());
            state.account_models.insert(provider.id.clone(), models);
        }
        Err(error) => {
            state.model_errors.insert(provider.id.clone(), error);
        }
    });
}

/// Whether to ask an agent for its models after a check.
fn wants_models(provider: &Provider, status: Option<&CliStatus>, fresh: bool) -> bool {
    let Some(status) = status.filter(|status| status.installed) else { return false };
    match provider.kind {
        CliProvider::Claude => false,
        CliProvider::Cursor => status.logged_in == Some(true),
        CliProvider::Codex => provider.enabled && status.logged_in == Some(true) && !fresh,
        CliProvider::Acp => provider.enabled && !fresh,
    }
}

async fn check(app: &AppHandle, force: bool) {
    let asked = Instant::now();
    let mut started = CHECK.lock().await;
    // One that began after this was asked for already saw the same settings.
    if started.is_some_and(|at| at >= asked) {
        return;
    }
    *started = Some(Instant::now());
    change(app, |state| state.checking = true);

    let saved = settings::read();
    let looking = unlisted(&saved);
    let all = futures_util::future::join_all(saved.providers().iter().chain(&looking).map(|provider| {
        let provider = provider.clone();
        async move { cli_agents::detect(provider.id.clone(), provider.kind, &launch_config(&provider)).await }
    }))
    .await;
    settings::update(app, |settings| {
        let (list, seen) = with_found(settings, &looking, &all)?;
        serde_json::json!({ "kodeProviders": list, "kodeAgentsSeen": seen }).as_object().cloned()
    });

    let providers = settings::read().providers();
    let statuses: Vec<CliStatus> = all.into_iter().filter(|s| providers.iter().any(|p| p.id == s.instance)).collect();
    let ask: Vec<&Provider> = {
        let state = STATE.lock().unwrap();
        let fresh = |id: &str| {
            !force
                && state.account_models.get(id).is_some_and(|models| !models.is_empty())
                && state.models_at.get(id).is_some_and(|at| u128::from(now().saturating_sub(*at)) < MODELS_MAX_AGE.as_millis())
        };
        providers.iter().filter(|p| wants_models(p, statuses.iter().find(|s| s.instance == p.id), fresh(&p.id))).collect()
    };
    change(app, |state| state.statuses = Some(statuses));
    futures_util::future::join_all(ask.into_iter().map(|provider| load_models(app, provider))).await;
    change(app, |state| {
        state.checking = false;
        state.checked_at = Some(now());
        remember(state);
    });
}

async fn keep_checking(app: AppHandle) {
    check(&app, false).await;
    loop {
        tokio::time::sleep(TICK).await;
        // Read each time: 0 turns it off, and a shorter wait counts at once.
        let every = settings::read().number("kodeCliHealthInterval");
        let last = *CHECK.lock().await;
        if every > 0.0 && last.is_none_or(|at| at.elapsed().as_secs_f64() + 1.0 >= every) {
            check(&app, false).await;
        }
    }
}

/// What is known now. The first call also starts looking.
#[tauri::command]
pub async fn providers_state(app: AppHandle) -> ProvidersState {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        tauri::async_runtime::spawn(keep_checking(app));
    });
    STATE.lock().unwrap().clone()
}

/// Check everything again now.
#[tauri::command]
pub async fn providers_refresh(app: AppHandle) {
    check(&app, true).await;
}

#[tauri::command]
pub async fn providers_load_models(app: AppHandle, instance: Provider) {
    load_models(&app, &instance).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_was_found_is_there_at_the_next_start() {
        let state = ProvidersState { statuses: Some(vec![CliStatus::found("x")]), account_models: [("x".to_string(), Vec::new())].into(), models_at: [("x".to_string(), 5)].into(), checking: true, ..Default::default() };
        remember(&state);
        let found: Found = device::store().json(REMEMBERED);
        assert_eq!((found.statuses.unwrap()[0].instance.as_str(), found.account_models.len(), found.models_at["x"]), ("x", 1, 5));
        device::store().apply([(REMEMBERED.to_string(), None)]);
    }

    #[test]
    fn models_are_asked_for_only_where_that_can_work() {
        let provider = |kind: &str, enabled: bool| serde_json::from_value::<Provider>(json!({ "id": "x", "kind": kind, "enabled": enabled })).unwrap();
        let status = |logged_in| {
            let mut status = CliStatus::found("x");
            status.logged_in = logged_in;
            status
        };
        let (signed_in, unknown) = (status(Some(true)), status(None));
        assert!(!wants_models(&provider("claude", true), Some(&signed_in), false));
        assert!(wants_models(&provider("cursor", false), Some(&signed_in), true));
        assert!(!wants_models(&provider("cursor", true), Some(&unknown), false));
        assert!(!wants_models(&provider("codex", true), Some(&unknown), false));
        assert!(wants_models(&provider("acp", true), Some(&unknown), false));
        assert!(!wants_models(&provider("acp", true), Some(&unknown), true));
        assert!(!wants_models(&provider("acp", false), Some(&unknown), false));
        assert!(!wants_models(&provider("acp", true), None, false));
        let mut missing = unknown;
        missing.installed = false;
        assert!(!wants_models(&provider("acp", true), Some(&missing), false));
    }
}
