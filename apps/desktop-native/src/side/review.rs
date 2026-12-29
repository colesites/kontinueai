// Code reviews: what was found, what became of it, and what is said to the
// agent that fixes it. The engine does the reviewing (review/engine.rs).

use std::collections::BTreeMap;

use engine::device::store;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::when;

const SAVED: &str = "kontinue.reviews";
const KEPT: usize = 20;

pub const CATEGORIES: [(&str, &str); 5] = [("bug", "Bugs"), ("security", "Security"), ("performance", "Performance"), ("quality", "Code quality"), ("suggestion", "Suggestions")];
const SEVERITIES: [(&str, &str); 4] = [("critical", "Critical"), ("high", "High"), ("medium", "Medium"), ("low", "Low")];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Finding {
    pub id: String,
    pub file: String,
    pub line: Option<u32>,
    pub severity: String,
    pub category: String,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
    /// "open", "sent", "fixed" or "dismissed".
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Finding {
    pub fn rank(&self) -> usize { SEVERITIES.iter().position(|(id, _)| *id == self.severity).unwrap_or(3) }
    pub fn level(&self) -> &'static str { SEVERITIES[self.rank()].1 }
    pub fn serious(&self) -> bool { self.rank() < 2 }
    pub fn open(&self) -> bool { self.state == "open" }
    pub fn place(&self) -> String { self.line.map_or_else(|| self.file.clone(), |line| format!("{}:{line}", self.file)) }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Review {
    pub id: String,
    pub root: String,
    pub scope: Value,
    pub model_id: String,
    pub against: String,
    pub started_at: f64,
    pub finished_at: Option<f64>,
    /// "running", "done", "failed" or "stopped".
    pub state: String,
    pub activity: String,
    pub error: Option<String>,
    pub summary: String,
    pub files: u32,
    pub skipped: Vec<String>,
    pub findings: Vec<Finding>,
    pub skills: Vec<String>,
    pub tools: Vec<String>,
    pub tool_errors: Vec<String>,
    pub rejected: u32,
}

impl Review {
    pub fn new(root: &str, scope: Value, model: &str) -> Self {
        Self { id: crate::work::uuid(), root: root.into(), scope, model_id: model.into(), started_at: when::now(), state: "running".into(), activity: "Reading the changes".into(), ..Self::default() }
    }

    pub fn running(&self) -> bool { self.state == "running" }

    pub fn pull(&self) -> Option<u32> { (self.scope["kind"] == "pr").then(|| self.scope["number"].as_u64().unwrap_or_default() as u32) }

    /// The parts of a review the engine changed; what it doesn't know stays.
    pub fn patch(&mut self, patch: &Value) {
        let mut whole = serde_json::to_value(&*self).unwrap_or_default();
        if let (Some(whole), Some(patch)) = (whole.as_object_mut(), patch.as_object()) {
            whole.extend(patch.iter().map(|(key, value)| (key.clone(), value.clone())));
        }
        if let Ok(next) = serde_json::from_value(whole) {
            *self = next;
        }
    }

    pub fn found(&mut self, findings: &Value) {
        let new: Vec<Finding> = serde_json::from_value(findings.clone()).unwrap_or_default();
        self.findings.extend(new.into_iter().map(|finding| Finding { id: crate::work::uuid(), state: "open".into(), ..finding }));
        self.findings.sort_by(|a, b| a.rank().cmp(&b.rank()).then(a.file.cmp(&b.file)).then(a.line.cmp(&b.line)));
    }

    pub fn mark(&mut self, ids: &[String], state: &str) {
        self.findings.iter_mut().filter(|finding| ids.contains(&finding.id)).for_each(|finding| finding.state = state.into());
    }

    /// After looking again at fixes: the ones that hold are done, the others open.
    pub fn checked(&mut self, sent: &[Finding], checks: &Value) {
        for finding in self.findings.iter_mut().filter(|finding| finding.state == "sent") {
            let Some(check) = sent.iter().position(|one| one.id == finding.id).map(|at| &checks[at]).filter(|check| check.is_object()) else { continue };
            if check["fixed"] == true {
                (finding.state, finding.note) = ("fixed".into(), None);
            } else {
                (finding.state, finding.note) = ("open".into(), check["note"].as_str().map(Into::into));
            }
        }
    }

    pub fn title(&self) -> String {
        let text = |key: &str| self.scope[key].as_str().unwrap_or_default().to_string();
        let what = match self.scope["kind"].as_str().unwrap_or_default() {
            "staged" => "Staged changes".into(),
            "unstaged" => "Unstaged changes".into(),
            "branch" => "Everything on this branch".into(),
            "commit" => format!("Commit {}", text("sha").chars().take(7).collect::<String>()),
            "file" => text("path"),
            "pr" => return format!("#{} {}", self.scope["number"], text("title")),
            _ => "Uncommitted changes".into(),
        };
        if self.files == 0 { what } else { format!("{what}, {} file{}", self.files, if self.files == 1 { "" } else { "s" }) }
    }

    /// What goes on GitHub when you post it.
    pub fn comment(&self) -> String {
        let items: Vec<String> = self.findings.iter().filter(|one| matches!(one.state.as_str(), "open" | "sent")).map(|one| {
            let more = [one.body.as_str(), one.why.as_deref().unwrap_or_default()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ").replace('\n', " ");
            format!("- **{}: {}** (`{}`){}", one.level(), one.title, one.place(), if more.is_empty() { String::new() } else { format!("\n  {more}") })
        }).collect();
        let list = if items.is_empty() { "No problems found.".into() } else { items.join("\n") };
        [self.summary.clone(), list].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n")
    }
}

pub fn fix_prompt(findings: &[Finding]) -> String {
    let many = findings.len() > 1;
    let list: Vec<String> = findings.iter().enumerate().map(|(at, one)| {
        let parts = [
            one.body.clone(), one.why.clone().unwrap_or_default(),
            one.fix.as_ref().map(|fix| format!("Suggested: {fix}")).unwrap_or_default(),
            one.replacement.as_ref().map(|code| format!("```\n{code}\n```")).unwrap_or_default(),
            one.note.as_ref().map(|note| format!("An earlier fix didn't work: {note}")).unwrap_or_default(),
        ];
        let number = if many { format!("{}. ", at + 1) } else { String::new() };
        format!("{number}{} ({})\n{}", one.title, one.place(), parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n"))
    }).collect();
    let (what, each) = if many { (format!("these {} problems", findings.len()), "each one") } else { ("this problem".into(), "it") };
    format!("A code review found {what}. Check {each} against the code first, and look at who else uses that code. Fix what is real with the smallest change that does it, run the tests that cover it, and tell me which you left alone and why.\n\n{}", list.join("\n\n"))
}

pub fn question(finding: &Finding) -> String {
    let more = [finding.body.as_str(), finding.why.as_deref().unwrap_or_default()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    format!("About this review finding: {} ({})\n{more}\n\n", finding.title, finding.place())
}

/// The last review of each project. One that was running when the app closed is gone.
pub fn saved() -> BTreeMap<String, Review> {
    let all: BTreeMap<String, Value> = store().json(SAVED);
    all.into_iter().filter_map(|(root, review)| Some((root, serde_json::from_value::<Review>(review).ok()?))).filter(|(_, review)| !review.running()).collect()
}

pub fn save(reviews: &BTreeMap<String, Review>) {
    let mut done: Vec<(&String, &Review)> = reviews.iter().filter(|(_, review)| !review.running()).collect();
    done.sort_by(|a, b| b.1.started_at.total_cmp(&a.1.started_at));
    let kept: serde_json::Map<String, Value> = done.into_iter().take(KEPT).map(|(root, review)| (root.clone(), json!(review))).collect();
    store().set(SAVED, Value::Object(kept).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn findings_come_worst_first_and_fixes_are_checked() {
        let mut review = Review::new("/shop", json!({ "kind": "uncommitted" }), "m");
        review.found(&json!([{ "file": "b.ts", "line": 3, "severity": "low", "title": "Name" }, { "file": "a.ts", "line": 9, "severity": "critical", "title": "Leak", "fix": "Close it" }]));
        review.patch(&json!({ "summary": "Two things.", "files": 2 }));
        assert_eq!((review.findings[0].title.as_str(), review.findings.len(), review.title().as_str()), ("Leak", 2, "Uncommitted changes, 2 files"));
        let ids: Vec<String> = review.findings.iter().map(|one| one.id.clone()).collect();
        review.mark(&ids, "sent");
        let sent = review.findings.clone();
        review.checked(&sent, &json!([{ "fixed": false, "note": "Still open" }, { "fixed": true, "note": "" }]));
        assert_eq!(review.findings.iter().map(|one| one.state.as_str()).collect::<Vec<_>>(), ["open", "fixed"]);
        let prompt = fix_prompt(&review.findings[..1]);
        assert!(prompt.contains("this problem") && prompt.contains("Suggested: Close it") && prompt.contains("didn't work: Still open"));
        assert_eq!(review.comment(), "Two things.\n\n- **Critical: Leak** (`a.ts:9`)");
    }
}
