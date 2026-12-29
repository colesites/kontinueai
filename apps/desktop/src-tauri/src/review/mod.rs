// Code review: which change to read, what the reviewer should know, the
// project's own checks, and holding each finding against the code. engine.rs
// runs them in order; the agent that reads the change is any the app has.

mod checks;
pub mod context;
pub use context::learn;
mod diff;
pub mod engine;
mod skills;
mod verify;

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Scope {
    /// Everything since the last commit.
    Uncommitted,
    Staged,
    Unstaged,
    /// Everything since the branch left `base` (the default branch when empty).
    Branch { base: Option<String> },
    Commit { sha: String },
    File { path: String },
    Pr {
        number: u32,
        #[serde(default)]
        title: String,
    },
}

struct Packet {
    diff: String,
    /// What it was compared with, for people.
    against: String,
    skills: Vec<&'static str>,
    instructions: String,
    project: String,
    files: Vec<context::FileContext>,
}

/// Lines shown around a change: enough to see the function it is in.
const AROUND: &str = "-U12";
const NOISE: [&str; 9] = [
    ":(exclude,glob)**/*.lock",
    ":(exclude,glob)**/bun.lockb",
    ":(exclude,glob)**/package-lock.json",
    ":(exclude,glob)**/pnpm-lock.yaml",
    ":(exclude,glob)**/*.min.js",
    ":(exclude,glob)**/*.min.css",
    ":(exclude,glob)**/*.snap",
    ":(exclude,glob)**/*.map",
    ":(exclude,glob)**/_generated/**",
];
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const NEW_FILES: usize = 200;
const NEW_FILE_BYTES: u64 = 300_000;

fn run_git(root: &str, args: &[&str]) -> Result<std::process::Output, String> {
    crate::system::command("git")
        .arg("-C")
        .arg(root)
        .args(["-c", "core.quotepath=off", "-c", "diff.noprefix=false", "-c", "diff.mnemonicPrefix=false"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_LITERAL_PATHSPECS", "0")
        .output()
        .map_err(|error| format!("Could not run git: {error}"))
}

fn git(root: &str, args: &[&str]) -> Result<String, String> {
    let output = run_git(root, args)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn commit_of(root: &str, name: &str) -> Option<String> {
    git(root, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{name}^{{commit}}")]).ok().map(|sha| sha.trim().to_string())
}

fn default_branch(root: &str) -> Option<String> {
    let remote = git(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]).ok().map(|name| name.trim().to_string());
    remote.into_iter().chain(["origin/main", "origin/master", "main", "master"].map(String::from)).find(|name| commit_of(root, name).is_some())
}

/// Files git doesn't know yet, as all-new diffs.
fn new_files(root: &str, only: &str) -> Result<String, String> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z", "--", only];
    args.extend(NOISE);
    let mut out = String::new();
    for path in git(root, &args)?.split('\0').filter(|path| !path.is_empty()).take(NEW_FILES) {
        if std::fs::metadata(Path::new(root).join(path)).is_ok_and(|meta| meta.is_file() && meta.len() <= NEW_FILE_BYTES) {
            // Exits with 1 because the files differ, which is the point.
            out.push_str(&String::from_utf8_lossy(&run_git(root, &["diff", "--no-color", "--no-ext-diff", "--no-index", "--", "/dev/null", path])?.stdout));
        }
    }
    Ok(out)
}

fn collect(root: &str, scope: &Scope) -> Result<(String, String), String> {
    if git(root, &["rev-parse", "--is-inside-work-tree"]).map_or(true, |out| out.trim() != "true") {
        return Err("Not a git repository.".into());
    }
    let head = commit_of(root, "HEAD");
    // Before the first commit, everything is new.
    let since = if head.is_some() { "HEAD" } else { EMPTY_TREE };
    let named = |name: &str| if head.is_some() { name.to_string() } else { "nothing committed yet".into() };
    let diff = |first: &[&str], only: &str| {
        let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--relative", AROUND];
        args.extend(first);
        args.extend(["--", only]);
        args.extend(NOISE);
        git(root, &args)
    };
    Ok(match scope {
        Scope::Uncommitted => (diff(&[since], ".")? + &new_files(root, ".")?, named("the last commit")),
        Scope::Staged => (diff(&["--cached", since], ".")?, named("the last commit")),
        Scope::Unstaged => (diff(&[], ".")? + &new_files(root, ".")?, "what is staged".into()),
        Scope::File { path } => {
            let only = format!(":(literal){path}");
            (diff(&[since], &only)? + &new_files(root, &only)?, named("the last commit"))
        }
        Scope::Branch { base } => {
            let base = match base.as_deref().map(str::trim).filter(|base| !base.is_empty()) {
                Some(base) => [format!("origin/{base}"), base.to_string()].into_iter().find(|name| commit_of(root, name).is_some()).ok_or_else(|| format!("There is no branch called {base}."))?,
                None => default_branch(root).ok_or("Can't tell which branch this one started from. Pick one, or review the uncommitted changes.")?,
            };
            let point = git(root, &["merge-base", &base, "HEAD"]).map_err(|_| format!("This branch shares no history with {base}."))?;
            (diff(&[point.trim()], ".")? + &new_files(root, ".")?, base.trim_start_matches("origin/").to_string())
        }
        Scope::Commit { sha } => {
            let sha = commit_of(root, sha).ok_or("That commit no longer exists.")?;
            let parent = commit_of(root, &format!("{sha}~1")).unwrap_or_else(|| EMPTY_TREE.to_string());
            (diff(&[&parent, &sha], ".")?, format!("the commit before {}", &sha[..7.min(sha.len())]))
        }
        Scope::Pr { .. } => return Err("Pull requests are read from GitHub.".into()),
    })
}

fn prepare(root: &str, scope: &Scope, given: Option<String>) -> Result<Packet, String> {
    let (diff, against) = match (scope, given) {
        (Scope::Pr { number, .. }, Some(diff)) => (diff, format!("pull request #{number}")),
        _ => collect(root, scope)?,
    };
    let files = diff::parse(&diff);
    let listing = git(root, &["ls-files", "--cached", "--others", "--exclude-standard"]).unwrap_or_default();
    let changed: Vec<(String, String)> = files.iter().map(|file| (file.path.clone(), file.text())).collect();
    let chosen = skills::choose(&changed);
    Ok(Packet {
        against,
        instructions: skills::instructions(&chosen, &changed),
        skills: chosen.iter().map(|skill| skill.name).collect(),
        project: context::project(root, &files, &listing),
        files: context::for_files(root, &files, &listing),
        diff,
    })
}

/// What the project's own tools say about the changed lines.
async fn run_checks(root: &str, scope: &Scope, files: &[diff::FileChange]) -> Result<checks::Checked, String> {
    let root = crate::system::real_path(root).map_err(|error| error.to_string())?;
    // Staged files can differ from the ones on disk, so their lines don't match up.
    let on_disk = !matches!(scope, Scope::Pr { .. } | Scope::Commit { .. } | Scope::Staged);
    Ok(checks::all(&root, files, on_disk).await)
}

/// Put a suggested fix in place, after the user has seen it. Only when the
/// lines it replaces are in the file exactly once.
#[tauri::command(async)]
pub fn review_apply(root: String, path: String, original: String, replacement: String) -> Result<(), String> {
    let target = crate::safe_join_for_write(&root, &path)?;
    let text = std::fs::read_to_string(&target).map_err(|error| format!("Could not read {path}: {error}"))?;
    let next = swap(&text, &original, &replacement)?;
    std::fs::write(&target, next).map_err(|error| format!("Could not write {path}: {error}"))
}

fn swap(text: &str, original: &str, replacement: &str) -> Result<String, String> {
    // The model writes \n; a file from Windows keeps its own line ends.
    let windows = text.contains("\r\n");
    let ends = |part: &str| {
        let part = part.trim_matches(['\n', '\r']).replace("\r\n", "\n");
        if windows { part.replace('\n', "\r\n") } else { part }
    };
    let original = ends(original);
    if original.trim().is_empty() {
        return Err("This fix doesn't say what to replace. Ask the agent to fix it.".into());
    }
    match text.matches(original.as_str()).count() {
        1 => Ok(text.replacen(original.as_str(), &ends(replacement), 1)),
        0 => Err("The code has changed since the review. Review it again, or ask the agent to fix it.".into()),
        _ => Err("These lines are in the file more than once. Ask the agent to fix it.".into()),
    }
}

#[derive(Debug, Serialize)]
pub struct CommitRef {
    sha: String,
    title: String,
}

/// Recent commits, to pick one to review.
#[tauri::command(async)]
pub fn review_commits(root: String) -> Vec<CommitRef> {
    git(&root, &["log", "-n", "30", "--format=%H%x09%s", "--", "."])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(sha, title)| CommitRef { sha: sha.into(), title: title.into() })
        .collect()
}

/// The newest commit, to notice when there is another one.
#[tauri::command(async)]
pub fn review_head(root: String) -> Option<String> {
    commit_of(&root, "HEAD")
}

#[cfg(test)]
mod tests;
