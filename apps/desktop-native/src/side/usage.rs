// How much of each plan is used, for the bar at the bottom.

use engine::device::settings::Settings;
use engine::device::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::when;
use crate::work::models;

const SAVED: &str = "kontinue.agent-usage";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Limit { pub label: String, pub percent: f64, pub resets_at: Option<f64> }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Spent { pub days: u32, pub messages: u64, pub tokens: u64, pub cost: f64 }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Saved { pub id: String, pub label: String, pub kind: String, pub plan: Option<String>, pub limits: Vec<Limit>, pub spent: Vec<Spent>, pub at: f64 }

/// What the bar shows for one plan, and what opens above it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub logo: String,
    pub plan: String,
    pub limits: Vec<Limit>,
    pub spent: Vec<Spent>,
    /// In the bar: "42%", "$0.56", "–".
    pub value: String,
    /// Something to do first: "Sign in", "Turn on".
    pub action: String,
    /// 0 is fine, 1 is close to the limit, 2 almost there.
    pub tone: i32,
}

/// A limit that has reset since counts as empty.
pub fn now_used(limit: &Limit, now: f64) -> f64 {
    if limit.resets_at.is_some_and(|at| at < now) { 0.0 } else { limit.percent.round().clamp(0.0, 100.0) }
}

pub fn saved() -> Vec<Saved> { store().json(SAVED) }

/// Keeps what the agents said, over what they said before.
pub fn keep(said: Vec<Saved>) {
    let said: Vec<Saved> = said.into_iter().filter(|one| !one.limits.is_empty() || !one.spent.is_empty()).map(|one| Saved { at: when::now(), ..one }).collect();
    if said.is_empty() {
        return;
    }
    let all: Vec<Saved> = saved().into_iter().filter(|old| !said.iter().any(|new| new.id == old.id)).chain(said.clone()).collect();
    if let Ok(text) = serde_json::to_string(&all) {
        store().set(SAVED, text);
    }
}

fn signed_out(state: &Value, id: &str) -> bool {
    state["statuses"].as_array().into_iter().flatten().any(|one| one["instance"] == id && one["loggedIn"] == false)
}

/// The accounts to ask, as the engine wants them. `free` leaves out those
/// whose first question can bring up a keychain window.
pub fn accounts(settings: &Settings, state: &Value, free: bool) -> Vec<Value> {
    let hidden = settings.words("usageHidden");
    let known = saved();
    let all: Vec<Value> = settings.providers().iter().filter(|one| one.enabled && !hidden.contains(&one.id) && !signed_out(state, &one.id)).filter_map(|one| {
        let kind = models::kind_name(one.kind);
        let config = serde_json::to_value(&one.config).unwrap_or_default();
        let text = |key: &str| config[key].as_str().unwrap_or_default().trim().to_string();
        let (kind, binary) = match kind {
            "cursor" if !settings.flag("cursorUsage") => return None,
            "acp" if one.preset.as_deref() == Some("opencode") => {
                let command = text("command");
                let program = command.split_whitespace().next().unwrap_or_default();
                ("opencode", if program == "opencode" || program.ends_with("/opencode") { program.to_string() } else { String::new() })
            }
            "acp" => return None,
            kind => (kind, text("binaryPath")),
        };
        Some(json!({ "id": one.id, "label": one.label, "kind": kind, "homeDir": text("homeDir"), "binaryPath": binary }))
    }).collect();
    let limited = |one: &Value| one["kind"] != "opencode";
    if free && !all.iter().any(|one| limited(one) && known.iter().any(|old| one["id"] == old.id.as_str())) {
        return all.into_iter().filter(|one| !limited(one)).collect();
    }
    all
}

fn plan_name(plan: &str) -> &'static str {
    match plan { "starter" => "Starter", "plus" => "Plus", "pro" => "Pro", "max" => "Max", _ => "Free" }
}

/// Kontinue's own plan, from the account.
fn own(usage: &Value) -> Option<Plan> {
    let limit = |label: &str, key: &str| {
        let (used, most) = (usage[key]["used"].as_f64()?, usage[key]["limit"].as_f64()?);
        Some(Limit { label: label.into(), percent: if most > 0.0 { used / most * 100.0 } else { 0.0 }, resets_at: usage[key]["resetAt"].as_f64() })
    };
    let limits: Vec<Limit> = [limit("5-hour limit", "session"), limit("Weekly, all models", "weekly")].into_iter().flatten().collect();
    (!limits.is_empty()).then(|| Plan { id: "kontinue".into(), name: "Kontinue".into(), logo: "kontinue".into(), plan: plan_name(usage["plan"].as_str().unwrap_or_default()).into(), limits, ..Plan::default() })
}

fn short(spent: &[Spent]) -> String {
    let Some(week) = spent.iter().find(|one| one.days == 7) else { return String::new() };
    if week.cost >= 0.005 { format!("${:.2}", week.cost) } else if week.tokens > 0 { tokens(week.tokens) } else if week.messages > 0 { messages(week.messages) } else { String::new() }
}

/// "950", "1.2K", "42K", "3.1M"
pub fn count(count: u64) -> String {
    let short = |size: f64, unit: &str| format!("{}{unit}", (count as f64 / size * 10.0).round() / 10.0);
    match count {
        0..1_000 => count.to_string(),
        1_000..10_000 => short(1e3, "K"),
        10_000..1_000_000 => format!("{}K", (count as f64 / 1e3).round()),
        _ => short(1e6, "M"),
    }
}

pub fn tokens(many: u64) -> String { format!("{} tokens", count(many)) }

pub fn messages(many: u64) -> String { format!("{} message{}", count(many), if many == 1 { "" } else { "s" }) }

pub fn window(days: u32) -> String { if days == 0 { "Today".into() } else { format!("Last {days} days") } }

/// "$1.20, 1.2M tokens"
pub fn spent_long(spent: &Spent) -> String {
    let mut parts = Vec::new();
    if spent.cost >= 0.005 { parts.push(format!("${:.2}", spent.cost)) }
    if spent.tokens > 0 { parts.push(tokens(spent.tokens)) }
    if spent.messages > 0 { parts.push(messages(spent.messages)) }
    parts.truncate(2);
    if parts.is_empty() { "Nothing".into() } else { parts.join(", ") }
}

/// Every plan the bar shows, and whether any of them has numbers yet.
pub fn plans(settings: &Settings, state: &Value, account: &Value, now: f64) -> (Vec<Plan>, bool) {
    let (hidden, known) = (settings.words("usageHidden"), saved());
    let agents = settings.providers().into_iter().filter(|one| one.enabled && !hidden.contains(&one.id)).map(|one| {
        let said = known.iter().find(|old| old.id == one.id).cloned().unwrap_or_default();
        let mut plan = Plan { name: one.label.clone(), logo: models::logo(&one), plan: said.plan.unwrap_or_default(), limits: said.limits, spent: said.spent, ..Plan::default() };
        if signed_out(state, &one.id) {
            (plan.action, plan.limits) = ("Sign in".into(), Vec::new());
        } else if models::kind_name(one.kind) == "cursor" && !settings.flag("cursorUsage") {
            (plan.action, plan.limits) = ("Turn on".into(), Vec::new());
        } else if models::kind_name(one.kind) == "acp" {
            plan.limits.clear();
            if plan.spent.is_empty() { plan.spent = super::ledger::spent(&one.id, now) }
        }
        plan.id = one.id;
        plan
    });
    let mut plans: Vec<Plan> = own(account).filter(|_| !hidden.iter().any(|id| id == "kontinue")).into_iter().chain(agents).collect();
    let any = plans.iter().any(|plan| plan.id != "kontinue" && !plan.limits.is_empty());
    for plan in &mut plans {
        let most = plan.limits.iter().map(|limit| now_used(limit, now)).fold(None, |most: Option<f64>, one| Some(most.unwrap_or_default().max(one)));
        plan.tone = match most { Some(most) if most >= 90.0 => 2, Some(most) if most >= 75.0 => 1, _ => 0 };
        plan.value = match most {
            Some(most) => format!("{most}%"),
            None => Some(short(&plan.spent)).filter(|text| !text.is_empty()).unwrap_or(if any { "–".into() } else { String::new() }),
        };
    }
    (plans, any)
}

/// "Resets 5:00 PM, 42%" beside a limit.
pub fn beside(limit: &Limit, now: f64) -> String {
    let used = now_used(limit, now);
    match limit.resets_at.filter(|at| *at > now) {
        Some(at) => format!("{}, {used}%", when::resets(at, now)),
        None => format!("{used}%"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_shows_the_limit_closest_to_running_out() {
        let limit = |percent, resets_at| Limit { label: "Weekly".into(), percent, resets_at };
        assert_eq!((now_used(&limit(91.6, None), 5.0), now_used(&limit(91.6, Some(4.0)), 5.0), now_used(&limit(130.0, Some(6.0)), 5.0)), (92.0, 0.0, 100.0));
        let settings = engine::device::settings::Settings::from_value(json!({ "kodeProviders": [{ "id": "claude", "kind": "claude", "label": "Claude Code", "enabled": true, "builtIn": true }] }));
        let account = json!({ "plan": "pro", "session": { "used": 5, "limit": 10, "resetAt": 900_000.0 }, "weekly": { "used": 78, "limit": 100, "resetAt": 9_000_000.0 } });
        let (plans, any) = plans(&settings, &json!({ "statuses": [{ "instance": "claude", "loggedIn": false }] }), &account, 0.0);
        assert_eq!((plans[0].value.as_str(), plans[0].tone, plans[0].plan.as_str(), any), ("78%", 1, "Pro", false));
        assert!(plans.iter().any(|plan| plan.name == "Claude Code" && plan.action == "Sign in"));
        assert_eq!((count(950), count(1_250), count(2_340_000)), ("950".into(), "1.3K".into(), "2.3M".into()));
    }
}
