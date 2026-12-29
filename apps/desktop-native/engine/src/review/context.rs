// What a reviewer needs besides the change: how the project is laid out, its
// own instructions, who uses what changed, and which tests exist. Found with
// git alone, so it works in any language and takes milliseconds.

use super::diff::FileChange;
use super::git;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

const SYMBOLS_PER_FILE: usize = 10;
const SYMBOLS: usize = 40;
const USES_PER_SYMBOL: usize = 8;
const INSTRUCTION_CHARS: usize = 8_000;
const INSTRUCTIONS_CHARS: usize = 20_000;

/// Named things defined on a line, across common languages. A plain `const x =`
/// counts only when exported or a function: locals have no users elsewhere.
static DEFINES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        \b(?:function\*?|fn|def|class|interface|struct|enum|trait|func|fun|type|macro_rules!)\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]{2,})
        | \bexport\s+(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]{2,})
        | ^\s*(?:const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]{2,})\s*=\s*(?:async\s*)?(?:\(|function|[A-Za-z_$]+\s*=>)
        | \bpub(?:\([^)]*\))?\s+(?:const|static)\s+([A-Za-z_][A-Za-z0-9_]{2,})",
    )
    .expect("valid pattern")
});

/// Names too common for a text search to say anything.
const COMMON: &[&str] = &["main", "new", "get", "set", "run", "init", "test", "default", "from", "into", "render", "props", "Props", "setup", "handler", "index", "start", "stop", "close", "open", "read", "write", "load", "save", "update", "parse", "name"];

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContext {
    pub path: String,
    /// Ready to put under the file's diff. Empty when nothing was found.
    pub notes: String,
}

pub fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.contains(".test.") || name.contains(".spec.") || name.contains("_test.") || name.starts_with("test_") || path.split('/').any(|part| matches!(part, "tests" | "__tests__" | "test" | "spec"))
}

pub fn symbols(file: &FileChange) -> Vec<String> {
    let mut found = BTreeSet::new();
    // The function a changed line is in: the closest definition above it.
    let inside = file.added.iter().filter_map(|(line, _)| file.around.iter().rev().find(|(at, text)| at < line && DEFINES.is_match(text))).map(|(_, text)| text);
    let lines = file.added.iter().map(|(_, text)| text).chain(&file.removed).chain(&file.inside).chain(inside);
    for line in lines {
        for hit in DEFINES.captures_iter(line) {
            if let Some(name) = hit.iter().skip(1).flatten().next().map(|m| m.as_str()) {
                if !COMMON.contains(&name) {
                    found.insert(name.to_string());
                }
            }
        }
    }
    found.into_iter().take(SYMBOLS_PER_FILE).collect()
}

/// Lines elsewhere that use each name: name → "path:line: code".
fn uses(root: &str, names: &BTreeSet<String>) -> BTreeMap<String, Vec<(String, String)>> {
    let mut found: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    if names.is_empty() {
        return found;
    }
    let mut args = vec!["grep", "-m", "20", "-n", "-w", "-F", "-I", "--untracked", "--no-color"];
    for name in names {
        args.extend(["-e", name.as_str()]);
    }
    args.extend(["--", ".", ":(exclude,glob)**/*.lock", ":(exclude,glob)**/*.min.*", ":(exclude,glob)**/*.map", ":(exclude,glob)**/dist/**", ":(exclude,glob)**/generated/**", ":(exclude,glob)**/*.md"]);
    // Git before 2.38, which Ubuntu 22.04 has, doesn't know `-m`. Finding nothing says nothing.
    let out = git(root, &args).or_else(|why| if why.trim().is_empty() { Err(why) } else { args.drain(1..3); git(root, &args) });
    let Ok(out) = out else { return found };
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for line in out.lines() {
        let mut parts = line.splitn(3, ':');
        let (Some(path), Some(number), Some(code)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let count = seen.entry(path).or_default();
        *count += 1;
        if *count > 20 {
            continue;
        }
        for name in names {
            let whole = code.match_indices(name.as_str()).any(|(at, _)| {
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                !word(code[..at].chars().next_back()) && !word(code[at + name.len()..].chars().next())
            });
            if whole {
                let code: String = code.trim().chars().take(160).collect();
                found.entry(name.clone()).or_default().push((path.to_string(), format!("{path}:{number}: {code}")));
            }
        }
    }
    found
}

/// `src/lib/pay.ts` → tests whose name has "pay" as a whole part.
fn tests_for<'a>(path: &str, tests: &[&'a str]) -> Vec<&'a str> {
    let stem = |path: &str| path.rsplit('/').next().unwrap_or(path).split('.').next().unwrap_or("").to_lowercase();
    let own = stem(path);
    if own.len() < 3 || matches!(own.as_str(), "index" | "mod" | "main" | "lib" | "page" | "route" | "layout") {
        let dir = path.rsplit_once('/').map_or("", |(dir, _)| dir);
        return tests.iter().copied().filter(|test| test.rsplit_once('/').map_or("", |(dir, _)| dir) == dir).take(3).collect();
    }
    tests
        .iter()
        .copied()
        .filter(|test| {
            let name = stem(test);
            name == own || name.trim_end_matches("_test") == own || name.trim_start_matches("test_") == own
        })
        .take(4)
        .collect()
}

pub fn for_files(root: &str, files: &[FileChange], listing: &str) -> Vec<FileContext> {
    let tests: Vec<&str> = listing.lines().filter(|path| is_test(path)).collect();
    let by_file: Vec<Vec<String>> = files.iter().map(symbols).collect();
    let names: BTreeSet<String> = by_file.iter().flatten().take(SYMBOLS).cloned().collect();
    let used = uses(root, &names);
    files
        .iter()
        .zip(by_file)
        .map(|(file, names)| {
            let mut notes = Vec::new();
            for name in names {
                let places: Vec<&str> = used.get(&name).into_iter().flatten().filter(|(path, _)| *path != file.path).map(|(_, line)| line.as_str()).collect();
                if places.is_empty() {
                    continue;
                }
                let more = places.len().saturating_sub(USES_PER_SYMBOL);
                notes.push(format!(
                    "Used in, `{name}`:\n{}{}",
                    places.iter().take(USES_PER_SYMBOL).map(|line| format!("  {line}")).collect::<Vec<_>>().join("\n"),
                    if more > 0 { format!("\n  and {more} more") } else { String::new() }
                ));
            }
            if !is_test(&file.path) {
                let found = tests_for(&file.path, &tests);
                if !found.is_empty() {
                    notes.push(format!("Tests: {}", found.join(", ")));
                }
            }
            FileContext { path: file.path.clone(), notes: notes.join("\n") }
        })
        .collect()
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.trim().to_string();
    }
    format!("{}\n[cut]", text.chars().take(limit).collect::<String>().trim())
}

/// Folders above the changed files, the project itself first.
fn folders(files: &[FileChange]) -> Vec<String> {
    let mut all = BTreeSet::from([String::new()]);
    for file in files {
        let mut dir = file.path.as_str();
        while let Some((parent, _)) = dir.rsplit_once('/') {
            all.insert(parent.to_string());
            dir = parent;
        }
    }
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|dir| dir.matches('/').count() + usize::from(!dir.is_empty()));
    all
}

fn at(root: &str, dir: &str, name: &str) -> std::path::PathBuf {
    Path::new(root).join(dir).join(name)
}

fn instructions(root: &str, folders: &[String]) -> String {
    let mut seen = BTreeSet::new();
    let mut out = String::new();
    for dir in folders {
        for name in ["REVIEW.md", "AGENTS.md", "CLAUDE.md", ".cursorrules", ".github/copilot-instructions.md"] {
            let Ok(text) = std::fs::read_to_string(at(root, dir, name)) else { continue };
            // AGENTS.md and CLAUDE.md are often the same text twice.
            if text.trim().is_empty() || !seen.insert(text.trim().to_string()) || out.len() > INSTRUCTIONS_CHARS {
                continue;
            }
            let shown = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
            out.push_str(&format!("### {shown}\n{}\n\n", clip(&text, INSTRUCTION_CHARS)));
        }
    }
    out
}

/// Versions of the packages the changed files import, from the nearest manifests.
fn versions(root: &str, folders: &[String], files: &[FileChange]) -> String {
    let mut out = BTreeSet::new();
    let code = files.iter().flat_map(|file| std::fs::read_to_string(Path::new(root).join(&file.path))).collect::<Vec<_>>().join("\n");
    for dir in folders {
        if let Some(manifest) = std::fs::read_to_string(at(root, dir, "package.json")).ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
            for group in ["dependencies", "devDependencies", "peerDependencies"] {
                for (name, version) in manifest[group].as_object().into_iter().flatten() {
                    let imported = ["\"", "'"].iter().any(|q| code.contains(&format!("{q}{name}{q}")) || code.contains(&format!("{q}{name}/")));
                    if imported || matches!(name.as_str(), "typescript" | "react" | "next") {
                        out.insert(format!("{name} {}", version.as_str().unwrap_or("")));
                    }
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(at(root, dir, "Cargo.toml")) {
            let mut inside = false;
            for line in text.lines() {
                if line.starts_with('[') {
                    inside = line.contains("dependencies");
                } else if let Some((name, version)) = line.split_once('=').filter(|_| inside) {
                    if code.contains(&name.trim().replace('-', "_")) {
                        out.insert(format!("{} {}", name.trim(), clip(version, 60)));
                    }
                }
            }
        }
    }
    out.into_iter().take(60).collect::<Vec<_>>().join(", ")
}

fn layout(listing: &str) -> String {
    let mut folders: BTreeMap<String, usize> = BTreeMap::new();
    for path in listing.lines() {
        let parts: Vec<_> = path.split('/').collect();
        let depth = parts.len().saturating_sub(1).min(3);
        if depth > 0 {
            *folders.entry(parts[..depth].join("/")).or_default() += 1;
        }
    }
    let mut largest: Vec<_> = folders.into_iter().collect();
    largest.sort_by(|a, b| b.1.cmp(&a.1));
    largest.truncate(40);
    largest.sort();
    largest.iter().map(|(dir, count)| format!("{dir}/ ({count})")).collect::<Vec<_>>().join("\n")
}

/// How many of the findings that weren't wanted a reviewer is told, the newest.
const LEARNED: usize = 60;

/// Beside the repository's own files, so that every worktree has the same and
/// none is committed. What a team shares goes into REVIEW.md.
fn learned_at(root: &str) -> Option<std::path::PathBuf> {
    Some(crate::kode_import::git_common_dir(std::path::Path::new(root))?.join("kontinue/review.md"))
}

fn learned(root: &str) -> String {
    let text = learned_at(root).and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|line| line.starts_with("- ")).collect();
    all[all.len().saturating_sub(LEARNED)..].join("\n")
}

/// Keeps a finding that nobody wants to see again.
pub fn learn(root: &str, file: &str, title: &str) -> Result<(), String> {
    let path = learned_at(root).ok_or("This project isn't a git repository.")?;
    let line = format!("- {} (in {file})", title.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    if text.lines().any(|one| one == line) {
        return Ok(());
    }
    text.push_str(&line);
    text.push('\n');
    let folder = path.parent().ok_or("That couldn't be kept.")?;
    std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&path, text)).map_err(|error| format!("That couldn't be kept: {error}"))
}

/// The part that is the same for every file of the change.
pub fn project(root: &str, files: &[FileChange], listing: &str) -> String {
    let folders = folders(files);
    let mut out = Vec::new();
    let rules = instructions(root, &folders);
    if !rules.is_empty() {
        out.push(format!("## Project instructions\n\n{}", rules.trim()));
    }
    let learned = learned(root);
    if !learned.is_empty() {
        out.push(format!("## Not wanted here\n\nThe people of this project saw these findings and said no. Report neither them nor others of the same kind:\n\n{learned}"));
    }
    let versions = versions(root, &folders, files);
    if !versions.is_empty() {
        out.push(format!("## Packages in use\n\n{versions}"));
    }
    out.push(format!("## Project layout (files per folder)\n\n{}", layout(listing)));
    out.join("\n\n")
}
