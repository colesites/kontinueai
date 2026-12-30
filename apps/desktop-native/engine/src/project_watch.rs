// Tells the app when files in an open project change on disk, whoever changed
// them: an agent, `bun add`, git, another editor. The file tree, open files
// and the TypeScript service refresh from these events instead of a reload.

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const EVENT: &str = "project-changed";
/// Quiet time before a batch is sent, and the longest a busy one waits.
const SETTLE: Duration = Duration::from_millis(180);
const MAX_WAIT: Duration = Duration::from_millis(1200);
/// An install touches thousands of files; past this, just say "refresh".
const MAX_PATHS: usize = 400;

#[derive(Default)]
pub struct WatchState {
    /// project root → (number of views using it, its watcher)
    watchers: Mutex<HashMap<String, (usize, RecommendedWatcher)>>,
}

#[derive(Clone, Serialize)]
struct ProjectChanged {
    root: String,
    /// Changed paths, relative to the root.
    paths: Vec<String>,
    /// Files or folders were added, removed or renamed.
    structure: bool,
    /// Something under a node_modules folder changed (packages were installed).
    packages: bool,
    /// Too much changed to list; re-read everything.
    overflow: bool,
    /// Another branch (or commit) was checked out.
    head: bool,
    /// Something was committed.
    commit: bool,
}

enum Place {
    Head,
    Commit,
    Source(String),
    Packages,
    Ignored,
}

/// Where git keeps this folder's HEAD: `.git`, or for a worktree or a folder
/// inside a bigger repository, somewhere outside the project.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let output = crate::system::command("git").arg("-C").arg(root).args(["rev-parse", "--absolute-git-dir"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    crate::system::real_path(String::from_utf8_lossy(&output.stdout).trim()).ok()
}

fn classify(root: &Path, git: Option<&Path>, path: &Path) -> Place {
    if git.is_some_and(|git| path.parent() == Some(git)) {
        return match path.file_name().and_then(|name| name.to_str()) {
            Some("HEAD") => Place::Head,
            // Written by every commit, however the message was given.
            Some("COMMIT_EDITMSG") => Place::Commit,
            _ => Place::Ignored,
        };
    }
    let inside = path.strip_prefix(root).ok();
    let parts: Vec<&str> = inside.unwrap_or(path).components().filter_map(|c| c.as_os_str().to_str()).collect();
    if parts.contains(&"node_modules") {
        // Tools write caches in here constantly (Vite, Babel, Turbo).
        return if parts.iter().any(|p| matches!(*p, ".cache" | ".vite" | ".vite-temp" | ".tmp")) { Place::Ignored } else { Place::Packages };
    }
    if inside.is_none() || parts.is_empty() || parts.iter().any(|p| matches!(*p, ".git" | "target" | ".turbo" | "DerivedData")) {
        return Place::Ignored;
    }
    if parts.last() == Some(&".DS_Store") {
        return Place::Ignored;
    }
    Place::Source(parts.join("/"))
}

/// Watching a whole home folder or disk would be all noise.
fn too_broad(root: &Path) -> bool {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    root.parent().is_none() || home.is_some_and(|home| home.starts_with(root))
}

/// node_modules folders above the project (a package opened from a monorepo).
fn outer_packages(root: &Path) -> Vec<PathBuf> {
    root.ancestors()
        .skip(1)
        .take(6)
        .filter(|dir| dir.join("package.json").is_file())
        .map(|dir| dir.join("node_modules"))
        .filter(|dir| dir.is_dir())
        .collect()
}

fn start(root: &Path, send: impl Fn(ProjectChanged) + Send + 'static) -> Result<RecommendedWatcher, String> {
    let name = root.to_string_lossy().into_owned();
    let real = crate::system::real_path(root).map_err(|error| error.to_string())?;
    let (tx, rx) = channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(tx).map_err(|error| error.to_string())?;
    watcher.watch(&real, RecursiveMode::Recursive).map_err(|error| error.to_string())?;
    for dir in outer_packages(&real) {
        let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
    }
    let git = git_dir(&real);
    if let Some(dir) = git.as_ref().filter(|dir| !dir.starts_with(&real)) {
        let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
    }
    // Ends by itself when the watcher (the sender) is dropped.
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut batch = Batch::default();
            batch.add(&real, git.as_deref(), first);
            let began = Instant::now();
            while began.elapsed() < MAX_WAIT {
                match rx.recv_timeout(SETTLE) {
                    Ok(event) => batch.add(&real, git.as_deref(), event),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            if let Some(change) = batch.finish(&name) {
                send(change);
            }
        }
    });
    Ok(watcher)
}

#[derive(Default)]
struct Batch {
    paths: BTreeSet<String>,
    structure: bool,
    packages: bool,
    overflow: bool,
    head: bool,
    commit: bool,
}

impl Batch {
    fn add(&mut self, root: &Path, git: Option<&Path>, event: notify::Result<Event>) {
        let Ok(event) = event else {
            self.overflow = true;
            return;
        };
        if event.need_rescan() {
            self.overflow = true;
        }
        // Some systems call a file that was only read "changed" (its last-read
        // time is). Looking at git would then set off the next look, for ever.
        if matches!(event.kind, EventKind::Access(_) | EventKind::Modify(notify::event::ModifyKind::Metadata(_))) {
            return;
        }
        for path in &event.paths {
            match classify(root, git, path) {
                Place::Head => self.head = true,
                Place::Commit => self.commit = true,
                Place::Source(rel) => {
                    // macOS often reports a removal as a plain change, so the
                    // missing file is what tells.
                    let changed_only = matches!(event.kind, EventKind::Modify(notify::event::ModifyKind::Data(_)));
                    self.structure |= !changed_only || !path.exists();
                    if self.paths.len() < MAX_PATHS {
                        self.paths.insert(rel);
                    } else {
                        self.overflow = true;
                    }
                }
                Place::Packages => self.packages = true,
                Place::Ignored => {}
            }
        }
    }

    fn finish(self, root: &str) -> Option<ProjectChanged> {
        if self.paths.is_empty() && !self.packages && !self.overflow && !self.head && !self.commit {
            return None;
        }
        Some(ProjectChanged {
            root: root.to_string(),
            paths: self.paths.into_iter().collect(),
            structure: self.structure || self.overflow,
            packages: self.packages,
            overflow: self.overflow,
            head: self.head,
            commit: self.commit,
        })
    }
}

#[tauri::command(async)]
pub fn project_watch(app: AppHandle, state: tauri::State<'_, WatchState>, root: String) -> Result<(), String> {
    if too_broad(Path::new(&root)) {
        return Ok(());
    }
    let mut watchers = state.watchers.lock().map_err(|_| "Watcher state unavailable")?;
    if let Some((users, _)) = watchers.get_mut(&root) {
        *users += 1;
        return Ok(());
    }
    let watcher = start(Path::new(&root), move |change| {
        let _ = app.emit_to("main", EVENT, change);
    })?;
    watchers.insert(root, (1, watcher));
    Ok(())
}

#[tauri::command(async)]
pub fn project_unwatch(state: tauri::State<'_, WatchState>, root: String) {
    let Ok(mut watchers) = state.watchers.lock() else { return };
    if let Some((users, _)) = watchers.get_mut(&root) {
        *users -= 1;
        if *users == 0 {
            watchers.remove(&root);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_changes() {
        let root = Path::new("/p");
        let git = Some(Path::new("/p/.git"));
        assert!(matches!(classify(root, git, Path::new("/p/src/a.ts")), Place::Source(rel) if rel == "src/a.ts"));
        assert!(matches!(classify(root, git, Path::new("/p/node_modules/react/index.js")), Place::Packages));
        assert!(matches!(classify(root, git, Path::new("/node_modules/react")), Place::Packages));
        assert!(matches!(classify(root, git, Path::new("/p/node_modules/.vite/deps/a.js")), Place::Ignored));
        assert!(matches!(classify(root, git, Path::new("/p/.git/index")), Place::Ignored));
        assert!(matches!(classify(root, git, Path::new("/p/.git/HEAD")), Place::Head));
        assert!(matches!(classify(root, git, Path::new("/p/.git/HEAD.lock")), Place::Ignored));
        assert!(matches!(classify(root, git, Path::new("/p/.git/refs/remotes/origin/HEAD")), Place::Ignored));
        // A worktree keeps its HEAD in the main repository.
        let tree = Some(Path::new("/main/.git/worktrees/p"));
        assert!(matches!(classify(root, tree, Path::new("/main/.git/worktrees/p/HEAD")), Place::Head));
        assert!(too_broad(Path::new("/")));
    }
    /// A real checkout, in a repository and in a worktree of it.
    #[test]
    fn notices_a_checkout() {
        let base = std::env::temp_dir().join(format!("kontinue-watch-{}", rand::random::<u32>()));
        let main = base.join("main");
        std::fs::create_dir_all(&main).unwrap();
        let git = |dir: &Path, args: &[&str]| {
            let out = crate::system::command("git").arg("-C").arg(dir).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        };
        git(&main, &["init", "-q", "-b", "main"]);
        git(&main, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let tree = base.join("tree");
        git(&main, &["worktree", "add", "-q", "-b", "side", tree.to_str().unwrap()]);
        for dir in [&main, &tree] {
            let (tx, rx) = channel();
            let watcher = start(dir, move |change| drop(tx.send(change))).unwrap();
            std::thread::sleep(Duration::from_millis(300));
            git(dir, &["checkout", "-q", "-b", &format!("next-{}", dir.file_name().unwrap().to_string_lossy())]);
            let until = Instant::now() + Duration::from_secs(5);
            let mut seen = false;
            while !seen && Instant::now() < until {
                seen = rx.recv_timeout(Duration::from_millis(500)).is_ok_and(|change: ProjectChanged| change.head);
            }
            drop(watcher);
            assert!(seen, "no event for {}", dir.display());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
