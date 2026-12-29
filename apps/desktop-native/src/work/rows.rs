// The sidebar of Workspaces: bots, projects with their threads, and threads
// without a project.

use std::collections::{HashMap, HashSet};

use super::helpers::{AgentView, Status};
use super::rest::{self, Stand};
use super::shelf::{Folder, Shelf};
use super::view::{Mood, Row, RowKind, Sidebar};
use crate::backend::Chat;
use crate::when;

const PAGE: usize = 5;
/// The group of threads without a project.
pub const LOOSE: &str = "";
/// The sections at the bottom. Each opens and closes like a project.
pub const SNOOZED: &str = ":snoozed";
pub const SETTLED: &str = ":settled";
/// What stands under a thread opens and closes with this in front of its id.
pub const UNDER: &str = "under:";
/// Rows a section shows before "more".
const RESTED: usize = 6;

/// How the sidebar is arranged right now.
#[derive(Default)]
pub struct Arranged {
    pub folded: HashSet<String>,
    /// How many threads a group shows beyond the first few.
    pub more: HashMap<String, usize>,
    /// "recent", "added" or "name"
    pub order: String,
    /// One list of threads instead of projects.
    pub flat: bool,
    pub bots_hidden: bool,
}

/// What a thread is up to right now.
#[derive(Default)]
pub struct Now {
    pub doing: String,
    /// Its agent's.
    pub logo: String,
    /// How long it has worked: "1m 07s".
    pub time: String,
    /// Its sub-agents that are at work.
    pub agents: Vec<AgentView>,
    /// How its last reply ended, when not well.
    pub ended: Mood,
    pub pr: (u32, i32),
}

/// Asked for every thread, so quick, and for the ones that are shown.
#[derive(Clone, Copy)]
pub struct Live<'a> { pub mood: &'a dyn Fn(&str) -> Mood, pub about: &'a dyn Fn(&str) -> Now }

/// The list while it is put together.
struct Listing<'a> {
    shelf: &'a Shelf,
    live: Live<'a>,
    how: &'a Arranged,
    now: f64,
    /// Threads an agent started, by the thread it did that in.
    under: HashMap<&'a str, Vec<&'a Chat>>,
    rows: Vec<Row>,
}

impl Listing<'_> {
    fn thread(&mut self, chat: &Chat) {
        let (mood, about) = ((self.live.mood)(&chat.id), (self.live.about)(&chat.id));
        let tree = self.shelf.place(&chat.id).and_then(|folder| Shelf::worktree_label(&folder.path));
        let line = match mood {
            Mood::Working => about.doing,
            Mood::Needs => "Needs you".into(),
            Mood::Failed => "Didn't finish".into(),
            _ => tree.clone().unwrap_or_default(),
        };
        let children = self.under.get(chat.id.as_str()).cloned().unwrap_or_default();
        let folded = self.how.folded.contains(&format!("{UNDER}{}", chat.id));
        self.rows.push(Row {
            kind: RowKind::Thread,
            id: chat.id.clone(),
            title: chat.title.clone(),
            when: if mood == Mood::Working { about.time } else { when::age(chat.updated_at, self.now) },
            worktree: tree.is_some() && matches!(mood, Mood::None | Mood::Done),
            line,
            logo: about.logo,
            mood,
            pinned: chat.pinned(),
            under: (children.len() + about.agents.len()) as i32,
            folded,
            pr: about.pr,
            gap: 2.0,
            ..Row::default()
        });
        if folded { return }
        for child in children {
            let (mood, about) = ((self.live.mood)(&child.id), (self.live.about)(&child.id));
            let when = if mood == Mood::Working { about.time } else { when::age(child.updated_at, self.now) };
            // It stays with its parent, so it keeps saying how it went.
            let mood = if mood == Mood::None { about.ended } else { mood };
            self.rows.push(Row { kind: RowKind::Child, id: child.id.clone(), title: child.title.clone(), when, logo: about.logo, mood, ..Row::default() });
        }
        for agent in about.agents {
            let mood = if agent.status == Status::Working { Mood::Working } else { Mood::None };
            self.rows.push(Row { kind: RowKind::Agent, id: chat.id.clone(), title: agent.name, line: agent.line, when: agent.time, logo: agent.logo, mood, ..Row::default() });
        }
    }

    fn page(&mut self, id: &str, threads: &[&Chat], first: usize) {
        let shown = first + self.how.more.get(id).copied().unwrap_or_default();
        for chat in threads.iter().take(shown) { self.thread(chat); }
        if threads.len() > shown {
            self.rows.push(Row { kind: RowKind::More, id: id.into(), title: format!("{} more", threads.len() - shown), ..Row::default() });
        }
    }

    /// Snoozed or settled threads under their heading.
    fn section(&self, id: &str, title: &str, chats: &[&Chat], when: impl Fn(&Chat) -> String) -> Vec<Row> {
        if chats.is_empty() { return Vec::new() }
        let folded = self.how.folded.contains(id);
        let mut rows = vec![Row { kind: RowKind::Section, id: id.into(), title: title.into(), when: chats.len().to_string(), folded, ..Row::default() }];
        if folded { return rows }
        let shown = RESTED + self.how.more.get(id).copied().unwrap_or_default();
        rows.extend(chats.iter().take(shown).map(|chat| Row { kind: RowKind::Rested, id: chat.id.clone(), title: chat.title.clone(), when: when(chat), logo: (self.live.about)(&chat.id).logo, ..Row::default() }));
        if chats.len() > shown {
            rows.push(Row { kind: RowKind::More, id: id.into(), title: format!("{} more", chats.len() - shown), ..Row::default() });
        }
        rows
    }
}

fn first_sentence(text: &str) -> &str {
    let line = text.trim().lines().next().unwrap_or_default();
    line.find(['.', '!', '?']).filter(|at| line[at + 1..].starts_with(' ')).map_or(line, |at| &line[..=at])
}

pub fn sidebar(chats: &[Chat], shelf: &Shelf, open: &str, live: Live, how: &Arranged) -> Sidebar {
    let now = when::now();
    let bots: HashSet<&str> = shelf.bots.iter().filter_map(|bot| bot.chat_id.as_deref()).collect();
    let mine: Vec<&Chat> = chats.iter().filter(|chat| !chat.archived && !shelf.is_helper(&chat.id)).collect();
    let known: HashSet<&str> = mine.iter().map(|chat| chat.id.as_str()).collect();
    let parent = |chat: &Chat| shelf.parent(&chat.id).filter(|parent| known.contains(parent) && !bots.contains(parent)).map(str::to_string);
    // What happens in a thread's children happens in it: it doesn't rest while they work.
    let mut moods: HashMap<&str, Mood> = mine.iter().map(|chat| (chat.id.as_str(), (live.mood)(&chat.id))).collect();
    let mut under: HashMap<&str, Vec<&Chat>> = HashMap::new();
    let mut here: HashSet<&str> = HashSet::from([open]);
    for chat in &mine {
        let Some(above) = parent(chat).and_then(|parent| known.get(parent.as_str()).copied()) else { continue };
        let mood = moods[chat.id.as_str()];
        if mood != Mood::None && moods[above] == Mood::None { moods.insert(above, mood); }
        if chat.id == open { here.insert(above); }
        under.entry(above).or_default().push(chat);
    }
    let (mut listed, mut snoozed, mut settled) = (Vec::new(), Vec::new(), Vec::new());
    for chat in mine.iter().copied().filter(|chat| !bots.contains(chat.id.as_str()) && parent(chat).is_none()) {
        match rest::stand(chat, moods[chat.id.as_str()], shelf.rest(&chat.id), here.contains(chat.id.as_str()), now) {
            Stand::Listed => listed.push(chat),
            Stand::Snoozed => snoozed.push(chat),
            Stand::Settled => settled.push(chat),
        }
    }
    // Children you settled leave their place, but not the one you are in.
    for children in under.values_mut() {
        children.retain(|chat| rest::stand(chat, moods[chat.id.as_str()], shelf.rest(&chat.id), chat.id == open, now) == Stand::Listed);
        children.sort_by(|a, b| a.created_at.unwrap_or(a.updated_at).total_cmp(&b.created_at.unwrap_or(b.updated_at)));
    }
    listed.sort_by(|a, b| b.pinned_at.unwrap_or_default().total_cmp(&a.pinned_at.unwrap_or_default()).then(b.updated_at.total_cmp(&a.updated_at)));
    let until = |chat: &Chat| shelf.rest(&chat.id).and_then(|rest| rest.until).unwrap_or_default();
    let last = |chat: &Chat| if until(chat) <= 0.0 { f64::MAX } else { until(chat) };
    snoozed.sort_by(|a, b| last(a).total_cmp(&last(b)));
    settled.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));

    let mut list = Listing { shelf, live, how, now, under, rows: Vec::new() };
    let rows = &mut list.rows;
    if !(how.bots_hidden && shelf.bots.is_empty()) {
        rows.push(Row { kind: RowKind::Bots, title: "Bots".into(), ..Row::default() });
        if shelf.bots.is_empty() {
            rows.push(Row { kind: RowKind::NoBots, ..Row::default() });
        }
    }
    for bot in &shelf.bots {
        let chat = bot.chat_id.as_deref().unwrap_or_default();
        let (mood, about) = ((live.mood)(chat), (live.about)(chat));
        let job = Some(first_sentence(&bot.job)).filter(|job| !job.is_empty()).unwrap_or("Ready for work");
        let work = shelf.work_of(&bot.id);
        let line = match mood {
            Mood::Needs => "Needs you".into(),
            Mood::Working => about.doing,
            Mood::Failed => "Didn't finish".into(),
            Mood::Done => work.iter().filter(|one| one.last_run_at.is_some()).max_by(|a, b| a.last_run_at.unwrap_or_default().total_cmp(&b.last_run_at.unwrap_or_default())).map_or("Has an answer for you".into(), |one| format!("{} is ready", one.name)),
            Mood::None | Mood::Stopped => work.iter().filter(|one| one.enabled).min_by(|a, b| a.next_run_at.total_cmp(&b.next_run_at)).map(|one| format!("{} at {}", one.name, when::time_ahead(one.next_run_at, now))).or_else(|| super::watch::said(&bot.watches)).unwrap_or_else(|| job.into()),
        };
        let when = chats.iter().find(|one| one.id == chat).map(|one| when::age(one.updated_at, now)).unwrap_or_default();
        rows.push(Row { kind: RowKind::Bot, id: bot.id.clone(), title: bot.name.clone(), line, face: bot.face, mood, when, ..Row::default() });
    }

    let mut projects: Vec<&Folder> = shelf.projects();
    let places: HashMap<&str, HashSet<String>> = projects.iter().map(|project| (project.id.as_str(), shelf.places_of(&project.id).into_iter().collect())).collect();
    let place = |chat: &Chat| shelf.place(&chat.id).map(|folder| folder.id.clone());
    let inside = |project: &Folder, chat: &Chat| place(chat).is_some_and(|id| places[project.id.as_str()].contains(&id));
    match how.order.as_str() {
        "name" => projects.sort_by_key(|project| project.name.to_lowercase()),
        "recent" => {
            let latest = |project: &Folder| mine.iter().filter(|chat| inside(project, chat)).map(|chat| chat.updated_at).fold(0.0, f64::max);
            projects.sort_by(|a, b| latest(b).total_cmp(&latest(a)));
        }
        _ => {}
    }
    let top = if rows.is_empty() { 0.0 } else { 12.0 };
    rows.push(Row { kind: RowKind::Projects, title: if how.flat { "Threads" } else { "Projects" }.into(), gap: top, ..Row::default() });
    if projects.is_empty() {
        rows.push(Row { kind: RowKind::Note, id: "add-project".into(), title: "Add a project folder so agents can read and change its files".into(), ..Row::default() });
    }
    let count = projects.len();
    let all_folded = count > 0 && projects.iter().all(|project| how.folded.contains(&project.id));
    if how.flat && count > 0 {
        for chat in &listed { list.thread(chat); }
    } else {
        for (at, project) in projects.iter().enumerate() {
            let here: Vec<&Chat> = listed.iter().copied().filter(|chat| inside(project, chat)).collect();
            let folded = how.folded.contains(&project.id);
            let mood = [Mood::Needs, Mood::Failed, Mood::Done, Mood::Working].into_iter().find(|mood| folded && here.iter().any(|chat| moods[chat.id.as_str()] == *mood)).unwrap_or_default();
            list.rows.push(Row { kind: RowKind::Project, id: project.id.clone(), title: project.name.clone(), folded, mood, gap: if at == 0 { 0.0 } else { 8.0 }, ..Row::default() });
            if folded {
                continue;
            }
            if here.is_empty() {
                let any = mine.iter().any(|chat| inside(project, chat));
                list.rows.push(Row { kind: RowKind::Note, title: if any { "Nothing recent" } else { "No threads yet" }.into(), ..Row::default() });
            }
            list.page(&project.id, &here, PAGE);
        }
        let loose: Vec<&Chat> = listed.iter().copied().filter(|chat| place(chat).is_none()).collect();
        if !loose.is_empty() {
            let folded = how.folded.contains(LOOSE);
            list.rows.push(Row { kind: RowKind::Loose, title: "No project".into(), folded, gap: 8.0, ..Row::default() });
            if !folded {
                list.page(LOOSE, &loose, PAGE);
            }
        }
    }
    let back = |chat: &Chat| match until(chat) { at if at <= 0.0 => String::new(), at => when::time_ahead(at, now) };
    let mut resting = list.section(SNOOZED, "Snoozed", &snoozed, back);
    resting.extend(list.section(SETTLED, "Settled", &settled, |chat| when::age(chat.updated_at, now)));
    let count_mood = |mood| mine.iter().filter(|chat| (live.mood)(&chat.id) == mood).count() as i32;
    Sidebar { rows: list.rows, resting, chat: open.into(), projects: count as i32, all_folded, running: count_mood(Mood::Working), waiting: count_mood(Mood::Needs) }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::work::shelf::tests::Memory;

    fn chat(id: &str, days: f64) -> Chat {
        serde_json::from_value(serde_json::json!({ "_id": id, "title": id, "updatedAt": when::now() - days * 86_400_000.0 })).unwrap()
    }

    fn told(side: &Sidebar) -> Vec<&str> {
        side.rows.iter().map(|row| row.title.as_str()).collect()
    }

    fn live<'a>(mood: &'a dyn Fn(&str) -> Mood) -> Live<'a> { Live { mood, about: &|id| Now { doing: "Reading".into(), time: "49s".into(), agents: if id == "with-agents" { vec![AgentView { name: "Kimi".into(), status: Status::Working, ..AgentView::default() }] } else { Vec::new() }, ..Now::default() } } }

    fn shown(rows: &[Row]) -> Vec<(RowKind, &str)> { rows.iter().map(|row| (row.kind, row.title.as_str())).collect() }

    #[test]
    fn threads_stand_under_their_project_and_old_ones_settle() {
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        let shop = shelf.add_folder("/code/shop");
        shelf.add_folder("/code/empty");
        for id in ["new", "old"] {
            shelf.put_in(id, Some(&shop));
        }
        let chats = [chat("loose", 1.0), chat("old", 9.0), chat("new", 0.0)];
        let quiet = |_: &str| Mood::None;
        let how = Arranged { bots_hidden: true, ..Arranged::default() };
        let side = sidebar(&chats, &shelf, "", live(&quiet), &how);
        assert_eq!(told(&side), ["Projects", "shop", "new", "empty", "No threads yet", "No project", "loose"]);
        assert_eq!(shown(&side.resting), [(RowKind::Section, "Settled"), (RowKind::Rested, "old")]);
        // One that is open or finished something stays.
        let side = sidebar(&chats, &shelf, "old", live(&quiet), &how);
        assert!(told(&side).contains(&"old") && side.resting.is_empty());
        let busy = |id: &str| if id == "new" { Mood::Working } else { Mood::None };
        let side = sidebar(&chats, &shelf, "", live(&busy), &Arranged { folded: [shop.clone()].into(), bots_hidden: true, ..Arranged::default() });
        assert_eq!((side.rows[1].mood, side.running), (Mood::Working, 1));
        let side = sidebar(&chats, &shelf, "", live(&busy), &how);
        assert_eq!((side.rows[2].when.as_str(), side.rows[2].line.as_str()), ("49s", "Reading"));
    }

    #[test]
    fn what_a_thread_started_stands_under_it() {
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        for child in ["child", "grandchild"] { shelf.set_parent(child, if child == "child" { "with-agents" } else { "child" }); }
        let chats = [chat("with-agents", 9.0), chat("child", 0.0), chat("grandchild", 0.5), chat("other", 0.0)];
        let how = Arranged { bots_hidden: true, ..Arranged::default() };
        let family = [(RowKind::Thread, "with-agents"), (RowKind::Child, "grandchild"), (RowKind::Child, "child"), (RowKind::Agent, "Kimi")];
        // Its children keep an old thread in the list while they work.
        let busy = |id: &str| if id == "child" { Mood::Working } else { Mood::None };
        let side = sidebar(&chats, &shelf, "", live(&busy), &how);
        let at = side.rows.iter().position(|row| row.title == "with-agents").unwrap();
        assert_eq!((&shown(&side.rows)[at..at + 4], side.rows[at].under, side.running), (&family[..], 3, 1));
        let folded = Arranged { folded: [format!("{UNDER}with-agents")].into(), bots_hidden: true, ..Arranged::default() };
        assert!(!told(&sidebar(&chats, &shelf, "", live(&busy), &folded)).contains(&"child"));
        // It rests with them, and they stand alone once it is gone.
        let quiet = |_: &str| Mood::None;
        assert_eq!(shown(&sidebar(&chats, &shelf, "", live(&quiet), &how).resting), [(RowKind::Section, "Settled"), (RowKind::Rested, "with-agents")]);
        assert!(shown(&sidebar(&chats[1..], &shelf, "", live(&quiet), &how).rows).contains(&(RowKind::Thread, "child")));
    }

    #[test]
    fn snoozed_threads_wait_with_the_next_one_first() {
        let mut shelf = Shelf::open(Arc::new(Memory::default()));
        let now = when::now();
        for (id, until) in [("some-day", 0.0), ("later", now + 9e6), ("soon", now + 4e6)] { shelf.set_rest(id, Some(rest::Rest::snoozed(now, until))); }
        let chats = ["some-day", "later", "soon", "here"].map(|id| chat(id, 0.0));
        let quiet = |_: &str| Mood::None;
        let how = Arranged { bots_hidden: true, ..Arranged::default() };
        let side = sidebar(&chats, &shelf, "", live(&quiet), &how);
        assert_eq!(side.resting.iter().map(|row| row.title.as_str()).collect::<Vec<_>>(), ["Snoozed", "soon", "later", "some-day"]);
        assert_eq!((side.resting[0].when.as_str(), side.resting[3].when.as_str()), ("3", ""));
        let side = sidebar(&chats, &shelf, "", live(&quiet), &Arranged { folded: [SNOOZED.to_string()].into(), bots_hidden: true, ..Arranged::default() });
        assert!(side.resting.len() == 1 && side.resting[0].folded);
    }

    #[test]
    fn long_lists_show_a_few_and_pinned_ones_come_first() {
        let shelf = Shelf::open(Arc::new(Memory::default()));
        let mut chats: Vec<Chat> = (0..8).map(|n| chat(&n.to_string(), f64::from(n) / 10.0)).collect();
        chats[7].pinned_at = Some(1.0);
        let quiet = |_: &str| Mood::None;
        let how = Arranged { bots_hidden: true, ..Arranged::default() };
        let side = sidebar(&chats, &shelf, "", live(&quiet), &how);
        assert_eq!((side.rows[3].title.as_str(), side.rows.last().unwrap().title.as_str()), ("7", "3 more"));
    }
}
