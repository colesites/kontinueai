// The files of a project: which folders are open, and finding one by typing.

use std::collections::{BTreeMap, BTreeSet, HashMap};

const HIDDEN: [&str; 2] = [".git", ".DS_Store"];
const MATCHES: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub path: String, pub folder: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub path: String,
    pub name: String,
    /// Where it is, when it was found by typing.
    pub place: String,
    pub level: i32,
    pub folder: bool,
    pub open: bool,
    /// What git says: "modified", "added", …
    pub mark: String,
    pub current: bool,
    /// A name is being typed here.
    pub naming: bool,
}

/// Naming something: new in a folder, or something that is there.
#[derive(Debug, Clone, PartialEq)]
pub enum Naming { New { dir: String, folder: bool }, Rename { path: String, folder: bool } }

#[derive(Debug, Default)]
pub struct Tree {
    pub inside: BTreeMap<String, Vec<Entry>>,
    pub open: BTreeSet<String>,
    pub all: Option<Vec<String>>,
    pub looking: String,
    pub naming: Option<Naming>,
    /// The folder new things go in.
    pub here: String,
    pub current: String,
    /// Cut or copied, to paste here: its path, and whether it moves.
    pub held: Option<(String, bool)>,
}

pub fn parent(path: &str) -> &str { path.rsplit_once('/').map_or("", |(dir, _)| dir) }
pub fn name(path: &str) -> &str { path.rsplit_once('/').map_or(path, |(_, name)| name) }
pub fn inside(dir: &str, name: &str) -> String { if dir.is_empty() { name.into() } else { format!("{dir}/{name}") } }

/// Every folder above a path, the nearest last.
pub fn above(path: &str) -> Vec<String> {
    path.match_indices('/').map(|(at, _)| path[..at].to_string()).collect()
}

/// A name that isn't taken: "cart copy.ts", "cart copy 2.ts".
pub fn free_name(name: &str, taken: &[String]) -> String {
    if !taken.iter().any(|one| one == name) {
        return name.into();
    }
    let (stem, end) = match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    };
    (1..).map(|n| if n == 1 { format!("{stem} copy{end}") } else { format!("{stem} copy {n}{end}") }).find(|one| !taken.contains(one)).unwrap()
}

/// How well letters typed in order match a path; `None` when they don't.
pub fn score(path: &str, typed: &str) -> Option<f64> {
    let letters: Vec<char> = path.to_lowercase().chars().collect();
    let name_at = letters.iter().rposition(|c| *c == '/').map_or(0, |at| at + 1);
    let typed: Vec<char> = typed.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let (mut total, mut from, mut last) = (0.0, 0, None);
    for want in &typed {
        let at = from + letters[from..].iter().position(|c| c == want)?;
        if last.is_some_and(|last| last + 1 == at) {
            total += 5.0;
        }
        if at == 0 || "/.-_".contains(letters[at - 1]) {
            total += 4.0;
        }
        total -= (at - from).min(10) as f64 * 0.1;
        (last, from) = (Some(at), at + 1);
    }
    let name: String = letters[name_at..].iter().collect();
    let typed: String = typed.into_iter().collect();
    if name.starts_with(&typed) {
        total += 20.0;
    } else if name.contains(&typed) {
        total += 10.0;
    }
    Some(total - letters.len() as f64 * 0.01)
}

pub fn find<'a>(files: &'a [String], typed: &str) -> Vec<&'a str> {
    let mut found: Vec<(f64, &str)> = files.iter().filter_map(|path| Some((score(path, typed)?, path.as_str()))).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(b.1)));
    found.into_iter().take(MATCHES).map(|(_, path)| path).collect()
}

impl Tree {
    pub fn put(&mut self, dir: &str, entries: Vec<Entry>) {
        self.inside.insert(dir.into(), entries.into_iter().filter(|entry| !HIDDEN.contains(&name(&entry.path))).collect());
    }

    /// Folders that are open but haven't been read.
    pub fn unread(&self) -> Vec<String> {
        std::iter::once(String::new()).chain(self.open.iter().cloned()).filter(|dir| !self.inside.contains_key(dir)).collect()
    }

    pub fn rows(&self, marks: &HashMap<&str, &str>) -> Vec<Row> {
        let row = |path: &str| Row { path: path.into(), name: name(path).into(), mark: marks.get(path).map(|mark| mark.to_string()).unwrap_or_default(), current: path == self.current, ..Row::default() };
        if !self.looking.trim().is_empty() {
            return find(self.all.as_deref().unwrap_or_default(), &self.looking).into_iter().map(|path| Row { place: parent(path).into(), ..row(path) }).collect();
        }
        let mut out = Vec::new();
        self.under("", 0, &row, &mut out);
        out
    }

    fn under(&self, dir: &str, level: i32, row: &impl Fn(&str) -> Row, out: &mut Vec<Row>) {
        if let Some(Naming::New { dir: at, folder }) = &self.naming
            && at == dir
        {
            out.push(Row { level, folder: *folder, naming: true, ..Row::default() });
        }
        for entry in self.inside.get(dir).into_iter().flatten() {
            let open = entry.folder && self.open.contains(&entry.path);
            let naming = matches!(&self.naming, Some(Naming::Rename { path, .. }) if *path == entry.path);
            out.push(Row { level, folder: entry.folder, open, naming, ..row(&entry.path) });
            if open {
                self.under(&entry.path, level + 1, row, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_open_folders_in_place_and_hides_git() {
        let mut tree = Tree::default();
        let entry = |path: &str, folder| Entry { path: path.into(), folder };
        tree.put("", vec![entry(".git", true), entry("src", true), entry("README.md", false)]);
        tree.open.insert("src".into());
        assert_eq!(tree.unread(), ["src"]);
        tree.put("src", vec![entry("src/cart.ts", false)]);
        let rows = tree.rows(&HashMap::from([("src/cart.ts", "modified")]));
        assert_eq!(rows.iter().map(|row| (row.name.as_str(), row.level, row.mark.as_str())).collect::<Vec<_>>(), [("src", 0, ""), ("cart.ts", 1, "modified"), ("README.md", 0, "")]);
        tree.naming = Some(Naming::New { dir: "src".into(), folder: false });
        assert!(tree.rows(&HashMap::new())[1].naming);
    }

    #[test]
    fn finds_by_letters_in_order_and_puts_names_first() {
        let files: Vec<String> = ["src/components/Cart.tsx", "docs/cartography/readme.md", "src/car/tank.ts", "zebra.ts"].map(String::from).into();
        assert_eq!(find(&files, "cart"), ["src/components/Cart.tsx", "docs/cartography/readme.md", "src/car/tank.ts"]);
        assert_eq!(find(&files, "zts"), ["zebra.ts"]);
    }

    #[test]
    fn a_copy_never_takes_a_name_that_is_there() {
        let taken = ["cart.ts".to_string(), "cart copy.ts".into(), ".env".into()];
        assert_eq!((free_name("cart.ts", &taken), free_name("new.ts", &taken), free_name(".env", &taken)), ("cart copy 2.ts".into(), "new.ts".into(), ".env copy".into()));
        assert_eq!(above("a/b/c.ts"), ["a", "a/b"]);
    }
}
