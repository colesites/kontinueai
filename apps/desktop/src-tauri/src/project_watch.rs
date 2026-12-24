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
}

enum Place {
    Source(String),
    Packages,
    Ignored,
}

fn classify(root: &Path, path: &Path) -> Place {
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

fn start(app: AppHandle, root: String) -> Result<RecommendedWatcher, String> {
    let real = crate::system::real_path(&root).map_err(|error| error.to_string())?;
    let (tx, rx) = channel::<notify::Result<Event>>();
    let mut watcher = notify::recommended_watcher(tx).map_err(|error| error.to_string())?;
    watcher.watch(&real, RecursiveMode::Recursive).map_err(|error| error.to_string())?;
    for dir in outer_packages(&real) {
        let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
    }
    // Ends by itself when the watcher (the sender) is dropped.
    std::thread::spawn(move || {
        while let Ok(first) = rx.recv() {
            let mut batch = Batch::default();
            batch.add(&real, first);
            let began = Instant::now();
            while began.elapsed() < MAX_WAIT {
                match rx.recv_timeout(SETTLE) {
                    Ok(event) => batch.add(&real, event),
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            if let Some(change) = batch.finish(&root) {
                let _ = app.emit_to("main", EVENT, change);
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
}

impl Batch {
    fn add(&mut self, root: &Path, event: notify::Result<Event>) {
        let Ok(event) = event else {
            self.overflow = true;
            return;
        };
        if event.need_rescan() {
            self.overflow = true;
        }
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        for path in &event.paths {
            match classify(root, path) {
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
        if self.paths.is_empty() && !self.packages && !self.overflow {
            return None;
        }
        Some(ProjectChanged {
            root: root.to_string(),
            paths: self.paths.into_iter().collect(),
            structure: self.structure || self.overflow,
            packages: self.packages,
            overflow: self.overflow,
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
    let watcher = start(app, root.clone())?;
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
        assert!(matches!(classify(root, Path::new("/p/src/a.ts")), Place::Source(rel) if rel == "src/a.ts"));
        assert!(matches!(classify(root, Path::new("/p/node_modules/react/index.js")), Place::Packages));
        assert!(matches!(classify(root, Path::new("/node_modules/react")), Place::Packages));
        assert!(matches!(classify(root, Path::new("/p/node_modules/.vite/deps/a.js")), Place::Ignored));
        assert!(matches!(classify(root, Path::new("/p/.git/index")), Place::Ignored));
        assert!(too_broad(Path::new("/")));
    }
}
