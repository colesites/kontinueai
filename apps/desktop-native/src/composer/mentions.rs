// The `@` list: the project one folder at a time (its root first), or, once
// you type, every file.
//
//   ""        → root folders and files
//   "src/"    → what is inside src
//   "src/app" → inside src, names with "app"
//   "button"  → matches at the root, then files anywhere

use std::collections::HashSet;

const MOST: usize = 40;

/// Folders have no slash at the end of their path.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub path: String, pub name: String, pub folder: bool, /** Its folder, or "". */ pub parent: String }

fn inside(files: &[String], dir: &str) -> Vec<Entry> {
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let mut folders = HashSet::new();
    let mut found: Vec<Entry> = files.iter().filter_map(|file| {
        let rest = file.strip_prefix(&prefix)?;
        match rest.split_once('/') {
            Some((name, _)) => folders.insert(name).then(|| Entry { path: format!("{prefix}{name}"), name: name.into(), folder: true, parent: dir.into() }),
            None => (!rest.is_empty()).then(|| Entry { path: file.clone(), name: rest.into(), folder: false, parent: dir.into() }),
        }
    }).collect();
    found.sort_by_cached_key(|one| (!one.folder, one.name.to_lowercase(), one.name.clone()));
    found
}

/// Names that start with the words first, then those that have them.
fn rank(entries: Vec<Entry>, words: &str) -> Vec<Entry> {
    let words = words.to_lowercase();
    let (mut first, rest): (Vec<_>, Vec<_>) = entries.into_iter().filter(|one| one.name.to_lowercase().contains(&words)).partition(|one| one.name.to_lowercase().starts_with(&words));
    first.extend(rest);
    first
}

/// The folder the words are in: "src" of "src/app".
pub fn folder(words: &str) -> &str { words.rsplit_once('/').map_or("", |(dir, _)| dir) }

pub fn entries(files: &[String], words: &str) -> Vec<Entry> {
    let mut found = match words.rsplit_once('/') {
        Some((dir, name)) => rank(inside(files, dir.trim_matches('/')), name),
        None => {
            let mut root = rank(inside(files, ""), words);
            if !words.is_empty() {
                let low = words.to_lowercase();
                let deep = files.iter().filter_map(|file| {
                    let (parent, name) = file.rsplit_once('/')?;
                    name.to_lowercase().contains(&low).then(|| Entry { path: file.clone(), name: name.into(), folder: false, parent: parent.into() })
                });
                root.extend(rank(deep.collect(), words));
            }
            root
        }
    };
    found.truncate(MOST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_open_and_words_search_everywhere() {
        let files: Vec<String> = ["src/app/page.tsx", "src/app.css", "src/my-app.ts", "README.md", "docs/app/notes.md"].map(String::from).to_vec();
        let paths = |words: &str| entries(&files, words).into_iter().map(|one| one.path).collect::<Vec<_>>();
        assert_eq!(paths(""), ["docs", "src", "README.md"]);
        assert_eq!(paths("src/"), ["src/app", "src/app.css", "src/my-app.ts"]);
        assert_eq!(paths("src/my"), ["src/my-app.ts"]);
        assert_eq!(paths("app"), ["src/app.css", "src/my-app.ts"]);
        assert_eq!(paths("read"), ["README.md"]);
        assert!(paths("nothing").is_empty());
        assert_eq!(folder("src/app/"), "src/app");
    }
}
