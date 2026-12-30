use std::collections::BTreeSet;

use super::find::Find;
use super::layout::Row;
use super::*;

/// "|" is a cursor; "[" … "|" a selection from there.
fn given(marked: &str) -> Buffer {
    let (mut text, mut sels, mut from) = (String::new(), Vec::new(), None);
    for c in marked.chars() {
        let here = after(Pos::default(), &text);
        match c {
            '‹' => from = Some(here),
            '|' => sels.push(Sel { from: from.take().unwrap_or(here), head: here }),
            c => text.push(c),
        }
    }
    let mut buffer = Buffer::new(&text);
    buffer.comment = ("//", ("/*", "*/"));
    buffer.select(sels);
    buffer
}

fn shown(buffer: &Buffer) -> String {
    let mut marks: Vec<(Pos, char)> = buffer.sels.iter().flat_map(|sel| [(!sel.empty()).then_some((sel.from, '‹')), Some((sel.head, '|'))].into_iter().flatten()).collect();
    marks.sort();
    let mut lines = buffer.lines.clone();
    for (at, mark) in marks.into_iter().rev() { lines[at.line].insert(at.at, mark); }
    lines.join("\n")
}

#[track_caller]
fn does(from: &str, act: impl FnOnce(&mut Buffer), to: &str) {
    let mut buffer = given(from);
    let before = buffer.text();
    act(&mut buffer);
    assert_eq!(shown(&buffer), to);
    // Whatever was done can be taken back.
    while !buffer.done.is_empty() { buffer.undo(); }
    assert_eq!((buffer.text(), buffer.dirty()), (before, false));
}

#[test]
fn typing_closes_brackets_and_quotes() {
    does("f|", |b| b.typed("("), "f(|)");
    does("f(|)", |b| b.typed(")"), "f()|");
    does("x = |", |b| { b.typed("\""); b.typed("a"); b.typed("\""); }, "x = \"a\"|");
    does("don|", |b| b.typed("'"), "don'|");
    does("a ‹word| b", |b| b.typed("("), "a (‹word|) b");
    does("f(|)", |b| b.remove(Act::Left), "f|");
    does("|name", |b| b.typed("("), "(|name");
}

#[test]
fn a_new_line_keeps_the_indent() {
    does("  if (a) {|}", Buffer::newline, "  if (a) {\n    |\n  }");
    does("  a;|", Buffer::newline, "  a;\n  |");
    does("  {\n    a\n    |", |b| b.typed("}"), "  {\n    a\n  }|");
}

#[test]
fn cursors_move_by_letter_word_and_row() {
    does("a |bc.de", |b| b.go(Act::WordRight, false, None), "a bc|.de");
    does("a bc|.de", |b| b.go(Act::WordLeft, true, None), "a |bc‹.de");
    does("  a|b", |b| b.go(Act::Home, false, None), "  |ab");
    does("  |ab", |b| b.go(Act::Home, false, None), "|  ab");
    does("abcd|\nx\nabcd", |b| { b.go(Act::Rows(1), false, None); b.go(Act::Rows(1), false, None); }, "abcd\nx\nabcd|");
    does("a👩‍👩‍👧|b", |b| b.go(Act::Left, false, None), "a|👩‍👩‍👧b");
}

#[test]
fn several_cursors_write_at_once() {
    does("|a\n|b", |b| b.typed("x"), "x|a\nx|b");
    does("‹foo| foo foo", |b| { b.add_next(false); b.insert("x"); }, "x| x| foo");
    does("f|oo foo", |b| { b.add_next(true); b.insert("x"); }, "x| x|");
    does("a|b\ncd", |b| { b.add_row(1, None); b.typed("-"); }, "a-|b\nc-|d");
}

#[test]
fn lines_move_copy_shift_and_go() {
    does("a\nb|\nc", |b| b.move_lines(false), "b|\na\nc");
    does("a|\nb\nc", |b| b.move_lines(true), "b\na|\nc");
    does("a|\nb", |b| b.copy_lines(true), "a\na|\nb");
    does("a|\nb", |b| b.copy_lines(false), "a|\na\nb");
    does("a\nb|c\nd", Buffer::delete_lines, "a\nd|");
    does("a\nb|", Buffer::delete_lines, "a|");
    does("‹a\nb|", |b| b.shift(true), "‹  a\n  b|");
    does("  a|", |b| b.shift(false), "a|");
    does("a|b", |b| b.open_line(true), "ab\n|");
}

#[test]
fn comments_go_on_and_off() {
    does("  ‹a\n    b|", Buffer::toggle_comment, "  ‹// a\n  //   b|");
    does("  // a|", Buffer::toggle_comment, "  a|");
    does("a|", |b| { b.comment = ("", ("<!--", "-->")); b.toggle_comment(); }, "<!-- a -->|");
}

#[test]
fn typing_is_one_step_and_saving_is_remembered() {
    let mut buffer = given("|");
    for c in ["a", "b", "c"] { buffer.typed(c); }
    buffer.saved(buffer.state());
    buffer.typed("d");
    assert!(buffer.dirty());
    buffer.undo();
    assert_eq!((buffer.text().as_str(), buffer.dirty()), ("abc", false));
    buffer.undo();
    assert_eq!((buffer.text().as_str(), buffer.dirty()), ("", true));
    buffer.redo();
    assert_eq!((buffer.text().as_str(), buffer.dirty()), ("abc", false));
}

#[test]
fn text_from_disk_changes_only_what_differs() {
    for (old, new) in [("a\nb|\nc", "a\nB\nc"), ("a|", "a\nb"), ("a\nb|", "b"), ("a|\nb", "a"), ("|", "a\n"), ("a\n|", ""), ("a|\nc", "a\nb\nc")] {
        let mut buffer = given(old);
        let before = buffer.text();
        buffer.become_text(new);
        assert_eq!(buffer.text(), new, "{old:?}");
        buffer.undo();
        assert_eq!(buffer.text(), before);
    }
    assert_eq!(Buffer::new("a\r\nb").text(), "a\r\nb");
}

#[test]
fn lines_copied_whole_are_pasted_whole() {
    let buffer = given("a\nb|c");
    assert_eq!(buffer.copied(), ("bc\n".into(), true));
    does("a\nb|c", |b| b.paste("x\n", true), "a\nx\nb|c");
    does("|a\n|b", |b| b.paste("1\n2", false), "1|a\n2|b");
}

#[test]
fn find_reads_patterns_and_replaces() {
    let mut buffer = given("|foo(a) Foo(b) food");
    let find = |words: &str, exact, whole, pattern| Find { words: words.into(), exact, whole, pattern };
    assert_eq!((find("foo", false, false, false).all(&buffer).len(), find("foo", true, true, false).all(&buffer).len(), find("(", false, false, false).all(&buffer).len()), (3, 1, 2));
    let pattern = find(r"foo\((\w)\)", false, false, true);
    let changes = pattern.all(&buffer).into_iter().map(|range| (range.clone(), pattern.with(&buffer, &range, "$1!"))).collect();
    buffer.replace_all(changes);
    assert_eq!(buffer.text(), "a! b! food");
    assert!(find("(", false, false, true).regex().is_err());
}

#[test]
fn rows_wrap_at_spaces_and_blocks_fold() {
    let buffer = given("one two three\n|x");
    let layout = Layout::new(&buffer, Some(8), &BTreeSet::new());
    assert_eq!((0..layout.len()).map(|n| layout.row(n)).collect::<Vec<_>>(), [Row { line: 0, from: 0, to: 8 }, Row { line: 0, from: 8, to: 13 }, Row { line: 1, from: 0, to: 1 }]);
    assert_eq!(layout.index_of(pos(0, 9)), 1);
    let block = given("a {\n  b\n\n  c\n}|");
    assert_eq!(layout::fold_end(&block, 0), Some(3));
    let folded = Layout::new(&block, None, &BTreeSet::from([0]));
    assert_eq!((folded.len(), folded.row(1).line, folded.index_of(pos(2, 0))), (2, 4, 0));
    assert_eq!((column("\ta", 4), at_column("\ta", 4, 4), at_column("ab", 9, 4)), (5, 1, 2));
}

#[test]
fn brackets_find_each_other() {
    let buffer = given("f(a, [b\n]) |");
    assert_eq!((buffer.partner(pos(0, 1)), buffer.partner(pos(1, 2)), buffer.partner(pos(0, 3))), (Some(pos(1, 1)), Some(pos(0, 1)), None));
    assert_eq!((indentation(&split("a\n    b\n        c")), indentation(&split("a\n\tb")), indentation(&split("a"))), ((4, true), (4, false), (2, true)));
}
