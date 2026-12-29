// What Workspaces shows, as plain data. The window turns it into rows.

use std::sync::Arc;

use super::asked::Card;
use super::helpers::{Entry, Helpers};
use super::log::{Log, is_note};
use super::panes::Rect;
use super::steps::{Piece, Step, Todo, elapsed, pieces, what_they_did};
use crate::composer::slash;
use crate::when;

/// What a thread wants from you.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mood { #[default] None, Working, Needs, Done, Failed, Stopped }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RowKind { Bots, Bot, NoBots, Projects, Project, #[default] Thread, Loose, Note, More,
    /// Under a thread: one its agent started, or a sub-agent at work.
    Child, Agent,
    /// "Snoozed 3" or "Settled 12", and a thread in it.
    Section, Rested }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub id: String,
    pub title: String,
    pub when: String,
    pub line: String,
    pub worktree: bool,
    pub logo: String,
    pub face: i32,
    pub mood: Mood,
    pub pinned: bool,
    pub folded: bool,
    /// Threads and agents it has under it.
    pub under: i32,
    pub gap: f32,
    /// Its pull request, 0 for none, and whether that is open (1), merged (2) or closed (3).
    pub pr: (u32, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Words(String),
    Plan(Vec<Todo>),
    /// A stretch of work on one line that opens.
    /// No `head` while it goes on: then it is shown as it is.
    Work { head: String, sub: String, entries: Vec<Entry> },
    Waiting(String),
    Note(String),
    /// Why the turn ended before it was finished.
    Stopped(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TurnView {
    pub id: String,
    pub yours: bool,
    pub text: String,
    /// What you sent along with it.
    pub sent: Vec<Sent>,
    pub when: String,
    pub parts: Vec<Part>,
    pub live: bool,
    /// The files its turn changed, under the last words of it.
    pub changes: Vec<super::around::Change>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TabKind { #[default] Thread, Draft, File, Diff, Terminal, Browser, Design, Phone }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TabView { pub id: String, pub kind: TabKind, pub title: String, pub logo: String, pub mood: Mood, pub preview: bool, pub unsaved: bool, pub closable: bool, pub active: bool,
    /// The project and path of the file it shows.
    pub file: Option<(String, String)>,
    pub shell: Option<Shell>,
    /// The address of a page.
    pub page: String }

/// Where a terminal starts, and what it runs first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shell { pub root: Option<String>, pub command: Option<String> }

/// What a pane shows instead of a thread.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Open { #[default] None, File { root: String, path: String }, Diff { root: String, path: Option<String> } }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Composer {
    pub model: String,
    pub model_id: String,
    pub logo: String,
    /// The level that was asked for; `effort` is what the model makes of it.
    pub asked: String,
    pub ultra: bool,
    pub window: Option<f64>,
    /// Return sends, rather than ⌘ Return.
    pub enter_sends: bool,
    pub effort: String,
    pub mode: String,
    pub mode_name: String,
    pub context: String,
    pub share: f32,
    /// "12K of 512K"
    pub filled: String,
    pub files: Vec<String>,
    /// What the small copy of each is known by; "" for one that isn't a picture.
    pub looks: Vec<String>,
    /// Picked commands and skills.
    pub chips: Vec<slash::Entry>,
    /// What `/` offers.
    pub slash: Arc<Vec<slash::Entry>>,
    /// What you noted on lines, and each note's id.
    pub notes: Vec<super::notes::Note>,
    /// Text a tab brings to its composer, taken whenever the number changes.
    pub draft: String,
    pub draft_at: i32,
}

/// A usage limit that stopped the thread.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Limit {
    /// The account it is on.
    pub agent: String,
    pub hit: f64,
    pub lifts: Option<f64>,
    /// It is over, and the work can go on.
    pub lifted: bool,
    /// Other accounts of yours with the same agent: id and name.
    pub accounts: Vec<(String, String)>,
}

/// A prompt that waits for its time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Waiting { pub id: String, pub at: f64, pub said: String }

#[derive(Debug, Clone, PartialEq)]
pub struct BotView { pub id: String, pub name: String, pub job: String, pub face: i32, /** Its schedules: id, and "Morning digest, Weekdays at 8:30 AM". */ pub work: Vec<(String, String)> }

#[derive(Debug, Clone, PartialEq)]
pub struct PaneView {
    /// The folder it works in, or "".
    pub root: String,
    /// The bot whose thread this is, while nothing was said in it.
    pub bot: Option<BotView>,
    pub id: String,
    pub at: Rect,
    pub focused: bool,
    pub corner: bool,
    /// It has all the space for now; others wait behind it.
    pub wide: bool,
    pub tabs: Vec<TabView>,
    pub kind: TabKind,
    pub open: Open,
    pub chat: String,
    pub turns: Arc<Vec<TurnView>>,
    pub live: Vec<TurnView>,
    pub loading: bool,
    pub earlier: bool,
    pub busy: bool,
    pub plan: Vec<Todo>,
    pub asked: Vec<Card>,
    pub queued: Vec<String>,
    pub joining: Vec<String>,
    pub problem: String,
    pub limit: Option<Limit>,
    pub pulls: Vec<super::pulls::Pull>,
    pub scheduled: Vec<Waiting>,
    pub project: String,
    pub project_id: String,
    pub folder: String,
    pub worktree: bool,
    pub branch: String,
    pub composer: Composer,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sidebar { pub rows: Vec<Row>, /** Snoozed and settled threads, at the bottom. */ pub resting: Vec<Row>, pub chat: String, pub projects: i32, pub all_folded: bool, pub running: i32, pub waiting: i32 }

/// Written at the end of a reply that you stopped.
pub const ENDED: &str = "_Stopped._";
const STOPPED: &str = "> **This turn stopped before finishing.** ";
const GO_ON: &str = " Send *continue* to pick up from there.";

/// The reply of a turn that failed partway: what it wrote, why it stopped and
/// where in its plan, so "continue" picks it up.
pub fn interrupted(partial: &str, reason: &str, todos: &[Todo]) -> String {
    let open: Vec<&Todo> = todos.iter().filter(|todo| todo.state() < 2).collect();
    let current = open.iter().find(|todo| todo.state() == 1).or(open.first());
    let more = open.len().saturating_sub(1);
    let place = current.map(|todo| {
        let after = if more == 0 { String::new() } else { format!(", with {more} more step{} after it", if more == 1 { "" } else { "s" }) };
        format!(" It was working on \"{}\"{after}.", todo.title)
    });
    let reason = Some(reason.trim()).filter(|text| !text.is_empty()).unwrap_or("The model connection failed.").replace('\n', " ");
    let note = format!("{STOPPED}{reason}{}{GO_ON}", place.unwrap_or_default());
    if partial.trim().is_empty() { note } else { format!("{}\n\n{note}", partial.trim()) }
}

/// The message without what only the app reads: saved pictures and notes.
/// A picture kept in the project, and the project it is in.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picture { pub root: String, pub path: String }

/// What went with a message of yours. A note can have a picture of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent { Picture(Picture), File(String), Note { title: String, note: String, picture: Option<Picture> } }

/// Saved files start with the time: "1731-shot.png".
pub fn shown_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.split_once('-').filter(|(time, _)| !time.is_empty() && time.bytes().all(|b| b.is_ascii_digit())).map_or(name, |(_, name)| name)
}

/// Takes a message of yours apart: its words, and what was attached to it.
fn apart(content: &str) -> (String, Vec<Sent>) {
    let mut text = content.to_string();
    let (mut pictures, mut files, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    let mut from = 0;
    while let Some(start) = text[from..].find("```kode-image\n").map(|at| from + at) {
        let Some(end) = text[start + 14..].find("\n```").map(|end| start + 14 + end) else { break };
        let image = serde_json::from_str::<serde_json::Value>(&text[start + 14..end]).unwrap_or_default();
        let (Some(path), true) = (image["path"].as_str(), image["mediaType"].is_string()) else { from = end; continue };
        pictures.push(Picture { root: image["root"].as_str().unwrap_or_default().into(), path: path.into() });
        let before = text[..start].trim_end_matches('\n').len();
        text.replace_range(before..end + 4, "");
        from = before;
    }
    let same = |name: &str| name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    if let Some((start, end)) = text.find("[Attached: ").and_then(|start| text[start..].find(']').map(|end| (start, start + end))).filter(|(start, end)| !text[*start..*end].contains('\n')) {
        let shown: Vec<String> = pictures.iter().map(|one| same(shown_name(&one.path))).collect();
        files.extend(text[start + 11..end].split(", ").map(str::trim).filter(|name| !name.is_empty() && !shown.contains(&same(name))).map(str::to_string));
        let before = text[..start].trim_end_matches('\n').len();
        text.replace_range(before..end + 1, "");
    }
    if let Some(start) = text.find("[Notes]\n- ").filter(|start| *start == 0 || text[..*start].ends_with('\n')) {
        let lines: Vec<&str> = text[start + 8..].lines().take_while(|line| line.starts_with("- ")).collect();
        let end = (start + 8 + lines.iter().map(|line| line.len() + 1).sum::<usize>()).min(text.len());
        notes.extend(lines.iter().map(|line| line[2..].split_once(" :: ").map_or((line[2..].to_string(), String::new()), |(title, note)| (title.into(), note.into()))));
        text.replace_range(text[..start].trim_end_matches('\n').len()..end, "\n\n");
    }
    let page = |name: &str| name.strip_prefix("page-note-").and_then(|rest| rest.strip_suffix(".png")).and_then(|n| n.parse::<usize>().ok());
    let mut own: Vec<Option<Picture>> = vec![None; notes.len()];
    pictures.retain(|one| match page(shown_name(&one.path)).and_then(|n| own.get_mut(n.wrapping_sub(1))) { Some(place) => { *place = Some(one.clone()); false } None => true });
    if !notes.is_empty() { files.retain(|name| page(name).is_none()); }
    let text = if !notes.is_empty() && text.trim() == super::notes::ONLY { String::new() } else { text.trim().into() };
    let sent = pictures.into_iter().map(Sent::Picture).chain(files.into_iter().map(Sent::File)).chain(notes.into_iter().zip(own).map(|((title, note), picture)| Sent::Note { title, note, picture }));
    (text, sent.collect())
}

fn words(text: &str, parts: &mut Vec<Part>) {
    let (said, stopped) = match text.rfind(STOPPED) {
        Some(at) if text.ends_with(GO_ON) => (text[..at].trim(), Some(&text[at + STOPPED.len()..text.len() - GO_ON.len()])),
        _ => (text, None),
    };
    if !said.is_empty() {
        parts.push(Part::Words(said.into()));
    }
    parts.extend(stopped.map(|why| Part::Stopped(why.into())));
}

/// The app's own first line ("Picked up from Codex"), and what comes after it.
fn opening(text: &str) -> (Option<String>, &str) {
    let text = text.trim();
    let first = text.split_once("\n\n").map_or(text, |(first, _)| first);
    if is_note(first) { (Some(first.trim_matches('_').into()), text[first.len()..].trim()) } else { (None, text) }
}

/// A thought on one line: its title, or how it begins.
fn gist(thought: &str) -> String {
    let line = thought.lines().map(|line| line.trim().trim_matches(['*', '#', ' '])).find(|line| !line.is_empty()).unwrap_or_default();
    line.char_indices().nth(180).map_or_else(|| line.into(), |(end, _)| format!("{}…", line[..end].trim_end()))
}

/// More than a remark on how it is going: it stays in sight.
fn tells(text: &str) -> bool { text.len() > 700 || text.contains("```") || text.contains("\n|") }

/// A saved message. `took` is how long the turn behind a reply ran, in ms.
/// What led up to the last words is one line that opens.
pub fn saved(id: &str, yours: bool, content: &str, todos: &[Todo], at: f64, took: Option<f64>, helpers: &Helpers) -> TurnView {
    let now = when::now();
    let mut turn = TurnView { id: id.into(), yours, when: when::stamp(at, now), ..TurnView::default() };
    if yours {
        (turn.text, turn.sent) = apart(content);
        return turn;
    }
    let mut all = pieces(content);
    if let Some(Piece::Words(first)) = all.first_mut() {
        let (note, rest) = opening(first);
        turn.parts.extend(note.map(Part::Note));
        *first = rest.to_string();
    }
    let ended = if let Some(Piece::Words(last)) = all.last_mut() && let Some(before) = last.trim_end().strip_suffix(ENDED) { *last = before.trim_end().to_string(); true } else { false };
    if !todos.is_empty() {
        turn.parts.push(Part::Plan(todos.to_vec()));
    }
    let last = all.iter().rposition(|piece| matches!(piece, Piece::Words(text) if !text.is_empty() && !text.starts_with(STOPPED)));
    let (mut said, mut folded, mut first) = (Vec::new(), Vec::<Piece>::new(), true);
    let mut fold = |folded: &mut Vec<Piece>, turn: &mut TurnView, said: &mut Vec<String>| {
        let steps: Vec<Step> = folded.iter().flat_map(|piece| if let Piece::Steps(steps) = piece { steps.clone() } else { Vec::new() }).collect();
        if steps.is_empty() {
            for piece in folded.drain(..) {
                if let Piece::Words(text) = piece { words(&text, &mut turn.parts); said.push(text) }
            }
            return;
        }
        let sub = what_they_did(steps.iter().filter(|step| step.name != "ask_options"));
        let (head, sub) = match took {
            Some(took) if first => (format!("Worked for {}", elapsed(took)), sub),
            _ if first || sub.is_empty() => ("Worked".into(), sub),
            _ => (sub, String::new()),
        };
        first = false;
        let entries = folded.drain(..).flat_map(|piece| match piece {
            Piece::Words(text) => vec![Entry::Said(text)],
            Piece::Thought(text) => vec![Entry::Thought(gist(&text))],
            Piece::Steps(steps) => helpers.entries(&steps, now),
        });
        // Others it started stay in sight: they can still be at work, or be read.
        let (others, own): (Vec<Entry>, Vec<Entry>) = entries.partition(|one| matches!(one, Entry::Agents(_)));
        turn.parts.push(Part::Work { head, sub, entries: own });
        turn.parts.extend(others.into_iter().map(|one| Part::Work { head: String::new(), sub: String::new(), entries: vec![one] }));
    };
    for (at, piece) in all.into_iter().enumerate() {
        match piece {
            Piece::Words(text) if text.is_empty() => {}
            Piece::Words(text) if last.is_none_or(|last| at >= last) || tells(&text) => {
                fold(&mut folded, &mut turn, &mut said);
                words(&text, &mut turn.parts);
                said.push(text);
            }
            piece => folded.push(piece),
        }
    }
    fold(&mut folded, &mut turn, &mut said);
    if ended { turn.parts.push(Part::Note("You stopped it here.".into())) }
    turn.text = said.join("\n\n");
    turn
}

/// The reply that is being written, in the order it happens. How long it has
/// been at it comes last, where you are looking.
pub fn live(id: &str, log: &Log, head: Option<String>, helpers: &Helpers) -> TurnView {
    let now = when::now();
    let mut parts = Vec::new();
    let end = log.pieces().len();
    for (at, piece) in log.pieces().iter().enumerate() {
        match piece {
            Piece::Words(text) => {
                let (note, rest) = opening(text);
                parts.extend(note.map(Part::Note));
                words(rest, &mut parts);
            }
            // The newest one as it comes, the ones before it by their title.
            Piece::Thought(text) if at + 1 == end => {
                let last = text.trim().lines().rev().map(|line| line.trim().trim_matches(['*', '#', ' '])).find(|line| !line.is_empty()).unwrap_or_default();
                parts.push(Part::Note(last.chars().take(400).collect()));
            }
            Piece::Thought(text) => parts.push(Part::Note(gist(text))),
            Piece::Steps(steps) => {
                let shown: Vec<Step> = steps.iter().filter(|step| !step.waits() && !step.keeps_list()).map(|step| {
                    let ran = now - step.since;
                    let clock = if step.running() && step.since > 0.0 && ran >= 2_000.0 { elapsed(ran) } else { String::new() };
                    Step { clock, ..step.clone() }
                }).collect();
                // Each on its own, so only the ones that change are drawn again.
                parts.extend(helpers.entries(&shown, now).into_iter().map(|entry| Part::Work { head: String::new(), sub: String::new(), entries: vec![entry] }));
            }
        }
    }
    // It only waits for others: say so.
    let others = parts.iter().rev().find_map(|part| match part { Part::Work { entries, .. } => entries.iter().find_map(|one| if let Entry::Agents(group) = one { Some(group) } else { None }), _ => None });
    let mut running = log.steps().filter(|step| step.running()).peekable();
    let waits = running.peek().is_some() && running.all(|step| step.is_long() && step.name != "ask_options");
    let head = head.map(|head| match others.filter(|group| waits && group.running()) {
        Some(group) => {
            let others = format!("Waiting for {}", group.head());
            match head.strip_prefix("Working for ") { Some(time) => format!("{others}, {time}"), None if head == "Working" => others, None => head }
        }
        None => head,
    });
    parts.extend(head.map(Part::Waiting));
    TurnView { id: id.into(), text: log.words(), parts, live: true, ..TurnView::default() }
}

/// "0.2%", "31%"
pub fn percent(share: f64) -> String {
    let n = (share * 100.0).max(0.0);
    if n == 0.0 { "0%".into() } else if n < 10.0 { format!("{n:.1}%") } else { format!("{n:.0}%") }
}

/// "0 of 512K", "12K of 1M": tokens it has, and how many it keeps.
pub fn filled(used: f64, window: f64) -> String {
    let short = |n: f64| match n {
        n if n <= 0.0 => "0".into(),
        n if n < 1e3 => "<1K".into(),
        n if n < 999_500.0 => format!("{:.0}K", n / 1e3),
        n => format!("{:.1}M", n / 1e6).replace(".0M", "M"),
    };
    format!("{} of {}", short(used), short(window))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_went_with_a_message_is_shown_above_it() {
        let image = |path: &str| format!("\n\n```kode-image\n{{\"path\":\"{path}\",\"mediaType\":\"image/png\",\"root\":\"/a\"}}\n```");
        let content = format!("Look at this\n\n[Attached: my shot.png, a.txt, page-note-1.png]\n\n[Notes]\n- “x” :: why?\n- “y”{}{}", image(".kode/attachments/17-my-shot.png"), image(".kode/attachments/18-page-note-1.png"));
        let (text, sent) = apart(&content);
        let picture = |path: &str| Picture { root: "/a".into(), path: path.into() };
        assert_eq!(text, "Look at this");
        assert_eq!(sent, [
            Sent::Picture(picture(".kode/attachments/17-my-shot.png")), Sent::File("a.txt".into()),
            Sent::Note { title: "“x”".into(), note: "why?".into(), picture: Some(picture(".kode/attachments/18-page-note-1.png")) }, Sent::Note { title: "“y”".into(), note: String::new(), picture: None },
        ]);
        assert_eq!(apart("Please address my notes.\n\n[Notes]\n- “x”"), (String::new(), vec![Sent::Note { title: "“x”".into(), note: String::new(), picture: None }]));
        assert_eq!(apart("[Notes] are fine"), ("[Notes] are fine".into(), Vec::new()));
    }
    use crate::work::steps::with_steps;

    #[test]
    fn a_saved_reply_shows_the_plan_the_work_and_the_words() {
        let step: Step = serde_json::from_value(serde_json::json!({ "id": "1", "name": "bash", "args": { "command": "ls" }, "state": "done" })).unwrap();
        let todos = [Todo { title: "a".into(), status: "completed".into() }];
        let turn = saved("m", false, &with_steps("Hi.", &[step]), &todos, 0.0, Some(60_000.0), &Helpers::default());
        assert!(matches!(&turn.parts[..], [Part::Plan(_), Part::Work { head, sub, .. }, Part::Words(text)] if head == "Worked for 1m 00s" && sub == "Ran 1 command" && text == "Hi."));
        assert_eq!(turn.text, "Hi.");
    }

    #[test]
    fn what_led_up_to_the_answer_is_one_line_and_the_answer_stays_open() {
        let step = |id: &str| -> Step { serde_json::from_value(serde_json::json!({ "id": id, "name": "bash", "args": { "command": "ls" }, "state": "done" })).unwrap() };
        let mut log = Log::default();
        log.note("_Picked up from Codex with 3 earlier messages._");
        log.say("I'll look first.");
        log.step(step("a"), 0.0);
        log.think("**Two files matter**\n\nBecause.");
        log.step(step("b"), 0.0);
        log.say("It is fixed.");
        let shape = |turn: &TurnView| turn.parts.iter().map(|part| match part {
            Part::Words(text) => text.clone(), Part::Note(text) => format!("({text})"), Part::Waiting(text) => format!("[{text}]"),
            Part::Work { head, sub, entries } => format!("{head}/{sub}/{}", entries.iter().map(|one| match one { Entry::Said(text) => format!("“{text}”"), Entry::Thought(text) => format!("({text})"), _ => "step".into() }).collect::<Vec<_>>().join(" ")),
            _ => "?".into(),
        }).collect::<Vec<_>>();
        let turn = live("m", &log, Some("Working".into()), &Helpers::default());
        assert_eq!(shape(&turn), ["(Picked up from Codex with 3 earlier messages.)", "I'll look first.", "//step", "(Two files matter)", "//step", "It is fixed.", "[Working]"]);
        let turn = saved("m", false, &log.written(), &[], 0.0, Some(60_000.0), &Helpers::default());
        assert_eq!(shape(&turn), ["(Picked up from Codex with 3 earlier messages.)", "Worked for 1m 00s/Ran 2 commands/“I'll look first.” step (Two files matter) step", "It is fixed."]);
        assert_eq!(turn.text, "It is fixed.");
        // Stopped after a step: what it said last stays open too, and so does a long answer on the way.
        log.step(step("c"), 0.0);
        log.note(&interrupted("", "Offline.", &[]));
        let turn = saved("m", false, &log.written(), &[], 0.0, None, &Helpers::default());
        assert_eq!(shape(&turn)[1..], ["Worked/Ran 2 commands/“I'll look first.” step (Two files matter) step".to_string(), "It is fixed.".into(), "Ran 1 command//step".into(), "?".into()]);
    }

    #[test]
    fn a_stopped_reply_says_why_on_its_own_line() {
        let todos = [Todo { title: "Test".into(), status: "in_progress".into() }, Todo { title: "Ship".into(), status: "pending".into() }];
        let content = interrupted("Half", "Offline.", &todos);
        assert!(content.ends_with("Offline. It was working on \"Test\", with 1 more step after it. Send *continue* to pick up from there."));
        let turn = saved("m", false, &content, &[], 0.0, None, &Helpers::default());
        assert!(matches!(&turn.parts[..], [Part::Words(text), Part::Stopped(why)] if text == "Half" && why.starts_with("Offline.")));
    }

    #[test]
    fn your_message_hides_what_only_the_app_reads() {
        let turn = saved("m", true, "Look\n\n```kode-image\n{\"path\":\"a.png\",\"mediaType\":\"image/png\"}\n```", &[], 0.0, None, &Helpers::default());
        assert_eq!(turn.text, "Look");
        assert_eq!((percent(0.0), percent(0.002), percent(0.314)), ("0%".into(), "0.2%".into(), "31%".into()));
        assert_eq!((filled(0.0, 512e3), filled(300.0, 128e3), filled(84_200.0, 1e6)), ("0 of 512K".into(), "<1K of 128K".into(), "84K of 1M".into()));
    }
}
