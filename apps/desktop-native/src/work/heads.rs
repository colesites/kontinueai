// Which branch a folder is on, read from git's own file. That is cheap enough
// to look at all the time, so a switch shows at once whoever made it: an agent
// in the middle of a turn, a terminal, another app.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Heads(HashMap<String, (PathBuf, String)>);

/// Git's HEAD for a folder, which can be inside a repository or a worktree.
fn file(root: &Path) -> Option<PathBuf> {
    root.ancestors().find_map(|dir| {
        let git = dir.join(".git");
        let kind = std::fs::metadata(&git).ok()?;
        if kind.is_dir() {
            return Some(git.join("HEAD"));
        }
        // A worktree has a file that says where its own part is.
        let place = std::fs::read_to_string(&git).ok()?;
        Some(dir.join(place.trim().strip_prefix("gitdir:")?.trim()).join("HEAD"))
    })
}

impl Heads {
    /// True when this folder is on something else than `known`, or than last time.
    pub fn moved(&mut self, root: &str, known: &str) -> bool {
        let Some(file) = self.0.get(root).map(|(file, _)| file.clone()).or_else(|| file(Path::new(root))) else { return false };
        let Ok(now) = std::fs::read_to_string(&file) else {
            self.0.remove(root);
            return false;
        };
        match self.0.insert(root.into(), (file, now.clone())) {
            Some((_, before)) => before != now,
            None => now.trim().strip_prefix("ref: refs/heads/").is_some_and(|branch| !known.is_empty() && branch != known),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_is_seen_in_a_repository_a_folder_in_it_and_a_worktree() {
        let dir = std::env::temp_dir().join(format!("kontinue-heads-{}", std::process::id()));
        let (inner, tree, own) = (dir.join("app/web"), dir.join("tree"), dir.join("app/.git/worktrees/tree"));
        for one in [&inner, &tree, &own] { std::fs::create_dir_all(one).unwrap(); }
        let main = dir.join("app/.git/HEAD");
        std::fs::write(&main, "ref: refs/heads/main\n").unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", own.display())).unwrap();
        std::fs::write(own.join("HEAD"), "ref: refs/heads/feat/a\n").unwrap();
        let mut heads = Heads::default();
        let (inner, tree) = (inner.to_string_lossy().to_string(), tree.to_string_lossy().to_string());
        assert!(!heads.moved(&inner, "main") && heads.moved(&tree, "main") && !heads.moved(&tree, "main"));
        std::fs::write(&main, "ref: refs/heads/next\n").unwrap();
        assert!(heads.moved(&inner, "main") && !heads.moved(&inner, "main"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!heads.moved(&inner, "main"));
    }
}
