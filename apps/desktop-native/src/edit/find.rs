// Find and replace.

use std::ops::Range;

use regex::{Regex, RegexBuilder};

use super::{Buffer, Pos, pos};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Find { pub words: String, pub exact: bool, pub whole: bool, pub pattern: bool }

/// More than this is not worth counting.
const MOST: usize = 20_000;

impl Find {
    pub fn regex(&self) -> Result<Regex, String> {
        let body = if self.pattern { self.words.clone() } else { regex::escape(&self.words) };
        let body = if self.whole { format!(r"\b(?:{body})\b") } else { body };
        RegexBuilder::new(&body).case_insensitive(!self.exact).build().map_err(|_| "That pattern isn't complete.".into())
    }

    /// Every place it is, top to bottom. Looks line by line.
    pub fn all(&self, text: &Buffer) -> Vec<Range<Pos>> { self.within(text, 0..text.len()) }

    pub fn within(&self, text: &Buffer, lines: Range<usize>) -> Vec<Range<Pos>> {
        let Some(regex) = Some(&self.words).filter(|words| !words.is_empty()).and_then(|_| self.regex().ok()) else { return Vec::new() };
        let mut out = Vec::new();
        for line in lines.start..lines.end.min(text.len()) {
            out.extend(regex.find_iter(text.line(line)).filter(|found| !found.is_empty()).map(|found| pos(line, found.start())..pos(line, found.end())));
            if out.len() >= MOST { break }
        }
        out
    }

    /// What replaces this match; `$1` works in a pattern.
    pub fn with(&self, text: &Buffer, range: &Range<Pos>, new: &str) -> String {
        if !self.pattern { return new.into() }
        let (line, mut out) = (text.line(range.start.line), String::new());
        match self.regex().ok().and_then(|regex| regex.captures_at(line, range.start.at)) {
            Some(found) => { found.expand(new, &mut out); out }
            None => new.into(),
        }
    }
}
