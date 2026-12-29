// Holding a finding against the code before anyone sees it. Models misplace
// lines and sometimes quote code that doesn't exist; both can be told without
// another model.

use super::diff::FileChange;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct Claim {
    pub file: String,
    pub line: Option<u32>,
    #[serde(default)]
    pub evidence: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Verdict {
    pub ok: bool,
    pub file: String,
    pub line: Option<u32>,
    pub reason: Option<&'static str>,
}

/// How far from a changed line a finding may point.
const NEAR: u32 = 6;

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn check(claim: &Claim, files: &[FileChange]) -> Verdict {
    let named = claim.file.trim().trim_start_matches("./");
    let no = |reason| Verdict { ok: false, file: named.to_string(), line: None, reason: Some(reason) };
    let ends = |long: &str, short: &str| long.len() > short.len() && long.ends_with(short) && long.as_bytes()[long.len() - short.len() - 1] == b'/';
    let Some(file) = files.iter().find(|file| file.path == named).or_else(|| files.iter().find(|file| !named.is_empty() && (ends(&file.path, named) || ends(named, &file.path)))) else {
        return no("It is about a file this change doesn't touch.");
    };
    let quoted: Vec<String> = claim
        .evidence
        .lines()
        .map(|line| squeeze(line.trim_start().strip_prefix(['+', '-']).filter(|_| !line.starts_with("--")).unwrap_or(line)))
        // A lone bracket is in every file.
        .filter(|line| line.chars().filter(|c| c.is_alphanumeric()).count() >= 3)
        .collect();
    let Some(first) = quoted.first() else { return no("It doesn't quote the code it is about.") };
    let touched = file.touched();
    let mut lines: Vec<(u32, String)> = file.added.iter().chain(&file.around).map(|(line, text)| (*line, squeeze(text))).collect();
    lines.sort_by_key(|(line, _)| *line);
    let matches = |text: &str, quote: &str| !text.is_empty() && (text.contains(quote) || (text.len() > 12 && quote.contains(text)));
    let near = |line: u32| touched.range(line.saturating_sub(NEAR)..=line + NEAR).next().is_some() || touched.is_empty();
    let wanted = claim.line.unwrap_or(0);
    let place = lines.iter().filter(|(line, text)| matches(text, first) && near(*line)).map(|(line, _)| *line).min_by_key(|line| (!touched.contains(line), line.abs_diff(wanted)));
    // Every quoted line has to be there, not just the first.
    let everywhere = |quote: &String| lines.iter().any(|(_, text)| matches(text, quote)) || file.removed.iter().any(|text| matches(&squeeze(text), quote));
    if !quoted.iter().all(everywhere) {
        return no("The code it quotes isn't in this change.");
    }
    match place {
        Some(line) => Verdict { ok: true, file: file.path.clone(), line: Some(line), reason: None },
        // Something that was taken out has no line in the new file.
        None if file.removed.iter().any(|text| matches(&squeeze(text), first)) => {
            let line = claim.line.filter(|line| lines.iter().any(|(at, _)| at == line));
            Verdict { ok: true, file: file.path.clone(), line, reason: None }
        }
        None => no("It is about code this change didn't touch."),
    }
}
