// Backend for the right-hand workspace panel: git status/diff for the
// Overview and Changes tabs, and interactive terminals (real PTYs) for the
// Terminal tab. All commands are scoped to a project root the user opened.

use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::ipc::Channel;

// ---------------------------------------------------------------------------
// Pull requests (GitHub CLI)
// ---------------------------------------------------------------------------

/// Run `gh` in the project with the user's login PATH. Async so network calls
/// don't block the window. Returns stdout, or a readable error.
/// Longest a `gh` call may take. A stalled network used to hang the call
/// forever, and the PR watcher (which waits for the previous check) stopped.
const GH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

async fn gh(root: &str, args: &[&str]) -> Result<String, String> {
    let run = crate::system::async_command(crate::cli_agents::program_path("gh"))
        .args(args)
        .current_dir(root)
        .env("PATH", crate::cli_agents::login_path())
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let output = tokio::time::timeout(GH_TIMEOUT, run)
        .await
        .map_err(|_| "GitHub didn't answer in time. Check your connection; Kode tries again shortly.".to_string())?
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "GitHub CLI isn't installed. Install it (brew install gh), then run `gh auth login`.".to_string()
            } else {
                format!("Could not run gh: {error}")
            }
        })?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.contains("gh auth login") || stderr.contains("not logged") {
        return Err("GitHub CLI isn't signed in. Run `gh auth login` in a terminal.".into());
    }
    if stderr.contains("none of the git remotes") || stderr.contains("no git remotes") {
        return Err("This project has no GitHub remote.".into());
    }
    Err(if stderr.is_empty() { format!("gh exited with {}", output.status) } else { stderr })
}

/// GitLab / Bitbucket remotes go through their APIs; GitHub (and unknown
/// hosts, which may be GitHub Enterprise) stay on `gh`.
fn other_host(root: &str) -> Option<crate::git_hosts::GitRemote> {
    crate::git_hosts::remote_for(root).filter(|r| r.kind == "gitlab" || r.kind == "bitbucket")
}

const PR_FIELDS: &str = "number,title,url,state,isDraft,author,headRefName,baseRefName,updatedAt,reviewDecision,mergeable,mergeStateStatus,statusCheckRollup,additions,deletions,latestReviews,reviewRequests,labels";

/// Pull requests for the project's GitHub repo. `state`: "open" | "all".
#[tauri::command]
pub async fn panel_pr_list(root: String, state: Option<String>) -> Result<serde_json::Value, String> {
    let state = match state.as_deref() {
        Some("all") => "all",
        _ => "open",
    };
    if let Some(remote) = other_host(&root) {
        return crate::git_hosts::list(&remote, state).await;
    }
    let out = gh(&root, &["pr", "list", "--state", state, "--limit", "50", "--json", PR_FIELDS]).await?;
    serde_json::from_str(&out).map_err(|error| format!("Couldn't read gh output: {error}"))
}

/// Issues of the project's GitHub repo, newest activity first. `state`: "open" | "all".
#[tauri::command]
pub async fn panel_issue_list(root: String, state: Option<String>) -> Result<serde_json::Value, String> {
    if other_host(&root).is_some() {
        return Err("Issues are read from GitHub projects only.".into());
    }
    let state = if state.as_deref() == Some("all") { "all" } else { "open" };
    let fields = "number,title,url,state,author,assignees,labels,updatedAt,comments,body";
    let out = gh(&root, &["issue", "list", "--state", state, "--limit", "50", "--json", fields]).await?;
    serde_json::from_str(&out).map_err(|error| format!("Couldn't read gh output: {error}"))
}

/// Opens an issue and returns its URL.
#[tauri::command]
pub async fn panel_issue_create(root: String, title: String, body: String) -> Result<String, String> {
    if title.trim().is_empty() {
        return Err("Give the issue a title.".into());
    }
    let out = gh(&root, &["issue", "create", "--title", title.trim(), "--body", &body]).await?;
    Ok(out.lines().rev().find(|line| line.starts_with("http")).unwrap_or_default().trim().to_string())
}

/// One pull request by URL, wherever it sits in the repo's history (the PR
/// watcher used to find it in the newest 50 and lost older ones).
#[tauri::command]
pub async fn panel_pr_view(root: String, url: String) -> Result<serde_json::Value, String> {
    if let Some(remote) = other_host(&root) {
        let all = crate::git_hosts::list(&remote, "all").await?;
        let wanted = url.to_lowercase();
        return all
            .as_array()
            .and_then(|items| {
                items.iter().find(|item| {
                    item.get("url").and_then(|u| u.as_str()).map(|u| u.to_lowercase()) == Some(wanted.clone())
                })
            })
            .cloned()
            .ok_or_else(|| "That pull request wasn't found.".to_string());
    }
    let out = gh(&root, &["pr", "view", &url, "--json", PR_FIELDS]).await?;
    serde_json::from_str(&out).map_err(|error| format!("Couldn't read gh output: {error}"))
}

/// Merge a PR. `method`: "squash" | "merge" | "rebase".
#[tauri::command]
pub async fn panel_pr_merge(root: String, number: u32, method: String) -> Result<(), String> {
    let flag = match method.as_str() {
        "merge" => "--merge",
        "rebase" => "--rebase",
        _ => "--squash",
    };
    if let Some(remote) = other_host(&root) {
        return crate::git_hosts::merge(&remote, number, &method).await;
    }
    let number = number.to_string();
    gh(&root, &["pr", "merge", &number, flag]).await.map(|_| ())
}

/// Review a PR. `action`: "approve" | "request_changes" | "comment".
#[tauri::command]
pub async fn panel_pr_review(
    root: String,
    number: u32,
    action: String,
    body: Option<String>,
) -> Result<(), String> {
    let flag = match action.as_str() {
        "approve" => "--approve",
        "request_changes" => "--request-changes",
        _ => "--comment",
    };
    if let Some(remote) = other_host(&root) {
        return crate::git_hosts::review(&remote, number, &action, body.as_deref().unwrap_or("")).await;
    }
    let number = number.to_string();
    let body = body.unwrap_or_default();
    let mut args = vec!["pr", "review", number.as_str(), flag];
    if !body.trim().is_empty() {
        args.push("--body");
        args.push(body.as_str());
    }
    gh(&root, &args).await.map(|_| ())
}

// ---------------------------------------------------------------------------
// Git
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    path: String,
    /// "modified" | "added" | "deleted" | "renamed" | "untracked"
    status: String,
    additions: u32,
    deletions: u32,
    /// In the index, in the working tree, or (partly staged) both.
    staged: bool,
    unstaged: bool,
    /// Where a renamed file was.
    #[serde(skip_serializing_if = "Option::is_none")]
    old_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    is_repo: bool,
    branch: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    files: Vec<GitFileChange>,
    additions: u32,
    deletions: u32,
    /// `origin` remote URL, if any (used for "Create PR").
    remote_url: Option<String>,
}

fn git(root: &str, args: &[&str]) -> Result<std::process::Output, String> {
    crate::system::command("git")
        .arg("-C")
        .arg(root)
        // File names with accents come back as written, not as escapes.
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| format!("Could not run git: {error}"))
}

fn stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn count_lines(path: &Path) -> u32 {
    // Untracked files count as all-added. Skip big or binary files.
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() && meta.len() <= 2_000_000 => {}
        _ => return 0,
    }
    std::fs::read(path)
        .ok()
        .filter(|bytes| !bytes.contains(&0))
        .map(|bytes| bytes.iter().filter(|b| **b == b'\n').count() as u32)
        .unwrap_or(0)
}

#[tauri::command(async)]
pub fn panel_git_status(root: String) -> Result<GitStatus, String> {
    let empty = GitStatus {
        is_repo: false,
        branch: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        files: Vec::new(),
        additions: 0,
        deletions: 0,
        remote_url: None,
    };
    let inside = git(&root, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return Ok(empty);
    }

    // Git prints paths relative to the repo's top level. Limit status to the
    // project folder and strip its prefix so every path is relative to `root`
    // (the project may be a subfolder of a larger repo).
    let prefix = stdout(&git(&root, &["rev-parse", "--show-prefix"])?)
        .trim()
        .to_string();
    let status = git(&root, &["status", "--porcelain=v1", "-b", "-uall", "--", "."])?;
    let mut branch = None;
    let mut upstream = None;
    let (mut ahead, mut behind) = (0u32, 0u32);
    let mut files: Vec<GitFileChange> = Vec::new();

    for line in stdout(&status).lines() {
        if let Some(header) = line.strip_prefix("## ") {
            // "main...origin/main [ahead 1, behind 2]" or "No commits yet on main"
            let (names, tracking) = match header.split_once(" [") {
                Some((names, rest)) => (names, Some(rest.trim_end_matches(']'))),
                None => (header, None),
            };
            let names = names.trim_start_matches("No commits yet on ");
            match names.split_once("...") {
                Some((local, remote)) => {
                    branch = Some(local.to_string());
                    upstream = Some(remote.to_string());
                }
                None => branch = Some(names.to_string()),
            }
            if let Some(tracking) = tracking {
                for part in tracking.split(", ") {
                    if let Some(n) = part.strip_prefix("ahead ") {
                        ahead = n.parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix("behind ") {
                        behind = n.parse().unwrap_or(0);
                    }
                }
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let code = &line[..2];
        let mut path = line[3..].to_string();
        let mut old_path = None;
        if let Some((from, to)) = path.clone().split_once(" -> ") {
            let from = from.trim_matches('"');
            old_path = Some(from.strip_prefix(prefix.as_str()).unwrap_or(from).to_string());
            path = to.to_string();
        }
        let path = path.trim_matches('"');
        let path = path.strip_prefix(prefix.as_str()).unwrap_or(path).to_string();
        let status = match code {
            "??" => "untracked",
            c if c.contains('D') => "deleted",
            c if c.contains('R') => "renamed",
            c if c.contains('A') => "added",
            _ => "modified",
        };
        files.push(GitFileChange {
            path,
            status: status.to_string(),
            additions: 0,
            deletions: 0,
            staged: !matches!(&code[..1], " " | "?"),
            unstaged: &code[1..] != " ",
            old_path,
        });
    }

    // Line counts against HEAD (staged + unstaged). Fails before the first
    // commit, in which case counts stay at zero.
    if let Ok(numstat) = git(&root, &["diff", "--numstat", "--relative", "HEAD"]) {
        for line in stdout(&numstat).lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(add), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let path = path.rsplit(" => ").next().unwrap_or(path).trim_end_matches('}');
            if let Some(file) = files.iter_mut().find(|f| f.path == path) {
                file.additions = add.parse().unwrap_or(0);
                file.deletions = del.parse().unwrap_or(0);
            }
        }
    }
    for file in files.iter_mut().filter(|f| f.status == "untracked") {
        file.additions = count_lines(&Path::new(&root).join(&file.path));
    }

    let additions = files.iter().map(|f| f.additions).sum();
    let deletions = files.iter().map(|f| f.deletions).sum();
    let remote_url = git(&root, &["remote", "get-url", "origin"])
        .ok()
        .filter(|o| o.status.success())
        .map(|o| stdout(&o).trim().to_string())
        .filter(|u| !u.is_empty());
    Ok(GitStatus {
        is_repo: true,
        branch,
        upstream,
        ahead,
        behind,
        files,
        additions,
        deletions,
        remote_url,
    })
}

/// Unified diff for one file against HEAD. Untracked files diff against an
/// empty file so they show as fully added.
#[tauri::command(async)]
pub fn panel_git_diff(
    root: String,
    path: String,
    untracked: bool,
    ignore_whitespace: Option<bool>,
) -> Result<String, String> {
    if path.contains("..") {
        return Err("Invalid path".to_string());
    }
    // Settings → General → Hide whitespace changes.
    let ws: &[&str] = if ignore_whitespace.unwrap_or(false) { &["-w"] } else { &[] };
    let with = |args: &[&str]| -> Vec<String> {
        let mut out: Vec<String> = vec!["diff".into(), "--no-color".into()];
        out.extend(ws.iter().map(|s| s.to_string()));
        out.extend(args.iter().map(|s| s.to_string()));
        out
    };
    let run = |args: Vec<String>| {
        let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        git(&root, &refs)
    };
    let output = if untracked {
        run(with(&["--no-index", "--", "/dev/null", &path]))?
    } else {
        let head = run(with(&["HEAD", "--", &path]))?;
        if head.status.success() {
            head
        } else {
            // No commits yet: show the staged version.
            run(with(&["--cached", "--", &path]))?
        }
    };
    // `--no-index` exits 1 when files differ, which is the normal case.
    Ok(stdout(&output))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranches {
    is_repo: bool,
    current: Option<String>,
    branches: Vec<String>,
    /// Uncommitted files in the whole repository.
    uncommitted: u32,
    /// Branches open in another worktree: switching here would fail, so the
    /// picker opens that folder instead.
    worktrees: Vec<WorktreeRef>,
}

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeRef {
    branch: String,
    /// The worktree's folder (the same project subfolder as `root`, when it exists there).
    path: String,
}

/// `git worktree list --porcelain` → (folder, branch) for each checkout on a branch.
fn parse_worktrees(out: &str) -> Vec<(String, String)> {
    let mut list = Vec::new();
    let mut path: Option<String> = None;
    for line in out.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            path = Some(p.to_string());
        } else if let Some(b) = line.strip_prefix("branch refs/heads/") {
            if let Some(p) = path.take() {
                list.push((p, b.to_string()));
            }
        } else if line.is_empty() {
            path = None;
        }
    }
    list
}

/// Branches checked out in worktrees other than the one `root` is in.
fn other_worktrees(root: &str) -> Vec<WorktreeRef> {
    let top = git_ok(root, &["rev-parse", "--show-toplevel"]).map(|t| t.trim().to_string()).unwrap_or_default();
    let prefix = git_ok(root, &["rev-parse", "--show-prefix"]).map(|p| p.trim().trim_end_matches('/').to_string()).unwrap_or_default();
    let canonical = |p: &str| crate::system::real_path(p).map(|c| c.to_string_lossy().to_string()).unwrap_or_else(|_| p.to_string());
    let here = canonical(&top);
    parse_worktrees(&git_ok(root, &["worktree", "list", "--porcelain"]).unwrap_or_default())
        .into_iter()
        .filter(|(path, _)| canonical(path) != here)
        .map(|(path, branch)| {
            let sub = Path::new(&path).join(&prefix);
            let path = if !prefix.is_empty() && sub.is_dir() { sub.to_string_lossy().to_string() } else { path };
            WorktreeRef { branch, path }
        })
        .collect()
}

fn git_ok(root: &str, args: &[&str]) -> Result<String, String> {
    let output = git(root, args)?;
    if output.status.success() {
        Ok(stdout(&output))
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if err.is_empty() { "git command failed".to_string() } else { err })
    }
}

fn valid_branch(root: &str, branch: &str) -> Result<(), String> {
    if branch.trim().is_empty() || branch.starts_with('-') {
        return Err("Enter a branch name.".to_string());
    }
    git_ok(root, &["check-ref-format", "--branch", branch])
        .map(|_| ())
        .map_err(|_| format!("\"{branch}\" isn't a valid branch name."))
}

#[tauri::command(async)]
pub fn panel_git_branches(root: String) -> Result<GitBranches, String> {
    let inside = git(&root, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return Ok(GitBranches { is_repo: false, current: None, branches: Vec::new(), uncommitted: 0, worktrees: Vec::new() });
    }
    let current = git_ok(&root, &["branch", "--show-current"])
        .ok()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty());
    let branches = git_ok(&root, &["branch", "--format=%(refname:short)", "--sort=-committerdate"])?
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    let uncommitted = git_ok(&root, &["status", "--porcelain=v1", "-uall"])
        .map(|out| out.lines().filter(|l| !l.trim().is_empty()).count() as u32)
        .unwrap_or(0);
    let worktrees = other_worktrees(&root);
    Ok(GitBranches { is_repo: true, current, branches, uncommitted, worktrees })
}

/// Push the current branch to origin. Sets the upstream when the branch has none.
#[tauri::command(async)]
pub fn panel_git_push(root: String) -> Result<(), String> {
    let inside = git(&root, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return Err("Not a git repository.".to_string());
    }
    let branch = git_ok(&root, &["branch", "--show-current"])?;
    if branch.trim().is_empty() {
        return Err("This checkout is not on a branch.".to_string());
    }
    git_ok(&root, &["push", "-u", "origin", "HEAD"]).map(|_| ())
}

/// What the commit / pull request dialog needs to draft its messages.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitShipInfo {
    branch: Option<String>,
    /// origin's default branch ("main"), or null when unknown.
    default_branch: Option<String>,
    /// `git status --short` of everything uncommitted.
    status: String,
    /// The uncommitted diff (untracked files listed by name), cut to `limit`.
    diff: String,
    /// One line per commit this branch has that the default branch doesn't.
    commits: String,
    /// Commits not pushed yet (null when there is no upstream).
    unpushed: Option<u32>,
}

fn default_branch(root: &str) -> Option<String> {
    git_ok(root, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
        .ok()
        .map(|r| r.trim().trim_start_matches("origin/").to_string())
        .filter(|b| !b.is_empty())
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|b| git_ok(root, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{b}")]).is_ok())
                .map(str::to_string)
        })
}

fn clip_chars(text: String, limit: usize) -> String {
    if text.len() <= limit {
        return text;
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… (cut)", &text[..end])
}

#[tauri::command(async)]
pub fn panel_git_ship_info(root: String, limit: Option<usize>, staged_only: Option<bool>) -> Result<GitShipInfo, String> {
    let inside = git(&root, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return Err("Not a git repository.".to_string());
    }
    let limit = limit.unwrap_or(16_000);
    let branch = git_ok(&root, &["branch", "--show-current"]).ok().map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    let base = default_branch(&root);
    let status = git_ok(&root, &["status", "--short", "-uall"]).unwrap_or_default();
    let has_head = git_ok(&root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    let against = if staged_only.unwrap_or(false) { "--cached" } else { "HEAD" };
    let diff = if has_head { git_ok(&root, &["diff", against, "--stat=120"]).unwrap_or_default() + "\n" + &git_ok(&root, &["diff", against]).unwrap_or_default() } else { String::new() };
    let commits = match (&base, &branch) {
        (Some(base), Some(branch)) if base != branch => {
            git_ok(&root, &["log", "--oneline", "--no-decorate", "-n", "30", &format!("origin/{base}..HEAD")]).unwrap_or_default()
        }
        _ => String::new(),
    };
    let unpushed = git_ok(&root, &["rev-list", "--count", "@{upstream}..HEAD"]).ok().and_then(|n| n.trim().parse().ok());
    Ok(GitShipInfo { branch, default_branch: base, status, diff: clip_chars(diff, limit), commits, unpushed })
}

/// Commit and return the new commit's short hash. Everything, or with
/// `staged_only` just what is staged.
#[tauri::command(async)]
pub fn panel_git_commit(root: String, message: String, staged_only: Option<bool>) -> Result<String, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Write a commit message.".to_string());
    }
    if !staged_only.unwrap_or(false) {
        git_ok(&root, &["add", "-A"])?;
    }
    let staged = git(&root, &["diff", "--cached", "--quiet"])?;
    if staged.status.success() {
        return Err("Nothing to commit.".to_string());
    }
    git_ok(&root, &["commit", "-m", message])?;
    git_ok(&root, &["rev-parse", "--short", "HEAD"]).map(|h| h.trim().to_string())
}

/// Paths from the panel are relative to the project and never leave it.
fn project_paths(paths: &[String]) -> Result<Vec<&str>, String> {
    if paths.is_empty() {
        return Err("Pick a file first.".into());
    }
    paths
        .iter()
        .map(|path| {
            let inside = !path.is_empty() && Path::new(path).components().all(|part| matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir));
            if inside { Ok(path.as_str()) } else { Err(format!("{path} is outside this project.")) }
        })
        .collect()
}

/// Stage or unstage files.
#[tauri::command(async)]
pub fn panel_git_stage(root: String, paths: Vec<String>, staged: bool) -> Result<(), String> {
    let paths = project_paths(&paths)?;
    let has_head = git_ok(&root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    let mut args = match (staged, has_head) {
        (true, _) => vec!["--literal-pathspecs", "add", "-A", "--"],
        (false, true) => vec!["--literal-pathspecs", "reset", "-q", "HEAD", "--"],
        // Nothing committed yet, so there is no version to reset to.
        (false, false) => vec!["--literal-pathspecs", "rm", "-r", "-q", "--cached", "--"],
    };
    args.extend(paths);
    git_ok(&root, &args).map(|_| ())
}

/// Put a file back to its last committed version. The version being thrown
/// away goes to the Trash first, so it can be found again.
#[tauri::command(async)]
pub fn panel_git_discard(root: String, path: String, old_path: Option<String>) -> Result<(), String> {
    discard(&root, &path, old_path.as_deref(), crate::trash)
}

fn discard(root: &str, path: &str, old_path: Option<&str>, keep: impl Fn(&Path) -> Result<(), String>) -> Result<(), String> {
    project_paths(&[path.to_string()])?;
    let committed = |p: &str| git_ok(root, &["cat-file", "-e", &format!("HEAD:./{p}")]).is_ok();
    let target = Path::new(root).join(path);
    if target.symlink_metadata().is_ok() {
        keep(&target)?;
    }
    let mut restore = Vec::new();
    if committed(path) {
        restore.push(path);
    } else {
        // New in the index: nothing to go back to.
        let _ = git(root, &["--literal-pathspecs", "rm", "-q", "--cached", "--ignore-unmatch", "--", path]);
    }
    if let Some(old) = old_path.filter(|old| committed(old)) {
        project_paths(&[old.to_string()])?;
        restore.push(old);
    }
    if restore.is_empty() {
        return Ok(());
    }
    let mut args = vec!["--literal-pathspecs", "restore", "--source=HEAD", "--staged", "--worktree", "--"];
    args.extend(restore);
    git_ok(root, &args).map(|_| ())
}

/// Bring in what others pushed to this branch, when it needs no merge.
#[tauri::command(async)]
pub fn panel_git_pull(root: String) -> Result<(), String> {
    git_ok(&root, &["pull", "--ff-only"]).map(|_| ()).map_err(|error| {
        if error.contains("fast-forward") || error.contains("diverg") {
            "This branch and its remote have both moved on. Ask an agent to merge or rebase them.".into()
        } else {
            error
        }
    })
}

/// What a review reads: a diff, and what it was compared with.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDiff {
    diff: String,
    /// "HEAD", or the branch point on "origin/main".
    base: String,
    /// Shown to people: "main".
    base_name: String,
}

/// Files whose diffs are noise in a review.
const GENERATED: [&str; 7] = [
    ":(exclude,glob)**/*.lock",
    ":(exclude,glob)**/bun.lockb",
    ":(exclude,glob)**/package-lock.json",
    ":(exclude,glob)**/pnpm-lock.yaml",
    ":(exclude,glob)**/*.min.js",
    ":(exclude,glob)**/*.snap",
    ":(exclude,glob)**/*.map",
];
const REVIEW_NEW_FILES: usize = 200;
const REVIEW_FILE_BYTES: u64 = 300_000;

/// `scope`: "uncommitted" (since the last commit) or "branch" (everything since
/// this branch left the default one, uncommitted work included).
#[tauri::command(async)]
pub fn panel_git_review_diff(root: String, scope: String) -> Result<ReviewDiff, String> {
    let inside = git(&root, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return Err("Not a git repository.".into());
    }
    let has_head = git_ok(&root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok();
    // The empty tree: before the first commit, everything is new.
    let (base, base_name) = if !has_head {
        ("4b825dc642cb6eb9a060e54bf8d69288fbee4904".to_string(), "nothing committed yet".to_string())
    } else if scope == "branch" {
        let name = default_branch(&root).ok_or("Can't tell which branch this one started from. Review the uncommitted changes instead.")?;
        let point = git_ok(&root, &["merge-base", &format!("origin/{name}"), "HEAD"])?;
        (point.trim().to_string(), name)
    } else {
        ("HEAD".to_string(), "the last commit".to_string())
    };
    let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--relative", base.as_str(), "--", "."];
    args.extend(GENERATED);
    let mut diff = git_ok(&root, &args)?;
    let mut listing = vec!["ls-files", "--others", "--exclude-standard", "--", "."];
    listing.extend(GENERATED);
    for path in git_ok(&root, &listing)?.lines().take(REVIEW_NEW_FILES) {
        let path = path.trim_matches('"');
        let small = std::fs::metadata(Path::new(&root).join(path)).is_ok_and(|meta| meta.len() <= REVIEW_FILE_BYTES);
        if small {
            // Exits 1 when the files differ, which is the point.
            diff.push_str(&stdout(&git(&root, &["diff", "--no-color", "--no-ext-diff", "--no-index", "--", "/dev/null", path])?));
        }
    }
    Ok(ReviewDiff { diff, base, base_name })
}

/// A pull request's diff, without checking it out.
#[tauri::command]
pub async fn panel_pr_diff(root: String, number: u32) -> Result<String, String> {
    if other_host(&root).is_some() {
        return Err("AI review reads pull requests from GitHub. Check the branch out and review it here instead.".into());
    }
    gh(&root, &["pr", "diff", &number.to_string(), "--color", "never"]).await
}

/// Open a pull request for the current branch with the GitHub CLI. Returns its
/// URL; if the branch already has one, returns that one.
#[tauri::command]
pub async fn panel_pr_create(
    root: String,
    title: String,
    body: String,
    base: Option<String>,
    draft: bool,
) -> Result<String, String> {
    if other_host(&root).is_some() {
        return Err("Opening merge requests from Kode works with GitHub for now. Push, then open it on your Git host.".into());
    }
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Write a title for the pull request.".to_string());
    }
    let mut args = vec!["pr", "create", "--title", title.as_str(), "--body", body.as_str()];
    if let Some(base) = base.as_deref().filter(|b| !b.trim().is_empty()) {
        args.push("--base");
        args.push(base);
    }
    if draft {
        args.push("--draft");
    }
    match gh(&root, &args).await {
        Ok(out) => pr_url(&out).ok_or_else(|| "GitHub didn't return the pull request's address.".to_string()),
        Err(error) if error.contains("already exists") => {
            pr_url(&error).ok_or(error)
        }
        Err(error) => Err(error),
    }
}

fn pr_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with("https://") && w.contains("/pull"))
        .map(|w| w.trim_end_matches(['.', ',']).to_string())
}

/// Switch to a branch, or create it from the current HEAD when `create` is set.
#[tauri::command(async)]
pub fn panel_git_switch(root: String, branch: String, create: bool) -> Result<(), String> {
    valid_branch(&root, &branch)?;
    if !create {
        if let Some(tree) = other_worktrees(&root).into_iter().find(|t| t.branch == branch) {
            return Err(format!("{branch} is open in another worktree ({}). Open that worktree instead.", tree.path));
        }
    }
    let args: Vec<&str> = if create { vec!["switch", "-c", &branch] } else { vec!["switch", &branch] };
    git_ok(&root, &args).map(|_| ())
}

/// Create a git worktree for `branch` (new branch if it doesn't exist) under
/// ~/.kontinue/worktrees/<repo>/<branch>. Returns the project folder inside it.
#[tauri::command(async)]
pub fn panel_git_worktree_add(
    root: String,
    branch: String,
    from_origin: Option<bool>,
    base_dir: Option<String>,
    // Branch the new branch starts from (default: the current one).
    base: Option<String>,
) -> Result<String, String> {
    valid_branch(&root, &branch)?;
    // Already open in a worktree: that's the folder for this branch.
    if let Some(tree) = other_worktrees(&root).into_iter().find(|t| t.branch == branch) {
        return Ok(tree.path);
    }
    let base_branch = base.map(|b| b.trim().to_string()).filter(|b| !b.is_empty());
    if let Some(b) = &base_branch {
        valid_branch(&root, b)?;
    }
    let top = git_ok(&root, &["rev-parse", "--show-toplevel"])?.trim().to_string();
    let prefix = git_ok(&root, &["rev-parse", "--show-prefix"])?.trim().to_string();
    let repo = Path::new(&top)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "repo".to_string());
    let safe_branch: String = branch
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '-' })
        .collect();
    // Settings → Storage → Worktree location (default ~/.kontinue/worktrees).
    let target = crate::settings_info::worktree_base(base_dir.as_deref())?.join(&repo).join(&safe_branch);
    if target.exists() {
        return Err(format!("A worktree for \"{branch}\" already exists at {}", target.display()));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let target_str = target.to_string_lossy().to_string();
    let exists = git(&top, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")])?
        .status
        .success();
    if exists {
        git_ok(&top, &["worktree", "add", &target_str, &branch])?;
    } else {
        // Settings → Source control → Start from origin: base the new branch
        // on the latest origin/<current branch>; fall back to local HEAD.
        let start = base_branch.clone().or_else(|| {
            git_ok(&top, &["rev-parse", "--abbrev-ref", "HEAD"])
                .ok()
                .map(|b| b.trim().to_string())
                .filter(|b| !b.is_empty() && b != "HEAD")
        });
        let base = if from_origin.unwrap_or(false) {
            start
                .clone()
                .and_then(|current| {
                    git_ok(&top, &["fetch", "--quiet", "origin", &current]).ok()?;
                    Some(format!("origin/{current}"))
                })
        } else {
            None
        };
        match base {
            Some(base) => {
                git_ok(&top, &["worktree", "add", "--no-track", "-b", &branch, &target_str, &base])?;
            }
            None => match &base_branch {
                Some(start) => {
                    git_ok(&top, &["worktree", "add", "-b", &branch, &target_str, start])?;
                }
                None => {
                    git_ok(&top, &["worktree", "add", "-b", &branch, &target_str])?;
                }
            },
        }
    }
    Ok(target.join(prefix.trim_end_matches('/')).to_string_lossy().trim_end_matches('/').to_string())
}

// ---------------------------------------------------------------------------
// PR watching: comments to relay to the chat, and cleanup after a merge
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrComment {
    /// Stable id, prefixed by kind so the three sources never collide.
    pub id: String,
    /// "comment" (conversation), "review" (review summary) or "inline" (on a line).
    pub kind: String,
    pub author: String,
    pub body: String,
    pub path: Option<String>,
    pub line: Option<u64>,
    pub created_at: String,
    pub url: Option<String>,
}

fn json_str(value: &serde_json::Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

fn login(value: &serde_json::Value) -> String {
    value
        .get("author")
        .or_else(|| value.get("user"))
        .and_then(|a| a.get("login"))
        .and_then(|l| l.as_str())
        .unwrap_or("unknown")
        .to_string()
}

/// Conversation comments, review summaries and inline review comments, from
/// the `gh pr view` JSON and the pulls/{n}/comments API. Empty bodies (a bare
/// "approved" review) are skipped.
pub fn parse_pr_comments(view: &serde_json::Value, inline: &serde_json::Value) -> Vec<PrComment> {
    let mut out = Vec::new();
    for c in view.get("comments").and_then(|v| v.as_array()).into_iter().flatten() {
        out.push(PrComment {
            id: format!("comment:{}", json_str(c, "id")),
            kind: "comment".into(),
            author: login(c),
            body: json_str(c, "body"),
            path: None,
            line: None,
            created_at: json_str(c, "createdAt"),
            url: Some(json_str(c, "url")).filter(|u| !u.is_empty()),
        });
    }
    for r in view.get("reviews").and_then(|v| v.as_array()).into_iter().flatten() {
        out.push(PrComment {
            id: format!("review:{}", json_str(r, "id")),
            kind: "review".into(),
            author: login(r),
            body: json_str(r, "body"),
            path: None,
            line: None,
            created_at: json_str(r, "submittedAt"),
            url: None,
        });
    }
    for c in inline.as_array().into_iter().flatten() {
        let id = c.get("id").map(|v| v.to_string()).unwrap_or_default();
        out.push(PrComment {
            id: format!("inline:{id}"),
            kind: "inline".into(),
            author: login(c),
            body: json_str(c, "body"),
            path: Some(json_str(c, "path")).filter(|p| !p.is_empty()),
            line: c.get("line").or_else(|| c.get("original_line")).and_then(|v| v.as_u64()),
            created_at: json_str(c, "created_at"),
            url: Some(json_str(c, "html_url")).filter(|u| !u.is_empty()),
        });
    }
    out.retain(|c| !c.body.trim().is_empty());
    out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    out
}

/// Every comment on a GitHub PR. GitLab/Bitbucket aren't supported yet and
/// return an empty list, so the watcher still reports CI and merges there.
#[tauri::command]
pub async fn panel_pr_comments(root: String, number: u32) -> Result<Vec<PrComment>, String> {
    if other_host(&root).is_some() {
        return Ok(Vec::new());
    }
    let n = number.to_string();
    let view = gh(&root, &["pr", "view", &n, "--json", "comments,reviews"]).await?;
    let view: serde_json::Value = serde_json::from_str(&view).map_err(|e| e.to_string())?;
    // gh fills {owner}/{repo} from the checkout's remote.
    let path = format!("repos/{{owner}}/{{repo}}/pulls/{n}/comments?per_page=100");
    let inline = gh(&root, &["api", &path]).await.unwrap_or_else(|_| "[]".into());
    let inline: serde_json::Value = serde_json::from_str(&inline).unwrap_or(serde_json::json!([]));
    Ok(parse_pr_comments(&view, &inline))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergedCleanup {
    /// What was done, in order, as short sentences for the UI.
    pub done: Vec<String>,
    /// Why something was left alone (uncommitted work, unpushed commits).
    pub kept: Vec<String>,
}

/// After a PR merges: get this checkout back onto the base branch, pull, and
/// delete the merged local branch, or remove the worktree it lived in. Never
/// discards work: stops at uncommitted changes and keeps a branch that has
/// commits the remote never saw.
#[tauri::command(async)]
pub fn panel_pr_cleanup_merged(root: String, branch: String, base: String) -> Result<MergedCleanup, String> {
    valid_branch(&root, &branch)?;
    valid_branch(&root, &base)?;
    let top = git_ok(&root, &["rev-parse", "--show-toplevel"])?.trim().to_string();
    let mut done = Vec::new();
    let mut kept = Vec::new();

    let dirty = !git_ok(&top, &["status", "--porcelain"])?.trim().is_empty();
    if dirty {
        kept.push("Left everything as is: this checkout has uncommitted changes. Commit or stash them, then clean up again.".into());
        return Ok(MergedCleanup { done, kept });
    }

    let _ = git(&top, &["fetch", "--prune", "origin"]);
    done.push("Fetched the latest from origin.".into());

    // Commits on the local branch that never reached the remote would be lost.
    let unpushed = git_ok(&top, &["rev-list", "--count", &format!("origin/{branch}..{branch}")])
        .ok()
        .and_then(|n| n.trim().parse::<u32>().ok())
        .unwrap_or(0);

    // A linked worktree has its own git dir under the main repo's common one.
    let git_dir = git_ok(&top, &["rev-parse", "--path-format=absolute", "--git-dir"])?.trim().to_string();
    let common_dir = git_ok(&top, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?.trim().to_string();
    let is_worktree = Path::new(&git_dir) != Path::new(&common_dir);

    if is_worktree {
        let current = git_ok(&top, &["branch", "--show-current"]).unwrap_or_default();
        if unpushed > 0 {
            kept.push(format!("Kept the worktree: \"{branch}\" has {unpushed} commit(s) that aren't on GitHub."));
            return Ok(MergedCleanup { done, kept });
        }
        // Run from the main checkout; a worktree can't remove itself.
        let main = Path::new(&common_dir)
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .ok_or("Couldn't find the main checkout.")?;
        git_ok(&main, &["worktree", "remove", &top])?;
        done.push("Removed the worktree for this branch.".into());
        if current.trim() == branch {
            if git_ok(&main, &["branch", "-D", &branch]).is_ok() {
                done.push(format!("Deleted the local branch \"{branch}\"."));
            }
        }
        return Ok(MergedCleanup { done, kept });
    }

    git_ok(&top, &["switch", &base])?;
    done.push(format!("Switched to \"{base}\"."));
    match git_ok(&top, &["pull", "--ff-only", "origin", &base]) {
        Ok(_) => done.push(format!("Pulled the merge into \"{base}\".")),
        Err(e) => kept.push(format!("Couldn't fast-forward \"{base}\": {e}")),
    }
    if unpushed > 0 {
        kept.push(format!("Kept \"{branch}\": it has {unpushed} commit(s) that aren't on GitHub."));
    } else if git_ok(&top, &["branch", "-D", &branch]).is_ok() {
        // -D because squash merges never look "merged" to git; the PR is.
        done.push(format!("Deleted the local branch \"{branch}\"."));
    }
    Ok(MergedCleanup { done, kept })
}

// ---------------------------------------------------------------------------
// Environment variables (from the project's environment settings)
// ---------------------------------------------------------------------------

const PROTECTED_ENV: &[&str] = &["PATH", "HOME", "SHELL", "USER", "LOGNAME", "TERM", "PWD", "TMPDIR"];

/// Valid, non-protected variables only (NAME = letters, digits, underscore).
pub fn allowed_env(env: Option<HashMap<String, String>>) -> Vec<(String, String)> {
    env.unwrap_or_default()
        .into_iter()
        .filter(|(name, _)| {
            !name.is_empty()
                && !name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true)
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !PROTECTED_ENV.contains(&name.as_str())
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Terminals
// ---------------------------------------------------------------------------

struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

#[derive(Default)]
pub struct PtyState {
    sessions: Mutex<HashMap<u32, PtySession>>,
    next_id: AtomicU32,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PtyEvent {
    Data { data: String },
    Exit,
}

#[tauri::command]
pub fn pty_spawn(
    state: tauri::State<'_, PtyState>,
    cwd: Option<String>,
    env: Option<HashMap<String, String>>,
    cols: u16,
    rows: u16,
    on_event: Channel<PtyEvent>,
) -> Result<u32, String> {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: rows.max(2),
            cols: cols.max(10),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|error| format!("Could not open a terminal: {error}"))?;

    let (shell, args) = crate::system::terminal_shell();
    let mut cmd = CommandBuilder::new(&shell);
    cmd.args(args);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    for (name, value) in allowed_env(env) {
        cmd.env(name, value);
    }
    let dir = cwd
        .filter(|dir| Path::new(dir).is_dir())
        .or_else(|| std::env::var("HOME").ok());
    if let Some(dir) = dir {
        cmd.cwd(dir);
    }

    let mut child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|error| format!("Could not start {shell}: {error}"))?;
    drop(pair.slave);

    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|error| error.to_string())?;
    let writer = pair.master.take_writer().map_err(|error| error.to_string())?;
    let killer = child.clone_killer();

    // Stream output. Keep incomplete UTF-8 sequences until the next read so
    // multi-byte characters are never split across events.
    let events = on_event.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut pending: Vec<u8> = Vec::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    let valid = match std::str::from_utf8(&pending) {
                        Ok(_) => pending.len(),
                        Err(error) if error.error_len().is_none() => error.valid_up_to(),
                        Err(_) => pending.len(), // invalid bytes: send lossily
                    };
                    let chunk: Vec<u8> = pending.drain(..valid).collect();
                    if !chunk.is_empty() {
                        let data = String::from_utf8_lossy(&chunk).to_string();
                        if events.send(PtyEvent::Data { data }).is_err() {
                            break;
                        }
                    }
                }
            }
        }
        let _ = events.send(PtyEvent::Exit);
    });
    // The shell exiting is the real signal: the output stream can stay open
    // on macOS (a background job still holds the terminal), so report it here
    // too. The web view ignores a second Exit.
    std::thread::spawn(move || {
        let _ = child.wait();
        let _ = on_event.send(PtyEvent::Exit);
    });

    let id = state.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    state
        .sessions
        .lock()
        .map_err(|_| "Terminal state is unavailable".to_string())?
        .insert(
            id,
            PtySession {
                master: pair.master,
                writer,
                killer,
            },
        );
    Ok(id)
}

#[tauri::command]
pub fn pty_write(state: tauri::State<'_, PtyState>, id: u32, data: String) -> Result<(), String> {
    let mut sessions = state.sessions.lock().map_err(|_| "Terminal state is unavailable")?;
    let session = sessions.get_mut(&id).ok_or("Terminal not found")?;
    session
        .writer
        .write_all(data.as_bytes())
        .and_then(|_| session.writer.flush())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pty_resize(
    state: tauri::State<'_, PtyState>,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let sessions = state.sessions.lock().map_err(|_| "Terminal state is unavailable")?;
    let session = sessions.get(&id).ok_or("Terminal not found")?;
    session
        .master
        .resize(PtySize {
            rows: rows.max(2),
            cols: cols.max(10),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn pty_kill(state: tauri::State<'_, PtyState>, id: u32) -> Result<(), String> {
    let session = state
        .sessions
        .lock()
        .map_err(|_| "Terminal state is unavailable")?
        .remove(&id);
    if let Some(mut session) = session {
        let _ = session.killer.kill();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_three_comment_kinds_and_skips_empty_reviews() {
        let view = serde_json::json!({
            "comments": [{ "id": "IC_1", "author": { "login": "amy" }, "body": "Looks good", "createdAt": "2026-11-10T10:00:00Z", "url": "https://x/c1" }],
            "reviews": [
                { "id": "R_1", "author": { "login": "bo" }, "body": "", "submittedAt": "2026-11-10T09:00:00Z" },
                { "id": "R_2", "author": { "login": "bo" }, "body": "Please rename", "submittedAt": "2026-11-10T11:00:00Z" }
            ]
        });
        let inline = serde_json::json!([
            { "id": 42, "user": { "login": "cy" }, "body": "nit", "path": "src/a.ts", "line": 7, "created_at": "2026-11-10T08:00:00Z", "html_url": "https://x/i42" }
        ]);
        let comments = parse_pr_comments(&view, &inline);
        let ids: Vec<&str> = comments.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["inline:42", "comment:IC_1", "review:R_2"]);
        assert_eq!(comments[0].path.as_deref(), Some("src/a.ts"));
        assert_eq!(comments[0].line, Some(7));
        assert_eq!(comments[0].author, "cy");
    }

    #[test]
    fn commit_stages_everything_and_reports_the_hash() {
        let dir = std::env::temp_dir().join(format!("kontinue-commit-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().to_string();
        git_ok(&root, &["init", "-q", "-b", "main"]).unwrap();
        git_ok(&root, &["config", "user.email", "t@example.com"]).unwrap();
        git_ok(&root, &["config", "user.name", "Test"]).unwrap();
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git_ok(&root, &["add", "-A"]).unwrap();
        git_ok(&root, &["commit", "-q", "-m", "first"]).unwrap();

        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(dir.join("new.txt"), "hi\n").unwrap();
        let info = panel_git_ship_info(root.clone(), None, None).unwrap();
        assert_eq!(info.branch.as_deref(), Some("main"));
        assert!(info.status.contains("new.txt"));
        assert!(info.diff.contains("+two"));

        let hash = panel_git_commit(root.clone(), "Add two".into(), None).unwrap();
        assert!(!hash.is_empty());
        assert!(git_ok(&root, &["status", "--porcelain"]).unwrap().trim().is_empty());
        assert_eq!(panel_git_commit(root.clone(), "Again".into(), None).unwrap_err(), "Nothing to commit.");
        assert!(panel_git_commit(root, "  ".into(), None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stages_discards_and_commits_by_file() {
        let dir = std::env::temp_dir().join(format!("kontinue-stage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        let kept = dir.join("kept");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::create_dir_all(&kept).unwrap();
        let root = repo.to_string_lossy().to_string();
        git_ok(&root, &["init", "-q", "-b", "main"]).unwrap();
        git_ok(&root, &["config", "user.email", "t@example.com"]).unwrap();
        git_ok(&root, &["config", "user.name", "Test"]).unwrap();
        std::fs::write(repo.join("src/a.txt"), "one\n").unwrap();
        // Before the first commit, everything is new, and unstaging still works.
        panel_git_stage(root.clone(), vec!["src/a.txt".into()], true).unwrap();
        panel_git_stage(root.clone(), vec!["src/a.txt".into()], false).unwrap();
        assert!(panel_git_review_diff(root.clone(), "uncommitted".into()).unwrap().diff.contains("+one"));
        git_ok(&root, &["add", "-A"]).unwrap();
        git_ok(&root, &["commit", "-q", "-m", "first"]).unwrap();

        std::fs::write(repo.join("src/a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(repo.join("café [1].txt"), "new\n").unwrap();
        std::fs::write(repo.join("bun.lock"), "noise\n").unwrap();
        let state = |root: &str| -> Vec<(String, bool, bool)> {
            panel_git_status(root.to_string()).unwrap().files.into_iter().map(|f| (f.path, f.staged, f.unstaged)).collect()
        };
        assert!(state(&root).contains(&("café [1].txt".into(), false, true)));
        let review = panel_git_review_diff(root.clone(), "uncommitted".into()).unwrap();
        assert!(review.diff.contains("+two") && review.diff.contains("+new") && !review.diff.contains("noise"));

        // Only what is staged is committed.
        panel_git_stage(root.clone(), vec!["café [1].txt".into()], true).unwrap();
        assert!(state(&root).contains(&("café [1].txt".into(), true, false)));
        panel_git_commit(root.clone(), "Add a file".into(), Some(true)).unwrap();
        assert!(state(&root).contains(&("src/a.txt".into(), false, true)));

        // Discarding keeps the thrown-away version.
        let keep = |path: &Path| std::fs::rename(path, kept.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        discard(&root, "src/a.txt", None, keep).unwrap();
        discard(&root, "bun.lock", None, keep).unwrap();
        assert_eq!(std::fs::read_to_string(repo.join("src/a.txt")).unwrap(), "one\n");
        assert_eq!(std::fs::read_to_string(kept.join("a.txt")).unwrap(), "one\ntwo\n");
        assert!(state(&root).is_empty());

        // A rename goes back to its old name.
        git_ok(&root, &["mv", "src/a.txt", "src/b.txt"]).unwrap();
        let renamed = panel_git_status(root.clone()).unwrap().files.remove(0);
        assert_eq!(renamed.old_path.as_deref(), Some("src/a.txt"));
        discard(&root, "src/b.txt", Some("src/a.txt"), keep).unwrap();
        assert!(repo.join("src/a.txt").is_file() && !repo.join("src/b.txt").exists());

        assert!(panel_git_stage(root.clone(), vec!["../x".into()], true).is_err());
        assert!(discard(&root, "/etc/hosts", None, keep).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worktrees_and_branches_stay_separate() {
        let dir = std::env::temp_dir().join(format!("kontinue-wt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let root = repo.to_string_lossy().to_string();
        git_ok(&root, &["init", "-q", "-b", "main"]).unwrap();
        git_ok(&root, &["config", "user.email", "t@example.com"]).unwrap();
        git_ok(&root, &["config", "user.name", "Test"]).unwrap();
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git_ok(&root, &["add", "-A"]).unwrap();
        git_ok(&root, &["commit", "-q", "-m", "first"]).unwrap();
        git_ok(&root, &["branch", "develop"]).unwrap();
        git_ok(&root, &["switch", "-q", "develop"]).unwrap();
        std::fs::write(repo.join("dev.txt"), "dev\n").unwrap();
        git_ok(&root, &["add", "-A"]).unwrap();
        git_ok(&root, &["commit", "-q", "-m", "dev"]).unwrap();
        git_ok(&root, &["switch", "-q", "main"]).unwrap();

        let base_dir = dir.join("trees").to_string_lossy().to_string();
        // A new worktree starts from the chosen base, not the current branch.
        let tree = panel_git_worktree_add(root.clone(), "feature".into(), Some(false), Some(base_dir.clone()), Some("develop".into())).unwrap();
        assert!(Path::new(&tree).join("dev.txt").exists());
        assert_eq!(git_ok(&root, &["branch", "--show-current"]).unwrap().trim(), "main");

        // The repo knows "feature" is open elsewhere; switching to it explains instead of failing.
        let branches = panel_git_branches(root.clone()).unwrap();
        assert!(branches.worktrees.iter().any(|t| t.branch == "feature"));
        assert!(panel_git_switch(root.clone(), "feature".into(), false).unwrap_err().contains("another worktree"));

        // Asking for that branch's worktree again reuses it.
        let again = panel_git_worktree_add(root.clone(), "feature".into(), Some(false), Some(base_dir), None).unwrap();
        assert_eq!(crate::system::real_path(&again).unwrap(), crate::system::real_path(&tree).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finds_the_pull_request_address() {
        assert_eq!(pr_url("https://github.com/o/r/pull/12\n").as_deref(), Some("https://github.com/o/r/pull/12"));
        let exists = "a pull request for branch \"x\" into branch \"main\" already exists:\nhttps://github.com/o/r/pull/9";
        assert_eq!(pr_url(exists).as_deref(), Some("https://github.com/o/r/pull/9"));
        assert_eq!(pr_url("no link here"), None);
    }

    // Runs against this repository's own working tree.
    #[test]
    fn lists_branches_for_this_repo() {
        let branches = panel_git_branches(env!("CARGO_MANIFEST_DIR").to_string()).expect("branches");
        assert!(branches.is_repo);
        assert!(!branches.branches.is_empty());
        assert!(branches.current.is_some());
        assert!(valid_branch(env!("CARGO_MANIFEST_DIR"), "bad name..").is_err());
    }

    #[test]
    fn reads_status_and_diff_for_this_repo() {
        let root = env!("CARGO_MANIFEST_DIR").to_string();
        let status = panel_git_status(root.clone()).expect("git status");
        assert!(status.is_repo);
        assert!(status.branch.is_some());
        if let Some(file) = status.files.iter().find(|f| f.status != "deleted") {
            let diff = panel_git_diff(root, file.path.clone(), file.status == "untracked", None)
                .expect("git diff");
            assert!(diff.contains("@@") || diff.contains("Binary"), "diff for {}", file.path);
        }
    }
}
