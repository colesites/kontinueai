// What you type, as the keys of a US keyboard: the way a simulator takes them.

/// A key's number on a USB keyboard, and whether shift is held.
pub fn key(letter: char) -> Option<(u8, bool)> {
    const ROW: &str = "1234567890\n\u{1b}\u{8}\t -=[]\\\u{0};'`,./";
    const SHIFTED: &str = "!@#$%^&*()\0\0\0\0\0_+{}|\0:\"~<>?";
    if letter.is_ascii_alphabetic() { return Some((letter.to_ascii_lowercase() as u8 - b'a' + 4, letter.is_ascii_uppercase())) }
    if letter == '\0' { return None }
    let place = |row: &str| row.chars().position(|one| one == letter).map(|at| at as u8 + 30);
    place(ROW).map(|code| (code, false)).or_else(|| place(SHIFTED).map(|code| (code, true)))
}

/// Keys that write nothing, by the names agents use.
pub fn named(name: &str) -> Option<(u8, u8)> {
    // On a USB keyboard, and on Android.
    Some(match name.to_lowercase().as_str() {
        "enter" | "return" => (40, 66),
        "escape" | "esc" => (41, 111),
        "backspace" | "delete" => (42, 67),
        "tab" => (43, 61),
        "space" => (44, 62),
        "right" => (79, 22),
        "left" => (80, 21),
        "down" => (81, 20),
        "up" => (82, 19),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_the_keys_of_a_us_keyboard() {
        for (letter, code) in [('a', (4, false)), ('Z', (29, true)), ('1', (30, false)), ('0', (39, false)), ('\n', (40, false)), (' ', (44, false)), ('-', (45, false)), ('/', (56, false)), ('?', (56, true)), ('@', (31, true)), ('_', (45, true)), ('"', (52, true)), ('~', (53, true)), (':', (51, true)), ('|', (49, true))] {
            assert_eq!(key(letter), Some(code), "{letter:?}");
        }
        assert_eq!((key('é'), key('\0')), (None, None));
    }
}
