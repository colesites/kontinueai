// The pull requests a thread opened, on a bar above its message box: where each
// stands, merging it, and getting back to the main branch after that. The engine
// finds and watches them (prs/links.rs, prs/watch.rs).

use std::collections::{BTreeMap, HashMap};

use engine::device::{settings, store};
use serde::Deserialize;

use super::{Event, Work};

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Checks { failed: u32, pending: u32, total: u32 }

/// The parts of the engine's `Watch` that are shown.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Watch {
    auto_fix: bool, number: Option<u32>, title: Option<String>, state: Option<String>, head: Option<String>, base: Option<String>, checks: Option<Checks>,
    conflicting: bool, is_draft: bool, review_decision: Option<String>, merge_state_status: Option<String>, merge_handled: bool, last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tone { #[default] Quiet, Good, Wait, Bad }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pull {
    pub url: String,
    pub number: u32,
    pub title: String,
    pub head: String,
    pub base: String,
    /// "Ready to merge", "2 checks failing"
    pub stands: String,
    pub tone: Tone,
    pub can_merge: bool,
    /// Nothing is in the way: merging is the next thing to do.
    pub ready: bool,
    pub merged: bool,
    pub auto_fix: bool,
    /// The project is on its branch already.
    pub here: bool,
    /// "merge", "switch" or "back" while that goes on.
    pub busy: String,
    pub problem: String,
    /// What going back did, and what it left alone (true).
    pub done: Vec<(String, bool)>,
}

/// What came of the last thing you did with one.
#[derive(Debug, Clone, Default)]
pub(super) struct News { busy: String, problem: String, done: Vec<(String, bool)> }

impl Watch {
    /// How it stands, and whether GitHub would let you merge it.
    fn stands(&self) -> (String, Tone, bool, bool) {
        let say = |text: &str, tone| (text.to_string(), tone, false, false);
        let merge = |text: String, tone, ready| (text, tone, true, ready);
        let checks = self.checks.clone().unwrap_or_default();
        match self.state.as_deref() {
            None if self.last_error.is_some() => say("Couldn't check", Tone::Bad),
            None => say("Checking", Tone::Quiet),
            Some("MERGED") => say("Merged", Tone::Quiet),
            Some("CLOSED") => say("Closed", Tone::Quiet),
            _ if self.is_draft => say("Draft", Tone::Quiet),
            _ if self.conflicting => say("Merge conflict", Tone::Bad),
            // Failing checks may not be required, so merging stays possible.
            _ if checks.failed > 0 => merge(format!("{} check{} failing", checks.failed, if checks.failed == 1 { "" } else { "s" }), Tone::Bad, false),
            _ if self.review_decision.as_deref() == Some("CHANGES_REQUESTED") => say("Changes requested", Tone::Bad),
            _ if checks.pending > 0 => merge("Checks running".into(), Tone::Wait, false),
            _ if self.review_decision.as_deref() == Some("REVIEW_REQUIRED") => say("Needs review", Tone::Wait),
            _ if self.merge_state_status.as_deref() == Some("BLOCKED") => say("Blocked by branch rules", Tone::Wait),
            _ if checks.total > 0 => merge("Ready to merge".into(), Tone::Good, true),
            _ => merge("Open".into(), Tone::Good, true),
        }
    }

    fn shown(&self, url: &str) -> Option<Pull> {
        let merged = self.state.as_deref() == Some("MERGED");
        if self.state.as_deref() == Some("CLOSED") || merged && self.merge_handled { return None }
        let (stands, tone, can_merge, ready) = self.stands();
        let text = |from: &Option<String>| from.clone().unwrap_or_default();
        Some(Pull {
            url: url.into(), number: self.number.or_else(|| url.rsplit('/').next()?.parse().ok()).unwrap_or_default(), title: text(&self.title), head: text(&self.head), base: text(&self.base),
            stands, tone, can_merge, ready, merged, auto_fix: self.auto_fix, problem: self.last_error.as_ref().filter(|_| !merged).map(|why| format!("Couldn't check it: {why}")).unwrap_or_default(), ..Pull::default()
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Link { chat_id: String }

/// The pull requests of every thread, newest first.
pub(super) fn all() -> HashMap<String, Vec<Pull>> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct Saved { watches: BTreeMap<String, Watch> }
    let saved: Saved = store().json("kode.pr-watch");
    let links: BTreeMap<String, Link> = store().json("kode.pr-threads");
    let auto_fix = settings::read().flag("prAutoFixDefault");
    let mut out: HashMap<String, Vec<Pull>> = HashMap::new();
    for (url, link) in links {
        let watch = saved.watches.get(&url).cloned().unwrap_or(Watch { auto_fix, ..Watch::default() });
        if let Some(pull) = watch.shown(&url) { out.entry(link.chat_id).or_default().push(pull) }
    }
    out.values_mut().for_each(|pulls| pulls.sort_by_key(|pull| std::cmp::Reverse(pull.number)));
    out
}

impl Work {
    /// The ones above a thread's message box.
    pub(super) fn pulls_of(&self, key: &str, branch: &str) -> Vec<Pull> {
        self.pulls.get(key).into_iter().flatten().map(|pull| {
            let mut pull = Pull { here: !pull.head.is_empty() && pull.head == branch, ..pull.clone() };
            if let Some(news) = self.pull_news.get(&pull.url) {
                (pull.busy, pull.done) = (news.busy.clone(), news.done.clone());
                if !news.problem.is_empty() { pull.problem = news.problem.clone() }
            }
            pull
        }).collect()
    }

    /// "merge", "switch", "back", "dismiss", "fix:on", "fix:off" or "forget".
    pub(super) fn pull(&mut self, key: &str, url: String, what: &str) {
        let (Some(agents), Some(root)) = (self.agents.clone(), self.root(key)) else { return };
        let Some(pull) = self.pulls.get(key).and_then(|pulls| pulls.iter().find(|pull| pull.url == url)).cloned() else { return };
        let (what, how) = what.split_once(':').unwrap_or((what, ""));
        if self.pull_news.get(&url).is_some_and(|news| !news.busy.is_empty()) { return }
        if matches!(what, "merge" | "switch" | "back") {
            self.pull_news.insert(url.clone(), News { busy: what.into(), ..News::default() });
        } else {
            self.pull_news.remove(&url);
        }
        let how = if what == "merge" { settings::read().text("prMergeMethod").to_string() } else { how.to_string() };
        let (tell, chat, what) = (self.tell.clone(), key.to_string(), what.to_string());
        tokio::spawn(async move {
            let done = agents.pull(chat, root.clone(), pull, what, how).await;
            let _ = tell.send(Event::Pulled { url, root, done });
        });
    }

    pub(super) fn pulled(&mut self, url: String, root: String, done: Result<Vec<(String, bool)>, String>) {
        match done {
            Ok(done) if done.is_empty() => drop(self.pull_news.remove(&url)),
            Ok(done) => drop(self.pull_news.insert(url, News { done, ..News::default() })),
            Err(problem) => drop(self.pull_news.insert(url, News { problem, ..News::default() })),
        }
        self.look_at_prs();
        self.ask_git(root);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watch(from: serde_json::Value) -> Watch { serde_json::from_value(from).unwrap() }

    #[test]
    fn it_says_where_a_pull_request_stands() {
        use serde_json::json;
        let open = |more: serde_json::Value| { let mut all = json!({ "state": "OPEN", "number": 7 }); all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); watch(all).stands() };
        assert_eq!(open(json!({ "checks": { "failed": 1, "pending": 2, "total": 3 } })), ("1 check failing".into(), Tone::Bad, true, false));
        assert_eq!(open(json!({ "checks": { "failed": 0, "pending": 0, "total": 3 } })), ("Ready to merge".into(), Tone::Good, true, true));
        assert_eq!(open(json!({ "conflicting": true })), ("Merge conflict".into(), Tone::Bad, false, false));
        assert_eq!(open(json!({ "reviewDecision": "REVIEW_REQUIRED" })), ("Needs review".into(), Tone::Wait, false, false));
        assert_eq!(watch(json!({ "lastError": "offline" })).stands().0, "Couldn't check");
        assert_eq!(watch(json!({})).stands().0, "Checking");
    }

    #[test]
    fn closed_ones_and_merges_you_saw_to_leave() {
        use serde_json::json;
        let url = "https://github.com/o/r/pull/41";
        assert_eq!(watch(json!({ "state": "CLOSED" })).shown(url), None);
        assert_eq!(watch(json!({ "state": "MERGED", "mergeHandled": true })).shown(url), None);
        let merged = watch(json!({ "state": "MERGED", "head": "feat", "base": "main" })).shown(url).unwrap();
        assert!(merged.merged && !merged.can_merge && merged.number == 41 && merged.head == "feat");
    }
}
