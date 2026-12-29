// ⌘P: jump to any file of the project by typing part of its name or path.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kontinue_ui::{Files, QuickFile};
use slint::ComponentHandle;

use super::{App, MainWindow, Over, Work, model};
use crate::side::tree;
use crate::work::Do;

const MOST: usize = 60;
const FRESH: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Known { reading: bool, root: String, at: Option<Instant>, files: Option<Arc<Vec<String>>> }

thread_local!(static KNOWN: RefCell<Known> = RefCell::default());

/// How well a path fits what you typed, its letters in order; None when it doesn't.
pub fn score(path: &str, words: &str) -> Option<f64> {
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path).to_string();
    let words: String = words.to_lowercase().split_whitespace().collect();
    if words.is_empty() { return Some(0.0) }
    let letters: Vec<char> = path.chars().collect();
    let (mut score, mut from, mut last) = (0.0, 0, None::<usize>);
    for letter in words.chars() {
        let at = letters[from..].iter().position(|one| *one == letter)? + from;
        if last.is_some_and(|last| at == last + 1) { score += 5.0; }
        if at == 0 || ['/', '.', '-', '_'].contains(&letters[at - 1]) { score += 4.0; }
        score -= (at - from).min(10) as f64 * 0.1;
        (last, from) = (Some(at), at + 1);
    }
    if name.contains(&words) { score += if name.starts_with(&words) { 30.0 } else { 20.0 }; }
    Some(score - letters.len() as f64 * 0.01)
}

pub fn best(files: &[String], words: &str, most: usize) -> Vec<String> {
    if words.trim().is_empty() { return files.iter().take(most).cloned().collect() }
    let mut found: Vec<(f64, &String)> = files.iter().filter_map(|path| Some((score(path, words)?, path))).collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().take(most).map(|(_, path)| path.clone()).collect()
}

fn show(window: &MainWindow, words: &str) {
    let files = window.global::<Files>();
    KNOWN.with_borrow(|known| {
        files.set_quick_known(known.files.is_some());
        let found = known.files.as_ref().map(|all| best(all, words, MOST)).unwrap_or_default();
        files.set_quick(model(found.into_iter().map(|path| QuickFile { name: tree::name(&path).into(), folder: tree::parent(&path).into(), icon: super::pictures::file_icon(&path), path: path.into() })));
    });
}

pub fn open(window: &MainWindow) {
    let root = window.global::<Work>().get_root().to_string();
    let fresh = KNOWN.with_borrow_mut(|known| {
        if known.root != root { *known = Known { root: root.clone(), ..Known::default() }; }
        known.at.is_some_and(|at| at.elapsed() < FRESH)
    });
    show(window, "");
    window.global::<App>().set_over(Over::Files);
    if !fresh { read(window, root, |window| show(window, &window.global::<Files>().get_quick_words())); }
}

/// A project's files, for the `@` list. When they aren't known (well), `then`
/// runs once they are.
pub fn of(window: &MainWindow, root: &str, then: fn(&MainWindow)) -> Option<Arc<Vec<String>>> {
    let (files, fresh) = KNOWN.with_borrow_mut(|known| {
        if known.root != root { *known = Known { root: root.into(), ..Known::default() }; }
        let fresh = known.at.is_some_and(|at| at.elapsed() < FRESH) || known.reading;
        known.reading |= !fresh;
        (known.files.clone(), fresh)
    });
    if !fresh { read(window, root.into(), then); }
    files
}

fn read(window: &MainWindow, root: String, then: fn(&MainWindow)) {
    let weak = window.as_weak();
    std::thread::spawn(move || {
        let found = engine::api::project_files(root.clone()).unwrap_or_default();
        let _ = weak.upgrade_in_event_loop(move |window| {
            KNOWN.with_borrow_mut(|known| if known.root == root { (known.files, known.at, known.reading) = (Some(Arc::new(found)), Some(Instant::now()), false); });
            then(&window);
        });
    });
}

/// Files came or went.
pub fn stale() { KNOWN.with_borrow_mut(|known| known.at = None); }

pub fn wire(window: &MainWindow) {
    let files = window.global::<Files>();
    let weak = window.as_weak();
    files.on_quick_typed(move |words| if let Some(window) = weak.upgrade() { show(&window, &words) });
    let weak = window.as_weak();
    files.on_quick_picked(move |path| if let Some(window) = weak.upgrade() {
        window.global::<App>().set_over(Over::None);
        super::files::tell(Do::OpenFile { root: window.global::<Work>().get_root().into(), path: path.into(), keep: true, beside: false });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_before_scattered_letters() {
        let files: Vec<String> = ["src/components/art.ts", "src/cart.ts", "docs/careful.md"].map(String::from).to_vec();
        assert_eq!(best(&files, "cart", 9), ["src/cart.ts", "src/components/art.ts"]);
        assert_eq!(best(&files, " ", 2).len(), 2);
        assert_eq!(score("a.ts", "z"), None);
    }
}
