// Settings → Storage: remove worktrees Kode no longer needs, and old saved
// attachments. Runs a minute after launch, every six hours, and from "Delete
// now". Branches always stay; worktrees with local changes stay unless
// "Keep worktrees with local changes" says otherwise.

use std::path::Path;
use std::time::Duration;

use serde::Serialize;
use serde_json::json;
use tauri::AppHandle;

use crate::desk::{self, Chat, Folder, Workspace};
use crate::device::settings::{self, Settings};
use crate::prs::{links, watch};
use crate::schedule::now_ms;
use crate::settings_info::{self, CleanResult, WorktreeInfo};
use crate::{device, panel};

const LAST_RUN: &str = "kode.cleanup.last-run";
const DAY_MS: f64 = 86_400_000.0;
const FIRST_AFTER: f64 = 60_000.0;
const EVERY: f64 = 6.0 * 3_600_000.0;

#[derive(Debug, Serialize)]
pub struct Entry {
    path: String,
    branch: String,
    reason: String,
    bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Run {
    at: f64,
    removed: Vec<Entry>,
    kept: Vec<Entry>,
    attachments: CleanResult,
    errors: Vec<String>,
}

fn looks_at_worktrees(settings: &Settings) -> bool {
    settings.number("cleanupInactiveDays") > 0.0 || ["cleanupDeletedThreads", "cleanupMerged", "cleanupUnchanged"].iter().any(|rule| settings.flag(rule))
}

fn enabled(settings: &Settings) -> bool {
    looks_at_worktrees(settings) || settings.number("cleanupAttachmentsDays") > 0.0
}

/// Windows writes one folder in more than one way: `C:/App`, `c:\app`.
fn is_in(path: &str, tree: &str) -> bool {
    if cfg!(windows) { Path::new(&path.to_lowercase()).starts_with(tree.to_lowercase()) } else { Path::new(path).starts_with(tree) }
}

fn folders_in<'a>(workspace: &'a Workspace, tree: &str) -> Vec<&'a Folder> {
    workspace.folders.iter().filter(|folder| is_in(&folder.path, tree)).collect()
}

fn chats_in<'a>(workspace: &'a Workspace, tree: &str) -> Vec<&'a Chat> {
    let folders = folders_in(workspace, tree);
    workspace.chats.iter().filter(|chat| folders.iter().any(|folder| Some(&folder.id) == chat.project_id.as_ref())).collect()
}

/// Why a worktree should go; None leaves it.
fn why(tree: &WorktreeInfo, chats: &[&Chat], merged: bool, settings: &Settings, now: f64) -> Option<String> {
    if settings.flag("cleanupDeletedThreads") && chats.is_empty() {
        return Some("No thread uses it".into());
    }
    if settings.flag("cleanupMerged") && merged {
        return Some("Pull request merged".into());
    }
    if settings.flag("cleanupUnchanged") && tree.ahead == Some(0) && tree.changes == 0 {
        return Some(format!("No commits beyond {}", tree.default_branch.as_deref().unwrap_or("the default branch")));
    }
    let days = settings.number("cleanupInactiveDays");
    let last = chats.iter().map(|chat| chat.updated_at).fold(tree.modified as f64 * 1000.0, f64::max);
    (days > 0.0 && now - last > days * DAY_MS).then(|| format!("Inactive for {days}+ days"))
}

fn count(n: u32, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

/// Work in it that would be lost.
fn unsaved(tree: &WorktreeInfo, settings: &Settings) -> Option<String> {
    let keep = settings.text("cleanupKeep");
    let unpushed = tree.unpushed.unwrap_or(0);
    if keep == "none" {
        None
    } else if tree.changes > 0 {
        Some(count(tree.changes, "uncommitted change"))
    } else {
        (keep == "unpushed" && unpushed > 0).then(|| count(unpushed, "unpushed commit"))
    }
}

/// Its own branch's pull request merged, not one on a branch of the same name elsewhere.
fn is_merged(tree: &WorktreeInfo, merged: &[(String, String)]) -> bool {
    let mut same_name = merged.iter().filter(|(branch, _)| *branch == tree.branch).peekable();
    if same_name.peek().is_none() {
        return false;
    }
    let repo = panel::remote_url(&tree.path).as_deref().and_then(links::repo_of_remote);
    repo.is_some() && same_name.any(|(_, url)| links::repo_of_pr(url) == repo)
}

/// Err when the window can't say which threads there are: nothing is removed on a guess.
async fn clean(app: &AppHandle) -> Result<Run, String> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let settings = settings::read();
    let now = now_ms();
    let mut workspace = desk::workspace().await?;
    let mut run = Run { at: now, removed: Vec::new(), kept: Vec::new(), attachments: CleanResult { removed: 0, bytes: 0 }, errors: Vec::new() };
    let location = Some(settings.text("worktreeLocation").trim().to_string()).filter(|path| !path.is_empty());

    if looks_at_worktrees(&settings) {
        let merged = watch::merged();
        for tree in settings_info::settings_list_worktrees(location.clone()).await? {
            let merged = is_merged(&tree, &merged);
            if why(&tree, &chats_in(&workspace, &tree.path), merged, &settings, now).is_none() {
                continue;
            }
            // Measuring and removing take a while: look again right before.
            workspace = desk::workspace().await?;
            let chats = chats_in(&workspace, &tree.path);
            let Some(reason) = why(&tree, &chats, merged, &settings, now) else { continue };
            let entry = |reason: String| Entry { path: tree.path.clone(), branch: tree.branch.clone(), reason, bytes: tree.bytes };
            if chats.iter().any(|chat| chat.busy) {
                run.kept.push(entry("A thread in it is open or running".into()));
            } else if let Some(work) = unsaved(&tree, &settings) {
                run.kept.push(entry(work));
            } else if let Err(error) = settings_info::settings_remove_worktree(tree.path.clone(), tree.changes > 0, location.clone()).await {
                run.errors.push(format!("{}: {error}", tree.branch));
            } else {
                run.removed.push(entry(reason));
                let folders: Vec<&String> = folders_in(&workspace, &tree.path).into_iter().map(|folder| &folder.id).collect();
                if chats.is_empty() && !folders.is_empty() {
                    let _ = desk::ask("removeFolders", json!({ "ids": folders })).await;
                }
            }
        }
    }

    let days = settings.number("cleanupAttachmentsDays");
    if days > 0.0 {
        let roots = workspace.folders.iter().map(|folder| folder.path.clone()).filter(|path| !path.is_empty()).collect();
        match settings_info::settings_clean_attachments(roots, days as u32).await {
            Ok(cleaned) => run.attachments = cleaned,
            Err(error) => run.errors.push(error),
        }
    }
    device::put(app, LAST_RUN, serde_json::to_string(&run).ok());
    Ok(run)
}

/// "Delete now".
#[tauri::command]
pub async fn cleanup_run(app: AppHandle) -> Result<Run, String> {
    clean(&app).await
}

pub async fn watch(app: AppHandle) {
    let mut next: Option<f64> = None;
    loop {
        let now = now_ms();
        if !enabled(&settings::read()) {
            next = None;
        } else if now >= *next.get_or_insert(now + FIRST_AFTER) {
            let done = desk::is_open() && clean(&app).await.is_ok();
            next = Some(now_ms() + if done { EVERY } else { FIRST_AFTER });
        }
        tokio::time::sleep(Duration::from_secs(20)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn tree() -> WorktreeInfo {
        WorktreeInfo {
            path: "/w/app/feat".into(),
            repo: "app".into(),
            branch: "feat".into(),
            bytes: 1,
            changes: 0,
            modified: 0,
            ahead: Some(2),
            unpushed: Some(1),
            default_branch: Some("origin/main".into()),
        }
    }

    fn workspace() -> Workspace {
        serde_json::from_value(json!({
            "folders": [{ "id": "in", "path": "/w/app/feat/web" }, { "id": "beside", "path": "/w/app/feature" }],
            "chats": [
                { "id": "1", "title": "a", "projectId": "in", "updatedAt": 5.0 * DAY_MS, "busy": false },
                { "id": "2", "title": "b", "projectId": "beside", "updatedAt": 1, "busy": true },
                { "id": "3", "title": "c", "projectId": null, "updatedAt": 1, "busy": true },
            ],
        }))
        .unwrap()
    }

    fn reason(tree: &WorktreeInfo, chats: &[&Chat], merged: bool, rules: Value) -> Option<String> {
        why(tree, chats, merged, &settings::from(rules), 10.0 * DAY_MS)
    }

    #[test]
    fn a_worktrees_threads_are_the_ones_in_its_own_folder() {
        let workspace = workspace();
        assert_eq!(chats_in(&workspace, "/w/app/feat").iter().map(|chat| chat.id.as_str()).collect::<Vec<_>>(), ["1"]);
    }

    #[test]
    fn each_rule_matches_only_what_it_says() {
        let workspace = workspace();
        let used = chats_in(&workspace, "/w/app/feat");
        assert_eq!(reason(&tree(), &[], true, json!({})), None);
        assert!(reason(&tree(), &[], false, json!({ "cleanupDeletedThreads": true })).is_some());
        assert_eq!(reason(&tree(), &used, false, json!({ "cleanupDeletedThreads": true, "cleanupMerged": true, "cleanupUnchanged": true })), None);
        assert!(reason(&tree(), &used, true, json!({ "cleanupMerged": true })).is_some());
        let unchanged = WorktreeInfo { ahead: Some(0), ..tree() };
        assert_eq!(reason(&unchanged, &used, false, json!({ "cleanupUnchanged": true })).as_deref(), Some("No commits beyond origin/main"));
        assert_eq!(reason(&WorktreeInfo { ahead: None, ..tree() }, &used, false, json!({ "cleanupUnchanged": true })), None);
        // Its thread was last used 5 days ago.
        assert!(reason(&tree(), &used, false, json!({ "cleanupInactiveDays": 3 })).is_some());
        assert_eq!(reason(&tree(), &used, false, json!({ "cleanupInactiveDays": 7 })), None);
    }

    #[test]
    fn local_work_is_kept_as_you_asked() {
        let kept = |tree: &WorktreeInfo, keep: &str| unsaved(tree, &settings::from(json!({ "cleanupKeep": keep })));
        let edited = WorktreeInfo { changes: 1, ..tree() };
        assert_eq!(kept(&edited, "uncommitted").as_deref(), Some("1 uncommitted change"));
        assert_eq!(kept(&edited, "none"), None);
        assert_eq!(kept(&tree(), "uncommitted"), None);
        assert_eq!(kept(&tree(), "unpushed").as_deref(), Some("1 unpushed commit"));
    }
}
