// Code checkpoints for "Rewind chat and code".
//
// At the start of every Kode turn the project's files are snapshotted as a git
// tree: a copy of the real index (so unchanged files aren't re-hashed) gets
// `git add -A` and `git write-tree`, in a temporary index file. The user's own
// index, branch and stash are never touched, and .gitignore is respected.
// Works whichever agent made the changes (Kode, Claude Code, Codex…), as long
// as the project is a git repository.
//
// Rewinding compares the snapshot with the files now (another snapshot):
// files added since are deleted, changed or deleted files are written back
// from the snapshot. Only the project folder is touched. Unreachable git
// objects are pruned by `git gc` after about two weeks, so very old
// checkpoints can expire; restoring one then fails with a clear error.

use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;

fn git(root: &Path, index: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut command = crate::system::command("git");
    command
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let output = command.output().map_err(|e| format!("Could not run git: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn temp_index() -> PathBuf {
    std::env::temp_dir().join(format!("kode-checkpoint-{}-{}.idx", std::process::id(), rand::random::<u64>()))
}

fn is_repo(root: &Path) -> bool {
    git(root, None, &["rev-parse", "--is-inside-work-tree"]).is_ok_and(|out| out.trim() == "true")
}

fn valid_tree(id: &str) -> bool {
    (id.len() == 40 || id.len() == 64) && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Snapshot the work tree as a git tree id.
fn snapshot(root: &Path) -> Result<String, String> {
    let index = temp_index();
    if let Ok(real) = git(root, None, &["rev-parse", "--path-format=absolute", "--git-path", "index"]) {
        let _ = std::fs::copy(real.trim(), &index);
    }
    let result = git(root, Some(&index), &["add", "-A", "--", "."]).and_then(|_| git(root, Some(&index), &["write-tree"]));
    let _ = std::fs::remove_file(&index);
    Ok(result?.trim().to_string())
}

/// A checkpoint of the project's files, or None when it isn't a git repo.
#[tauri::command(async)]
pub fn kode_checkpoint_create(root: String) -> Result<Option<String>, String> {
    let root = Path::new(&root);
    if !is_repo(root) {
        return Ok(None);
    }
    snapshot(root).map(Some)
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointChange {
    pub path: String,
    /// Zero for binary files.
    pub additions: u32,
    pub deletions: u32,
}

/// What changed in the project since the checkpoint, for the card under a
/// finished turn. Empty when git no longer has the checkpoint.
#[tauri::command(async)]
pub fn kode_checkpoint_changes(root: String, tree: String) -> Result<Vec<CheckpointChange>, String> {
    let root = Path::new(&root);
    if !valid_tree(&tree) {
        return Err("Not a checkpoint id.".into());
    }
    if git(root, None, &["cat-file", "-e", &format!("{tree}^{{tree}}")]).is_err() {
        return Ok(vec![]);
    }
    let now = snapshot(root)?;
    if now == tree {
        return Ok(vec![]);
    }
    let diff = git(root, None, &["diff-tree", "-r", "--relative", "--no-renames", "--numstat", "-z", &tree, &now])?;
    Ok(diff
        .split('\0')
        .filter_map(|entry| {
            let mut fields = entry.splitn(3, '\t');
            let additions = fields.next()?.parse().unwrap_or(0);
            let deletions = fields.next()?.parse().unwrap_or(0);
            Some(CheckpointChange { path: fields.next()?.to_string(), additions, deletions })
        })
        .collect())
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointRestore {
    /// Files written back from the checkpoint (changed or deleted since).
    pub restored: Vec<String>,
    /// Files created since the checkpoint, deleted.
    pub removed: Vec<String>,
}

/// What restoring would change (`dry_run`), or restore it.
#[tauri::command(async)]
pub fn kode_checkpoint_restore(root: String, tree: String, dry_run: bool) -> Result<CheckpointRestore, String> {
    let root_path = Path::new(&root);
    if !valid_tree(&tree) {
        return Err("Not a checkpoint id.".into());
    }
    if git(root_path, None, &["cat-file", "-e", &format!("{tree}^{{tree}}")]).is_err() {
        return Err("This checkpoint is no longer available (git cleaned it up). The chat can still be rewound.".into());
    }
    let now = snapshot(root_path)?;
    let mut out = CheckpointRestore::default();
    if now == tree {
        return Ok(out);
    }
    // Paths relative to the project folder, limited to it.
    let diff = git(root_path, None, &["diff-tree", "-r", "--relative", "--no-renames", "--name-status", "-z", &tree, &now])?;
    let mut fields = diff.split('\0').filter(|f| !f.is_empty());
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        match status.chars().next() {
            Some('A') => out.removed.push(path.to_string()),
            Some(_) => out.restored.push(path.to_string()),
            None => {}
        }
    }
    if dry_run {
        return Ok(out);
    }

    let canon_root = crate::system::real_path(root_path).map_err(|e| e.to_string())?;
    for path in &out.removed {
        let target = root_path.join(path);
        // Never follow a path out of the project.
        let inside = target
            .parent()
            .and_then(|p| crate::system::real_path(p).ok())
            .is_some_and(|p| p.starts_with(&canon_root));
        if inside {
            let _ = std::fs::remove_file(&target);
        }
    }
    if !out.restored.is_empty() {
        let index = temp_index();
        let result = (|| -> Result<(), String> {
            git(root_path, Some(&index), &["read-tree", &tree])?;
            let mut child = crate::system::command("git")
                .arg("-C")
                .arg(root_path)
                .args(["checkout-index", "-f", "-z", "--stdin"])
                .env("GIT_INDEX_FILE", &index)
                .env("GIT_OPTIONAL_LOCKS", "0")
                .current_dir(root_path)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Could not run git: {e}"))?;
            {
                let stdin = child.stdin.as_mut().ok_or("git stdin unavailable")?;
                for path in &out.restored {
                    // Relative to the project folder, like diff-tree --relative gave them.
                    stdin.write_all(path.as_bytes()).map_err(|e| e.to_string())?;
                    stdin.write_all(b"\0").map_err(|e| e.to_string())?;
                }
            }
            let output = child.wait_with_output().map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
            }
            Ok(())
        })();
        let _ = std::fs::remove_file(&index);
        result?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn run(root: &Path, args: &[&str]) {
        assert!(Command::new("git").arg("-C").arg(root).args(args).output().unwrap().status.success(), "git {args:?}");
    }

    #[test]
    fn rewinds_files_to_a_checkpoint() {
        let dir = std::env::temp_dir().join(format!("kode-ckpt-test-{}", rand::random::<u32>()));
        let root = dir.join("app");
        std::fs::create_dir_all(root.join("src")).unwrap();
        run(&dir, &["init", "-q"]);
        std::fs::write(root.join("src/a.txt"), "one").unwrap();
        std::fs::write(root.join("keep.txt"), "keep").unwrap();
        std::fs::write(dir.join("outside.txt"), "outside").unwrap();
        run(&dir, &["add", "-A"]);

        let tree = kode_checkpoint_create(root.to_string_lossy().into()).unwrap().unwrap();
        // The agent edits, deletes and creates files, and touches a file outside the project.
        std::fs::write(root.join("src/a.txt"), "two").unwrap();
        std::fs::remove_file(root.join("keep.txt")).unwrap();
        std::fs::write(root.join("src/new.txt"), "new").unwrap();
        std::fs::write(dir.join("outside.txt"), "changed").unwrap();

        let changes = kode_checkpoint_changes(root.to_string_lossy().into(), tree.clone()).unwrap();
        let change = |path: &str, additions, deletions| CheckpointChange { path: path.into(), additions, deletions };
        assert_eq!(changes, [change("keep.txt", 0, 1), change("src/a.txt", 1, 1), change("src/new.txt", 1, 0)]);

        let preview = kode_checkpoint_restore(root.to_string_lossy().into(), tree.clone(), true).unwrap();
        assert_eq!(preview.removed, ["src/new.txt"]);
        let mut restored = preview.restored.clone();
        restored.sort();
        assert_eq!(restored, ["keep.txt", "src/a.txt"]);

        kode_checkpoint_restore(root.to_string_lossy().into(), tree, false).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("src/a.txt")).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(root.join("keep.txt")).unwrap(), "keep");
        assert!(!root.join("src/new.txt").exists());
        // Outside the project folder: left alone.
        assert_eq!(std::fs::read_to_string(dir.join("outside.txt")).unwrap(), "changed");
        // The user's own index is untouched (keep.txt still staged as added).
        let staged = Command::new("git").arg("-C").arg(&dir).args(["diff", "--cached", "--name-only"]).output().unwrap();
        assert!(String::from_utf8_lossy(&staged.stdout).contains("app/keep.txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn not_a_repo_has_no_checkpoint() {
        let dir = std::env::temp_dir().join(format!("kode-ckpt-none-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(kode_checkpoint_create(dir.to_string_lossy().into()).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
