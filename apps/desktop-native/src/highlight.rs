// Colours for code: the app's own syntax colours (code-theme.ts of the web view
// it replaces) on real grammars, for messages, changes and the editor.

use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use syntect::highlighting::{Color, FontStyle, HighlightState, Highlighter, RangedHighlightIterator, ScopeSelectors, StyleModifier, Theme, ThemeItem, ThemeSettings};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

/// Longer code is shown plain, so a huge file never slows the window.
const LONGEST: usize = 200_000;
/// One line longer than this is data, not code.
const LONG_LINE: usize = 5_000;

pub struct Language {
    pub id: &'static str,
    pub label: &'static str,
    /// Its name among the grammars; empty when there is none.
    syntax: &'static str,
    pub line: &'static str,
    pub block: (&'static str, &'static str),
    extensions: &'static [&'static str],
    names: &'static [&'static str],
}

#[rustfmt::skip]
const LANGUAGES: &[Language] = &[
    Language { id: "typescript", label: "TypeScript", syntax: "TypeScript", line: "//", block: ("/*", "*/"), extensions: &[".ts", ".mts", ".cts"], names: &[] },
    Language { id: "typescriptreact", label: "TypeScript JSX", syntax: "TypeScriptReact", line: "//", block: ("/*", "*/"), extensions: &[".tsx"], names: &[] },
    Language { id: "javascript", label: "JavaScript", syntax: "JavaScript (Babel)", line: "//", block: ("/*", "*/"), extensions: &[".js", ".jsx", ".mjs", ".cjs", ".es6"], names: &["jakefile"] },
    Language { id: "json", label: "JSON", syntax: "JSON", line: "//", block: ("/*", "*/"), extensions: &[".json", ".jsonc", ".json5", ".code-workspace", ".har", ".webmanifest", ".map"], names: &[".babelrc", ".eslintrc", ".prettierrc", ".jshintrc", ".swcrc", ".watchmanconfig", "composer.lock", "flake.lock"] },
    Language { id: "css", label: "CSS", syntax: "CSS", line: "", block: ("/*", "*/"), extensions: &[".css", ".pcss", ".postcss"], names: &[] },
    Language { id: "scss", label: "SCSS", syntax: "SCSS", line: "//", block: ("/*", "*/"), extensions: &[".scss", ".sass"], names: &[] },
    Language { id: "less", label: "Less", syntax: "LESS", line: "//", block: ("/*", "*/"), extensions: &[".less"], names: &[] },
    Language { id: "html", label: "HTML", syntax: "HTML", line: "", block: ("<!--", "-->"), extensions: &[".html", ".htm", ".xhtml", ".shtml"], names: &[] },
    Language { id: "vue", label: "Vue", syntax: "Vue Component", line: "", block: ("<!--", "-->"), extensions: &[".vue"], names: &[] },
    Language { id: "svelte", label: "Svelte", syntax: "Svelte", line: "", block: ("<!--", "-->"), extensions: &[".svelte"], names: &[] },
    Language { id: "astro", label: "Astro", syntax: "HTML", line: "", block: ("<!--", "-->"), extensions: &[".astro"], names: &[] },
    Language { id: "markdown", label: "Markdown", syntax: "Markdown", line: "", block: ("<!--", "-->"), extensions: &[".md", ".markdown", ".mdown", ".mkd", ".mdx"], names: &[] },
    Language { id: "python", label: "Python", syntax: "Python", line: "#", block: ("", ""), extensions: &[".py", ".pyw", ".pyi", ".rpy", ".gyp", ".gypi", ".ipy"], names: &["sconstruct", "sconscript", "snakefile"] },
    Language { id: "rust", label: "Rust", syntax: "Rust", line: "//", block: ("/*", "*/"), extensions: &[".rs"], names: &[] },
    Language { id: "go", label: "Go", syntax: "Go", line: "//", block: ("/*", "*/"), extensions: &[".go"], names: &[] },
    Language { id: "java", label: "Java", syntax: "Java", line: "//", block: ("/*", "*/"), extensions: &[".java", ".jav"], names: &[] },
    Language { id: "c", label: "C", syntax: "C", line: "//", block: ("/*", "*/"), extensions: &[".c", ".h", ".i"], names: &[] },
    Language { id: "cpp", label: "C++", syntax: "C++", line: "//", block: ("/*", "*/"), extensions: &[".cpp", ".cc", ".cxx", ".c++", ".hpp", ".hh", ".hxx", ".h++", ".ipp", ".inl", ".tpp", ".ino", ".cu"], names: &[] },
    Language { id: "csharp", label: "C#", syntax: "C#", line: "//", block: ("/*", "*/"), extensions: &[".cs", ".csx", ".cake"], names: &[] },
    Language { id: "php", label: "PHP", syntax: "PHP", line: "//", block: ("/*", "*/"), extensions: &[".php", ".phtml", ".php4", ".php5", ".phps", ".ctp"], names: &[] },
    Language { id: "swift", label: "Swift", syntax: "Swift", line: "//", block: ("/*", "*/"), extensions: &[".swift"], names: &[] },
    Language { id: "kotlin", label: "Kotlin", syntax: "Kotlin", line: "//", block: ("/*", "*/"), extensions: &[".kt", ".kts"], names: &[] },
    Language { id: "yaml", label: "YAML", syntax: "YAML", line: "#", block: ("", ""), extensions: &[".yml", ".yaml", ".eyaml", ".eyml", ".cff"], names: &[".clang-format", ".clang-tidy", ".clangd"] },
    Language { id: "toml", label: "TOML", syntax: "TOML", line: "#", block: ("", ""), extensions: &[".toml"], names: &["cargo.lock", "poetry.lock", "pipfile", "uv.lock"] },
    Language { id: "sql", label: "SQL", syntax: "SQL", line: "--", block: ("/*", "*/"), extensions: &[".sql", ".dsql", ".psql", ".pgsql"], names: &[] },
    Language { id: "shell", label: "Shell", syntax: "Bourne Again Shell (bash)", line: "#", block: ("", ""), extensions: &[".sh", ".bash", ".zsh", ".ksh", ".fish", ".command", ".bats", ".ebuild"], names: &[".bashrc", ".bash_profile", ".bash_login", ".bash_logout", ".bash_aliases", ".zshrc", ".zprofile", ".zshenv", ".zlogin", ".zlogout", ".profile", ".kshrc", "pkgbuild", "apkbuild"] },
    Language { id: "dockerfile", label: "Dockerfile", syntax: "Dockerfile", line: "#", block: ("", ""), extensions: &[".dockerfile", ".containerfile"], names: &["dockerfile", "containerfile"] },
    Language { id: "graphql", label: "GraphQL", syntax: "GraphQL", line: "#", block: ("", ""), extensions: &[".graphql", ".gql", ".graphqls"], names: &[] },
    Language { id: "xml", label: "XML", syntax: "XML", line: "", block: ("<!--", "-->"), extensions: &[".xml", ".xsd", ".xsl", ".xslt", ".svg", ".plist", ".csproj", ".fsproj", ".vbproj", ".props", ".targets", ".resx", ".storyboard", ".xib", ".xaml", ".wsdl", ".rss", ".atom", ".entitlements"], names: &[] },
    Language { id: "dotenv", label: "Environment", syntax: "DotENV", line: "#", block: ("", ""), extensions: &[".env"], names: &[] },
    Language { id: "ini", label: "INI", syntax: "INI", line: "#", block: ("", ""), extensions: &[".ini", ".cfg", ".conf", ".properties", ".editorconfig", ".npmrc", ".yarnrc", ".pypirc", ".gitconfig"], names: &[".editorconfig", ".npmrc", ".yarnrc", ".gitconfig", ".gitmodules", "gitconfig", ".pylintrc", "setup.cfg", "tox.ini", "pytest.ini", ".flake8"] },
    Language { id: "ignore", label: "Ignore", syntax: "Git Ignore", line: "#", block: ("", ""), extensions: &[".gitignore", ".dockerignore", ".npmignore", ".prettierignore", ".eslintignore", ".vercelignore", ".gcloudignore"], names: &[".gitignore", ".gitattributes", ".dockerignore", ".npmignore", ".prettierignore", ".eslintignore", ".vercelignore", ".gcloudignore", ".stylelintignore", ".ignore", "codeowners", ".git-blame-ignore-revs"] },
    Language { id: "git-commit", label: "Git Commit", syntax: "Git Commit", line: "#", block: ("", ""), extensions: &[], names: &["commit_editmsg", "merge_msg", "tag_editmsg"] },
    Language { id: "diff", label: "Diff", syntax: "Diff", line: "", block: ("", ""), extensions: &[".diff", ".patch", ".rej"], names: &[] },
    Language { id: "makefile", label: "Makefile", syntax: "Makefile", line: "#", block: ("", ""), extensions: &[".mk", ".mak"], names: &["makefile", "gnumakefile", "bsdmakefile"] },
    Language { id: "ruby", label: "Ruby", syntax: "Ruby", line: "#", block: ("", ""), extensions: &[".rb", ".rbx", ".gemspec", ".rake", ".ru", ".erb"], names: &["gemfile", "rakefile", "podfile", "fastfile", "brewfile", "vagrantfile", "guardfile"] },
    Language { id: "lua", label: "Lua", syntax: "Lua", line: "--", block: ("", ""), extensions: &[".lua"], names: &[] },
    Language { id: "dart", label: "Dart", syntax: "Dart", line: "//", block: ("/*", "*/"), extensions: &[".dart"], names: &[] },
    Language { id: "scala", label: "Scala", syntax: "Scala", line: "//", block: ("/*", "*/"), extensions: &[".scala", ".sc", ".sbt"], names: &[] },
    Language { id: "elixir", label: "Elixir", syntax: "Elixir", line: "#", block: ("", ""), extensions: &[".ex", ".exs"], names: &[] },
    Language { id: "powershell", label: "PowerShell", syntax: "", line: "#", block: ("", ""), extensions: &[".ps1", ".psm1", ".psd1"], names: &[] },
    Language { id: "hcl", label: "Terraform", syntax: "Terraform", line: "#", block: ("/*", "*/"), extensions: &[".tf", ".tfvars", ".hcl"], names: &[] },
    Language { id: "proto", label: "Protocol Buffers", syntax: "Protocol Buffer", line: "//", block: ("/*", "*/"), extensions: &[".proto"], names: &[] },
    Language { id: "prisma", label: "Prisma", syntax: "", line: "//", block: ("", ""), extensions: &[".prisma"], names: &[] },
    Language { id: "zig", label: "Zig", syntax: "Zig", line: "//", block: ("", ""), extensions: &[".zig", ".zon"], names: &[] },
    Language { id: "nginx", label: "Nginx", syntax: "nginx", line: "#", block: ("", ""), extensions: &[], names: &["nginx.conf"] },
    Language { id: "plaintext", label: "Plain Text", syntax: "", line: "", block: ("", ""), extensions: &[".txt", ".text", ".log"], names: &["license", "licence", "authors", "contributors", "notice"] },
];
/// Other names people put on a block of code.
const ALIASES: &[(&str, &str)] = &[("bash", "shell"), ("sh", "shell"), ("zsh", "shell"), ("console", "shell"), ("shellscript", "shell"), ("jsx", "javascript"), ("tsx", "typescriptreact"), ("c#", "csharp"), ("c++", "cpp"), ("terraform", "hcl"), ("docker", "dockerfile"), ("golang", "go"), ("make", "makefile"), ("env", "dotenv"), ("gitignore", "ignore")];
const SHEBANGS: &[(&str, &str)] = &[("node", "javascript"), ("deno", "typescript"), ("bun", "typescript"), ("python", "python"), ("ruby", "ruby"), ("lua", "lua"), ("sh", "shell")];

fn known(id: &str) -> &'static Language { LANGUAGES.iter().find(|one| one.id == id).unwrap_or(&LANGUAGES[LANGUAGES.len() - 1]) }

/// The language of a file, by its name and, when that says nothing, its first line.
pub fn language(path: &str, first: &str) -> &'static Language {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    let path = path.to_lowercase();
    if name == ".env" || name.starts_with(".env.") || name.ends_with(".env") { return known("dotenv") }
    if path.ends_with(".git/config") { return known("ini") }
    if path.ends_with(".git/info/exclude") { return known("ignore") }
    if name.starts_with("dockerfile") || name.starts_with("containerfile") { return known("dockerfile") }
    if let Some(one) = LANGUAGES.iter().find(|one| one.names.contains(&name.as_str())) { return one }
    // The longest ending that is known: "a.d.ts" still ends in ".ts".
    let ending = |from: usize| LANGUAGES.iter().find(|one| one.extensions.contains(&&name[from..]));
    if let Some(one) = name.match_indices('.').find_map(|(at, _)| ending(at)) { return one }
    if let Some(run) = first.strip_prefix("#!") {
        if let Some((_, id)) = SHEBANGS.iter().find(|(word, _)| run.contains(word)) { return known(id) }
    }
    known(if first.starts_with("<?xml") { "xml" } else { "plaintext" })
}

/// The language named on a block of code in a message.
pub fn named(name: &str) -> &'static Language {
    let name = name.trim().to_lowercase();
    let id = ALIASES.iter().find(|(alias, _)| *alias == name).map_or(name.as_str(), |(_, id)| id);
    LANGUAGES.iter().find(|one| one.id == id).unwrap_or_else(|| language(&format!("x.{name}"), ""))
}

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// Reads the grammars before the first file needs them.
pub fn warm() { LazyLock::force(&SYNTAXES); LazyLock::force(&THEME); }

impl Language {
    fn grammar(&self) -> Option<&'static SyntaxReference> {
        (!self.syntax.is_empty()).then(|| SYNTAXES.find_syntax_by_name(self.syntax).or_else(|| self.extensions.iter().find_map(|end| SYNTAXES.find_syntax_by_extension(&end[1..])))).flatten()
    }
}

/// What a word is; its colour depends on the theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Role { #[default] Text, Comment, Keyword, String, Value, Name, Type, Property, Punctuation, Added, Removed, First, Second, Third }

pub const ROLES: [Role; 14] = [Role::Text, Role::Comment, Role::Keyword, Role::String, Role::Value, Role::Name, Role::Type, Role::Property, Role::Punctuation, Role::Added, Role::Removed, Role::First, Role::Second, Role::Third];
const DARK: [&str; 14] = ["#e6e6ea", "#7f7f88", "#f59a84", "#a3cf93", "#ecbc6e", "#82bdff", "#73cfc4", "#c6d2de", "#a2a2aa", "#4fc587", "#ff7068", "#d9b44a", "#6cb6ff", "#6fcf97"];
const LIGHT: [&str; 14] = ["#1f1f23", "#73737b", "#b23a22", "#256e3c", "#8c5a05", "#0d5bb0", "#0b6b62", "#34495c", "#5d5d65", "#1a7f4e", "#c92a22", "#8a6100", "#0969da", "#1a7f37"];

impl Role {
    pub fn colour(self, dark: bool) -> &'static str { if dark { DARK[self as usize] } else { LIGHT[self as usize] } }
}

#[rustfmt::skip]
const RULES: &[(&str, Role)] = &[
    ("comment, punctuation.definition.comment, string.comment", Role::Comment),
    ("keyword, storage, storage.type, storage.modifier, keyword.control, keyword.operator.new, keyword.operator.expression, keyword.operator.word, variable.language, entity.name.tag, punctuation.definition.keyword, markup.heading", Role::Keyword),
    ("string, string.quoted, string.template, punctuation.definition.string, string.unquoted, markup.inline.raw, markup.raw.inline, entity.other.inherited-class.css", Role::String),
    ("constant, constant.numeric, constant.language, constant.other, support.constant, entity.other.attribute-name, keyword.other.unit, variable.other.constant, constant.other.color", Role::Value),
    ("entity.name.function, support.function, meta.function-call entity.name.function, variable.function, entity.name.method, markup.underline.link", Role::Name),
    ("entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.trait, entity.name.interface, entity.name.namespace, support.type, support.class, entity.other.inherited-class, support.class.component, string.regexp, constant.character.escape, entity.name.type.module, storage.type.primitive, storage.type.numeric.rust, storage.type.rust", Role::Type),
    ("variable.other.property, variable.other.member, variable.other.object.property, meta.object-literal.key, support.type.property-name, support.type.property-name.json, meta.mapping.key string, entity.name.tag.yaml, support.variable.property, variable.object.property", Role::Property),
    ("variable, variable.other, variable.parameter, meta.definition.variable, meta.embedded, source.embedded, punctuation.section.embedded, meta.jsx.children", Role::Text),
    ("punctuation, meta.brace, keyword.operator, punctuation.separator, punctuation.terminator, punctuation.definition.tag", Role::Punctuation),
    ("entity.other.attribute-name.class.css, entity.other.attribute-name.id.css, entity.other.attribute-name.pseudo-class.css", Role::Name),
    ("markup.inserted, punctuation.definition.inserted, meta.diff.header.to-file", Role::Added),
    ("markup.deleted, punctuation.definition.deleted, meta.diff.header.from-file, invalid, invalid.illegal", Role::Removed),
    ("markup.changed, meta.diff.range", Role::Value),
];

/// The rules, with the role where a theme has its red.
static THEME: LazyLock<Theme> = LazyLock::new(|| {
    let colour = |role: Role| Color { r: role as u8, g: 0, b: 0, a: 255 };
    let item = |(scopes, role): &(&str, Role)| Some(ThemeItem { scope: scopes.parse::<ScopeSelectors>().ok()?, style: StyleModifier { foreground: Some(colour(*role)), background: None, font_style: None } });
    let marked = |scopes: &str, style| Some(ThemeItem { scope: scopes.parse().ok()?, style: StyleModifier { foreground: None, background: None, font_style: Some(style) } });
    let mut scopes: Vec<ThemeItem> = RULES.iter().filter_map(item).collect();
    scopes.extend([marked("markup.bold", FontStyle::BOLD), marked("markup.italic", FontStyle::ITALIC)].into_iter().flatten());
    Theme { settings: ThemeSettings { foreground: Some(colour(Role::Text)), ..ThemeSettings::default() }, scopes, ..Theme::default() }
});

/// A run of letters that look the same; `end` counts bytes from the start of the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span { pub end: usize, pub role: Role, pub bold: bool, pub italic: bool }
pub type Spans = Arc<[Span]>;

/// Colours a file from its top, and after an edit only from there.
pub struct Painter {
    grammar: Option<&'static SyntaxReference>,
    /// How every finished line looks, and what its end leaves open.
    done: Vec<(Spans, ParseState, HighlightState, i32)>,
    /// Nested brackets get colours of their own.
    brackets: bool,
}

impl Painter {
    pub fn new(language: &Language) -> Self { Self { grammar: language.grammar(), done: Vec::new(), brackets: false } }
    pub fn for_editor(language: &Language) -> Self { Self { brackets: true, ..Self::new(language) } }
    /// How many lines are finished.
    pub fn done(&self) -> usize { self.done.len() }

    pub fn line(&self, at: usize) -> Option<&Spans> { self.done.get(at).map(|line| &line.0) }

    /// Lines from here on have changed.
    pub fn cut(&mut self, at: usize) { self.done.truncate(at); }

    /// Works until `upto` lines are done or the time is up. True when there is nothing left to do.
    pub fn work<'a>(&mut self, line: impl Fn(usize) -> &'a str, upto: usize, time: Duration) -> bool {
        let Some(grammar) = self.grammar else { return true };
        let (highlighter, started) = (Highlighter::new(&THEME), Instant::now());
        let (mut parse, mut look, mut depth) = match self.done.last() {
            Some((_, parse, look, depth)) => (parse.clone(), look.clone(), *depth),
            None => (ParseState::new(grammar), HighlightState::new(&highlighter, ScopeStack::new()), 0),
        };
        let mut text = String::new();
        while self.done.len() < upto {
            let source = line(self.done.len());
            let mut spans: Vec<Span> = Vec::new();
            if source.len() <= LONG_LINE {
                text.clear();
                text.push_str(source);
                text.push('\n');
                if let Ok(steps) = parse.parse_line(&text, &SYNTAXES) {
                    let mut end = 0;
                    for (style, piece, _) in RangedHighlightIterator::new(&mut look, &steps, &text, &highlighter) {
                        end = (end + piece.len()).min(source.len());
                        let span = Span { end, role: ROLES[usize::from(style.foreground.r).min(ROLES.len() - 1)], bold: style.font_style.contains(FontStyle::BOLD), italic: style.font_style.contains(FontStyle::ITALIC) };
                        match spans.last_mut() {
                            Some(last) if last.end == end => {}
                            Some(last) if (last.role, last.bold, last.italic) == (span.role, span.bold, span.italic) => last.end = end,
                            _ => spans.push(span),
                        }
                    }
                }
            }
            if self.brackets { spans = nested(source, spans, &mut depth); }
            self.done.push((spans.into(), parse.clone(), look.clone(), depth));
            if self.done.len() % 16 == 0 && started.elapsed() > time {
                return self.done.len() >= upto;
            }
        }
        true
    }
}

/// Brackets in code take turns with three colours, by how deep they are.
fn nested(source: &str, spans: Vec<Span>, depth: &mut i32) -> Vec<Span> {
    let (mut out, mut from) = (Vec::with_capacity(spans.len()), 0);
    for span in spans {
        if matches!(span.role, Role::Comment | Role::String) || !source[from..span.end].contains(['(', ')', '[', ']', '{', '}']) { out.push(span); from = span.end; continue }
        let mut last = from;
        for (at, c) in source[from..span.end].char_indices() {
            let (open, close) = ("([{".contains(c), ")]}".contains(c));
            if !open && !close { continue }
            let at = from + at;
            if at > last { out.push(Span { end: at, ..span }); }
            if close { *depth -= 1; }
            out.push(Span { end: at + 1, role: [Role::First, Role::Second, Role::Third][depth.rem_euclid(3) as usize], ..span });
            if open { *depth += 1; }
            last = at + 1;
        }
        if last < span.end { out.push(Span { end: span.end, ..span }); }
        from = span.end;
    }
    out
}

/// Every line of some code, coloured. Empty when it is too long to be worth it.
pub fn lines(source: &[&str], language: &Language) -> Vec<Spans> {
    if source.iter().map(|line| line.len() + 1).sum::<usize>() > LONGEST {
        return Vec::new();
    }
    let mut painter = Painter::new(language);
    painter.work(|at| source[at], source.len(), Duration::MAX);
    painter.done.into_iter().map(|line| line.0).collect()
}

/// Text as Markdown that shows exactly itself.
pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}

/// One line as Markdown with its colours.
pub fn line(source: &str, spans: Option<&Spans>, dark: bool, tab: usize) -> String { part(source, 0..source.len(), spans, dark, tab, false) }

/// Part of a line. Tabs reach the next stop; `seen` draws spaces as dots.
pub fn part(source: &str, range: std::ops::Range<usize>, spans: Option<&Spans>, dark: bool, tab: usize, seen: bool) -> String {
    let (mut out, mut column) = (String::new(), 0);
    let blank = |wide: usize, tab: bool| if !seen { "&nbsp;".repeat(wide) } else { format!("<font color=\"#70707a\">{}{}</font>", if tab { "→" } else { "·" }, if tab { "&nbsp;".repeat(wide - 1) } else { "·".repeat(wide - 1) }) };
    let whole = [Span { end: source.len(), role: Role::Text, bold: false, italic: false }];
    let spans = match spans { Some(spans) if spans.last().is_some_and(|last| last.end >= source.len()) => &spans[..], _ => &whole };
    let (mut from, mut to) = (range.start, range.end.min(source.len()));
    while !source.is_char_boundary(to) { to -= 1; }
    for span in spans {
        if span.end <= from || from >= to { continue }
        let piece = source.get(from..span.end.min(to)).unwrap_or_default();
        from = span.end.min(to);
        let word = piece.trim_start_matches([' ', '\t']);
        // Markdown drops spaces unless they are written out.
        for c in piece[..piece.len() - word.len()].chars() {
            let wide = if c == '\t' { tab - column % tab } else { 1 };
            out.push_str(&blank(wide, c == '\t'));
            column += wide;
        }
        if word.is_empty() {
            continue;
        }
        // Shown spaces have a colour of their own, and colours don't nest.
        let coloured = span.role != Role::Text && !(seen && word.contains([' ', '\t']));
        if coloured { out.push_str(&format!("<font color=\"{}\">", span.role.colour(dark))); }
        for c in word.chars() {
            match c {
                '\t' => {
                    let wide = tab - column % tab;
                    out.push_str(&blank(wide, true));
                    column += wide;
                    continue;
                }
                ' ' => out.push_str(&blank(1, false)),
                c if c.is_ascii_punctuation() => out.extend(['\\', c]),
                '\r' => {}
                c => out.push(c),
            }
            column += 1;
        }
        if coloured { out.push_str("</font>"); }
    }
    out
}

/// Code of a message as Markdown with colours.
pub fn code(source: &str, language: &str, dark: bool) -> String {
    let source: Vec<&str> = source.split('\n').collect();
    let painted = lines(&source, named(language));
    let line = |(at, text): (usize, &&str)| {
        let line = line(text, painted.get(at), dark, 4);
        // A line needs something on it to be a line.
        if line.is_empty() { "&nbsp;".into() } else { line }
    };
    source.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_with_colours_has_its_grammar() {
        let missing: Vec<_> = LANGUAGES.iter().filter(|one| !one.syntax.is_empty() && one.grammar().is_none()).map(|one| one.id).collect();
        assert_eq!(missing, Vec::<&str>::new());
    }

    #[test]
    fn files_are_known_by_name_ending_or_first_line() {
        let of = |path: &str, first: &str| language(path, first).id;
        assert_eq!((of("src/a.d.ts", ""), of("App.TSX", ""), of("Dockerfile.dev", ""), of(".env.local", ""), of("Cargo.lock", "")), ("typescript", "typescriptreact", "dockerfile", "dotenv", "toml"));
        assert_eq!((of("run", "#!/usr/bin/env python3"), of("run", "#!/bin/zsh"), of("LICENSE", ""), of("what", "")), ("python", "shell", "plaintext", "plaintext"));
        assert_eq!((named("ts").id, named("bash").id, named("jsx").id, named("").id), ("typescript", "shell", "javascript", "plaintext"));
    }

    #[test]
    fn words_get_the_role_the_original_gives_them() {
        let source = "export const total = async (cart: Cart) => load(\"x\", 12); // sum";
        let painted = lines(&[source], known("typescript"));
        let role = |word: &str| { let at = source.find(word).unwrap(); painted[0].iter().find(|span| span.end > at).unwrap().role };
        assert_eq!((role("const"), role("Cart"), role("load"), role("x\""), role("12"), role("// sum")), (Role::Keyword, Role::Type, Role::Name, Role::String, Role::Value, Role::Comment));
    }

    #[test]
    fn an_edit_paints_from_its_line_on() {
        let mut source = vec!["let a = 1;", "/* b", "c */ let d = 2;"];
        let mut painter = Painter::new(known("rust"));
        assert!(painter.work(|at| source[at], 3, Duration::MAX));
        assert_eq!(painter.line(2).unwrap()[0].role, Role::Comment);
        source[1] = "b();";
        painter.cut(1);
        assert!(painter.line(1).is_none() && painter.work(|at| source[at], 3, Duration::MAX));
        assert_ne!(painter.line(2).unwrap()[0].role, Role::Comment);
    }

    #[test]
    fn markdown_shows_the_code_and_nothing_else() {
        assert_eq!(line("\ta *b*", None, true, 4), "&nbsp;&nbsp;&nbsp;&nbsp;a&nbsp;\\*b\\*");
        assert_eq!(code("a\n\nb", "", true), "a\n&nbsp;\nb");
    }
}
