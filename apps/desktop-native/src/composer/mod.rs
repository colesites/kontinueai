// What a message box knows beyond its text: the `/` and `@` lists above it,
// commands and skills, drafts put aside, and lists that go on by themselves.

pub mod lines;
pub mod mentions;
pub mod slash;
pub mod stash;

/// Something is being typed after a `/` or an `@`, right before the caret.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked { pub mention: bool, /** Where its `/` or `@` is, in bytes. */ pub at: usize, pub words: String }

pub fn asked(text: &str, caret: usize) -> Option<Asked> {
    let before = text.get(..caret)?;
    let start = before.rfind(char::is_whitespace).map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
    let word = &before[start..];
    let found = |mention, words: &str| Some(Asked { mention, at: start, words: words.into() });
    match word.chars().next()? {
        '@' if !word[1..].contains('@') => found(true, &word[1..]),
        '/' if word[1..].chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '_' | '-')) => found(false, &word[1..]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_opens_only_for_the_word_at_the_caret() {
        let words = |text: &str| asked(text, text.len()).map(|one| (one.mention, one.at, one.words));
        assert_eq!(words("/re"), Some((false, 0, "re".into())));
        assert_eq!(words("look at /git"), Some((false, 8, "git".into())));
        assert_eq!(words("é\n@src/app"), Some((true, 3, "src/app".into())));
        // A path or an address is neither.
        assert_eq!(words("/usr/bin"), None);
        assert_eq!(words("me@home"), None);
        assert_eq!(words("@a "), None);
        assert_eq!(asked("/review this", 3), Some(Asked { mention: false, at: 0, words: "re".into() }));
        assert_eq!(asked("", 0), None);
    }
}
