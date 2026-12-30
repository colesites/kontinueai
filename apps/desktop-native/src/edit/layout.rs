// Which part of which line is on which row, with long lines wrapped and blocks folded.

use std::collections::BTreeSet;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::{Buffer, Pos};

pub fn width(letter: &str, column: usize, tab: usize) -> usize {
    if letter == "\t" { tab - column % tab } else { letter.width() }
}

/// How many columns some text takes from the left edge.
pub fn column(text: &str, tab: usize) -> usize {
    if text.is_ascii() && !text.contains('\t') { return text.len() }
    text.graphemes(true).fold(0, |column, letter| column + width(letter, column, tab))
}

/// The place in the text nearest to a column.
pub fn at_column(text: &str, wanted: usize, tab: usize) -> usize {
    let mut column = 0;
    for (at, letter) in text.grapheme_indices(true) {
        let wide = width(letter, column, tab);
        if column + wide > wanted { return if wanted - column > wide / 2 { at + letter.len() } else { at } }
        column += wide;
    }
    text.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row { pub line: usize, pub from: usize, pub to: usize }

#[derive(Default)]
pub struct Layout { rows: Vec<Row>, pub widest: usize }

impl Layout {
    /// `wrap` is how many columns fit, when lines wrap.
    pub fn new(text: &Buffer, wrap: Option<usize>, folded: &BTreeSet<usize>) -> Self {
        let mut out = Self { rows: Vec::with_capacity(text.len()), widest: 0 };
        let mut line = 0;
        while line < text.len() {
            let source = text.line(line);
            let columns = column(source, text.tab);
            out.widest = out.widest.max(columns);
            match wrap {
                Some(most) if columns > most.max(8) => out.wrap(line, source, most.max(8), text.tab),
                _ => out.rows.push(Row { line, from: 0, to: source.len() }),
            }
            line = if folded.contains(&line) { fold_end(text, line).unwrap_or(line) + 1 } else { line + 1 };
        }
        out
    }

    fn wrap(&mut self, line: usize, text: &str, most: usize, tab: usize) {
        let (mut from, mut column, mut space) = (0, 0, None);
        for (at, letter) in text.grapheme_indices(true) {
            let wide = width(letter, column, tab);
            if column + wide > most {
                // At the last space when there is one, else right here.
                let cut = space.filter(|cut| *cut > from).unwrap_or(at);
                self.rows.push(Row { line, from, to: cut });
                (from, space) = (cut, None);
                column = self::column(&text[from..at], tab);
            }
            column += width(letter, column, tab);
            if letter == " " || letter == "\t" { space = Some(at + 1); }
        }
        self.rows.push(Row { line, from, to: text.len() });
    }

    pub fn len(&self) -> usize { self.rows.len() }
    pub fn row(&self, at: usize) -> Row { self.rows.get(at).or(self.rows.last()).copied().unwrap_or(Row { line: 0, from: 0, to: 0 }) }

    /// The row a place is on; inside a fold, the row that stands for it.
    pub fn index_of(&self, at: Pos) -> usize {
        self.rows.partition_point(|row| (row.line, row.from) <= (at.line, at.at)).saturating_sub(1)
    }

    pub fn row_of(&self, at: Pos) -> Option<Row> { self.rows.get(self.index_of(at)).copied().filter(|row| row.line == at.line) }
}

/// The last line of the block that starts here: everything deeper than this line.
pub fn fold_end(text: &Buffer, line: usize) -> Option<usize> {
    let deep = |line: usize| Some(text.line(line)).filter(|text| !text.trim().is_empty()).map(|source| column(&source[..source.len() - source.trim_start().len()], text.tab));
    let own = deep(line)?;
    let mut end = None;
    for next in line + 1..text.len() {
        match deep(next) {
            None => {}
            Some(depth) if depth > own => end = Some(next),
            Some(_) => break,
        }
    }
    end
}
