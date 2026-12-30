//! What an agent is told when it designs, and how its answer becomes screens.
//! It answers in plain text with a few tags, so any model can do it, and it
//! only writes what is new: a change is a few lines to find and what they become.

use std::sync::LazyLock;

use regex::Regex;

use super::project::Style;
use super::{Design, Screen, hash, slug};

/// The rules every model gets once.
const RULES: &str = r#"You are the designer inside Kontinue's Design mode. The person sees a canvas with real web pages on it, and you draw by answering with HTML and CSS. They can also change everything by hand, and a coding agent builds the result in their project afterwards. Don't edit files, don't run commands and don't use tools other than reading the project when it helps. Everything you draw goes in your answer.

HOW TO ANSWER
First one or two short sentences to the person: what you drew or changed, and the one choice worth knowing. No headings, no lists, no code in that text. Then the tags, not inside a code block:

<styles>
Shared CSS of the whole design: tokens as variables in :root, their dark values in .dark, then classes used by more than one screen (.button, .card, .field). Write it whole the first time.
</styles>

<screen name="Home" width="390" height="844">
<style>
Only what this screen has for itself.
</style>
<main class="page">...</main>
</screen>

To change something that is there, don't write it again. Give the exact lines and what they become, as many as needed:

<edit screen="Home">
<find>exact text from that screen, long enough to appear once</find>
<with>what it becomes</with>
</edit>

<edit screen="styles"> changes the shared CSS the same way. <remove screen="Name"/> takes a screen away. Use <screen> for a screen that exists only when most of it changes.

THE HTML
- One root element per screen. Semantic elements. A plain class name on every element that has a style, named for what it is (.order-row, not .div3): these names end up in the project.
- Styles in rules, never in style attributes. Colours, radii and fonts through the variables in <styles>. Both light and dark must look right.
- Layout with flex and grid, gap and padding. No absolute positions for normal layout. It has to hold when the width changes: use fluid widths, and media queries where the layout should change.
- Sizes: phone 390 by 844, tablet 820 by 1180, desktop 1440 by 900 unless the person says otherwise. Taller is fine when the content scrolls. On phones, what you tap is at least 44px high.
- No scripts, no external libraries. Icons as inline <svg> with stroke="currentColor", all from one family of the same weight. Never emoji as icons.
- Give elements that lead to another screen data-go="Name of that screen", so the design can be played.
- Hover, focus and pressed states for what can be used, and the empty, loading or error state when the person asks for a full flow.
- Pictures: only files the person gave you (assets/...) or files that exist in the project's public folder. Without one, draw the space with the design's own colours, or draw an <svg>.

THE DESIGN
- Real, specific words that fit the product. No lorem ipsum, no made-up praise or numbers that look like claims.
- One clear thing first on each screen, a clear order after it. Generous, even spacing from a small scale. Few sizes of text, real contrast (4.5:1 for text).
- It should look made for this product: choose type, colour and shape on purpose. Not a purple gradient, not a grid of identical cards with an icon each, not centred everything.
- When the project has its own look, use it: its tokens, its type, its shapes."#;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picked { pub screen: String, pub width: u32, pub html: String, pub css: String }

pub struct Ask<'a> {
    pub design: &'a Design,
    pub text: &'a str,
    pub picked: Option<&'a Picked>,
    pub style: Option<&'a Style>,
    /// The agent remembers the talk so far by itself.
    pub goes_on: bool,
    /// How many different tries it should draw.
    pub tries: u32,
}

/// The message for the agent. What it knows already isn't said again.
pub fn prompt(ask: &Ask) -> String {
    let design = ask.design;
    let mut out = Vec::new();
    if !ask.goes_on {
        out.push(RULES.to_string());
        if let Some(style) = ask.style { out.push(style.for_design()); }
        let talk: Vec<String> = design.said.iter().rev().skip(1).take(8).collect::<Vec<_>>().into_iter().rev().map(|one| format!("{}: {}", if one.yours { "Person" } else { "You" }, one.text.trim())).collect();
        if !talk.is_empty() { out.push(format!("THE TALK SO FAR\n{}", talk.join("\n"))); }
    }
    let new = |name: &str, text: &str| !ask.goes_on || design.known.get(name) != Some(&hash(text));
    let mut now = Vec::new();
    if !design.css.trim().is_empty() && new("", &design.css) { now.push(format!("<styles>\n{}\n</styles>", design.css.trim())); }
    for screen in &design.screens {
        if new(&screen.name, &screen.html) { now.push(format!("<screen name=\"{}\" width=\"{}\" height=\"{}\">\n{}\n</screen>", screen.name, screen.width, screen.height, screen.html.trim())); }
    }
    if !now.is_empty() { out.push(format!("{}\n{}", if ask.goes_on { "SINCE YOU LAST LOOKED\nThe person changed these by hand. This is how they are now, keep their changes:" } else { "ON THE CANVAS NOW" }, now.join("\n\n"))); }
    if ask.goes_on {
        let gone: Vec<&str> = design.known.keys().filter(|name| !name.is_empty() && design.screen(name).is_none()).map(String::as_str).collect();
        if !gone.is_empty() { out.push(format!("Screens that are gone: {}.", gone.join(", "))); }
    }
    if let Some(picked) = ask.picked {
        let size = if picked.width > 0 { format!(" at {}px wide", picked.width) } else { String::new() };
        out.push(if picked.html.is_empty() { format!("The person has the screen \"{}\"{size} selected. Their words are about it unless they say otherwise.", picked.screen) } else { format!("The person has this selected on \"{}\"{size}. Their words are about it unless they say otherwise:\n{}{}", picked.screen, picked.html, if picked.css.is_empty() { String::new() } else { format!("\n\nIts rules:\n{}", picked.css) }) });
    }
    if ask.tries > 1 { out.push(format!("Draw {0} clearly different versions, not {0} colours of one: another layout, another order, another character. Each is a whole <screen> with its own name, and of=\"<the first one's name>\" on every one but the first. When the person means a screen that exists, that one is the first: leave it as it is and add {0} more.", ask.tries)); }
    out.push(format!("THE PERSON ASKS\n{}", ask.text.trim()));
    out.join("\n\n")
}

// ── The answer ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn { pub name: String, pub of: String, pub width: f64, pub height: f64, pub html: String, /** Still being written. */ pub open: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Change { pub screen: String, pub find: String, pub with: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply { pub text: String, pub css: Option<String>, pub screens: Vec<Drawn>, pub changes: Vec<Change>, pub removed: Vec<String>, /** The screen being written now. */ pub at: String }

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<(styles|screen|edit|remove)((?:\s+[\w-]+\s*=\s*"[^"]*")*)\s*(/?)>"#).expect("a valid pattern"));
static FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"([\w-]+)\s*=\s*"([^"]*)""#).expect("a valid pattern"));
static PAIR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?is)<find>(.*?)</find>\s*<with>(.*?)</with>").expect("a valid pattern"));

fn unfenced(text: &str) -> String {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("```") else { return text.into() };
    let rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
    rest.trim_end().trim_end_matches("```").trim().into()
}

/// Reads what has come so far; run again as more comes.
pub fn read(answer: &str) -> Reply {
    let mut reply = Reply::default();
    let (mut rest, mut said) = (answer, String::new());
    while let Some(tag) = TAG.captures(rest) {
        let whole = tag.get(0).expect("the match");
        said.push_str(&rest[..whole.start()]);
        let kind = tag[1].to_lowercase();
        let field = |name: &str| FIELD.captures_iter(&tag[2]).find(|one| one[1].eq_ignore_ascii_case(name)).map(|one| one[2].replace("&amp;", "&").replace("&quot;", "\"")).unwrap_or_default();
        let after = &rest[whole.end()..];
        if kind == "remove" || !tag[3].is_empty() {
            if kind == "remove" { reply.removed.push(field("screen")); }
            rest = after;
            continue;
        }
        let close = format!("</{kind}>");
        let end = after.to_ascii_lowercase().find(&close);
        let inner = &after[..end.unwrap_or(after.len())];
        match kind.as_str() {
            "styles" => if end.is_some() { reply.css = Some(clean_css(&unfenced(inner))) } else { reply.at = "Shared styles".into() },
            "screen" => {
                let size = |name: &str| field(name).trim_end_matches("px").parse::<f64>().ok().filter(|size| (80.0..=8000.0).contains(size)).unwrap_or(0.0);
                let name = Some(field("name")).filter(|name| !name.trim().is_empty()).unwrap_or_else(|| "Screen".into());
                if end.is_none() { reply.at = name.clone(); }
                reply.screens.push(Drawn { name, of: field("of"), width: size("width"), height: size("height"), html: clean(&partial(&unfenced(inner), end.is_none())), open: end.is_none() });
            }
            _ => {
                let screen = field("screen");
                if end.is_none() { reply.at = screen.clone(); }
                reply.changes.extend(PAIR.captures_iter(inner).map(|pair| Change { screen: screen.clone(), find: pair[1].trim_matches('\n').into(), with: pair[2].trim_matches('\n').into() }));
            }
        }
        match end { Some(end) => rest = &after[end + close.len()..], None => { rest = ""; break } }
    }
    said.push_str(rest);
    // The start of a tag that isn't whole yet is not for reading.
    let cut = said.rfind('<').filter(|at| { let end = said[*at..].to_lowercase(); ["<styles", "<screen", "<edit", "<remove"].iter().any(|tag| tag.starts_with(&end) || end.starts_with(tag)) }).unwrap_or(said.len());
    static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^```\w*\s*$").expect("a valid pattern"));
    static GAPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").expect("a valid pattern"));
    reply.text = GAPS.replace_all(FENCE.replace_all(&said[..cut], "").trim(), "\n\n").into_owned();
    reply
}

/// Half a page stops at its last whole tag, so nothing odd flashes by.
fn partial(html: &str, open: bool) -> String {
    if !open { return html.into() }
    match (html.rfind('<'), html.rfind('>')) { (Some(from), Some(to)) if from > to => html[..from].into(), (Some(from), None) => html[..from].into(), _ => html.into() }
}

/// A design is a drawing: nothing in it runs.
pub fn clean(html: &str) -> String {
    static GONE: LazyLock<Vec<Regex>> = LazyLock::new(|| [
        r"(?is)<script\b.*?</script\s*>", r"(?is)<script\b[^>]*>", r"(?is)<(iframe|object|embed)\b.*?</(iframe|object|embed)\s*>", r"(?is)<(iframe|object|embed|base|meta|link)\b[^>]*>",
        r#"(?i)\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#, r#"(?i)(href|src|action|formaction|xlink:href)\s*=\s*(["'])\s*javascript:[^"']*["']"#, r"(?is)</?(html|head|body)\b[^>]*>", r"(?i)<!doctype[^>]*>", r"(?is)<title>.*?</title>",
    ].iter().map(|one| Regex::new(one).expect("a valid pattern")).collect());
    GONE.iter().fold(html.to_string(), |text, gone| gone.replace_all(&text, "").into_owned()).trim().into()
}

/// CSS can't close the style element it stands in.
pub fn clean_css(css: &str) -> String {
    static CLOSE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)</?style[^>]*>").expect("a valid pattern"));
    CLOSE.replace_all(css, "").trim().into()
}

/// Where the lines to find stand: exactly, or with other spaces between them.
fn place(text: &str, find: &str) -> Option<std::ops::Range<usize>> {
    if find.trim().is_empty() { return None }
    if let Some(at) = text.find(find) { return Some(at..at + find.len()) }
    let loose = find.split_whitespace().map(regex::escape).collect::<Vec<_>>().join(r"\s*");
    Regex::new(&loose).ok()?.find(text).map(|found| found.range())
}

/// Puts an answer on the design. Gives what it drew or changed, and the
/// changes whose lines weren't found.
pub fn apply(design: &mut Design, reply: &Reply) -> (Vec<String>, Vec<Change>) {
    let (mut drew, mut lost) = (Vec::new(), Vec::new());
    let mut note = |name: &str| if !drew.iter().any(|had| had == name) { drew.push(name.to_string()) };
    if let Some(css) = &reply.css && *css != design.css { design.css = css.clone(); note("Shared styles"); }
    for one in reply.screens.iter().filter(|one| !one.html.is_empty()) {
        note(&one.name);
        let size = |asked: f64, had: f64, else_: f64| if asked > 0.0 { asked } else if had > 0.0 { had } else { else_ };
        match design.screens.iter_mut().find(|had| had.name.eq_ignore_ascii_case(&one.name)) {
            Some(had) => { had.html = one.html.clone(); (had.width, had.height) = (size(one.width, had.width, 390.0), size(one.height, had.height, 844.0)); }
            None => design.screens.push(Screen { id: format!("s-{}-{:04x}", slug(&one.name), rand::random::<u16>()), name: one.name.clone(), of: one.of.clone(), width: size(one.width, 0.0, 390.0), height: size(one.height, 0.0, 844.0), html: one.html.clone(), ..Screen::default() }),
        }
    }
    for change in &reply.changes {
        let styles = change.screen.trim().is_empty() || ["styles", "shared styles"].iter().any(|name| change.screen.trim().eq_ignore_ascii_case(name));
        let target = if styles { Some(&mut design.css) } else { design.screens.iter_mut().find(|one| one.name.eq_ignore_ascii_case(change.screen.trim())).map(|one| &mut one.html) };
        let found = target.and_then(|text| place(text, &change.find).map(|at| (text, at)));
        let Some((text, at)) = found else { lost.push(change.clone()); continue };
        text.replace_range(at, &change.with);
        *text = if styles { clean_css(text) } else { clean(text) };
        note(if styles { "Shared styles" } else { change.screen.trim() });
    }
    for name in &reply.removed { design.screens.retain(|one| !one.name.eq_ignore_ascii_case(name.trim())); }
    (drew, lost)
}

/// Asks once more for what couldn't be placed.
pub fn again(lost: &[Change]) -> String {
    let mut names: Vec<&str> = lost.iter().map(|one| one.screen.trim()).collect();
    names.sort_unstable();
    names.dedup();
    format!("Some of your <find> lines aren't in {}, so those changes weren't made. Write only {} again, whole, with every change in it, and nothing else:\n\n{}", names.join(" and "), if names.len() == 1 { "that one" } else { "those" }, lost.iter().map(|one| format!("<find>\n{}\n</find>", one.find)).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "Here is a calm home screen.\n\n<styles>\n:root { --accent: #0f766e }\n.button { background: var(--accent) }\n</styles>\n\n<screen name=\"Home\" width=\"390\" height=\"844\">\n<style>.page { padding: 24px }</style>\n<main class=\"page\"><h1 onclick=\"x()\">Hi</h1><script>alert(1)</script></main>\n</screen>\nSay if you want it denser.";

    #[test]
    fn an_answer_becomes_words_styles_and_screens() {
        let reply = read(ANSWER);
        assert_eq!(reply.text, "Here is a calm home screen.\n\nSay if you want it denser.");
        assert!(reply.css.as_deref().unwrap().contains("--accent"));
        assert_eq!((reply.screens.len(), reply.screens[0].width, reply.screens[0].open), (1, 390.0, false));
        assert_eq!(reply.screens[0].html, "<style>.page { padding: 24px }</style>\n<main class=\"page\"><h1>Hi</h1></main>");
    }

    #[test]
    fn it_can_be_read_while_it_is_written() {
        for end in 0..ANSWER.len() {
            let reply = read(&ANSWER[..end]);
            assert!(!reply.text.contains('<') && !reply.text.contains("--accent") && !reply.text.contains("padding"), "at {end}: {}", reply.text);
        }
        let half = read(&ANSWER[..ANSWER.find("<script").unwrap() + 4]);
        assert_eq!((half.at.as_str(), half.screens[0].open), ("Home", true));
        assert!(half.screens[0].html.ends_with("</h1>"));
    }

    #[test]
    fn small_changes_find_their_lines_and_say_when_they_cant() {
        let mut design = Design::default();
        apply(&mut design, &read(ANSWER));
        let reply = read("Greener.\n<edit screen=\"styles\"><find>--accent:   #0f766e</find><with>--accent: #15803d</with></edit><edit screen=\"home\"><find><h1>Hi</h1></find><with><h1>Hello</h1>\n<p>There</p></with></edit><edit screen=\"Home\"><find>nowhere</find><with>x</with></edit><edit screen=\"Gone\"><find>a</find><with>b</with></edit>");
        let (drew, lost) = apply(&mut design, &reply);
        assert_eq!(drew, ["Shared styles", "home"]);
        assert!(design.css.contains("#15803d") && design.screens[0].html.contains("<h1>Hello</h1>\n<p>There</p>"));
        assert_eq!(lost.len(), 2);
        assert!(again(&lost).contains("Gone and Home"));
        apply(&mut design, &read("<remove screen=\"Home\"/>Gone."));
        assert!(design.screens.is_empty());
    }

    #[test]
    fn an_agent_is_only_told_what_it_doesnt_know() {
        let mut design = Design { css: ":root { --a: 1px }".into(), ..Design::default() };
        apply(&mut design, &read(ANSWER));
        design.seen();
        let ask = |design: &Design, goes_on| prompt(&Ask { design, text: "Make it bigger", picked: None, style: None, goes_on, tries: 1 });
        assert!(ask(&design, false).contains("HOW TO ANSWER") && ask(&design, false).contains("<main class=\"page\">"));
        assert_eq!(ask(&design, true), "THE PERSON ASKS\nMake it bigger");
        design.screens[0].html = design.screens[0].html.replace("Hi", "Hey");
        let told = ask(&design, true);
        assert!(told.contains("changed these by hand") && told.contains("Hey") && !told.contains("--accent"));
    }

    #[test]
    fn a_model_that_fences_its_code_is_understood() {
        let reply = read("Done.\n```html\n<screen name=\"A\" width=\"1280\" height=\"800\">\n```html\n<main>x</main>\n```\n</screen>\n```");
        assert_eq!((reply.text.as_str(), reply.screens[0].html.as_str(), reply.screens[0].width), ("Done.", "<main>x</main>", 1280.0));
    }
}
