// A unified diff, by file and line.

use std::collections::BTreeSet;

#[derive(Debug, Default, Clone)]
pub struct FileChange {
    pub path: String,
    pub added: Vec<(u32, String)>,
    pub removed: Vec<String>,
    /// Unchanged lines shown around the change.
    pub around: Vec<(u32, String)>,
    /// What git prints after `@@`: usually the function the lines are in.
    pub inside: Vec<String>,
    /// The change as the reviewer reads it, with the new file's line numbers
    /// written in so a finding can name them.
    pub numbered: String,
}

impl FileChange {
    /// Lines of the new file that this change touches, or that sit right next
    /// to something it removed.
    pub fn touched(&self) -> BTreeSet<u32> {
        self.added.iter().map(|(line, _)| *line).collect()
    }

    pub fn text(&self) -> String {
        self.added.iter().map(|(_, text)| text.as_str()).chain(self.removed.iter().map(String::as_str)).collect::<Vec<_>>().join("\n")
    }
}

fn name(line: &str) -> Option<String> {
    let path = line.trim_end_matches('\t').trim_matches('"');
    (path != "/dev/null").then(|| path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")).unwrap_or(path).to_string())
}

pub fn parse(diff: &str) -> Vec<FileChange> {
    let mut files: Vec<FileChange> = Vec::new();
    let mut at = 0u32;
    // How many old and new lines the current hunk still has: a removed line
    // that reads "-- a/x" is not a header.
    let (mut old_left, mut new_left) = (0u32, 0u32);
    for line in diff.lines() {
        if old_left == 0 && new_left == 0 {
            if line.starts_with("diff --git ") {
                files.push(FileChange::default());
                continue;
            }
            let Some(file) = files.last_mut() else { continue };
            if let Some(path) = line.strip_prefix("--- ").and_then(name) {
                file.path = path;
            } else if let Some(path) = line.strip_prefix("+++ ").and_then(name) {
                file.path = path;
            } else if let Some(path) = line.strip_prefix("rename to ") {
                file.path = path.trim_matches('"').to_string();
            } else if let Some(rest) = line.strip_prefix("@@ -") {
                let mut parts = rest.splitn(3, ' ');
                let range = |text: &str| {
                    let mut numbers = text.trim_start_matches('+').split(',').map(|n| n.parse::<u32>().unwrap_or(0));
                    (numbers.next().unwrap_or(0), numbers.next().unwrap_or(1))
                };
                old_left = range(parts.next().unwrap_or("")).1;
                (at, new_left) = range(parts.next().unwrap_or(""));
                if let Some(inside) = parts.next().map(|text| text.trim_start_matches('@').trim()).filter(|text| !text.is_empty()) {
                    file.numbered.push_str(&format!("\n@@ line {at} {inside}"));
                    file.inside.push(inside.to_string());
                } else {
                    file.numbered.push_str(&format!("\n@@ line {at}"));
                }
            }
            continue;
        }
        let Some(file) = files.last_mut() else { continue };
        match line.as_bytes().first() {
            Some(b'+') => {
                file.numbered.push_str(&format!("\n{at:>5} + {}", &line[1..]));
                file.added.push((at, line[1..].to_string()));
                at += 1;
                new_left = new_left.saturating_sub(1);
            }
            Some(b'-') => {
                file.numbered.push_str(&format!("\n      - {}", &line[1..]));
                file.removed.push(line[1..].to_string());
                old_left = old_left.saturating_sub(1);
            }
            Some(b'\\') => {}
            _ => {
                file.numbered.push_str(&format!("\n{at:>5}   {}", line.get(1..).unwrap_or("")));
                file.around.push((at, line.get(1..).unwrap_or("").to_string()));
                at += 1;
                old_left = old_left.saturating_sub(1);
                new_left = new_left.saturating_sub(1);
            }
        }
    }
    files.retain(|file| !file.path.is_empty());
    files
}
