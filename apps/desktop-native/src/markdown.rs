// A reply as blocks the window can draw. Slint shows styled lines of text but
// not headings, lists, quotes, tables or code, so those are blocks of ours.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd, TextMergeStream};

use crate::highlight::escape;
use crate::maths;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Kind {
    #[default]
    Text,
    Heading,
    Item,
    Code,
    Table,
    Rule,
    /// A picture kept on this computer: `text` is where, `label` what it shows.
    Picture,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub kind: Kind,
    /// Inline Markdown that StyledText understands; for code, the code itself.
    pub text: String,
    /// A heading's size, or how deep a list item sits.
    pub level: i32,
    /// "•" or "2." for an item, the language for code.
    pub label: String,
    pub quoted: bool,
    pub rows: Vec<Vec<String>>,
    /// Code that is still being written.
    pub unfinished: bool,
}

/// Code that is meant to be looked at, not read: diagrams, and the small pages
/// agents are asked to put into a reply.
pub fn is_drawing(language: &str) -> bool { matches!(language.to_lowercase().as_str(), "mermaid" | "kode-artifact" | "html-live") }

/// Commands for a terminal.
pub fn is_shell(language: &str) -> bool { matches!(language.to_lowercase().as_str(), "bash" | "sh" | "zsh" | "shell" | "console" | "terminal" | "fish" | "powershell" | "ps1" | "cmd") }

/// What a block of commands runs: without prompts and remarks.
pub fn commands(code: &str) -> String {
    code.lines().map(|line| { let line = line.trim_end(); line.trim_start().strip_prefix("$ ").unwrap_or(line) }).filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#')).collect::<Vec<_>>().join("\n")
}

#[derive(Default)]
struct Builder {
    blocks: Vec<Block>,
    text: String,
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    heading: i32,
    quotes: usize,
    code: Option<String>,
    links: Vec<String>,
    rows: Vec<Vec<String>>,
    /// Bold and the like that is still open.
    styles: usize,
    /// The picture whose words are being read.
    picture: Option<String>,
}

impl Builder {
    fn push(&mut self, kind: Kind, text: String, label: String, level: i32) {
        let rows = std::mem::take(&mut self.rows);
        self.blocks.push(Block { kind, text, level, label, quoted: self.quotes > 0, rows, unfinished: false });
    }

    /// Ends the line being written, if there is one.
    fn flush(&mut self) {
        let text = std::mem::take(&mut self.text).trim().to_string();
        if text.is_empty() {
            return;
        }
        let depth = self.lists.len() as i32;
        if self.heading > 0 {
            self.push(Kind::Heading, text, String::new(), self.heading);
        } else if let Some(marker) = self.marker.take() {
            self.push(Kind::Item, text, marker, depth);
        } else if depth > 0 {
            // A second paragraph in an item lines up under the first.
            self.push(Kind::Item, text, String::new(), depth);
        } else {
            self.push(Kind::Text, text, String::new(), 0);
        }
    }

    fn write(&mut self, text: &str) {
        if !self.links.is_empty() {
            return escape(text, &mut self.text);
        }
        let mut rest = text;
        while let Some(at) = rest.find("https://").or_else(|| rest.find("http://")) {
            let end = rest[at..].find(|c: char| c.is_whitespace() || "<>\"|".contains(c)).map_or(rest.len(), |end| at + end);
            let mut url = rest[at..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
            if url.ends_with(')') && !url.contains('(') {
                url = url.trim_end_matches(')');
            }
            escape(&rest[..at], &mut self.text);
            self.text.push('[');
            escape(url, &mut self.text);
            self.text.push_str(&target(url));
            rest = &rest[at + url.len()..];
        }
        escape(rest, &mut self.text);
    }

    fn code_span(&mut self, code: &str) {
        let mut fence = "`".to_string();
        while code.contains(&fence) {
            fence.push('`');
        }
        let pad = if code.starts_with('`') || code.ends_with('`') { " " } else { "" };
        self.text.push_str(&format!("{fence}{pad}{}{pad}{fence}", code.replace('\n', " ")));
    }

    /// A formula on lines of its own.
    fn formula(&mut self, source: &str) {
        let alone = self.heading == 0 && self.rows.is_empty() && self.links.is_empty() && self.styles == 0;
        let text = maths::plain(source, alone);
        if !alone { return escape(&text, &mut self.text) }
        self.flush();
        for (at, line) in text.lines().enumerate() {
            if at > 0 { self.text.push_str("\\\n"); }
            self.text.push_str("&nbsp;&nbsp;&nbsp;&nbsp;");
            escape(line, &mut self.text);
        }
        self.flush();
    }

    /// Only a file: a picture from the web would tell its owner that you read this.
    fn shows(&self, path: &str) -> bool {
        let ending = path.rsplit('.').next().unwrap_or_default().to_lowercase();
        let file = path.starts_with("file://") || !path.contains("://") && !path.starts_with("data:");
        file && self.links.is_empty() && self.rows.is_empty() && self.heading == 0 && self.styles == 0 && matches!(ending.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp")
    }

    fn start(&mut self, tag: Tag) {
        if matches!(tag, Tag::Strong | Tag::Emphasis | Tag::Strikethrough) { self.styles += 1 }
        match tag {
            Tag::Heading { level, .. } => {
                self.flush();
                self.heading = level as i32;
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                self.marker = Some(match self.lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}.", *number - 1)
                    }
                    _ => "•".to_string(),
                });
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info.split([' ', ',', '{']).next().unwrap_or_default().to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some(language);
            }
            Tag::Table(_) => self.flush(),
            Tag::TableHead | Tag::TableRow => self.rows.push(Vec::new()),
            Tag::Strong => self.text.push_str("**"),
            Tag::Emphasis => self.text.push('*'),
            Tag::Strikethrough => self.text.push_str("~~"),
            Tag::Image { dest_url, .. } if self.shows(&dest_url) => {
                self.flush();
                self.picture = Some(dest_url.trim_start_matches("file://").trim_start_matches("./").to_string());
            }
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                // Markdown has no link inside a link.
                if self.links.is_empty() {
                    self.text.push('[');
                }
                self.links.push(dest_url.to_string());
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        if matches!(tag, TagEnd::Strong | TagEnd::Emphasis | TagEnd::Strikethrough) { self.styles = self.styles.saturating_sub(1) }
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.heading = 0;
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Item => {
                self.flush();
                self.marker = None;
            }
            TagEnd::CodeBlock => {
                let code = std::mem::take(&mut self.text);
                let language = self.code.take().unwrap_or_default();
                let depth = self.lists.len() as i32;
                self.push(Kind::Code, code.trim_end_matches('\n').to_string(), language, depth);
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.text).trim().to_string();
                if let Some(row) = self.rows.last_mut() {
                    row.push(cell);
                }
            }
            TagEnd::Table => self.push(Kind::Table, String::new(), String::new(), 0),
            TagEnd::Strong => self.text.push_str("**"),
            TagEnd::Emphasis => self.text.push('*'),
            TagEnd::Strikethrough => self.text.push_str("~~"),
            TagEnd::Image if self.picture.is_some() => {
                let (path, about) = (self.picture.take().unwrap_or_default(), std::mem::take(&mut self.text));
                let depth = self.lists.len() as i32;
                self.push(Kind::Picture, path, bare(&about), depth);
            }
            TagEnd::Link | TagEnd::Image => {
                let url = self.links.pop().unwrap_or_default();
                if self.links.is_empty() {
                    self.text.push_str(&target(&url));
                }
            }
            _ => {}
        }
    }
}

/// The end of a link. Only web and mail addresses can be opened.
fn target(url: &str) -> String {
    let safe = ["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme));
    let url: String = if safe { url.chars().filter(|c| !matches!(c, '<' | '>' | '\n' | '\\')).collect() } else { "#".into() };
    format!("](<{url}>)")
}

/// Only the words, for a place that can't show more than words.
pub fn bare(markdown: &str) -> String {
    let mut text = String::new();
    let end = |text: &mut String| if !text.is_empty() && !text.ends_with('\n') { text.push('\n') };
    for event in TextMergeStream::new(Parser::new_ext(markdown, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS)) {
        match event {
            Event::Text(words) | Event::Code(words) => text.push_str(&words),
            Event::Start(Tag::Item) => { end(&mut text); text.push_str("• "); }
            Event::End(TagEnd::TableCell) => text.push_str("  "),
            Event::SoftBreak => text.push(' '),
            Event::HardBreak | Event::Rule | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::CodeBlock | TagEnd::TableRow | TagEnd::TableHead) => end(&mut text),
            _ => {}
        }
    }
    text.trim_end().into()
}

/// Whether there is a link in words you wrote.
pub fn linked(text: &str) -> bool { text.contains("https://") || text.contains("http://") }

/// Words you wrote, line by line as they are, with only the links as Markdown.
pub fn plain(text: &str) -> String {
    let mut builder = Builder::default();
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            builder.text.push_str("\\\n");
        }
        let words = line.trim_start_matches([' ', '\t']);
        for space in line[..line.len() - words.len()].chars() {
            builder.text.push_str(if space == '\t' { "&nbsp;&nbsp;&nbsp;&nbsp;" } else { "&nbsp;" });
        }
        // Markdown ends a paragraph at an empty line.
        if words.trim_end().is_empty() { builder.text.push_str("&nbsp;") } else { builder.write(words.trim_end()) }
    }
    builder.text
}

pub fn blocks(markdown: &str) -> Vec<Block> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_MATH;
    let markdown = &*maths::dollars(markdown);
    let mut builder = Builder::default();
    for event in TextMergeStream::new(Parser::new_ext(markdown, options)) {
        match event {
            Event::Start(tag) => builder.start(tag),
            Event::End(tag) => builder.end(tag),
            Event::Text(text) if builder.code.is_some() => builder.text.push_str(&text),
            Event::Text(text) => builder.write(&text),
            Event::Code(code) => builder.code_span(&code),
            Event::InlineMath(source) if maths::is_formula(&source) => escape(&maths::plain(&source, false), &mut builder.text),
            Event::InlineMath(text) => builder.write(&format!("${text}$")),
            Event::DisplayMath(source) => builder.formula(&source),
            Event::SoftBreak => builder.text.push(' '),
            Event::HardBreak => builder.text.push('\n'),
            Event::InlineHtml(html) if html.starts_with("<br") => builder.text.push('\n'),
            Event::Html(html) | Event::InlineHtml(html) => escape(html.trim_end(), &mut builder.text),
            Event::Rule => {
                builder.flush();
                builder.push(Kind::Rule, String::new(), String::new(), 0);
            }
            Event::TaskListMarker(done) => builder.marker = Some(if done { "☑" } else { "☐" }.to_string()),
            _ => {}
        }
    }
    builder.flush();
    let closed = markdown.lines().rev().map(str::trim).find(|line| !line.is_empty()).is_some_and(|line| matches!(line.trim_start_matches(['>', ' ']).get(..3), Some("```" | "~~~")));
    if let Some(last) = builder.blocks.last_mut() && last.kind == Kind::Code { last.unfinished = !closed; }
    builder.blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_in_the_project_is_shown_and_one_from_the_web_is_a_link() {
        let all = blocks("The page now:\n\n![Cart, dark](./shots/cart_1.png)\n\nand ![logo](https://x.dev/a.png)");
        assert_eq!(all.iter().map(|one| one.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Picture, Kind::Text]);
        assert_eq!((all[1].text.as_str(), all[1].label.as_str()), ("shots/cart_1.png", "Cart, dark"));
        assert!(all[2].text.contains("](<https://x.dev/a.png>)"));
        assert!(blocks("![x](data:image/png;base64,AA.png) ![y](notes.txt)").iter().all(|one| one.kind == Kind::Text));
    }

    const REPLY: &str = "# Title *x*\n\nHello **bold _both_** and `a|b` ~~no~~ [site](https://a.b/c_(d)).\nSame line  \nnext 1. line\n\n> quoted\n> - inside\n\n1. one\n   - deep\n\n     more\n2. two\n\n- [x] done\n\n```rust,ignore\nfn main() {}\n\n```\n\n| a | b |\n|---|---|\n| **1** | 2 |\n\n---\n<div>raw</div>\n\nSee https://x.dev/a_b. ![pic](https://i.mg/p.png) [bad](javascript:alert)";

    #[test]
    fn every_block_is_its_own_kind() {
        let found = blocks(REPLY);
        let kinds: Vec<Kind> = found.iter().map(|block| block.kind).collect();
        use Kind::*;
        assert_eq!(kinds, [Heading, Text, Text, Item, Item, Item, Item, Item, Item, Code, Table, Rule, Text, Text]);
        assert!(found[2].quoted && found[3].quoted && !found[4].quoted);
        assert_eq!((found[5].level, found[5].label.as_str(), found[6].label.as_str(), found[7].label.as_str()), (2, "•", "", "2."));
        assert_eq!((found[9].label.as_str(), found[9].text.as_str()), ("rust", "fn main() {}"));
        assert_eq!(found[10].rows, [["a", "b"], ["**1**", "2"]]);
        assert!(found[13].text.contains("](<https://x.dev/a_b>)\\.") && !found[13].text.contains("javascript"));
    }

    #[test]
    fn formulas_are_drawn_and_prices_stay() {
        let said = "It costs $5 or $10, and $HOME/$USER too.\n\nSo $x^2$ and \\(\\pi\\):\n\n$$\na = b \\\\\nc\n$$\n\n- **so $$y^2$$**\n\n| f |\n|---|\n| $$z_1$$ |";
        let found = blocks(said);
        let words = |at: usize| found[at].text.replace('\\', "").replace("&nbsp;", " ");
        assert_eq!((words(0).as_str(), words(1).as_str()), ("It costs $5 or $10, and $HOME/$USER too.", "So x² and π:"));
        assert_eq!((words(2).as_str(), words(3).as_str(), found[4].rows[1][0].as_str()), ("    a = b\n    c", "**so y²**", "z₁"));
        for end in (0..=said.len()).filter(|end| said.is_char_boundary(*end)) {
            for block in blocks(&said[..end]) {
                for text in std::iter::once(&block.text).chain(block.rows.iter().flatten()) { slint::StyledText::from_markdown(text).unwrap_or_else(|error| panic!("{error:?}\n{text}")); }
            }
        }
    }

    #[test]
    fn words_you_wrote_stay_as_they_are() {
        let said = "# not a title\n\n  - *see* https://x.dev/a_b?c=1, then\n1. go\n";
        assert_eq!(plain(said), "\\# not a title\\\n&nbsp;\\\n&nbsp;&nbsp;\\- \\*see\\* [https\\:\\/\\/x\\.dev\\/a\\_b\\?c\\=1](<https://x.dev/a_b?c=1>)\\, then\\\n1\\. go\\\n&nbsp;");
        assert!(linked(said) && !linked("no link"));
        for end in (0..=said.len()).filter(|end| said.is_char_boundary(*end)) {
            slint::StyledText::from_markdown(&plain(&said[..end])).unwrap_or_else(|error| panic!("{error:?}"));
        }
    }

    #[test]
    fn slint_takes_every_line_also_half_written() {
        for end in (0..=REPLY.len()).filter(|end| REPLY.is_char_boundary(*end)) {
            for block in blocks(&REPLY[..end]).iter().filter(|block| block.kind != Kind::Code) {
                for text in std::iter::once(&block.text).chain(block.rows.iter().flatten()) {
                    slint::StyledText::from_markdown(text).unwrap_or_else(|error| panic!("{error:?}\n{text}"));
                }
            }
        }
    }

    #[test]
    fn code_is_drawn_or_run_only_when_it_is_whole() {
        let whole = blocks("Look:\n\n```mermaid\ngraph TD; A-->B\n```\n");
        assert!(is_drawing(&whole[1].label) && !whole[1].unfinished);
        assert!(blocks("Look:\n\n```mermaid\ngraph TD; A-->").last().unwrap().unfinished);
        assert!(!blocks("```bash\nls\n```\n\nDone.")[0].unfinished);
        assert_eq!(commands("$ npm i\n\n# then\nnpm run dev  "), "npm i\nnpm run dev");
    }
}
