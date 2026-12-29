// Workspaces on screen: turns what src/work says into rows the window can
// draw, and clicks into commands. A reply that is being written changes only
// its last lines, so rows are kept and changed in place.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use slint::{ComponentHandle, Model as _, ModelRc, SharedString, StyledText, VecModel, Weak};
use tokio::sync::mpsc::UnboundedSender;

use super::{App, MainWindow, Over, Page, Work, menus, model, styled, update_rows};
use crate::markdown;
use crate::work::models::MODES;
use crate::work::asked::Card;
use crate::work::helpers::{AgentView, Entry, Status};
use crate::work::pulls::Pull;
use crate::work::steps::{Kind, Step, Todo, kind_of, what_they_did};
use crate::work::view::{self, Mood, PaneView, RowKind, TabKind, TurnView};
use crate::work::{Do, Event, Front, Lists, Show};
use crate::{highlight, when};

/// Rows on screen and what they were made from.
struct Kept<A, B: Clone + 'static> { from: Vec<A>, rows: Rc<VecModel<B>> }

impl<A, B: Clone + 'static> Default for Kept<A, B> {
    fn default() -> Self { Self { from: Vec::new(), rows: Rc::default() } }
}

impl<A: PartialEq + Clone, B: Clone + 'static> Kept<A, B> {
    fn show(&mut self, new: &[A], make: impl Fn(&A) -> B) -> ModelRc<B> {
        if self.from != new {
            update_rows(&self.rows, &self.from, new, make);
            self.from = new.to_vec();
        }
        self.rows.clone().into()
    }
}

/// A line of a reply: one block of its words, or a part as it is.
#[derive(Clone, PartialEq)]
enum Line { Block(markdown::Block, bool), Part(view::Part, bool) }

fn lines(turn: &TurnView, last: bool) -> Vec<Line> {
    let mut out = Vec::new();
    for part in &turn.parts {
        match part {
            view::Part::Words(text) => out.extend(markdown::blocks(text).into_iter().enumerate().map(|(at, block)| Line::Block(block, at == 0))),
            other => out.push(Line::Part(other.clone(), last)),
        }
    }
    out
}

fn todo(from: &Todo) -> kontinue_ui::TodoLine {
    kontinue_ui::TodoLine { title: from.title.as_str().into(), state: from.state() }
}

/// The place of a kind of step in StepIcon (ui/thread.slint).
fn step_icon(kind: Kind) -> i32 {
    match kind {
        Kind::Command => 0, Kind::Edit => 1, Kind::Delete => 2, Kind::Read => 3, Kind::List => 4,
        Kind::Search => 5, Kind::Web => 6, Kind::Skill => 7, Kind::Agent => 8, Kind::Other => 9, Kind::Thread => 11, Kind::Check => 12, Kind::Phone => 13,
    }
}

/// `inside` is what it is part of: ids only have to differ within one turn.
fn step(from: &Step, inside: &str) -> kontinue_ui::StepLine {
    let said: String = from.result.as_deref().unwrap_or_default().chars().take(6000).collect();
    let said = said.trim_end();
    // A question you answered: the question and your answer on one line.
    if from.name == "ask_options" && !said.is_empty() {
        let answer = said.strip_prefix("User selected:").map_or(said, str::trim);
        let answer = if answer.trim_end_matches('.') == "User did not select anything" { "no answer" } else { answer };
        return kontinue_ui::StepLine { id: format!("{inside}:{}", from.id).into(), icon: 10, text: from.description.replace('`', "").into(), answer: answer.into(), ..Default::default() };
    }
    let command = from.command();
    kontinue_ui::StepLine {
        id: format!("{inside}:{}", from.id).into(),
        icon: if command.is_some() { 0 } else { step_icon(kind_of(&from.name)) },
        command: command.is_some(),
        clock: from.clock.as_str().into(),
        text: command.map_or_else(|| from.says().replace('`', ""), |command| command.lines().next().unwrap_or_default().into()).into(),
        running: from.running(),
        failed: matches!(from.state.as_str(), "error" | "rejected"),
        result: match command {
            Some(command) if said.trim().is_empty() => format!("$ {command}"),
            Some(command) => format!("$ {command}\n\n{said}"),
            None => said.into(),
        }.into(),
        ..Default::default()
    }
}

fn steps(all: &[Step], inside: &str) -> kontinue_ui::StepGroup {
    let rows = model(all.iter().map(|one| step(one, inside)));
    let id = all.first().map(|one| format!("{inside}:group:{}", one.id)).unwrap_or_default().into();
    if all.len() < 2 { return kontinue_ui::StepGroup { id, steps: rows, ..Default::default() } }
    let kind = kind_of(&all[0].name);
    kontinue_ui::StepGroup {
        id,
        head: what_they_did(all).into(),
        icon: if all.iter().all(|one| kind_of(&one.name) == kind) { step_icon(kind) } else { 9 },
        failed: all.iter().filter(|one| one.state == "error").count() as i32,
        steps: rows,
    }
}

/// `panel` is how the side panel says it.
pub fn agent(from: &AgentView, inside: &str, panel: bool) -> kontinue_ui::AgentLine {
    let (state, tone) = match (from.status, panel) {
        (Status::Waiting, false) => ("Waiting", 0),
        (Status::Waiting, true) => ("Queued", 4),
        (Status::Working, _) => ("Working", 1),
        (Status::Needs, _) => ("Needs you", 5),
        (Status::Done, false) => ("Done", 2),
        (Status::Done, true) => ("Done", 4),
        (Status::Failed, _) => ("Failed", 3),
        (Status::Stopped, false) => ("Stopped", 0),
        (Status::Stopped, true) => ("Stopped", 4),
    };
    let id = format!("{inside}:agent:{}", from.key);
    kontinue_ui::AgentLine {
        run: from.run.as_str().into(), chat: from.chat.as_str().into(), name: from.name.as_str().into(), logo: from.logo.as_str().into(),
        model: from.model.as_str().into(), task: crate::work::steps::clip(from.task.trim(), 900).into(), thread: from.thread,
        line: from.line.as_str().into(), files: from.files.as_str().into(), tone, working: matches!(from.status, Status::Waiting | Status::Working), state: state.into(), time: from.time.as_str().into(),
        steps: model(from.steps.iter().filter(|_| !panel).map(|group| steps(group, &id))),
        id: id.into(),
    }
}

fn entry(from: &Entry, turn: &str, dark: bool, root: &str) -> kontinue_ui::WorkEntry {
    match from {
        Entry::Steps(all) => kontinue_ui::WorkEntry { steps: steps(all, turn), ..Default::default() },
        Entry::Thought(text) => kontinue_ui::WorkEntry { thought: text.as_str().into(), ..Default::default() },
        Entry::Said(text) => kontinue_ui::WorkEntry { said: model(markdown::blocks(text).iter().map(|one| super::block(one, dark, root))), ..Default::default() },
        Entry::Agents(group) => kontinue_ui::WorkEntry {
            group: kontinue_ui::AgentGroup {
                id: format!("{turn}:agents:{}", group.key).into(),
                head: group.head().into(),
                about: group.summary().into(),
                time: group.time.as_str().into(),
                running: group.running(),
                stays: group.running() || group.agents.iter().all(|one| one.thread),
                agents: model(group.agents.iter().map(|one| agent(one, turn, false))),
            },
            ..Default::default()
        },
    }
}

fn line(from: &Line, id: &str, (pane, root): (&str, &str), dark: bool) -> kontinue_ui::Part {
    use kontinue_ui::PartKind;
    let empty = kontinue_ui::Part::default();
    let (part, last) = match from {
        Line::Block(block, first) => return kontinue_ui::Part { kind: PartKind::Block, block: super::block(block, dark, root), first: *first, ..empty },
        Line::Part(part, last) => (part, *last),
    };
    match part {
        view::Part::Words(_) => empty,
        view::Part::Plan(todos) => {
            let done = todos.iter().filter(|todo| todo.state() >= 2).count();
            let head = if done == todos.len() { format!("Finished {done} step{} of the plan", if done == 1 { "" } else { "s" }) } else { format!("Finished {done} of {} steps of the plan", todos.len()) };
            kontinue_ui::Part { kind: PartKind::Plan, head: head.into(), todos: model(todos.iter().map(todo)), ..empty }
        }
        view::Part::Work { head, sub, entries } => kontinue_ui::Part { kind: PartKind::Steps, head: head.into(), sub: sub.into(), entries: model(entries.iter().map(|one| entry(one, id, dark, root))), ..empty },
        view::Part::Waiting(head) => kontinue_ui::Part { kind: PartKind::Waiting, head: head.into(), ..empty },
        view::Part::Note(head) => kontinue_ui::Part { kind: PartKind::Note, head: head.into(), ..empty },
        // Only the newest reply can be picked up from here.
        view::Part::Stopped(why) => kontinue_ui::Part { kind: PartKind::Stopped, head: why.into(), active: if last { pane.into() } else { SharedString::default() }, ..empty },
    }
}

fn turn(from: &TurnView, parts: ModelRc<kontinue_ui::Part>) -> kontinue_ui::WorkTurn {
    kontinue_ui::WorkTurn { id: from.id.as_str().into(), yours: from.yours, text: from.text.as_str().into(), when: from.when.as_str().into(), parts, live: from.live, notice: false, sent: model(from.sent.iter().map(sent)),
        changed: model(from.changes.iter().map(|one| changed(&one.path, one.additions, one.deletions, false))),
        added: from.changes.iter().map(|one| one.additions as i32).sum(),
        removed: from.changes.iter().map(|one| one.deletions as i32).sum(),
    }
}

fn changed(path: &str, added: u32, removed: u32, gone: bool) -> kontinue_ui::ChangedFile {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    kontinue_ui::ChangedFile { path: path.into(), name: name.into(), folder: folder.into(), icon: super::pictures::file_icon(path), added: added as i32, removed: removed as i32, gone }
}

fn pull(from: &Pull) -> kontinue_ui::PullBar {
    kontinue_ui::PullBar {
        url: from.url.as_str().into(), number: from.number as i32, title: from.title.as_str().into(), head: from.head.as_str().into(), base: if from.base.is_empty() { "main" } else { &from.base }.into(),
        stands: from.stands.as_str().into(), tone: from.tone as i32, can_merge: from.can_merge, ready: from.ready, merged: from.merged, auto_fix: from.auto_fix, here: from.here, busy: from.busy.as_str().into(), problem: from.problem.as_str().into(),
        done: model(from.done.iter().map(|(text, kept)| kontinue_ui::PullNews { text: text.as_str().into(), kept: *kept })),
    }
}

fn sent(from: &view::Sent) -> kontinue_ui::Sent {
    let at = |picture: &view::Picture| kontinue_ui::Sent { root: picture.root.as_str().into(), path: picture.path.as_str().into(), name: view::shown_name(&picture.path).into(), ..Default::default() };
    match from {
        view::Sent::Picture(picture) => at(picture),
        view::Sent::File(name) => kontinue_ui::Sent { kind: 1, name: name.into(), note: name.rsplit_once('.').map_or(String::new(), |(_, end)| end.chars().take(4).collect::<String>().to_uppercase()).into(), ..Default::default() },
        view::Sent::Note { title, note, picture } => kontinue_ui::Sent { kind: 2, name: title.into(), note: note.into(), ..picture.as_ref().map(at).unwrap_or_default() },
    }
}

pub fn mood(from: Mood) -> kontinue_ui::Mood {
    match from {
        Mood::None => kontinue_ui::Mood::None,
        Mood::Working => kontinue_ui::Mood::Working,
        Mood::Needs => kontinue_ui::Mood::Needs,
        Mood::Done => kontinue_ui::Mood::Done,
        Mood::Failed => kontinue_ui::Mood::Failed,
        Mood::Stopped => kontinue_ui::Mood::Stopped,
    }
}

fn tab_kind(from: TabKind) -> kontinue_ui::TabKind {
    match from {
        TabKind::Thread => kontinue_ui::TabKind::Thread,
        TabKind::Draft => kontinue_ui::TabKind::Draft,
        TabKind::File => kontinue_ui::TabKind::File,
        TabKind::Diff => kontinue_ui::TabKind::Diff,
        TabKind::Terminal => kontinue_ui::TabKind::Terminal,
        TabKind::Browser => kontinue_ui::TabKind::Browser,
        TabKind::Design => kontinue_ui::TabKind::Design,
        TabKind::Phone => kontinue_ui::TabKind::Phone,
    }
}

fn detail(card: &Card, dark: bool) -> StyledText {
    let (added, removed) = if dark { ("#5fcf8a", "#f0736a") } else { ("#1c8a4b", "#c9372c") };
    let line = |text: &str| {
        let mut out = String::new();
        highlight::escape(text, &mut out);
        match text.as_bytes().first() {
            _ if !card.edit => out,
            Some(b'+') => format!("<font color=\"{added}\">{out}</font>"),
            Some(b'-') => format!("<font color=\"{removed}\">{out}</font>"),
            _ => out,
        }
    };
    styled(&card.detail.lines().map(line).collect::<Vec<_>>().join("\\\n"))
}

fn asked(card: &Card, dark: bool) -> kontinue_ui::Asked {
    kontinue_ui::Asked {
        id: card.id.as_str().into(),
        title: card.title.as_str().into(),
        line: card.line.as_str().into(),
        detail: detail(card, dark),
        more: !card.detail.is_empty(),
        options: model(card.choices.iter().map(|one| kontinue_ui::Answer { label: one.label.as_str().into(), note: one.note.as_str().into(), chosen: one.chosen })),
        many: card.many,
        hint: card.hint.as_str().into(),
        approve: card.approve,
        edit: card.edit,
        always: card.always.as_str().into(),
    }
}

/// One turn being written, with its lines kept.
struct Live { turn: TurnView, lines: Kept<Line, kontinue_ui::Part> }

#[derive(Default)]
struct PaneRows {
    chat: String,
    shown: Option<Arc<Vec<TurnView>>>,
    turns: Rc<VecModel<kontinue_ui::WorkTurn>>,
    live: Vec<Live>,
    live_rows: Rc<VecModel<kontinue_ui::WorkTurn>>,
    tabs: Kept<view::TabView, kontinue_ui::WorkTab>,
    plan: Kept<Todo, kontinue_ui::TodoLine>,
    asked: Kept<Card, kontinue_ui::Asked>,
    queued: Kept<String, SharedString>,
    joining: Kept<String, SharedString>,
    files: Kept<String, SharedString>,
    looks: Kept<String, SharedString>,
    chips: Kept<crate::composer::slash::Entry, kontinue_ui::PickedChip>,
    notes: Kept<crate::work::notes::Note, kontinue_ui::NoteChip>,
    scheduled: Kept<view::Waiting, kontinue_ui::Later>,
    bot_work: Kept<(String, String), kontinue_ui::BotWork>,
    accounts: Kept<(String, String), kontinue_ui::Account>,
    pulls: Kept<Pull, kontinue_ui::PullBar>,
}

impl PaneRows {
    fn turns(&mut self, pane: &PaneView, dark: bool) {
        // Another thread is another list; its rows must not keep what was open.
        if self.chat != pane.chat && !self.chat.is_empty() {
            self.turns = Rc::default();
            self.live_rows = Rc::default();
            self.live.clear();
            self.shown = None;
        }
        self.chat = pane.chat.clone();
        if !self.shown.as_ref().is_some_and(|old| Arc::ptr_eq(old, &pane.turns)) {
            let old = self.shown.take().unwrap_or_default();
            let last = pane.turns.last().map(|turn| turn.id.clone());
            // The one before lost its "Continue" when another came after it.
            let was = old.last().map(|turn| turn.id.clone()).filter(|id| Some(id) != last.as_ref());
            let make = |one: &TurnView| {
                let last = last.as_ref() == Some(&one.id) && pane.live.is_empty() && pane.limit.is_none();
                let id = &one.id;
                turn(one, model(lines(one, last).iter().map(|one| line(one, id, (&pane.id, &pane.root), dark))))
            };
            update_rows(&self.turns, &old, &pane.turns, make);
            if let Some(at) = was.and_then(|id| pane.turns.iter().position(|turn| turn.id == id)) {
                self.turns.set_row_data(at, make(&pane.turns[at]));
            }
            self.shown = Some(pane.turns.clone());
        }
        for (at, one) in pane.live.iter().enumerate() {
            let lines = lines(one, at + 1 == pane.live.len() && !one.live);
            let id = &one.id;
            match self.live.get_mut(at).filter(|kept| kept.turn.id == one.id) {
                Some(kept) => {
                    kept.lines.show(&lines, |one| line(one, id, (&pane.id, &pane.root), dark));
                    // Its lines are the same list: only the rest is set again.
                    if kept.turn.text != one.text || kept.turn.live != one.live || kept.turn.changes != one.changes {
                        self.live_rows.set_row_data(at, turn(one, kept.lines.rows.clone().into()));
                    }
                    kept.turn = one.clone();
                }
                None => {
                    let mut kept = Kept::default();
                    let row = turn(one, kept.show(&lines, |one| line(one, id, (&pane.id, &pane.root), dark)));
                    self.live.truncate(at);
                    while self.live_rows.row_count() > at {
                        self.live_rows.remove(at);
                    }
                    self.live.push(Live { turn: one.clone(), lines: kept });
                    self.live_rows.push(row);
                }
            }
        }
        self.live.truncate(pane.live.len());
        while self.live_rows.row_count() > pane.live.len() {
            self.live_rows.remove(self.live_rows.row_count() - 1);
        }
    }

    fn row(&mut self, pane: &PaneView, dark: bool) -> kontinue_ui::Pane {
        self.turns(pane, dark);
        let now = when::now();
        let done = pane.plan.iter().filter(|todo| todo.state() >= 2).count();
        let words = |text: &String| SharedString::from(text.as_str());
        let on = pane.plan.iter().position(|todo| todo.state() == 1).or_else(|| pane.plan.iter().position(|todo| todo.state() == 0)).unwrap_or(pane.plan.len().saturating_sub(1));
        let limit = pane.limit.as_ref();
        let lifted = limit.is_some_and(|limit| limit.lifted);
        let known = limit.and_then(|limit| limit.lifts).filter(|at| *at > now && !lifted);
        let settings = &pane.composer;
        kontinue_ui::Pane {
            bot: pane.bot.as_ref().map(|bot| kontinue_ui::BotCard {
                id: bot.id.as_str().into(), name: bot.name.as_str().into(), face: bot.face,
                job: if bot.job.is_empty() { "Say what it should do. It remembers this thread.".into() } else { bot.job.as_str().into() },
                work: self.bot_work.show(&bot.work, |(id, said)| kontinue_ui::BotWork { id: id.as_str().into(), said: said.as_str().into() }),
            }).unwrap_or_default(),
            id: pane.id.as_str().into(),
            x: pane.at.x as f32,
            y: pane.at.y as f32,
            w: pane.at.w as f32,
            h: pane.at.h as f32,
            focused: pane.focused,
            corner: pane.corner,
            wide: pane.wide,
            tabs: self.tabs.show(&pane.tabs, |tab| kontinue_ui::WorkTab {
                id: tab.id.as_str().into(), kind: tab_kind(tab.kind), icon: tab.file.as_ref().map_or(0, |(_, path)| super::pictures::file_icon(path)), title: tab.title.as_str().into(), logo: tab.logo.as_str().into(), mood: mood(tab.mood),
                preview: tab.preview, unsaved: tab.unsaved, closable: tab.closable, active: tab.active,
            }),
            kind: tab_kind(pane.kind),
            chat: pane.chat.as_str().into(),
            turns: self.turns.clone().into(),
            live: self.live_rows.clone().into(),
            loading: pane.loading,
            earlier: pane.earlier,
            busy: pane.busy,
            plan: self.plan.show(&pane.plan, todo),
            plan_count: format!("{done} of {}", pane.plan.len()).into(),
            plan_done: done as i32,
            plan_now: pane.plan.get(on).map(|todo| todo.title.as_str()).unwrap_or_default().into(),
            plan_at: on as i32,
            asked: self.asked.show(&pane.asked, |card| asked(card, dark)),
            queued: self.queued.show(&pane.queued, words),
            joining: self.joining.show(&pane.joining, words),
            scheduled: self.scheduled.show(&pane.scheduled, |one| kontinue_ui::Later {
                id: one.id.as_str().into(),
                when: if one.at <= now { "Sending now".into() } else { format!("Sends {} at {}", when::countdown(one.at, now), when::time_ahead(one.at, now)).into() },
                said: one.said.as_str().into(),
            }),
            problem: pane.problem.as_str().into(),
            limit: limit.is_some(),
            pulls: self.pulls.show(&pane.pulls, pull),
            limit_known: known.is_some(),
            limit_lifted: lifted,
            limit_text: known.map_or(if lifted { "Your limit has reset." } else { "You hit a usage limit." }.into(), |at| format!("You hit a limit. It resets at {}, {}.", when::time_ahead(at, now), when::countdown(at, now))).into(),
            accounts: self.accounts.show(limit.map(|limit| limit.accounts.as_slice()).unwrap_or_default(), |(id, name)| kontinue_ui::Account { id: id.as_str().into(), name: name.as_str().into() }),
            project: pane.project.as_str().into(),
            project_id: pane.project_id.as_str().into(),
            folder: pane.folder.as_str().into(),
            worktree: pane.worktree,
            branch: pane.branch.as_str().into(),
            model: settings.model.as_str().into(),
            logo: settings.logo.as_str().into(),
            effort: settings.effort.as_str().into(),
            enter_sends: settings.enter_sends,
            mode: settings.mode.as_str().into(),
            mode_name: settings.mode_name.as_str().into(),
            context: settings.context.as_str().into(),
            context_share: settings.share,
            context_about: settings.filled.as_str().into(),
            files: self.files.show(&settings.files, words),
            looks: self.looks.show(&settings.looks, words),
            chips: self.chips.show(&settings.chips, super::pick::chip),
            notes: self.notes.show(&settings.notes, |note| kontinue_ui::NoteChip { id: note.id.as_str().into(), title: note.chip().into() }),
            view: super::files::view_of(&pane.id),
            term: super::terminals::view_of(pane.tabs.iter().find(|tab| tab.active).map(|tab| tab.id.as_str())),
            page: super::web::page_of(pane.tabs.iter().find(|tab| tab.active && tab.kind == TabKind::Browser).map(|tab| tab.id.as_str())),
            phone: super::phone::view_of(pane.tabs.iter().find(|tab| tab.active && tab.kind == TabKind::Phone).map(|tab| tab.id.as_str())),
            draft_at: settings.draft_at,
        }
    }
}

/// What Workspaces shows now. Lives on the window's thread.
#[derive(Default)]
pub struct Desk {
    agents: Kept<AgentView, kontinue_ui::AgentLine>,
    pub panes: Vec<PaneView>,
    rows: HashMap<String, PaneRows>,
    list: Rc<VecModel<kontinue_ui::Pane>>,
    side: Kept<view::Row, kontinue_ui::WorkRow>,
    resting: Kept<view::Row, kontinue_ui::WorkRow>,
    pub lists: Arc<Lists>,
    pub front: Front,
    pub branches: HashMap<String, serde_json::Value>,
    /// What the open menu's search field says.
    pub words: String,
    pub picks: String,
}

/// The pane your keyboard is in, or the first.
pub fn pane_in_use() -> String {
    DESK.with_borrow(|desk| desk.panes.iter().find(|pane| pane.focused).or(desk.panes.first()).map(|pane| pane.id.clone())).unwrap_or_default()
}

thread_local! {
    pub static DESK: RefCell<Desk> = RefCell::default();
    /// What you opened or closed in replies, by its id.
    static FLIPS: RefCell<HashMap<String, bool>> = RefCell::default();
    /// What is being written in each pane. Not part of its row, or every key
    /// you press would draw the whole pane again.
    static WORDS: RefCell<HashMap<String, String>> = RefCell::default();
}

fn side_row(from: &view::Row) -> kontinue_ui::WorkRow {
    use kontinue_ui::WorkKind;
    kontinue_ui::WorkRow {
        kind: match from.kind {
            RowKind::Bots => WorkKind::Bots, RowKind::Bot => WorkKind::Bot, RowKind::NoBots => WorkKind::NoBots, RowKind::Projects => WorkKind::Projects,
            RowKind::Project => WorkKind::Project, RowKind::Thread => WorkKind::Thread, RowKind::Loose => WorkKind::Loose, RowKind::Note => WorkKind::Note, RowKind::More => WorkKind::More,
            RowKind::Child => WorkKind::Child, RowKind::Agent => WorkKind::Agent, RowKind::Section => WorkKind::Section, RowKind::Rested => WorkKind::Rested,
        },
        id: from.id.as_str().into(), title: from.title.as_str().into(), when: from.when.as_str().into(), line: from.line.as_str().into(), worktree: from.worktree,
        logo: from.logo.as_str().into(), face: from.face, mood: mood(from.mood), pinned: from.pinned, folded: from.folded, under: from.under, gap: from.gap, pr: from.pr.0 as i32, pr_state: from.pr.1,
    }
}

impl Desk {
    /// Whether a thread is among the snoozed or settled ones.
    pub fn rests(&self, chat: &str) -> bool { self.resting.from.iter().any(|row| row.kind == RowKind::Rested && row.id == chat) }

    fn show(&mut self, window: &MainWindow, what: Show) {
        let work = window.global::<Work>();
        let dark = window.global::<super::Theme>().get_dark();
        match what {
            Show::Sidebar(side) => {
                work.set_rows(self.side.show(&side.rows, side_row));
                work.set_resting(self.resting.show(&side.resting, side_row));
                work.set_chat(side.chat.into());
                work.set_project_count(side.projects);
                work.set_all_folded(side.all_folded);
                work.set_running(side.running);
                work.set_waiting(side.waiting);
            }
            Show::Peek(card) => work.set_peeked(card.map(|card| kontinue_ui::Peek {
                chat: card.chat.into(), title: card.title.into(), project: card.project.into(), branch: card.branch.into(), worktree: card.worktree, model: card.model.into(), logo: card.logo.into(),
                pr: card.pr.0 as i32, pr_state: card.pr.1, at: card.at.into(),
            }).unwrap_or_default()),
            Show::Disk(change) => super::files::disk(window, &change),
            Show::Panes(mut panes) => {
                super::motion::along();
                WORDS.set(panes.iter().map(|pane| (pane.id.clone(), pane.composer.draft.clone())).collect());
                for tab in panes.iter_mut().flat_map(|pane| &mut pane.tabs) { tab.unsaved = tab.file.is_some() && super::files::unsaved(&tab.id); }
                super::speech::panes(window, &panes);
                super::files::panes(window, &panes);
                super::terminals::panes(window, &panes);
                super::web::panes(window, &panes);
                super::phone::panes(window, &panes);
                for tab in panes.iter_mut().flat_map(|pane| &mut pane.tabs).filter(|tab| tab.kind == TabKind::Phone) { if let Some(title) = super::phone::title(&tab.id) { tab.title = title; } }
                for tab in panes.iter_mut().flat_map(|pane| &mut pane.tabs).filter(|tab| tab.kind == TabKind::Design) { if let Some(title) = super::design::tab_title(window) { tab.title = title; } }
                work.set_drawing(panes.iter().any(|pane| pane.tabs.iter().any(|tab| tab.active && tab.kind == TabKind::Design)));
                for tab in panes.iter_mut().flat_map(|pane| &mut pane.tabs).filter(|tab| tab.kind == TabKind::Browser) { if let Some(title) = super::web::title(&tab.id) { tab.title = title; } }
                self.rows.retain(|id, _| panes.iter().any(|pane| pane.id == *id));
                let rows: Vec<_> = panes.iter().map(|pane| self.rows.entry(pane.id.clone()).or_default().row(pane, dark)).collect();
                seat(&self.list, |row| row.id.clone(), rows);
                self.panes = panes;
                super::pick::again(window);
                // What you choose in the model card shows there at once.
                if window.global::<App>().get_over() == Over::WorkModels { menus::picker(&work, self, None) }
            }
            Show::Front(front) => {
                work.set_root(front.root.as_str().into());
                let side = window.global::<super::Side>();
                side.set_agents(self.agents.show(&front.agents, |one| agent(one, "", true)));
                side.set_agents_working(front.agents.iter().filter(|one| matches!(one.status, Status::Waiting | Status::Working)).count() as i32);
                work.set_context_share(front.share as f32);
                work.set_context_about(front.about.as_str().into());
                let file = (!front.file.is_empty() && front.file != self.front.file).then(|| front.file.clone());
                self.front = front;
                self.git(&work);
                let title = self.lists.chats.iter().find(|chat| chat.0 == self.front.chat).map(|chat| chat.1.as_str()).unwrap_or_default();
                super::side::front(window, self, title);
                super::bring::follow(window, &self.front.chat);
                if let Some(file) = file { super::side::current(&file) }
                super::files::changes(window, &self.front.git);
                super::terminals::front(window, &self.front.root);
                super::environments::front(window, &self.front.root);
            }
            Show::Spent => super::side::ask_usage(),
            Show::Lists(lists) => {
                self.lists = lists;
                let title = |id: &str| self.lists.chats.iter().find(|chat| chat.0 == id).map(|chat| chat.1.clone()).unwrap_or_default();
                super::tray::busy(self.lists.busy.iter().map(|one| (one.0.clone(), title(&one.0), one.1)).collect());
                super::places::fill(window, self);
                super::welcome::look(window, self);
                if window.global::<App>().get_over() == Over::WorkModels {
                    menus::picker(&work, self, None);
                }
            }
            Show::Page { call, check, args, root, front } => super::web::called(window, call, check, args, root, front),
            Show::Phone { call, args, front } => super::phone::called(window, call, args, front),
            Show::Notice(said) => window.global::<App>().set_notice(said.into()),
            Show::Notify { chat, title, kind, detail, viewed, said, logo } => {
                super::places::told(window, &chat, &title, kind, &detail, viewed, (&said, &logo));
                super::places::fill(window, self);
            }
            Show::Opened => window.global::<App>().set_page(super::Page::Work),
            Show::HookMade(problem) => super::places::hook_made(window, problem),
            Show::Changed { chat, root } => super::side::changed(chat, root),
            Show::Back(back) => {
                work.set_back_count(back.files.len() as i32);
                work.set_back_files(model(back.files.iter().take(8).map(|(path, gone)| changed(path, 0, 0, *gone))));
                work.set_back_problem(back.problem.into());
                work.set_back_beside(back.beside.into());
                window.global::<App>().set_over(Over::Rewind);
            }
        }
    }

    fn git(&self, work: &Work) {
        let git = &self.front.git;
        let count = |key: &str| git[key].as_i64().unwrap_or_default() as i32;
        work.set_repo(git["isRepo"] == true);
        work.set_git_note(git["error"].as_str().unwrap_or(if git.is_null() { "Reading the repository" } else { "Not a Git repository" }).into());
        work.set_branch(git["branch"].as_str().unwrap_or_default().into());
        work.set_ahead(count("ahead"));
        work.set_behind(count("behind"));
        let files: Vec<&serde_json::Value> = git["files"].as_array().into_iter().flatten().collect();
        let sum = |key: &str| files.iter().filter_map(|file| file[key].as_i64()).sum::<i64>() as i32;
        work.set_added(sum("additions"));
        work.set_removed(sum("deletions"));
    }
}

/// The folder in front, "" without a project.
pub fn front_root() -> String { DESK.with_borrow(|desk| desk.front.root.clone()) }

/// The pane in front.
pub fn front_pane() -> String { DESK.with_borrow(|desk| desk.front.pane.clone()) }

/// The pane a tab is in.
pub fn pane_with(tab: &str) -> Option<String> { DESK.with_borrow(|desk| desk.panes.iter().find(|pane| pane.tabs.iter().any(|one| one.id == tab)).map(|pane| pane.id.clone())) }

/// The pane you write in: the one in front, or beside a page or a file the one
/// whose thread is open.
pub fn writing_pane() -> String {
    DESK.with_borrow(|desk| {
        let writes = |pane: &&PaneView| matches!(pane.kind, TabKind::Thread | TabKind::Draft);
        let front = desk.panes.iter().find(|pane| pane.focused).filter(writes);
        front.or_else(|| desk.panes.iter().filter(writes).find(|pane| pane.chat == desk.front.chat)).or_else(|| desk.panes.iter().find(writes)).map_or_else(|| desk.front.pane.clone(), |pane| pane.id.clone())
    })
}

/// The tab ⌘W closes; none with only a new thread left.
pub fn closable(pane: &str) -> Option<String> {
    DESK.with_borrow(|desk| {
        let open: usize = desk.panes.iter().map(|pane| pane.tabs.len()).sum();
        let tab = desk.panes.iter().find(|one| one.id == pane)?.tabs.iter().find(|tab| tab.active)?;
        (tab.kind != TabKind::Draft || open > 1).then(|| tab.id.clone())
    })
}

/// Panes that stay keep their place and what is typed in them: only one that is
/// new is made, and only one that is gone is taken away. Which ones there are is
/// read from the list itself: with a copy of it kept apart, a change of look once
/// left the old pane lying over the new one.
fn seat<T: Clone + PartialEq + 'static, I: PartialEq>(list: &VecModel<T>, name: impl Fn(&T) -> I, now: Vec<T>) {
    let mut was: Vec<I> = list.iter().map(|row| name(&row)).collect();
    for at in (0..was.len()).rev() {
        if !now.iter().any(|row| name(row) == was[at]) { was.remove(at); list.remove(at); }
    }
    for (at, row) in now.into_iter().enumerate() {
        let id = name(&row);
        if was.get(at) == Some(&id) {
            if list.row_data(at).as_ref() != Some(&row) { list.set_row_data(at, row); }
            continue;
        }
        if let Some(from) = was.iter().position(|one| *one == id) { was.remove(from); list.remove(from); }
        was.insert(at, id);
        list.insert(at, row);
    }
}

#[cfg(test)]
mod seats {
    use super::*;

    #[test]
    fn panes_that_stay_are_not_made_again() {
        let list = VecModel::from(vec![("a", 1), ("b", 2), ("c", 3)]);
        let seat = |now: &[(&'static str, i32)]| { seat(&list, |row| row.0, now.to_vec()); list.iter().collect::<Vec<_>>() };
        assert_eq!(seat(&[("a", 1), ("new", 9), ("b", 2), ("c", 4)]), [("a", 1), ("new", 9), ("b", 2), ("c", 4)]);
        assert_eq!(seat(&[("c", 4), ("a", 1)]), [("c", 4), ("a", 1)]);
        assert_eq!(seat(&[]), []);
    }

    #[test]
    fn a_pane_drawn_again_is_there_once() {
        use kontinue_ui::{Pane, TabKind};
        let list = VecModel::default();
        // A thread, the same one in a new look, then Design in its place.
        for kind in [TabKind::Draft, TabKind::Draft, TabKind::Design] {
            seat(&list, |row: &Pane| row.id.clone(), vec![Pane { id: "main".into(), kind, ..Pane::default() }]);
        }
        assert_eq!(list.iter().map(|row| row.kind).collect::<Vec<_>>(), [TabKind::Design]);
    }
}

/// The thread, and whether it is pinned.
pub fn pin_of(chat: &str) -> Option<(String, bool)> { DESK.with_borrow(|desk| desk.lists.chats.iter().find(|one| one.0 == chat).map(|one| (one.0.clone(), one.3))) }

/// The tabs, once more: something in them is or isn't saved now.
pub fn redraw(window: &MainWindow) {
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || if let Some(window) = weak.upgrade() {
        DESK.with_borrow_mut(|desk| { let panes = desk.panes.clone(); desk.show(&window, Show::Panes(panes)); });
    });
}

/// Code is coloured when it is made, so a new theme makes it again.
pub fn recolour(window: &MainWindow) {
    super::files::redraw(window);
    super::terminals::redraw(window);
    DESK.with_borrow_mut(|desk| {
        desk.rows.clear();
        let panes = desk.panes.clone();
        desk.show(window, Show::Panes(panes));
    });
}

pub struct Screen(pub Weak<MainWindow>);

impl crate::work::Screen for Screen {
    fn show(&self, what: Show) {
        // Fails only when the window is already gone.
        let _ = self.0.upgrade_in_event_loop(move |window| DESK.with_borrow_mut(|desk| desk.show(&window, what)));
    }
}

pub fn wire(window: &MainWindow, tell: UnboundedSender<Event>) {
    let work = window.global::<Work>();
    DESK.with_borrow(|desk| work.set_panes(desk.list.clone().into()));
    let send = move |what| {
        let _ = tell.send(Event::Do(what));
    };
    macro_rules! on {
        ($callback:ident, |$($given:ident),*| $command:expr) => {{
            let send = send.clone();
            work.$callback(move |$($given),*| send($command));
        }};
    }
    on!(on_open, |chat| Do::Open(chat.into()));
    work.on_stop_agent(|run| engine::subagents::subagents_stop(run.into()));
    work.on_flipped(|id, open, _| FLIPS.with_borrow(|flips| flips.get(id.as_str()).copied().unwrap_or(open)));
    let weak = window.as_weak();
    work.on_flip(move |id, open| {
        FLIPS.with_borrow_mut(|flips| { let now = flips.get(id.as_str()).copied().unwrap_or(open); flips.insert(id.into(), !now); });
        if let Some(window) = weak.upgrade() { let work = window.global::<Work>(); work.set_flips(work.get_flips().wrapping_add(1)); }
    });
    on!(on_drop_note, |id| Do::DropNote(id.into()));
    on!(on_peek, |id| Do::Peek(id.into()));
    on!(on_fold, |id| Do::Fold(id.into()));
    on!(on_fold_all, | | Do::FoldAll);
    on!(on_more, |id| Do::More(id.into()));
    on!(on_settle, |id| Do::Settle(id.into()));
    on!(on_bring_back, |id| Do::BringBack(id.into()));
    on!(on_start, |place| Do::Start(place.into()));
    {
        let (weak, send) = (window.as_weak(), send.clone());
        work.on_open_bot(move |id| match weak.upgrade() {
            Some(window) if id == "new" => super::bots::open(&window, ""),
            _ => send(Do::OpenBot(id.into())),
        });
    }
    on!(on_hide_bots, | | Do::Set("botsHidden".into(), true.into()));
    on!(on_focus_pane, |pane| Do::Focus(pane.into()));
    on!(on_pick_tab, |_pane, tab| Do::PickTab(tab.into()));
    {
        let (weak, tell) = (window.as_weak(), send.clone());
        work.on_close_tab(move |_, tab| if let Some(window) = weak.upgrade() { super::menus::close(&window, vec![tab.to_string()], Do::CloseTab(tab.into()), &tell) });
    }
    on!(on_keep_tab, |tab| Do::KeepTab(tab.into()));
    {
        let send = send.clone();
        window.global::<kontinue_ui::Drag>().on_drop(move |tab, pane, side, slot| {
            use crate::work::panes::Side;
            let side = match side { 1 => Side::Left, 2 => Side::Right, 3 => Side::Top, 4 => Side::Bottom, _ => Side::Among };
            send(Do::DropTab { tab: tab.into(), pane: pane.into(), side, at: usize::try_from(slot).ok() });
        });
    }
    on!(on_split, |pane, down| Do::Split { pane: pane.into(), down });
    on!(on_widen, |pane| Do::Widen(pane.into()));
    on!(on_resize_pane, |pane, across, down| Do::Resize { pane: pane.into(), across: across.into(), down: down.into() });
    on!(on_space, |width, height| Do::Space(width.into(), height.into()));
    on!(on_send, |pane, text| Do::Send { pane: pane.into(), text: text.into() });
    on!(on_send_now, |pane| Do::SendNow(pane.into()));
    on!(on_stop, |pane| Do::Stop(pane.into()));
    on!(on_stop_thread, |chat| Do::StopThread(chat.into()));
    on!(on_go_on, |pane| Do::GoOn(pane.into()));
    on!(on_typed, |pane, text| {
        WORDS.with_borrow_mut(|words| words.insert(pane.to_string(), text.to_string()));
        Do::Typed { pane: pane.into(), text: text.into() }
    });
    work.on_words(|pane| WORDS.with_borrow(|words| words.get(pane.as_str()).map(|text| text.as_str().into()).unwrap_or_default()));
    let told = send.clone();
    work.on_next_mode(move |pane| {
        let now = DESK.with_borrow(|desk| desk.panes.iter().find(|one| one.id == pane.as_str()).map(|one| one.composer.mode.clone())).unwrap_or_default();
        let at = MODES.iter().position(|mode| mode.0 == now).map_or(0, |at| (at + 1) % MODES.len());
        told(Do::PickMode { pane: pane.into(), mode: MODES[at].0.into() });
    });
    on!(on_detach, |pane, at| Do::Detach { pane: pane.into(), at: at.max(0) as usize });
    on!(on_unqueue, |pane, at| Do::Unqueue { pane: pane.into(), at: at.max(0) as usize });
    on!(on_say, |pane, id, text| Do::Say { pane: pane.into(), id: id.into(), text: text.into() });
    on!(on_send_later, |id, now| if now { Do::SendScheduled(id.into()) } else { Do::Unschedule(id.into()) });
    on!(on_earlier, |pane| Do::Earlier(pane.into()));
    on!(on_rewind, |chat, message| Do::Rewind { chat: chat.into(), message: message.into() });
    on!(on_go_back, |code| Do::GoBack { code });
    let told = send.clone();
    work.on_open_changed(move |path| {
        // What was committed since has nothing to compare with any more.
        let (root, changed) = DESK.with_borrow(|desk| (desk.front.root.clone(), desk.front.git["files"].as_array().is_some_and(|files| files.iter().any(|file| file["path"] == path.as_str()))));
        told(if path.is_empty() || changed { Do::OpenDiff((!path.is_empty()).then(|| path.into())) } else { Do::OpenFile { root, path: path.into(), keep: false, beside: false } });
    });
    let told = send.clone();
    work.on_pull(move |pane, url, what| if what == "web" { super::open_link(&url) } else { told(Do::Pull { pane: pane.into(), url: url.into(), what: what.into() }) });
    on!(on_fork, |chat, message| Do::Fork { chat: chat.into(), message: message.into() });
    on!(on_edit, |chat, message, text| Do::Edit { chat: chat.into(), message: message.into(), text: text.into() });
    on!(on_answer, |pane, id, choice| {
        let (pane, id) = (pane.into(), id.into());
        match choice {
            -1 => Do::Decide { pane, id, yes: false, always: false },
            -2 => Do::Decide { pane, id, yes: true, always: false },
            -3 => Do::Decide { pane, id, yes: true, always: true },
            -4 => Do::AllowEdits { pane, id },
            at => Do::Choose { pane, id, at: at.max(0) as usize },
        }
    });
    on!(on_after_limit, |pane, what| {
        let pane: String = pane.into();
        match what.as_str() {
            "again" => Do::Again(pane),
            "go" => Do::GoOn(pane),
            "reset" => {
                let lifts = DESK.with_borrow(|desk| desk.panes.iter().find(|one| one.id == pane)?.limit.as_ref()?.lifts);
                Do::Later { pane, at: lifts.unwrap_or_else(when::now) + 60_000.0 }
            }
            agent => Do::Account { pane, agent: agent.into() },
        }
    });
    let picked = send.clone();
    work.on_add_project(move || pick_folder(picked.clone()));
    menus::wire(window, send);
}

pub fn pick_files(pane: String, send: impl Fn(Do) + 'static) {
    let chosen = slint::spawn_local(async move {
        if let Some(files) = rfd::AsyncFileDialog::new().set_title("Attach files").pick_files().await {
            send(Do::Attach { pane, files: files.iter().map(|file| file.path().to_path_buf()).collect() });
        }
    });
    if let Err(error) = chosen {
        tracing::warn!(%error, "could not open the file dialog");
    }
}

pub fn pick_folder(send: impl Fn(Do) + 'static) {
    let chosen = slint::spawn_local(async move {
        if let Some(folder) = rfd::AsyncFileDialog::new().set_title("Add a project folder").pick_folder().await {
            send(Do::AddFolder(folder.path().to_path_buf()));
        }
    });
    if let Err(error) = chosen {
        tracing::warn!(%error, "could not open the folder dialog");
    }
}

/// Files dropped on the window, or pasted, go to the pane in front.
pub fn attach(window: &MainWindow, files: Vec<std::path::PathBuf>, send: impl Fn(Do)) {
    let pane = DESK.with_borrow(|desk| desk.front.pane.clone());
    window.global::<App>().set_page(Page::Work);
    send(Do::Attach { pane, files });
}
