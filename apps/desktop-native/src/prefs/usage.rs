// Settings, Usage: what your plan has left, what your agents say of theirs,
// how the week went, and credits.

use engine::device::settings::Settings;
use serde_json::Value;

use super::{Button, Card, Facts, Kind, Row, Toggle, facts::Ask};
use crate::side::ledger;
use crate::side::usage::{Limit, Spent, now_used, spent_long, window};
use crate::when;
use crate::work::models;

const PRICING: &str = "web:/pricing";
const WEEK: f64 = 7.0 * 86_400_000.0;
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
/// id, dollars, and how much more you get.
pub const PACKS: [(&str, u32, u32); 4] = [("credits_10", 10, 0), ("credits_25", 25, 5), ("credits_50", 50, 10), ("credits_100", 100, 15)];
/// Where an agent shows its own usage, by preset.
const SITES: [(&str, &str, &str); 6] = [
    ("cursor", "Cursor", "https://cursor.com/dashboard?tab=usage"), ("gemini", "Gemini CLI", "https://aistudio.google.com/usage"), ("antigravity", "Antigravity", "https://antigravity.google/docs/plans"),
    ("opencode", "OpenCode", "https://opencode.ai/auth"), ("copilot", "GitHub Copilot", "https://github.com/settings/copilot"), ("amp", "Amp", "https://ampcode.com/settings"),
];

fn number(value: &Value) -> f64 { value.as_f64().unwrap_or_default() }
fn usd(micros: f64) -> String { format!("${:.2}", micros / 1_000_000.0) }

/// "12,340"
pub fn grouped(count: f64) -> String {
    let digits = format!("{count:.0}");
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) { out.push(',') }
        out.push(digit);
    }
    out
}

/// What we count: 100 only when it is all used, and never over it.
fn percent(used: f64, limit: f64) -> f64 { if limit <= 0.0 { if used > 0.0 { 100.0 } else { 0.0 } } else { (used / limit * 100.0).round().min(100.0) } }

/// `percent` None: it reset since anyone looked.
fn meter(label: &str, about: String, percent: Option<f64>) -> Row {
    let said = percent.map_or("Unknown".to_string(), |percent| format!("{percent:.0}% used"));
    Row { label: label.into(), about, share: (percent.unwrap_or_default() / 100.0) as f32, ..Row::of(Kind::Meter, "") }.said(said)
}

fn limit_row(label: &str, limit: &Value, about: String) -> Row { meter(label, about, Some(percent(number(&limit["used"]), number(&limit["limit"])))) }

/// Kontinue's own models' names, newest list first; the id when nobody knows it.
fn model_name(id: &str, facts: &Facts) -> String { facts.models.iter().find(|one| one.id == id).map(|one| one.name.clone()).unwrap_or_else(|| models::bare_name(id).to_string()) }

pub fn page(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let (Some(usage), Some(history)) = (&facts.usage, &facts.history) else {
        return [Card::new("", vec![Row { busy: true, ..Row::words("Looking at your usage") }])].into_iter().chain(agents(settings, facts)).collect();
    };
    if usage.is_null() || history.is_null() {
        return [Card { plain: true, ..Card::new("", vec![Row::words("Sign in to see your Kontinue usage.")]) }].into_iter().chain(agents(settings, facts)).collect();
    }
    let mut cards = Vec::new();
    if let Some(row) = pace(&usage["weekly"], history, facts) { cards.push(Card::new("", vec![row])) }
    let session = match usage["session"]["resetAt"].as_f64() { None => "Starts with your first message".into(), Some(at) => when::resets(at, facts.now) };
    let mut rows = vec![
        limit_row("Kode, 5 hours", &usage["session"], session),
        limit_row("Kode, this week", &usage["weekly"], when::resets(number(&usage["weekly"]["resetAt"]), facts.now)),
    ];
    if number(&usage["relaxed"]["limit"]) > 0.0 { rows.push(limit_row("Kode 1.0 after a limit", &usage["relaxed"], "Its own weekly allowance".into())) }
    rows.extend(chat(&facts.month, facts.now));
    let mut own = Card::new("Kontinue", rows).count(crate::ui::capital(usage["plan"].as_str().unwrap_or("free")));
    if usage["plan"] != "max" { own = own.action(Button::new(PRICING, "Upgrade").icon("outside")) }
    cards.push(own);
    cards.extend(research(&facts.research, facts.now));
    cards.extend(agents(settings, facts));
    cards.push(week(history, facts));
    cards.push(credits(&usage["credits"]));
    cards
}

/// Said before you run out, not after.
fn pace(weekly: &Value, history: &Value, facts: &Facts) -> Option<Row> {
    let (used, limit, reset) = (number(&weekly["used"]), number(&weekly["limit"]), number(&weekly["resetAt"]));
    let start = reset - WEEK;
    let rate = used / (facts.now - start).max(3_600_000.0);
    if rate <= 0.0 || used < limit * 0.15 || used >= limit { return None }
    let out = start + limit / rate;
    if out >= reset { return None }
    let hour = when::hour(out);
    let part = match hour { ..5 | 21.. => "night", 5..12 => "morning", 12..17 => "afternoon", _ => "evening" };
    let mut said = format!("At this pace Kode runs out {} {part}, before it resets.", DAYS[when::weekday(out)]);
    let all = history["models"].as_array().cloned().unwrap_or_default();
    let total: f64 = all.iter().map(|one| number(&one["micros"])).sum();
    let top = all.first().and_then(|one| Some((one["modelId"].as_str()?.to_string(), percent(number(&one["micros"]), total))));
    let heavy = top.filter(|(id, share)| id != engine::api::KODE_MODEL && *share >= 40.0);
    if let Some((id, share)) = &heavy { said += &format!(" {} used {share:.0}% of it.", model_name(id, facts)) }
    let row = Row { about_tone: super::Tone::Careful, ..Row::new("pace", &said, "") }.icon("warning");
    Some(if heavy.is_some() { row.button(Button::new("lighter", "Start threads with Kode 1.0")) } else { row })
}

fn chat(month: &Value, now: f64) -> Vec<Row> {
    if !month.is_object() { return Vec::new() }
    let resets = when::resets(when::next_month(now), now);
    [("Chat, K-AI 1.0", "kai"), ("Chat, standard models", "paidStandard"), ("Chat, pro models", "paidPremium"), ("Chat, frontier models", "frontier"), ("Automatic imports", "monthlyImport")].iter().filter_map(|(label, key)| {
        let (used, limit) = (number(&month[format!("{key}Used")]), number(&month[format!("{key}Limit")]));
        (limit > 0.0).then(|| meter(label, format!("{} of {} this month. {resets}", grouped(used), grouped(limit)), Some(percent(used, limit))))
    }).collect()
}

fn research(usage: &Value, now: f64) -> Option<Card> {
    if usage["configured"] != true { return None }
    let about = |id: &str| match id { "lite" => ("Quick search", "searches"), "auto" => ("Web search", "searches"), "deep" => ("Deep search", "searches"), "agent" => ("Deep research", "reports"), _ => ("Page reading", "pages") };
    let all: Vec<&Value> = usage["capabilities"].as_array()?.iter().filter(|one| one["disabled"] != true).collect();
    let id = |one: &Value| one["id"].as_str().unwrap_or_default().to_string();
    let mut rows: Vec<Row> = all.iter().filter(|one| one["included"] == true).map(|one| {
        let (label, unit) = about(&id(one));
        let (used, limit) = (number(&one["used"]), number(&one["limit"]));
        meter(label, format!("{} of {} {unit}, {} left", grouped(used), grouped(limit), grouped(number(&one["remaining"]))), Some(percent(used, limit)))
    }).collect();
    let missing: Vec<String> = all.iter().filter(|one| one["included"] != true).map(|one| about(&id(one)).0.to_lowercase()).collect();
    let more = if missing.is_empty() { String::new() } else { format!(" Higher plans add {}.", missing.join(", ")) };
    let searches = &usage["searches"];
    rows.push(Row::words(format!("Quick and web searches share {} a month, with {} left.{more}", grouped(number(&searches["limit"])), grouped(number(&searches["remaining"])))));
    Some(Card::new("Web research", rows).count(when::resets(number(&usage["resetAt"]), now)))
}

/// What to ask your agents about, one at a time.
pub fn asks(settings: &Settings, facts: &Facts) -> Vec<Ask> { crate::side::usage::accounts(settings, &facts.agents, false).into_iter().map(Ask::Limits).collect() }

fn agents(settings: &Settings, facts: &Facts) -> Option<Card> {
    let all: Vec<_> = settings.providers().into_iter().filter(|one| one.enabled).collect();
    if all.is_empty() { return None }
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
    let out = |id: &str| facts.status(id)["loggedIn"] == false;
    // Two entries with one sign-in share one limit.
    let mut said: Vec<Value> = Vec::new();
    for agent in &all {
        let Some(one) = facts.limits.iter().find(|one| one["id"] == agent.id.as_str() && one["kind"] != "opencode").filter(|_| !out(&agent.id)) else { continue };
        let twin = |old: &&mut Value| old["kind"] == one["kind"] && old["email"].is_string() && old["email"] == one["email"];
        match said.iter_mut().find(twin) { Some(old) => old["label"] = format!("{}, {}", text(old, "label"), text(one, "label")).into(), None => said.push(one.clone()) }
    }
    let mut rows = Vec::new();
    if said.is_empty() && facts.waits("limits") { rows.push(Row { busy: true, ..Row::words("Asking your agents") }) }
    for one in &said {
        let logo = match one["kind"].as_str() { Some("claude") => "claude", Some("codex") => "openai", _ => "cursor" };
        let from = if one["live"] == true { None } else { one["asOf"].as_f64().map(|at| format!("from {}", when::ago(at, facts.now))) };
        let who: Vec<String> = [Some(text(one, "email")).filter(|email| !email.is_empty()), from].into_iter().flatten().collect();
        rows.push(Row { label: text(one, "label"), note: crate::ui::capital(&text(one, "plan")), logo: logo.into(), ..Row::of(Kind::Group, "") }.said(who.join(", ")));
        let limits: Vec<Limit> = serde_json::from_value(one["limits"].clone()).unwrap_or_default();
        rows.extend(limits.iter().map(|limit| {
            let lapsed = limit.resets_at.is_some_and(|at| at < facts.now);
            let about = if lapsed { "Reset since the last check".into() } else { limit.resets_at.map(|at| when::resets(at, facts.now)).unwrap_or_default() };
            Row { bare: true, ..meter(&limit.label, about, (!lapsed).then(|| now_used(limit, facts.now))) }
        }));
        if limits.is_empty() { rows.push(Row { bare: true, ..Row::words(Some(text(one, "note")).filter(|note| !note.is_empty()).unwrap_or_else(|| "No usage reported yet.".into())) }) }
    }
    if !settings.flag("cursorUsage") && all.iter().any(|one| models::kind_name(one.kind) == "cursor") {
        rows.push(Row { bare: true, ..Row::new("cursor", "Cursor", &format!("Kept on cursor.com. Kontinue can ask with the sign-in the Cursor app saved on {}, sent only to cursor.com.", super::THIS)) }.logo("cursor").button(Button::new("show", "Show usage")));
    }
    rows.extend(all.iter().filter(|one| out(&one.id)).map(|one| Row { bare: true, ..Row::new("", &one.label, "Signed out. Sign in from Agents to see its limits.") }.logo(models::logo(one))));
    for agent in all.iter().filter(|one| models::kind_name(one.kind) == "acp") {
        let own = facts.limits.iter().find(|one| one["id"] == agent.id.as_str()).and_then(|one| serde_json::from_value::<Vec<Spent>>(one["spent"].clone()).ok()).unwrap_or_default();
        let counted = if own.is_empty() { ledger::spent(&agent.id, facts.now) } else { own.clone() };
        let words = if own.is_empty() { format!("Counted by Kontinue. {} doesn't tell other apps how much of your plan is left.", agent.label) } else { format!("Everything {} did on this computer.", agent.label) };
        let mut foot = Row {
            label: agent.label.clone(), about: words, hint: format!("Nothing sent to {} yet.", agent.label),
            parts: counted.iter().map(|one| super::Part { name: window(one.days), said: spent_long(one), ..super::Part::default() }).collect(),
            ..Row::of(Kind::Spent, "")
        }.logo(models::logo(agent));
        if let Some((_, name, url)) = SITES.iter().find(|(preset, ..)| agent.preset.as_deref() == Some(preset)) { foot = foot.button(Button::new(&format!("web:{url}"), &format!("{name} website")).icon("outside")) }
        rows.push(foot);
    }
    let checking = facts.waits("limits");
    Some(Card::new("Your agents", rows).action(Button::new("limits", if checking { "Checking" } else { "Refresh" }).icon("reload").off(checking)))
}

/// The share of the week each day had, and then each hour of each day.
pub(super) fn week_of(history: &Value) -> (Vec<f32>, f64) {
    let mut cells = [[0.0f64; 24]; 7];
    for one in history["hours"].as_array().into_iter().flatten() {
        let at = number(&one["hourStartMs"]);
        cells[when::weekday(at)][when::hour(at) as usize] += number(&one["micros"]);
    }
    let total: f64 = cells.iter().flatten().sum();
    let share = |micros: f64| (micros / total.max(1.0)) as f32;
    (cells.iter().map(|day| share(day.iter().sum())).chain(cells.iter().flatten().map(|micros| share(*micros))).collect(), total)
}

fn week(history: &Value, facts: &Facts) -> Card {
    let (numbers, total) = week_of(history);
    if total <= 0.0 { return Card::new("Kode this week", vec![Row::words("Nothing used yet this week.")]) }
    let most = |list: &[f32]| list.iter().copied().fold(0.0, f32::max);
    let mut rows = vec![
        Row { options: vec!["Days".into(), "Hours".into()], at: facts.by_hour as usize, ..Row::new("by-hour", "Kode this week", "") },
        Row { at: facts.by_hour as usize, share: most(&numbers[..7]), top: most(&numbers[7..]), numbers, ink: when::weekday(facts.now) as u32, ..Row::of(Kind::Week, "week") },
    ];
    let all = history["models"].as_array().cloned().unwrap_or_default();
    let sum: f64 = all.iter().map(|one| number(&one["micros"])).sum();
    rows.extend(all.iter().take(6).map(|one| {
        let share = percent(number(&one["micros"]), sum);
        Row { label: model_name(one["modelId"].as_str().unwrap_or_default(), facts), share: (share / 100.0) as f32, ..Row::of(Kind::Bar, "") }.said(format!("{share:.0}%"))
    }));
    Card::new("", rows)
}

fn credits(credits: &Value) -> Card {
    let packs = PACKS.iter().map(|(id, price, more)| {
        let gets = usd(*price as f64 * (100 + more) as f64 * 10_000.0);
        Button::new(id, &if *more > 0 { format!("${price} +{more}%") } else { format!("${price}") }).hint(format!("{gets} of usage"))
    }).collect();
    Card::new("Credits", vec![
        Row { mono_said: true, ..Row::new("balance", "Balance", "For any Kode model. Credits don't expire.") }.said(usd(number(&credits["balance"]))),
        Row::new("credits", "Keep going after a limit", "Kode uses credits once your plan runs out.").toggle(Toggle::of(credits["autoUse"] == true)),
        Row::new("credit-limit", "Monthly limit", &format!("{} of {} spent. {}", usd(number(&credits["monthSpent"])), usd(number(&credits["monthlyLimit"])), when::resets_on(number(&credits["monthResetAt"])))).button(Button::new("change", "Change")),
        Row { buttons: packs, ..Row::new("buy", "Buy credits", "Paid with Stripe, in your browser.") },
    ])
}
