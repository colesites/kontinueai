// A new line inside a list starts the next item: "2. " after "1. …", another
// "- " after "- …". A new line on an empty item ends the list instead.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, PartialEq)]
pub struct Edit { pub from: usize, pub to: usize, pub insert: String, pub caret: usize }

static NUMBERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([ \t]*)(\d{1,9})([.)])([ \t]+)").expect("valid pattern"));
static BULLET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([ \t]*)([-*+•])([ \t]+)(\[[ xX]\][ \t]+)?").expect("valid pattern"));

/// The items right below count on from the new one, so no number appears twice.
fn renumber(rest: &str, indent: &str, mark: &str, last: u64) -> String {
    let mut lines: Vec<String> = rest.split('\n').map(str::to_string).collect();
    let mut next = last + 1;
    // The first piece is the remainder of the line being split.
    for line in lines.iter_mut().skip(1) {
        match NUMBERED.captures(line).filter(|item| &item[1] == indent && &item[3] == mark) {
            Some(item) => {
                let new = format!("{indent}{next}{mark}{}{}", &item[4], &line[item[0].len()..]);
                *line = new;
                next += 1;
            }
            // Lines indented under an item belong to it; anything else ends the list.
            None if line.strip_prefix(indent).is_some_and(|rest| rest.starts_with([' ', '\t'])) => {}
            None => break,
        }
    }
    lines.join("\n")
}

/// What a new line at the caret should do, or None for a plain one.
pub fn go_on(text: &str, start: usize, end: usize) -> Option<Edit> {
    let first = text.get(..start)?.rfind('\n').map_or(0, |at| at + 1);
    let line = &text[first..start];
    let rest = text.get(end..)?;
    let after = rest.split('\n').next().unwrap_or_default();
    let number = NUMBERED.captures(line);
    let bullet = if number.is_some() { None } else { BULLET.captures(line) };
    let marker = number.as_ref().or(bullet.as_ref())?[0].len();
    if start == end && line[marker..].trim().is_empty() && after.trim().is_empty() {
        return Some(Edit { from: first, to: start + after.len(), insert: String::new(), caret: first });
    }
    if let Some(item) = bullet {
        let insert = format!("\n{}{}{}{}", &item[1], &item[2], &item[3], if item.get(4).is_some() { "[ ] " } else { "" });
        return Some(Edit { from: start, to: end, caret: start + insert.len(), insert });
    }
    let item = number?;
    let next = item[2].parse::<u64>().ok()? + 1;
    let insert = format!("\n{}{next}{}{}", &item[1], &item[3], &item[4]);
    let counted = renumber(rest, &item[1], &item[3], next);
    Some(Edit { from: start, to: text.len(), caret: start + insert.len(), insert: insert + &counted })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<String> {
        let caret = text.find('|').unwrap();
        let text = text.replacen('|', "", 1);
        go_on(&text, caret, caret).map(|edit| {
            let mut new = format!("{}{}{}", &text[..edit.from], edit.insert, &text[edit.to..]);
            new.insert(edit.caret, '|');
            new
        })
    }

    #[test]
    fn a_list_goes_on_and_ends() {
        assert_eq!(at("1. one|").unwrap(), "1. one\n2. |");
        assert_eq!(at("- one|").unwrap(), "- one\n- |");
        assert_eq!(at("- [x] done|").unwrap(), "- [x] done\n- [ ] |");
        assert_eq!(at("1. one\n2. |").unwrap(), "1. one\n|");
        assert_eq!(at("plain|"), None);
    }

    #[test]
    fn the_numbers_below_move_up() {
        assert_eq!(at("1. one|\n2. two\n   more\n3. three\nend\n4. x").unwrap(), "1. one\n2. |\n3. two\n   more\n4. three\nend\n4. x");
        // Another kind of list isn't counted.
        assert_eq!(at("  1) é|\n2) b").unwrap(), "  1) é\n  2) |\n2) b");
    }
}
