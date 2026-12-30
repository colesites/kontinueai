// Which chat opened which pull request.
//
// Only a turn that published work (`git push`, `gh pr create`, …) links
// anything, and only pull requests of its project's own repo: a chat that
// merely read or quoted a link isn't that pull request's chat.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::AppHandle;

use super::PullRequest;
use crate::{device, git_hosts, panel, schedule::now_ms};

const KEY: &str = "kode.pr-threads";
/// A merged one found by its branch counts only if it changed this recently:
/// this turn's, not an old one on a reused branch name.
const RECENT_MS: f64 = 60.0 * 60.0 * 1000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub chat_id: String,
    pub chat_title: String,
}

/// By lower-cased address.
pub type Links = BTreeMap<String, Link>;

#[derive(Debug, Deserialize)]
pub struct TurnStep {
    #[serde(default)]
    args: Map<String, Value>,
    #[serde(default)]
    result: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

// GitHub /pull/N, GitLab (any host) /-/merge_requests/N, Bitbucket /pull-requests/N.
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)https://(?:github\.com/[\w.-]+/[\w.-]+/pull/\d+|[\w.-]+/(?:[\w.-]+/)+-/merge_requests/\d+|bitbucket\.org/[\w.-]+/[\w.-]+/pull-requests/\d+)").unwrap()
});
static SHIPS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bgit\s+push\b|\bgh\s+pr\s+(?:create|merge|ready|edit|reopen)\b|\bglab\s+mr\b").unwrap());
static REPO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^https://([^/]+)/(.+?)/(?:pull|-/merge_requests|pull-requests)/\d+").unwrap());

static CHANGING: Mutex<()> = Mutex::new(());

pub fn read() -> Links {
    device::store().json(KEY)
}

fn change(app: &AppHandle, change: impl FnOnce(&mut Links) -> bool) {
    let _one = CHANGING.lock().unwrap();
    let mut links = read();
    if change(&mut links) {
        device::put(app, KEY, serde_json::to_string(&links).ok());
    }
}

/// "host/owner/repo" for a remote (https, ssh or scp-style).
pub fn repo_of_remote(remote: &str) -> Option<String> {
    git_hosts::parse_remote(remote).map(|(host, path)| format!("{host}/{path}").to_lowercase())
}

/// "host/owner/repo" for a pull request's address.
pub fn repo_of_pr(url: &str) -> Option<String> {
    REPO.captures(url).map(|found| format!("{}/{}", &found[1], &found[2]).to_lowercase())
}

/// The command a step ran, not its output: printed text can mention `git push`.
fn command(step: &TurnStep) -> &str {
    step.args.get("command").and_then(Value::as_str).or(step.description.as_deref()).unwrap_or_default()
}

/// The parts of a turn whose links are its own; None when nothing was published.
fn published(steps: &[TurnStep], reply: &str) -> Option<String> {
    let shipped: Vec<&TurnStep> = steps.iter().filter(|step| SHIPS.is_match(command(step))).collect();
    if shipped.is_empty() {
        return None;
    }
    let mut text = reply.to_string();
    for step in shipped {
        let args = Value::Object(step.args.clone()).to_string();
        for part in [step.description.as_deref().unwrap_or_default(), &args, step.result.as_deref().unwrap_or_default()] {
            text.push('\n');
            text.push_str(part);
        }
    }
    Some(text)
}

fn addresses(text: &str, repo: &str) -> Vec<String> {
    ADDRESS.find_iter(text).map(|found| found.as_str().to_lowercase()).filter(|url| repo_of_pr(url).as_deref() == Some(repo)).collect()
}

/// The branch's own pull request: a push to a branch that has one prints no address.
fn of_branch<'a>(prs: &'a [PullRequest], branch: &str, now: f64) -> Option<&'a PullRequest> {
    let recent = |pr: &PullRequest| chrono::DateTime::parse_from_rfc3339(&pr.updated_at).is_ok_and(|at| now - (at.timestamp_millis() as f64) < RECENT_MS);
    let mine = || prs.iter().filter(|pr| pr.head_ref_name == branch);
    mine().find(|pr| pr.state == "OPEN").or_else(|| mine().find(|pr| pr.state == "MERGED" && recent(pr)))
}

/// The first chat to publish one keeps it.
fn record(app: &AppHandle, link: &Link, urls: Vec<String>) {
    change(app, |links| {
        let before = links.len();
        for url in urls {
            links.entry(url).or_insert_with(|| link.clone());
        }
        links.len() > before
    });
}

/// Link the pull requests a finished turn opened or pushed to, whichever agent ran it.
#[tauri::command]
pub async fn pr_link_turn(app: AppHandle, link: Link, root: String, steps: Vec<TurnStep>, reply: String) -> Result<(), String> {
    let Some(text) = published(&steps, &reply) else { return Ok(()) };
    let folder = root.clone();
    let status = tauri::async_runtime::spawn_blocking(move || panel::panel_git_status(folder)).await.map_err(|error| error.to_string())??;
    let Some(repo) = status.remote_url.as_deref().and_then(repo_of_remote) else { return Ok(()) };
    record(&app, &link, addresses(&text, &repo));
    let Some(branch) = status.branch else { return Ok(()) };
    // No GitHub CLI or not signed in: nothing more to find.
    let Ok(Value::Array(prs)) = panel::panel_pr_list(root, Some("all".into())).await else { return Ok(()) };
    let prs: Vec<PullRequest> = prs.into_iter().filter_map(|pr| serde_json::from_value(pr).ok()).collect();
    if let Some(pr) = of_branch(&prs, &branch, now_ms()) {
        record(&app, &link, vec![pr.url.to_lowercase()]);
    }
    Ok(())
}

/// "Not this chat's": forget the link.
#[tauri::command(async)]
pub fn pr_unlink(app: AppHandle, url: String) {
    change(&app, |links| links.remove(&url.to_lowercase()).is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(command: &str, result: &str) -> TurnStep {
        serde_json::from_value(json!({ "args": { "command": command }, "result": result })).unwrap()
    }

    #[test]
    fn an_address_printed_after_the_pushs_own_output_is_found() {
        let noise = "remote: Resolving deltas: 100% (3/3)\n".repeat(40);
        let steps = [step("git push -u origin feat/a && gh pr create --fill", &format!("{noise}https://github.com/O/r/pull/41\n"))];
        assert_eq!(addresses(&published(&steps, "").unwrap(), "github.com/o/r"), ["https://github.com/o/r/pull/41"]);
    }

    #[test]
    fn links_that_were_only_read_or_belong_elsewhere_are_not_the_chats() {
        let read = [step("cat notes.md", "git push\nhttps://github.com/o/r/pull/50"), step("git status", "clean")];
        assert_eq!(published(&read, "Look at https://github.com/o/r/pull/50"), None);
        let other = [step("git push && gh pr create --fill", "https://github.com/other/repo/pull/7")];
        assert!(addresses(&published(&other, "").unwrap(), "github.com/o/r").is_empty());
    }

    #[test]
    fn addresses_on_every_host_are_known() {
        for (url, repo) in [
            ("https://github.com/Owner/Repo/pull/12", "github.com/owner/repo"),
            ("https://gitlab.com/g/sub/r/-/merge_requests/7", "gitlab.com/g/sub/r"),
            ("https://bitbucket.org/w/r/pull-requests/3", "bitbucket.org/w/r"),
            ("https://git.acme.dev/team/app/-/merge_requests/2", "git.acme.dev/team/app"),
        ] {
            assert_eq!(addresses(&format!("Opened {url}."), repo), [url.to_lowercase()]);
        }
    }

    #[test]
    fn a_branch_finds_its_open_or_just_merged_pull_request() {
        let pr = |number: u32, state: &str, at: &str| -> PullRequest {
            serde_json::from_value(json!({ "number": number, "title": "t", "url": "u", "state": state, "headRefName": "feat", "baseRefName": "main", "updatedAt": at })).unwrap()
        };
        let now = chrono::DateTime::parse_from_rfc3339("2026-11-10T10:30:00Z").unwrap().timestamp_millis() as f64;
        let (old, fresh, open) = (pr(1, "MERGED", "2020-01-01T00:00:00Z"), pr(2, "MERGED", "2026-11-10T10:00:00Z"), pr(3, "OPEN", "2020-01-01T00:00:00Z"));
        let found = |prs: &[PullRequest], branch: &str| of_branch(prs, branch, now).map(|pr| pr.number);
        assert_eq!(found(&[old.clone()], "feat"), None);
        assert_eq!(found(&[old.clone(), fresh.clone()], "feat"), Some(2));
        assert_eq!(found(&[old, fresh, open.clone()], "feat"), Some(3));
        assert_eq!(found(&[open], "main"), None);
    }

    #[test]
    fn remotes_and_addresses_name_the_same_repo() {
        for remote in ["git@github.com:Colesites/Kontinueai.git", "https://github.com/colesites/kontinueai"] {
            assert_eq!(repo_of_remote(remote).as_deref(), Some("github.com/colesites/kontinueai"));
        }
        assert_eq!(repo_of_remote("ssh://git@gitlab.com/group/sub/repo.git").as_deref(), Some("gitlab.com/group/sub/repo"));
        assert_eq!(repo_of_pr("https://github.com/colesites/kontinueai/pull/22").as_deref(), Some("github.com/colesites/kontinueai"));
        assert_eq!(repo_of_pr("https://gitlab.com/group/sub/repo/-/merge_requests/4").as_deref(), Some("gitlab.com/group/sub/repo"));
        assert_eq!(repo_of_pr("https://bitbucket.org/ws/repo/pull-requests/9").as_deref(), Some("bitbucket.org/ws/repo"));
    }
}
