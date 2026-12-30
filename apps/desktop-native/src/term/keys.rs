// Keys and the mouse, as a shell expects them (what xterm sends).

use alacritty_terminal::term::TermMode;
use slint::platform::Key;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held { pub shift: bool, pub alt: bool, pub control: bool }

impl Held {
    fn number(self) -> u8 { 1 + self.shift as u8 + 2 * self.alt as u8 + 4 * self.control as u8 }
}

/// None for keys that are text, or mean nothing here.
pub fn encode(text: &str, held: Held, mode: TermMode) -> Option<String> {
    let first = text.chars().next()?;
    let key = |key: Key| first == char::from(key);
    let (app, n) = (mode.contains(TermMode::APP_CURSOR), held.number());
    let arrow = |letter: char| if n > 1 { format!("\x1b[1;{n}{letter}") } else if app { format!("\x1bO{letter}") } else { format!("\x1b[{letter}") };
    let tilde = |code: u8| if n > 1 { format!("\x1b[{code};{n}~") } else { format!("\x1b[{code}~") };
    let lead = if held.alt { "\x1b" } else { "" };
    let only_alt = held == Held { alt: true, ..Held::default() };
    let mac = cfg!(target_os = "macos");
    // By words, the way shells on a Mac are set up.
    if key(Key::LeftArrow) { return Some(if only_alt && mac { "\x1bb".into() } else { arrow('D') }) }
    if key(Key::RightArrow) { return Some(if only_alt && mac { "\x1bf".into() } else { arrow('C') }) }
    if key(Key::UpArrow) { return Some(arrow('A')) }
    if key(Key::DownArrow) { return Some(arrow('B')) }
    if key(Key::Home) { return Some(arrow('H')) }
    if key(Key::End) { return Some(arrow('F')) }
    if key(Key::Insert) { return Some(tilde(2)) }
    if key(Key::Delete) { return Some(tilde(3)) }
    if key(Key::PageUp) { return Some(tilde(5)) }
    if key(Key::PageDown) { return Some(tilde(6)) }
    if key(Key::Return) { return Some(format!("{lead}\r")) }
    if key(Key::Escape) { return Some(format!("{lead}\x1b")) }
    if key(Key::Backtab) || (key(Key::Tab) && held.shift) { return Some("\x1b[Z".into()) }
    if key(Key::Tab) { return Some(format!("{lead}\t")) }
    if key(Key::Backspace) { return Some(format!("{lead}{}", if held.control { '\x08' } else { '\x7f' })) }
    let function = [Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12].into_iter().position(key);
    if let Some(at) = function {
        if at < 4 { let letter = ['P', 'Q', 'R', 'S'][at]; return Some(if n > 1 { format!("\x1b[1;{n}{letter}") } else { format!("\x1bO{letter}") }) }
        return Some(tilde([15, 17, 18, 19, 20, 21, 23, 24][at - 4]));
    }
    if held.control {
        // Some systems already hand over the control letter itself.
        let code = match first.to_ascii_lowercase() {
            letter @ 'a'..='z' => letter as u8 - b'a' + 1,
            ' ' | '@' | '2' => 0,
            '[' | '3' => 27,
            '\\' | '4' => 28,
            ']' | '5' => 29,
            '^' | '6' => 30,
            '_' | '-' | '/' | '7' => 31,
            '8' => 127,
            code if (code as u32) < 27 => code as u8,
            _ => return None,
        };
        return Some(format!("{lead}{}", code as char));
    }
    // Option writes signs on a Mac; elsewhere Alt goes along with the letter.
    (held.alt && !mac && !first.is_control()).then(|| format!("\x1b{text}"))
}

/// What is told of the mouse, when the program inside asked for it.
/// Button 0 to 2, 64 and 65 for the wheel; 3 when it moves with none held.
pub fn mouse(button: u8, down: bool, moved: bool, x: usize, y: usize, held: Held, mode: TermMode) -> Option<String> {
    let wants = if moved { mode.contains(TermMode::MOUSE_MOTION) || (button != 3 && mode.contains(TermMode::MOUSE_DRAG)) } else { mode.intersects(TermMode::MOUSE_MODE) };
    if !wants { return None }
    let extra = 4 * held.shift as u8 + 8 * held.alt as u8 + 16 * held.control as u8 + 32 * moved as u8;
    if mode.contains(TermMode::SGR_MOUSE) { return Some(format!("\x1b[<{};{};{}{}", button + extra, x + 1, y + 1, if down || moved { 'M' } else { 'm' })) }
    let code = if down || moved { button } else { 3 } + extra;
    // The old way has no room for places further out.
    let sign = |n: usize| char::from_u32(n as u32 + 33).filter(|_| n < 95);
    Some(format!("\x1b[M{}{}{}", (code + 32) as char, sign(x)?, sign(y)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_what_xterm_sends() {
        let send = |key: Key, held: Held, mode: TermMode| encode(&slint::SharedString::from(key), held, mode).unwrap();
        let (none, control) = (Held::default(), Held { control: true, ..Held::default() });
        assert_eq!(send(Key::UpArrow, none, TermMode::NONE), "\x1b[A");
        assert_eq!(send(Key::UpArrow, none, TermMode::APP_CURSOR), "\x1bOA");
        assert_eq!(send(Key::RightArrow, control, TermMode::APP_CURSOR), "\x1b[1;5C");
        assert_eq!((send(Key::F1, none, TermMode::NONE), send(Key::F5, none, TermMode::NONE)), ("\x1bOP".into(), "\x1b[15~".into()));
        assert_eq!(send(Key::Backspace, none, TermMode::NONE), "\x7f");
        assert_eq!(encode("c", control, TermMode::NONE).unwrap(), "\x03");
        assert_eq!(encode("c", none, TermMode::NONE), None);
    }

    #[test]
    fn the_mouse_is_told_only_when_asked_for() {
        let held = Held::default();
        assert_eq!(mouse(0, true, false, 2, 3, held, TermMode::NONE), None);
        assert_eq!(mouse(0, true, false, 2, 3, held, TermMode::MOUSE_REPORT_CLICK | TermMode::SGR_MOUSE).unwrap(), "\x1b[<0;3;4M");
        assert_eq!(mouse(0, false, false, 2, 3, held, TermMode::MOUSE_REPORT_CLICK).unwrap(), "\x1b[M##$");
        assert_eq!(mouse(3, false, true, 2, 3, held, TermMode::MOUSE_DRAG), None);
        assert_eq!(mouse(200, true, false, 2, 300, held, TermMode::NONE), None);
    }
}
