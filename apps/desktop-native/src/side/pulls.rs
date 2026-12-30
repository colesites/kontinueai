// Pull requests as GitHub's own tool lists them, and what each one waits for.

use serde::Deserialize;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Check {
    #[serde(rename = "__typename")]
    pub kind: String,
    pub name: Option<String>,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub context: Option<String>,
    pub state: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CheckState { Failed, Running, Passed }

impl Check {
    pub fn state(&self) -> CheckState {
        if self.kind == "CheckRun" {
            return match (self.status.as_deref(), self.conclusion.as_deref()) {
                (Some("COMPLETED"), Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) => CheckState::Passed,
                (Some("COMPLETED"), _) => CheckState::Failed,
                _ => CheckState::Running,
            };
        }
        match self.state.as_deref() {
            Some("SUCCESS") => CheckState::Passed,
            Some("PENDING" | "EXPECTED") => CheckState::Running,
            _ => CheckState::Failed,
        }
    }

    pub fn title(&self) -> &str {
        self.name.as_deref().or(self.context.as_deref()).filter(|name| !name.is_empty()).unwrap_or("check")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pull {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: String,
    pub is_draft: bool,
    pub head_ref_name: String,
    pub base_ref_name: String,
    pub updated_at: String,
    pub review_decision: Option<String>,
    pub mergeable: String,
    pub merge_state_status: String,
    pub status_check_rollup: Option<Vec<Check>>,
    pub additions: i32,
    pub deletions: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Comment { pub author: String, pub body: String, pub path: Option<String>, pub line: Option<i64> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone { Good, Wait, Bad, Quiet }

impl Pull {
    pub fn live(&self) -> bool { self.state == "OPEN" }

    pub fn checks(&self) -> Vec<(&str, CheckState)> {
        let mut checks: Vec<_> = self.status_check_rollup.iter().flatten().map(|check| (check.title(), check.state())).collect();
        checks.sort_by_key(|(_, state)| *state);
        checks
    }

    fn any(&self, state: CheckState) -> bool { self.status_check_rollup.iter().flatten().any(|check| check.state() == state) }

    /// What it waits for; the ones you can finish come first.
    pub fn ready(&self) -> (u8, &'static str, Tone) {
        let decision = self.review_decision.as_deref().unwrap_or_default();
        match self.state.as_str() {
            "MERGED" => (8, "Merged", Tone::Quiet),
            "CLOSED" => (9, "Closed", Tone::Quiet),
            _ if self.is_draft => (7, "Draft", Tone::Quiet),
            _ if self.mergeable == "CONFLICTING" => (6, "Conflicts", Tone::Bad),
            _ if self.any(CheckState::Failed) => (5, "Checks failing", Tone::Bad),
            _ if decision == "CHANGES_REQUESTED" => (4, "Changes requested", Tone::Bad),
            _ if self.any(CheckState::Running) => (2, "Checks running", Tone::Wait),
            _ if decision == "REVIEW_REQUIRED" => (3, "Needs review", Tone::Wait),
            _ if self.merge_state_status == "BLOCKED" => (3, "Blocked", Tone::Wait),
            _ => (0, "Ready to merge", Tone::Good),
        }
    }

    /// Something an agent could put right.
    pub fn needs_work(&self) -> bool {
        self.live() && (self.any(CheckState::Failed) || self.mergeable == "CONFLICTING" || self.review_decision.as_deref() == Some("CHANGES_REQUESTED"))
    }

    pub fn failing(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.checks().into_iter().filter(|(_, state)| *state == CheckState::Failed).map(|(name, _)| name).collect();
        names.sort();
        names.dedup();
        names
    }
}

pub fn sort(pulls: &mut [Pull]) {
    pulls.sort_by(|a, b| a.ready().0.cmp(&b.ready().0).then(b.updated_at.cmp(&a.updated_at)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pull(more: serde_json::Value) -> Pull {
        let mut whole = json!({ "number": 1, "state": "OPEN", "mergeable": "MERGEABLE", "updatedAt": "2026-01-01" });
        whole.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(whole).unwrap()
    }

    #[test]
    fn says_what_a_pull_request_waits_for() {
        let failed = json!([{ "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE" }, { "__typename": "StatusContext", "context": "deploy", "state": "SUCCESS" }]);
        let mut all = vec![
            pull(json!({ "number": 1, "state": "MERGED" })),
            pull(json!({ "number": 2, "statusCheckRollup": failed })),
            pull(json!({ "number": 3, "reviewDecision": "REVIEW_REQUIRED" })),
            pull(json!({ "number": 4 })),
            pull(json!({ "number": 5, "updatedAt": "2026-02-01" })),
        ];
        sort(&mut all);
        assert_eq!(all.iter().map(|one| (one.number, one.ready().1)).collect::<Vec<_>>(), [(5, "Ready to merge"), (4, "Ready to merge"), (3, "Needs review"), (2, "Checks failing"), (1, "Merged")]);
        assert_eq!((all[3].needs_work(), all[3].failing(), all[4].needs_work()), (true, vec!["test"], false));
    }
}
