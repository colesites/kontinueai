// Settings pages.
use engine::device::settings::{Settings, Variable};
use serde_json::{Value, json};

use super::facts::{Draft, Task};
use super::*;

fn usual() -> Settings { Settings::from_value(json!({})) }

/// Every page, as it looks with something on it.
fn everything(settings: &Settings, facts: &Facts) -> Vec<(&'static str, Row)> {
    all_pages().flat_map(|one| page(one.id, settings, facts).into_iter().flat_map(move |card| card.rows.into_iter().map(move |row| (one.id, row)))).collect()
}

#[test]
fn every_switch_and_menu_changes_a_setting_there_is() {
    let settings = usual();
    let facts = Facts { usage: Some(json!({ "credits": { "balance": 0, "autoUse": false, "monthSpent": 0, "monthlyLimit": 0, "monthResetAt": 0 } })), ..Facts::default() };
    let known: Value = serde_json::from_str(include_str!("../../../desktop/src/lib/settings-defaults.json")).unwrap();
    let mut seen = 0;
    for (page, row) in everything(&settings, &facts) {
        // Rows about one thing, and a few with code of their own.
        if row.id.contains([':', '.', '-']) || matches!(row.id.as_str(), "" | "credits" | "memory" | "responseStyle") { continue }
        let changes = row.toggle != Toggle::None || !row.select.is_empty() || !row.options.is_empty() || row.field;
        if !changes { continue }
        assert!(known.get(&row.id).is_some(), "{page}: \"{}\" ({}) is not a setting", row.id, row.label);
        if !row.select.is_empty() && !row.quiet { assert!(!choices(&row.id).is_empty() || row.id == "notificationSound", "{page}: \"{}\" has nothing to choose from", row.id) }
        if !row.options.is_empty() { assert_eq!(choices(&row.id).len(), row.options.len(), "{}", row.id) }
        seen += 1;
    }
    assert!(seen > 40, "only {seen} settings are on the pages");
}

#[test]
fn rows_of_a_card_have_ids_of_their_own() {
    let (settings, facts) = (usual(), Facts::default());
    for one in all_pages() {
        for card in page(one.id, &settings, &facts) {
            let mut ids: Vec<&String> = card.rows.iter().filter(|row| !row.id.is_empty()).map(|row| &row.id).collect();
            let all = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), all, "{}: {}", one.id, card.title);
        }
    }
}

#[test]
fn the_search_finds_pages_by_what_is_on_them() {
    let ids = |words: &str| found(words).into_iter().flat_map(|(_, pages)| pages).map(|page| page.id).collect::<Vec<_>>();
    assert!(ids("api key").contains(&"providers"));
    assert!(ids("WORKTREE").contains(&"storage"));
    assert!(ids("nothing like this").is_empty());
    assert!(ids("").len() > 10);
}

#[test]
fn restoring_puts_the_general_page_back() {
    let settings = usual();
    for (key, value) in restored() { assert_eq!(settings.value(&key), &value, "{key}") }
}

#[test]
fn sizes_are_short() {
    assert_eq!(bytes(0.0), "0 B");
    assert_eq!(bytes(1536.0), "1.5 KB");
}

#[test]
fn an_agent_can_be_added_changed_and_removed() {
    let settings = usual();
    let first = settings.providers().into_iter().next().expect("the usual agents");
    assert_ne!(agents::free_id(&settings, &first.id), first.id);
    let mut second = first.clone();
    (second.id, second.label, second.built_in) = (agents::free_id(&settings, &first.id), "Work".into(), false);
    let with = |patch: serde_json::Map<String, Value>| Settings::from_value(Value::Object(patch));
    let settings = with(agents::added(&settings, second.clone()));
    let settings = with(agents::with(&settings, &second.id, |one| {
        agents::put_variable(one, Variable { name: "A".into(), value: "1".into(), secret: false });
        agents::put_variable(one, Variable { name: "A".into(), value: "2".into(), secret: false });
    }));
    let kept = settings.providers().into_iter().find(|one| one.id == second.id).expect("it was added");
    assert_eq!(kept.variables.iter().map(|one| one.value.as_str()).collect::<Vec<_>>(), ["2"]);
    let without = agents::without(&settings, &second.id);
    assert!(without["kodeAgentsSeen"].as_array().is_some_and(|seen| !seen.is_empty()), "or it comes back");
    assert!(with(without).providers().iter().all(|one| one.id != second.id));
}

#[test]
fn names_of_variables() {
    assert_eq!(agents::variable_name("api key"), "API_KEY");
    assert!(agents::good_name("_A1") && !agents::good_name("1A") && !agents::good_name(""));
    assert!(agents::looks_secret("GITHUB_TOKEN") && !agents::looks_secret("REGION"));
}

#[test]
fn a_task_keeps_its_last_link() {
    let mut task = Task::default();
    task.heard("Visit https://a.example/one to sign in".into());
    task.heard("or \"https://b.example/two\".".into());
    task.heard("Waiting".into());
    assert_eq!(task.link().as_deref(), Some("https://b.example/two"));
}

#[test]
fn a_secret_being_typed_is_marked_as_one() {
    let settings = usual();
    let first = settings.providers()[0].id.clone();
    let facts = Facts { open: first, drafts: vec![Draft { key: 7, name: "API_KEY".into(), value: "s".into(), secret: true, error: String::new() }], ..Facts::default() };
    let rows: Vec<Row> = page("providers", &settings, &facts).into_iter().flat_map(|card| card.rows).collect();
    assert!(rows.iter().any(|row| row.id == "draft:7" && row.secret));
}

#[test]
fn finished_pull_requests_stay_out_of_the_way() {
    let watch = |url: &str, state: &str| json!({ "url": url, "chatId": "c", "title": url, "state": state, "autoFix": true });
    let all = vec![watch("a", "OPEN"), watch("b", "MERGED")];
    let shown = |facts: &Facts| pages::watched_from(all.clone(), facts).rows.iter().filter(|row| row.id.starts_with("pull:")).count();
    assert_eq!(shown(&Facts::default()), 1);
    assert_eq!(shown(&Facts { show_done: true, ..Facts::default() }), 2);
}
