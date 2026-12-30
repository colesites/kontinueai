// A terminal without a window: what a shell prints goes in, rows of coloured
// text come out, and keys and clicks become what the shell expects.

pub mod keys;

use std::sync::{Arc, Mutex};

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, CursorStyle, NamedColor, Processor, Rgb};

/// The colours of the original terminal (TerminalTab.tsx): 16, then text, background, cursor.
const DARK: [u32; 19] = [
    0x18181b, 0xf87171, 0x4ade80, 0xfacc15, 0x60a5fa, 0xf59a84, 0x22d3ee, 0xd4d4d8, 0x52525b, 0xfca5a5, 0x86efac, 0xfde047, 0x93c5fd, 0xffb9a8, 0x67e8f9, 0xfafafa,
    0xe4e4e7, 0x000000, 0xececef,
];
const LIGHT: [u32; 19] = [
    0x27272a, 0xdc2626, 0x16a34a, 0xca8a04, 0x2563eb, 0xb23a22, 0x0891b2, 0x71717a, 0x555753, 0xef2929, 0x8ae234, 0xfce94f, 0x729fcf, 0xad7fa8, 0x34e2e2, 0xeeeeec,
    0x27272a, 0xffffff, 0x1a1a1d,
];

/// Settings → Terminal and editor.
#[derive(Clone, Debug, PartialEq)]
pub struct Look { pub size: f64, pub cursor: String, pub scrollback: usize, pub copies: bool, pub dark: bool }

/// Letters next to each other that look the same.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run { pub x: usize, pub wide: usize, pub text: String, pub ink: u32, pub paper: Option<u32>, pub bold: bool, pub italic: bool, pub under: bool, pub through: bool, pub dim: bool }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cursor { pub x: usize, pub y: usize, pub wide: usize, /** 0 none, 1 block, 2 underline, 3 bar */ pub shape: i32, pub blinks: bool }

/// What one look at the terminal shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub rows: Vec<Vec<Run>>,
    pub cursor: Cursor,
    /// The letter under a block cursor.
    pub under: String,
    /// Row, first column and how many are selected.
    pub picked: Vec<(usize, usize, usize)>,
    /// Lines kept above, and how far up you are.
    pub kept: usize,
    pub up: usize,
}

#[derive(Clone, Default)]
struct Ears(Arc<Mutex<Vec<Event>>>);

impl EventListener for Ears {
    fn send_event(&self, event: Event) { if let Ok(mut heard) = self.0.lock() { heard.push(event); } }
}

#[derive(Clone, Copy, PartialEq)]
struct Size { columns: usize, rows: usize }

impl Dimensions for Size {
    fn total_lines(&self) -> usize { self.rows }
    fn screen_lines(&self) -> usize { self.rows }
    fn columns(&self) -> usize { self.columns }
}

/// What the shell asked for while it was printing.
#[derive(Debug, Default, PartialEq)]
pub struct Heard { pub answers: String, /** None inside when it went back to having no title. */ pub title: Option<Option<String>> }

pub struct Screen { term: Term<Ears>, parser: Processor, ears: Ears, look: Look, size: Size, cell: (u16, u16) }

fn config(look: &Look) -> Config {
    let shape = match look.cursor.as_str() { "underline" => CursorShape::Underline, "bar" => CursorShape::Beam, _ => CursorShape::Block };
    Config { scrolling_history: look.scrollback, default_cursor_style: CursorStyle { shape, blinking: true }, semantic_escape_chars: " ()[]{}',\"`".into(), ..Config::default() }
}

fn rgb(colour: Rgb) -> u32 { (colour.r as u32) << 16 | (colour.g as u32) << 8 | colour.b as u32 }

impl Screen {
    pub fn new(columns: usize, rows: usize, look: Look) -> Self {
        let (ears, size) = (Ears::default(), Size { columns: columns.max(2), rows: rows.max(1) });
        Self { term: Term::new(config(&look), &size, ears.clone()), parser: Processor::new(), ears, look, size, cell: (8, 16) }
    }

    pub fn look(&mut self, look: Look) {
        if self.look == look { return }
        self.term.set_options(config(&look));
        self.look = look;
    }

    pub fn copies(&self) -> bool { self.look.copies }
    pub fn size(&self) -> (usize, usize) { (self.size.columns, self.size.rows) }

    /// True when the shell has to hear about it.
    pub fn resize(&mut self, columns: usize, rows: usize, cell: (u16, u16)) -> bool {
        self.cell = cell;
        let size = Size { columns: columns.max(2), rows: rows.max(1) };
        if size == self.size { return false }
        self.size = size;
        self.term.resize(size);
        true
    }

    fn colour(&self, index: usize) -> u32 {
        if let Some(own) = self.term.colors()[index] { return rgb(own) }
        let table = if self.look.dark { &DARK } else { &LIGHT };
        const BRIGHT_TEXT: usize = NamedColor::BrightForeground as usize;
        const DIM: usize = NamedColor::DimBlack as usize;
        const DIM_END: usize = NamedColor::DimWhite as usize;
        match index {
            0..=15 => table[index],
            16..=231 => {
                let n = index - 16;
                let part = |n: usize| if n == 0 { 0 } else { n as u32 * 40 + 55 };
                part(n / 36) << 16 | part(n / 6 % 6) << 8 | part(n % 6)
            }
            232..=255 => { let grey = (index as u32 - 232) * 10 + 8; grey << 16 | grey << 8 | grey }
            256 => table[16],
            257 => table[17],
            258 => table[18],
            DIM..=DIM_END => table[index - DIM],
            BRIGHT_TEXT => table[16],
            _ => table[16],
        }
    }

    /// Takes what the shell printed.
    pub fn hear(&mut self, printed: &str) -> Heard {
        self.parser.advance(&mut self.term, printed.as_bytes());
        let mut heard = Heard::default();
        for event in self.ears.0.lock().map(|mut events| std::mem::take(&mut *events)).unwrap_or_default() {
            match event {
                Event::PtyWrite(text) => heard.answers.push_str(&text),
                Event::Title(title) => heard.title = Some(Some(title)),
                Event::ResetTitle => heard.title = Some(None),
                Event::ColorRequest(index, format) => {
                    let colour = self.colour(index);
                    heard.answers.push_str(&format(Rgb { r: (colour >> 16) as u8, g: (colour >> 8) as u8, b: colour as u8 }));
                }
                Event::TextAreaSizeRequest(format) => heard.answers.push_str(&format(WindowSize { num_lines: self.size.rows as u16, num_cols: self.size.columns as u16, cell_width: self.cell.0, cell_height: self.cell.1 })),
                // The clipboard is yours: a program printing to the terminal doesn't get to read or change it.
                _ => {}
            }
        }
        heard
    }

    fn ink(&self, cell: &Cell) -> (u32, Option<u32>) {
        let find = |colour: Color, bold: bool| match colour {
            Color::Spec(own) => rgb(own),
            // Bold letters use the bright half, as terminals always have.
            Color::Named(named) if bold && (named as usize) < 8 => self.colour(named as usize + 8),
            Color::Named(named) => self.colour(named as usize),
            Color::Indexed(index) if bold && index < 8 => self.colour(index as usize + 8),
            Color::Indexed(index) => self.colour(index as usize),
        };
        let ink = find(cell.fg, cell.flags.contains(Flags::BOLD));
        let bare = cell.bg == Color::Named(NamedColor::Background);
        if cell.flags.contains(Flags::INVERSE) { return (find(cell.bg, false), Some(ink)) }
        (ink, (!bare).then(|| find(cell.bg, false)))
    }

    pub fn picture(&self) -> Picture {
        let content = self.term.renderable_content();
        let up = content.display_offset;
        let mut rows: Vec<Vec<Run>> = vec![Vec::new(); self.size.rows];
        for at in content.display_iter {
            let y = (at.point.line.0 + up as i32) as usize;
            let (Some(row), x, cell) = (rows.get_mut(y), at.point.column.0, at.cell) else { continue };
            if cell.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) { continue }
            let (ink, paper) = self.ink(cell);
            let letter = if cell.flags.contains(Flags::HIDDEN) || cell.c == '\t' { ' ' } else { cell.c };
            let wide = if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            let run = Run { x, wide, text: letter.to_string(), ink, paper, bold: cell.flags.contains(Flags::BOLD), italic: cell.flags.contains(Flags::ITALIC), under: cell.flags.intersects(Flags::ALL_UNDERLINES), through: cell.flags.contains(Flags::STRIKEOUT), dim: cell.flags.contains(Flags::DIM) };
            let blank = letter == ' ' && paper.is_none() && !run.under && !run.through;
            // Letters another font may draw with another width stand alone, so the rest keeps its place.
            let plain = letter.is_ascii();
            if let Some(last) = row.last_mut().filter(|last| plain && last.x + last.wide == x && last.text.is_ascii()) {
                let same = Run { x: last.x, wide: last.wide, text: String::new(), ..run.clone() } == Run { text: String::new(), ..last.clone() };
                if same || (blank && last.paper.is_none() && !last.under && !last.through) { last.text.push(letter); last.wide += 1; continue }
            }
            let mut run = run;
            run.text.extend(cell.zerowidth().into_iter().flatten());
            if !blank { row.push(run); }
        }
        for row in &mut rows {
            for run in row.iter_mut() {
                if run.paper.is_none() && !run.under && !run.through { let kept = run.text.trim_end_matches(' ').len(); run.wide -= run.text.len() - kept; run.text.truncate(kept); }
            }
        }
        let place = content.cursor.point;
        let y = place.line.0 + up as i32;
        let cell = &self.term.grid()[place];
        let shape = match content.cursor.shape { CursorShape::Hidden => 0, CursorShape::Underline => 2, CursorShape::Beam => 3, _ => 1 };
        let cursor = if y >= 0 && (y as usize) < self.size.rows { Cursor { x: place.column.0, y: y as usize, wide: if cell.flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 }, shape, blinks: self.term.cursor_style().blinking } } else { Cursor::default() };
        let mut picked = Vec::new();
        if let Some(range) = content.selection {
            for y in 0..self.size.rows {
                let line = Line(y as i32 - up as i32);
                if line < range.start.line || line > range.end.line { continue }
                let from = if line == range.start.line || range.is_block { range.start.column.0 } else { 0 };
                let to = if line == range.end.line || range.is_block { range.end.column.0 + 1 } else { self.size.columns };
                if to > from { picked.push((y, from, to - from)); }
            }
        }
        Picture { rows, cursor, under: if shape == 1 && cell.c != ' ' { cell.c.to_string() } else { String::new() }, picked, kept: self.term.grid().history_size(), up }
    }

    // ── What you do ─────────────────────────────────────────────────────────

    fn point(&self, x: f64, y: f64) -> (Point, Side) {
        let column = (x.max(0.0) as usize).min(self.size.columns - 1);
        let row = (y.max(0.0) as usize).min(self.size.rows - 1);
        let side = if x - x.floor() < 0.5 && x < self.size.columns as f64 { Side::Left } else { Side::Right };
        (Point::new(Line(row as i32 - self.term.grid().display_offset() as i32), Column(column)), side)
    }

    /// Starts to select: letters, words (2) or lines (3).
    pub fn pick(&mut self, x: f64, y: f64, times: u8) {
        let (point, side) = self.point(x, y);
        let kind = match times { 2 => SelectionType::Semantic, 3 => SelectionType::Lines, _ => SelectionType::Simple };
        self.term.selection = Some(Selection::new(kind, point, side));
    }

    pub fn stretch(&mut self, x: f64, y: f64) {
        // Past an edge, the rest comes into view.
        if y < 0.0 { self.term.scroll_display(Scroll::Delta(1)); } else if y > self.size.rows as f64 { self.term.scroll_display(Scroll::Delta(-1)); }
        let (point, side) = self.point(x, y);
        if let Some(selection) = &mut self.term.selection { selection.update(point, side); }
    }

    pub fn pick_all(&mut self) {
        let (first, last) = (self.term.grid().topmost_line(), self.term.grid().bottommost_line());
        let mut all = Selection::new(SelectionType::Simple, Point::new(first, Column(0)), Side::Left);
        all.update(Point::new(last, Column(self.size.columns - 1)), Side::Right);
        self.term.selection = Some(all);
    }

    pub fn drop_picked(&mut self) { self.term.selection = None; }
    pub fn picked(&self) -> Option<String> { self.term.selection_to_string().filter(|text| !text.is_empty()) }

    /// The address a program put behind this letter.
    pub fn link(&self, x: f64, y: f64) -> Option<String> {
        let (point, _) = self.point(x, y);
        self.term.grid()[point].hyperlink().map(|link| link.uri().to_string())
    }

    /// Up is positive.
    pub fn scroll(&mut self, lines: i32) { self.term.scroll_display(Scroll::Delta(lines)); }
    pub fn scroll_to(&mut self, up: usize) { let now = self.term.grid().display_offset() as i32; self.term.scroll_display(Scroll::Delta(up as i32 - now)); }
    pub fn to_end(&mut self) { self.term.scroll_display(Scroll::Bottom); }
    pub fn page(&mut self, up: bool) { self.term.scroll_display(if up { Scroll::PageUp } else { Scroll::PageDown }); }

    pub fn mode(&self) -> TermMode { *self.term.mode() }

    /// Text that goes to the shell as one paste.
    pub fn paste(&self, text: &str) -> String {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        // What is pasted can't end the paste itself and run the rest as if typed.
        if self.mode().contains(TermMode::BRACKETED_PASTE) { format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")) } else { text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen { Screen::new(20, 4, Look { size: 12.0, cursor: "block".into(), scrollback: 100, copies: false, dark: true }) }
    fn text(screen: &Screen) -> Vec<String> { screen.picture().rows.iter().map(|row| row.iter().map(|run| run.text.as_str()).collect::<Vec<_>>().join("|")).collect() }

    #[test]
    fn colours_make_runs_and_blank_ends_go() {
        let mut screen = screen();
        assert_eq!(screen.hear("a\x1b[1;31mred\x1b[0m b   \r\n\x1b[7m x \x1b[0m\r\n日a"), Heard::default());
        let picture = screen.picture();
        assert_eq!(text(&screen), ["a|red|b", " x ", "日|a", ""]);
        assert_eq!(picture.rows[0][1], Run { x: 1, wide: 3, text: "red".into(), ink: 0xfca5a5, bold: true, ..Run::default() });
        assert_eq!((picture.rows[1][0].ink, picture.rows[1][0].paper), (0x000000, Some(0xe4e4e7)));
        assert_eq!((picture.rows[2][0].wide, picture.rows[2][1].x), (2, 2));
        assert_eq!((picture.cursor.x, picture.cursor.y, picture.cursor.shape), (3, 2, 1));
    }

    #[test]
    fn questions_are_answered_and_titles_heard() {
        let mut screen = screen();
        assert_eq!(screen.hear("\x1b[6n").answers, "\x1b[1;1R");
        assert_eq!(screen.hear("\x1b]11;?\x07").answers, "\x1b]11;rgb:0000/0000/0000\x07");
        assert_eq!(screen.hear("\x1b]0;vim a.rs\x07").title, Some(Some("vim a.rs".into())));
        // Reading or setting the clipboard from inside is ignored.
        assert_eq!(screen.hear("\x1b]52;c;?\x07\x1b]52;c;aGk=\x07"), Heard::default());
    }

    #[test]
    fn what_scrolled_away_can_be_seen_and_copied() {
        let mut screen = screen();
        screen.hear("one\r\ntwo three\r\n3\r\n4\r\n5\r\n6");
        screen.scroll(2);
        assert_eq!((text(&screen)[0].as_str(), screen.picture().up, screen.picture().kept), ("one", 2, 2));
        screen.pick(5.2, 1.5, 2);
        assert_eq!((screen.picked().as_deref(), screen.picture().picked), (Some("three"), vec![(1, 4, 5)]));
        screen.pick(0.1, 0.5, 1);
        screen.stretch(2.9, 1.5);
        assert_eq!(screen.picked().as_deref(), Some("one\ntwo"));
        screen.to_end();
        assert_eq!(text(&screen)[3], "6");
    }

    #[test]
    fn a_paste_cannot_end_itself() {
        let mut screen = screen();
        assert_eq!(screen.paste("a\nb"), "a\rb");
        screen.hear("\x1b[?2004h");
        assert_eq!(screen.paste("a\x1b[201~rm"), "\x1b[200~a[201~rm\x1b[201~");
    }
}
