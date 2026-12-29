// Pull requests your chats opened: which chat each belongs to (links.rs), and
// watching them for failures, comments and merges (watch.rs).

pub mod links;
pub mod watch;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    #[serde(rename = "__typename")]
    kind: String,
    name: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
    context: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Outcome {
    Passed,
    Failed,
    Pending,
}

impl Check {
    fn outcome(&self) -> Outcome {
        if self.kind == "CheckRun" {
            return match (self.status.as_deref(), self.conclusion.as_deref()) {
                (Some("COMPLETED"), Some("SUCCESS" | "NEUTRAL" | "SKIPPED")) => Outcome::Passed,
                (Some("COMPLETED"), _) => Outcome::Failed,
                _ => Outcome::Pending,
            };
        }
        match self.state.as_deref() {
            Some("SUCCESS") => Outcome::Passed,
            Some("PENDING" | "EXPECTED") => Outcome::Pending,
            _ => Outcome::Failed,
        }
    }

    fn label(&self) -> String {
        let (name, unnamed) = if self.kind == "CheckRun" { (&self.name, "check") } else { (&self.context, "status") };
        name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| unnamed.into())
    }
}

/// A pull request as the panel's commands answer with it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: String,
    #[serde(default)]
    pub is_draft: bool,
    pub head_ref_name: String,
    pub base_ref_name: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub review_decision: Option<String>,
    #[serde(default)]
    pub mergeable: String,
    #[serde(default)]
    pub merge_state_status: String,
    #[serde(default)]
    pub status_check_rollup: Option<Vec<Check>>,
}

impl PullRequest {
    fn checks(&self) -> &[Check] {
        self.status_check_rollup.as_deref().unwrap_or_default()
    }

    /// Names of the checks that finished and failed.
    fn failing(&self) -> Vec<String> {
        let mut names: Vec<String> = self.checks().iter().filter(|check| check.outcome() == Outcome::Failed).map(Check::label).collect();
        names.sort();
        names.dedup();
        names
    }
}
