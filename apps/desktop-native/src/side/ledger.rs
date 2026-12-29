// What each connected agent did in Kontinue, by day. Agents like Antigravity
// don't say how much of a plan is used, so this is what the status bar and
// Usage can honestly show for them. Kept on this computer.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use engine::device::store;
use serde::{Deserialize, Serialize};

use super::usage::Spent;
use crate::when;

const KEY: &str = "kontinue.agent-ledger";
/// Today, the last 7 days and the last 30.
const WINDOWS: [u32; 3] = [0, 7, 30];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Day { day: String, messages: u64, tokens: u64 }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Entry { since: f64, days: Vec<Day> }

type Ledger = BTreeMap<String, Entry>;

fn add(ledger: &mut Ledger, agent: &str, messages: u64, tokens: u64, now: f64) {
    let (today, oldest) = (when::plain_day(now, 0), when::plain_day(now, 30));
    let entry = ledger.entry(agent.into()).or_insert_with(|| Entry { since: now, days: Vec::new() });
    entry.days.retain(|day| day.day >= oldest);
    if entry.days.last().is_none_or(|day| day.day != today) { entry.days.push(Day { day: today, ..Day::default() }) }
    if let Some(day) = entry.days.last_mut() { day.messages += messages; day.tokens += tokens; }
}

fn sums(ledger: &Ledger, agent: &str, now: f64) -> Vec<Spent> {
    let Some(entry) = ledger.get(agent).filter(|entry| !entry.days.is_empty()) else { return Vec::new() };
    WINDOWS.iter().map(|days| {
        let from = when::plain_day(now, days.saturating_sub(1) as u64);
        let inside = || entry.days.iter().filter(|day| day.day >= from);
        Spent { days: *days, messages: inside().map(|day| day.messages).sum(), tokens: inside().map(|day| day.tokens).sum(), cost: 0.0 }
    }).collect()
}

static WRITTEN: AtomicU64 = AtomicU64::new(0);

/// Goes up whenever something was counted.
pub fn version() -> u64 { WRITTEN.load(Ordering::Relaxed) }

/// Messages sent to an agent and tokens it told of. A message counts when it
/// goes out, its tokens when the agent tells of them.
pub fn record(agent: &str, messages: u64, tokens: u64) {
    // Two agents can finish at the same moment.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut ledger: Ledger = store().json(KEY);
    add(&mut ledger, agent, messages, tokens, when::now());
    if let Ok(text) = serde_json::to_string(&ledger) { store().set(KEY, text); }
    WRITTEN.fetch_add(1, Ordering::Relaxed);
}

pub fn spent(agent: &str, now: f64) -> Vec<Spent> { sums(&store().json(KEY), agent, now) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_by_day_and_forgets_after_a_month() {
        const DAY: f64 = 86_400_000.0;
        let now = when::on(2026, 5, 20).unwrap() + DAY / 2.0;
        let mut ledger = Ledger::new();
        for back in [40.0, 10.0, 3.0, 0.0, 0.0] { add(&mut ledger, "gemini", 1, 100, now - back * DAY); }
        let said: Vec<(u32, u64, u64)> = sums(&ledger, "gemini", now).iter().map(|one| (one.days, one.messages, one.tokens)).collect();
        assert_eq!(said, [(0, 2, 200), (7, 3, 300), (30, 4, 400)]);
        assert!(!ledger["gemini"].days.iter().any(|day| day.day == when::plain_day(now, 40)) && sums(&ledger, "amp", now).is_empty());
    }
}
