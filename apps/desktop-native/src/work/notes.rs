// Notes you leave on lines and selections; they go with your next message.

const QUOTE: usize = 1_500;
/// Said when there are notes and nothing typed.
pub const ONLY: &str = "Please address my notes.";

/// The line of a change a note is on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Place { pub path: String, pub line: usize, pub removed: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub id: String,
    pub source: String,
    pub quote: String,
    pub note: String,
    pub at: Option<Place>,
    /// What it is about, as it looked.
    pub picture: Option<crate::attachments::Attachment>,
}

fn clip(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() > most { format!("{}…", text.chars().take(most).collect::<String>()) } else { text.into() }
}

fn short(text: String) -> String {
    if text.chars().count() > 48 { format!("{}…", text.chars().take(47).collect::<String>()) } else { text }
}

impl Note {
    pub fn on_text(source: String, quote: String, note: String) -> Self { Self { id: super::uuid(), source, quote, note, at: None, picture: None } }

    pub fn on_line(at: Place, quote: String, note: String) -> Self {
        Self { id: super::uuid(), source: format!("File {}, {}line {}", at.path, if at.removed { "removed " } else { "" }, at.line), quote, note, at: Some(at), picture: None }
    }

    /// What it is about.
    pub fn title(&self) -> String {
        // Part of a page: `span.name "Ada Obi"` and then its code.
        let label = self.source.starts_with("The page ").then(|| self.quote.lines().next().unwrap_or_default());
        let about = label.map_or(self.quote.as_str(), |label| label.split_once('"').map_or(label, |(_, words)| words.trim_end_matches('"')));
        short(format!("“{}”", about.split_whitespace().collect::<Vec<_>>().join(" ")))
    }

    /// What its chip says: your words, when there are any.
    pub fn chip(&self) -> String {
        let note = self.note.split_whitespace().collect::<Vec<_>>().join(" ");
        if note.is_empty() { self.title() } else { short(note) }
    }
}

/// For the model.
pub fn told(notes: &[Note]) -> String {
    if notes.is_empty() { return String::new() }
    let blocks: Vec<String> = notes.iter().enumerate().map(|(n, one)| {
        let quote: Vec<String> = clip(&one.quote, QUOTE).lines().map(|line| format!("> {line}")).collect();
        let note = Some(one.note.trim()).filter(|note| !note.is_empty()).unwrap_or("(no note)");
        format!("{}. {}:\n{}\nNote: {note}", n + 1, one.source, quote.join("\n"))
    }).collect();
    format!("\n\n[The user annotated these. Address each note.]\n\n{}", blocks.join("\n\n"))
}

/// Saved with the message, so the thread can show the notes again.
pub fn saved(notes: &[Note]) -> String {
    if notes.is_empty() { return String::new() }
    let lines: Vec<String> = notes.iter().map(|one| {
        let note = one.note.split_whitespace().collect::<Vec<_>>().join(" ");
        if note.is_empty() { format!("- {}", one.title()) } else { format!("- {} :: {note}", one.title()) }
    }).collect();
    format!("\n\n[Notes]\n{}", lines.join("\n"))
}

/// The file in front of you and what you have selected there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Editing { pub root: String, pub path: String, pub language: String, pub line: usize, pub selected: Option<(usize, usize, String)>, pub dirty: bool, pub at: f64 }

impl Editing {
    /// The block added for the model, when it is about this project and not old.
    pub fn told(&self, root: &str, now: f64) -> String {
        const OLD: f64 = 30.0 * 60_000.0;
        if self.root != root || now - self.at > OLD { return String::new() }
        let state = if self.dirty { " (it has unsaved changes in the editor)" } else { "" };
        match self.selected.as_ref().filter(|(.., text)| !text.trim().is_empty()) {
            Some((from, to, text)) => {
                let range = if from == to { format!("line {from}") } else { format!("lines {from}-{to}") };
                let text = if text.chars().count() > 6_000 { format!("{}\n…(selection truncated)", text.chars().take(6_000).collect::<String>()) } else { text.clone() };
                let fence = match self.language.as_str() { "typescriptreact" => "tsx", "plaintext" | "ignore" | "git-commit" => "", "dotenv" => "sh", other => other };
                format!("\n\n[Editor: the user has {} open{state} with {range} selected:]\n```{fence}\n{text}\n```", self.path)
            }
            None => format!("\n\n[Editor: the user has {} open{state}, cursor on line {}.]", self.path, self.line),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_told_in_full_and_saved_short() {
        let note = Note::on_line(Place { path: "a.ts".into(), line: 3, removed: true }, "let a = 1;".into(), "why\ngone?".into());
        assert_eq!(told(std::slice::from_ref(&note)), "\n\n[The user annotated these. Address each note.]\n\n1. File a.ts, removed line 3:\n> let a = 1;\nNote: why\ngone?");
        assert_eq!(saved(&[note]), "\n\n[Notes]\n- “let a = 1;” :: why gone?");
        assert_eq!((told(&[]), saved(&[])), (String::new(), String::new()));
        let page = Note::on_text("The page http://localhost:3000/".into(), "span.name \"Ada Obi\"\nSelector: main > span".into(), "Make it bolder".into());
        assert_eq!((page.title().as_str(), page.chip().as_str()), ("“Ada Obi”", "Make it bolder"));
    }

    #[test]
    fn the_open_file_is_told_only_for_its_own_project() {
        let editing = Editing { root: "/a".into(), path: "x.tsx".into(), language: "typescriptreact".into(), line: 4, selected: Some((2, 3, "a\nb".into())), dirty: true, at: 0.0 };
        assert_eq!(editing.told("/a", 1.0), "\n\n[Editor: the user has x.tsx open (it has unsaved changes in the editor) with lines 2-3 selected:]\n```tsx\na\nb\n```");
        assert_eq!((editing.told("/b", 1.0), editing.told("/a", 1e9)), (String::new(), String::new()));
        assert!(Editing { selected: None, dirty: false, ..editing }.told("/a", 1.0).ends_with("x.tsx open, cursor on line 4.]"));
    }
}
