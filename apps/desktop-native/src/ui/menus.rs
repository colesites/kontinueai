// What the menus of Workspaces list, and what choosing does. Slint draws every
// one of them the same way (WorkMenu in ui/over.slint).

use slint::{ComponentHandle, Weak};

use super::work::{DESK, Desk, pick_files, pick_folder};
pub use super::MenuLineItem;
use super::{App, MainWindow, Over, Page, PickRow, Shelf, Work, model};
use crate::composer::stash;
use crate::when;
use crate::work::models::{Choice, MODES, effort_name, sizes_name};
use crate::work::view::Composer;
use crate::work::shelf::Shelf as Kept;
use crate::work::Do;

/// Places in WorkIcons (ui/theme.slint).
#[derive(Clone, Copy)]
#[repr(i32)]
pub enum Mark { New = 0, Rename, Delete, Folder, FolderNew, Branch, Fork, Right, Down, Close, Pin, Unpin, Archive, Move, Terminal, Attach = 17, Locked, Edit, Bolt, Steps, Copy, Play, Add, System, Clock, ByName, History = 29, Picture = 34, Settings = 37, Gauge, Stop, Outside, Code, Slash = 45, Comment, Plugins, Chat = 49, Bell, Tasks, Due, Again, Repository, Snooze = 56, Settle, Back, Assistant, Snapshot = 60 }

#[derive(Default)]
pub struct List { pub items: Vec<MenuLineItem>, pub wide: f32, pub search: String, pub foot: String, pub problem: String }

pub fn item(id: &str, label: &str, mark: Mark) -> MenuLineItem {
    MenuLineItem { id: id.into(), label: label.into(), icon: mark as i32, ..plain() }
}
pub fn plain() -> MenuLineItem { MenuLineItem { icon: -1, ..MenuLineItem::default() } }
pub fn heading(label: &str) -> MenuLineItem { MenuLineItem { label: label.into(), heading: true, ..plain() } }
pub fn rule() -> MenuLineItem { MenuLineItem { line: true, ..plain() } }
pub fn say(label: &str) -> MenuLineItem { MenuLineItem { label: label.into(), off: true, ..plain() } }
pub fn chosen(mut one: MenuLineItem, on: bool) -> MenuLineItem { one.chosen = on; one }
pub fn danger(mut one: MenuLineItem) -> MenuLineItem { one.danger = true; one }
pub fn off(mut one: MenuLineItem, off: bool) -> MenuLineItem { one.off = off; one }
fn about(mut one: MenuLineItem, about: &str) -> MenuLineItem { one.about = about.into(); one }
/// A field to type a name in; `action` is on its button.
fn field(id: &str, text: &str, hint: &str, action: &str) -> MenuLineItem {
    MenuLineItem { id: id.into(), label: text.into(), note: hint.into(), about: action.into(), field: true, ..plain() }
}

fn has(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    words.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// The threads other than the pane's own, last used first.
fn others<'a>(desk: &'a Desk, pane: Option<&'a crate::work::view::PaneView>) -> impl Iterator<Item = (&'a (String, String, String, bool, bool), f64)> {
    let here = pane.map(|pane| pane.chat.as_str()).unwrap_or_default();
    desk.lists.recent.iter().filter(move |(id, _)| id != here).filter_map(|(id, at)| desk.lists.chats.iter().find(|chat| chat.0 == *id && !chat.4).map(|chat| (chat, *at)))
}

fn base_mode(desk: &Desk, root: &str) -> bool {
    let draft = desk.panes.iter().any(|pane| pane.id == desk.front.pane && pane.chat.is_empty() && pane.folder == root);
    draft && desk.lists.apart && !Kept::is_worktree(root)
}

fn branches(desk: &Desk, root: &str) -> List {
    let mut list = List { wide: 320.0, search: "Search branches".into(), ..List::default() };
    let choosing = base_mode(desk, root);
    list.items.push(heading(if choosing { "New worktree starts from" } else { "Branches" }));
    let Some(git) = desk.branches.get(root) else {
        list.items.push(say("Loading"));
        return list;
    };
    if git["isRepo"] != true {
        return List { items: vec![say("This folder isn't a git repository.")], wide: 280.0, ..List::default() };
    }
    let current = git["current"].as_str().unwrap_or_default();
    let base = desk.lists.bases.get(root).map_or(current, String::as_str);
    let words = desk.words.trim();
    let all: Vec<&str> = git["branches"].as_array().into_iter().flatten().filter_map(|one| one.as_str()).collect();
    for branch in all.iter().filter(|branch| has(branch, words)) {
        let tree = git["worktrees"].as_array().into_iter().flatten().any(|tree| tree["branch"] == *branch);
        let changed = git["uncommitted"].as_u64().filter(|count| *branch == current && *count > 0);
        let mut one = item(&format!("on:{branch}"), branch, if tree && !choosing { Mark::Fork } else { Mark::Branch });
        if tree && !choosing {
            one = about(one, "In a worktree, opens that folder");
        } else if let Some(count) = changed {
            one = about(one, &format!("Uncommitted: {count} file{}", if count == 1 { "" } else { "s" }));
        }
        list.items.push(chosen(one, *branch == if choosing { base } else { current }));
    }
    if list.items.len() == 1 {
        list.items.push(say(if words.is_empty() { "No branches yet." } else { "No matching branches." }));
    }
    if choosing {
        list.foot = format!("The worktree gets its own new branch from here. Your project folder stays on {current}.");
        return list;
    }
    list.items.push(rule());
    if !words.is_empty() && !all.iter().any(|branch| branch.eq_ignore_ascii_case(words)) {
        list.items.push(item(&format!("new:{words}"), &format!("Create and check out “{words}”"), Mark::Add));
    } else {
        list.items.push(item("name", "Create and check out new branch…", Mark::Add));
    }
    list
}

/// `subject` is what was clicked: a tab, a thread, a pane or a folder.
fn list(desk: &Desk, name: &str, subject: &str) -> List {
    if let Some(list) = super::environments::list(name, subject).or_else(|| super::bring::list(name)).or_else(|| super::bots::list(desk, name, subject)).or_else(|| super::settings::list(desk, name, subject)).or_else(|| super::agents::list(name)).or_else(|| super::plugins::list(name)).or_else(|| super::assistant::list(name)).or_else(|| super::canvas::list(name)).or_else(|| super::web::list(name, subject)).or_else(|| super::phone::list(name, subject)).or_else(|| super::design::list(desk, name, subject)).or_else(|| super::places::list(desk, name, subject)).or_else(|| super::todo::list(name, subject)).or_else(|| super::github::list(desk, name)).or_else(|| super::files::list(name, subject, &desk.words)).or_else(|| super::side::list(desk, name, subject)) {
        return list;
    }
    let pane = desk.panes.iter().find(|pane| pane.id == subject);
    let items = match name {
        "tab" => {
            let Some(pane) = desk.panes.iter().find(|pane| pane.tabs.iter().any(|tab| tab.id == subject)) else { return List::default() };
            let alone = pane.tabs.len() == 1;
            let tab = pane.tabs.iter().find(|tab| tab.id == subject);
            let mut items = vec![off(item("right", "Move to the right", Mark::Right), alone), off(item("down", "Move below", Mark::Down), alone), rule()];
            if tab.is_some_and(|tab| tab.preview) {
                items.push(MenuLineItem { id: "keep".into(), label: "Keep open".into(), ..plain() });
            }
            items.push(off(MenuLineItem { id: "close".into(), label: "Close".into(), ..plain() }, !tab.is_some_and(|tab| tab.closable)));
            items.push(off(MenuLineItem { id: "others".into(), label: "Close others".into(), ..plain() }, alone));
            items
        }
        "context" => {
            // From the panel it is about the thread in front.
            let asked = if subject.is_empty() { &desk.front.pane } else { subject };
            let filled = desk.panes.iter().find(|one| one.id == *asked).map(|one| one.composer.filled.clone()).unwrap_or_default();
            vec![heading(&format!("{filled} tokens used")), item("sizes", "Choose how much it remembers", Mark::Gauge), item("fresh", "Go on in a new thread", Mark::New)]
        }
        "thread" => {
            let Some((_, _, _, pinned, _)) = desk.lists.chats.iter().find(|chat| chat.0 == subject) else { return List::default() };
            let mut items = vec![off(item("beside", "Open to the side", Mark::Right), desk.front.chat == subject)];
            items.push(if *pinned { item("unpin", "Unpin", Mark::Unpin) } else { item("pin", "Pin", Mark::Pin) });
            items.push(item("rename", "Rename", Mark::Rename));
            if !desk.lists.projects.is_empty() {
                items.push(item("move", "Move to project", Mark::Move));
            }
            if desk.rests(subject) {
                items.push(item("back", "Bring back to the list", Mark::Back));
            } else {
                items.extend([item("snooze", "Snooze", Mark::Snooze), item("settle", "Settle", Mark::Settle)]);
            }
            items.extend([item("archive", "Archive", Mark::Archive), rule(), danger(item("delete", "Delete", Mark::Delete))]);
            items
        }
        "snooze" => {
            let now = when::now();
            let mut items = vec![heading("Snooze until")];
            items.extend(crate::work::rest::choices(now).into_iter().map(|(name, at)| MenuLineItem { note: when::time_ahead(at, now).into(), ..item(&format!("at:{at}"), name, Mark::Snooze) }));
            items.extend([item("at:0", "I bring it back", Mark::Back), rule(), field("until", "", "2h, 3 days or 17:30", "Snooze")]);
            return List { items, wide: 260.0, ..List::default() };
        }
        "rename" => {
            let title = desk.lists.chats.iter().find(|chat| chat.0 == subject).map(|chat| chat.1.as_str()).unwrap_or_default();
            vec![field("rename", title, "Thread name", "Save")]
        }
        "move" => {
            let place = desk.lists.chats.iter().find(|chat| chat.0 == subject).map(|chat| chat.2.as_str()).unwrap_or_default();
            desk.lists.projects.iter().map(|project| off(chosen(item(&project.id, &project.name, Mark::Folder), project.id == place), project.id == place)).collect()
        }
        "project-row" => vec![item("new", "New thread", Mark::New), item("rename", "Rename", Mark::Rename), item("move", "Move to another computer", Mark::Outside), rule(), danger(item("remove", "Remove from Kode", Mark::Delete))],
        "rename-project" => {
            let title = desk.lists.projects.iter().find(|project| project.id == subject).map(|project| project.name.as_str()).unwrap_or_default();
            vec![field("rename", title, "Project name", "Save")]
        }
        "arrange" => {
            let settings = engine::device::settings::read();
            let (group, order) = (settings.text("sidebarGroup").to_string(), settings.text("projectOrder").to_string());
            let mut items = vec![heading("Threads")];
            items.extend([("project", "By project", Mark::Folder), ("recent", "Most recent first", Mark::Clock)].map(|(id, label, mark)| chosen(item(&format!("group:{id}"), label, mark), group == id)));
            items.extend([rule(), heading("Projects by")]);
            items.extend([("activity", "Last activity", Mark::Clock), ("name", "Name", Mark::ByName), ("added", "Date added", Mark::History)].map(|(id, label, mark)| chosen(item(&format!("order:{id}"), label, mark), order == id)));
            items
        }
        "project" => {
            let home = pane.map(|pane| pane.project_id.as_str()).unwrap_or_default();
            let fits = desk.lists.projects.iter().filter(|project| has(&format!("{} {}", project.name, project.path), &desk.words));
            let mut items: Vec<_> = fits.map(|project| chosen(item(&format!("in:{}", project.id), &project.name, Mark::Folder), project.id == home)).collect();
            if items.is_empty() {
                items.push(say("No matching projects."));
            }
            items.extend([rule(), item("add", "Add project folder…", Mark::FolderNew), item("none", "Don't work in a project", Mark::Close)]);
            return List { items, wide: 288.0, search: "Search projects".into(), ..List::default() };
        }
        "where" => {
            let inside = pane.is_some_and(|pane| pane.worktree);
            let mut items = vec![heading("Work in"), chosen(item("here", if inside { "This worktree" } else { "Current checkout" }, Mark::System), inside || !desk.lists.apart)];
            if !inside {
                items.push(chosen(about(item("apart", "New worktree, named from your message", Mark::Fork), "On its own branch, the default for new threads"), desk.lists.apart));
            }
            items.push(about(item("named", "New worktree with a branch name…", Mark::Fork), "Separate folder on its own branch"));
            return List { items, wide: 320.0, ..List::default() };
        }
        "worktree" => {
            let prefix = engine::device::settings::read().text("branchPrefix").to_string();
            return List { items: vec![field("worktree", &crate::work::branch_prefix(&prefix), "Branch for the new worktree", "Create")], wide: 288.0, ..List::default() };
        }
        "branch" => return branches(desk, subject),
        "new-branch" => return List { items: vec![field("branch", "", "new-branch-name", "Create")], wide: 320.0, ..List::default() },
        "mode" => {
            let mode = pane.map(|pane| pane.composer.mode.as_str()).unwrap_or_default();
            let marks = [Mark::Steps, Mark::Locked, Mark::Edit, Mark::Gauge, Mark::Bolt];
            let mut items = vec![heading("Permissions")];
            items.extend(MODES.iter().zip(marks).map(|((id, label, says), mark)| MenuLineItem { caution: *id == "full_access", ..chosen(about(item(id, label, mark), says), *id == mode) }));
            return List { items, wide: 288.0, foot: "⇧Tab to switch modes".into(), ..List::default() };
        }
        "add" => {
            let more = |one: MenuLineItem| MenuLineItem { opens: true, ..one };
            let mut items = vec![item("files", "Add files or photos", Mark::Attach), item("commands", "Commands and skills", Mark::Slash)];
            items.extend(super::snapshot::offer());
            if others(desk, pane).next().is_some() {
                items.push(more(item("chats", "Add a chat as context", Mark::Comment)));
            }
            let stashed = stash::all().len();
            if stashed > 0 {
                items.push(more(MenuLineItem { note: stashed.to_string().into(), ..item("stash", "Stashed drafts", Mark::Archive) }));
            }
            return List { items, wide: 224.0, ..List::default() };
        }
        "add-chat" => {
            let now = when::now();
            let project = |id: &str| desk.lists.projects.iter().find(|one| one.id == id).map(|one| one.name.as_str()).unwrap_or_default();
            let fits = others(desk, pane).map(|(chat, at)| (chat, project(&chat.2), at)).filter(|(chat, project, _)| has(&format!("{} {project}", chat.1), &desk.words));
            let mut items: Vec<_> = fits.take(50).map(|(chat, project, at)| MenuLineItem { id: chat.0.as_str().into(), label: chat.1.as_str().into(), about: project.into(), note: when::age(at, now).into(), ..plain() }).collect();
            if items.is_empty() {
                items.push(say("No chats match."));
            }
            return List { items, wide: 288.0, search: "Search chats".into(), ..List::default() };
        }
        "stashed" => {
            let now = when::now();
            let mut items = vec![heading(if cfg!(target_os = "macos") { "⌘S stashes what you're typing." } else { "Ctrl+S stashes what you're typing." })];
            items.extend(stash::all().into_iter().map(|one| MenuLineItem {
                label: one.text.split_whitespace().collect::<Vec<_>>().join(" ").into(), about: when::stamp(one.created_at, now).into(),
                end: format!("drop:{}", one.id).into(), end_icon: Mark::Close as i32, end_label: "Delete stashed draft".into(), id: one.id.into(), ..plain()
            }));
            return List { items, wide: 288.0, ..List::default() };
        }
        "later" => {
            let now = when::now();
            let hours = [1.0, 3.0, 5.0].map(|hours: f64| (format!("In {hours} hour{}", if hours == 1.0 { "" } else { "s" }), now + hours * 3_600_000.0));
            let times = hours.into_iter().chain([("Tomorrow at 9 AM".to_string(), when::tomorrow_at_nine(now))]);
            times.map(|(label, at)| MenuLineItem { id: at.to_string().into(), label: label.into(), note: when::time_ahead(at, now).into(), ..plain() }).collect()
        }
        "running" => {
            use crate::work::view::Mood;
            let title = |id: &str| desk.lists.chats.iter().find(|chat| chat.0 == id).map(|chat| chat.1.clone()).unwrap_or_default();
            let busy = |mood: Mood| desk.lists.busy.iter().filter(move |one| one.1 == mood);
            let mut items = Vec::new();
            for (label, mood) in [("Needs you", Mood::Needs), ("Working", Mood::Working)] {
                let rows: Vec<_> = busy(mood).map(|(id, _, doing)| about(item(id, &title(id), Mark::New), doing)).map(|one| MenuLineItem { icon: -1, ..one }).collect();
                if !rows.is_empty() {
                    items.push(heading(label));
                    items.extend(rows);
                }
            }
            return List { items, wide: 300.0, ..List::default() };
        }
        _ => Vec::new(),
    };
    List { items, wide: 232.0, ..List::default() }
}

pub fn show(window: &MainWindow, desk: &Desk, name: &str, subject: &str) {
    let work = window.global::<Work>();
    let list = list(desk, name, subject);
    work.set_menu(name.into());
    work.set_menu_for(subject.into());
    put(&work, list);
}

pub fn put(work: &Work, list: List) {
    work.set_menu_items(model(list.items));
    work.set_menu_wide(list.wide);
    work.set_menu_search(list.search.into());
    work.set_menu_foot(list.foot.into());
    work.set_menu_problem(list.problem.into());
}

/// Asks git in the background; the menu fills when it has answered.
pub fn ask_branches(weak: Weak<MainWindow>, root: String) {
    std::thread::spawn(move || {
        let answer = engine::panel::panel_git_branches(root.clone()).ok().and_then(|answer| serde_json::to_value(answer).ok()).unwrap_or_default();
        let _ = weak.upgrade_in_event_loop(move |window| {
            DESK.with_borrow_mut(|desk| desk.branches.insert(root.clone(), answer));
            let work = window.global::<Work>();
            let name = work.get_menu();
            if ["branch", "checkout", "review-of"].contains(&name.as_str()) && work.get_menu_for() == root.as_str() {
                DESK.with_borrow(|desk| show(&window, desk, &name, &root));
            }
        });
    });
}

fn switch(weak: Weak<MainWindow>, root: String, branch: String, create: bool, send: impl Fn(Do) + Send + 'static) {
    std::thread::spawn(move || {
        let done = engine::panel::panel_git_switch(root.clone(), branch, create);
        let _ = weak.upgrade_in_event_loop(move |window| match done {
            Ok(()) => {
                window.global::<App>().set_over(Over::None);
                send(Do::Look(root));
            }
            Err(error) => window.global::<Work>().set_menu_problem(error.into()),
        });
    });
}

/// Closes tabs, once what is unsaved in them is saved or let go.
pub fn close(window: &MainWindow, tabs: Vec<String>, event: Do, tell: &(impl Fn(Do) + Clone + 'static)) {
    let tell = tell.clone();
    super::files::may_close(window, &tabs, move || tell(event));
}

pub fn wire(window: &MainWindow, send: impl Fn(Do) + Clone + Send + 'static) {
    let work = window.global::<Work>();
    let weak = window.as_weak();
    work.on_list_menu(move |name, subject| {
        let Some(window) = weak.upgrade() else { return };
        if name == "branch" {
            ask_branches(weak.clone(), subject.to_string());
        }
        super::side::before(&window, &name, &subject);
        DESK.with_borrow_mut(|desk| desk.words.clear());
        DESK.with_borrow(|desk| show(&window, desk, &name, &subject));
    });
    let weak = window.as_weak();
    work.on_search_menu(move |words| {
        let Some(window) = weak.upgrade() else { return };
        let work = window.global::<Work>();
        DESK.with_borrow_mut(|desk| desk.words = words.into());
        DESK.with_borrow(|desk| show(&window, desk, &work.get_menu(), &work.get_menu_for()));
    });
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_name_menu(move |id, words| {
        let Some(window) = weak.upgrade() else { return };
        let (work, app) = (window.global::<Work>(), window.global::<App>());
        let (menu, subject): (String, String) = (work.get_menu().into(), work.get_menu_for().into());
        let words = words.trim().to_string();
        if id != "search" && super::design::named(&window, &menu, &subject, &words) { return app.set_over(Over::None) }
        match (id.as_str(), menu.as_str()) {
            // Enter in the search field takes the first that fits.
            ("search", _) => {
                let first = DESK.with_borrow(|desk| list(desk, &menu, &subject).items.into_iter().find(|item| !item.heading && !item.line && !item.off));
                if let Some(first) = first {
                    work.invoke_pick(first.id);
                }
            }
            ("until", _) => match crate::work::rest::typed(&words, when::now()) {
                Some(until) => { app.set_over(Over::None); tell(Do::Snooze { chat: subject, until }); }
                None => work.set_menu_problem("Write a time like 2h, 3 days or 17:30.".into()),
            },
            ("rename", "rename") => {
                app.set_over(Over::None);
                tell(Do::Rename { chat: subject, title: words });
            }
            ("rename", _) => {
                app.set_over(Over::None);
                tell(Do::RenameFolder { id: subject, name: words });
            }
            ("worktree", _) => {
                let root = DESK.with_borrow(|desk| desk.panes.iter().find(|pane| pane.id == subject).map(|pane| pane.folder.clone()));
                app.set_over(Over::None);
                if let Some(root) = root {
                    tell(Do::Worktree { root, branch: words });
                }
            }
            ("branch", _) => switch(weak.clone(), subject, words, true, tell.clone()),
            _ => {}
        }
    });
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_pick(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let (work, app) = (window.global::<Work>(), window.global::<App>());
        let (menu, subject): (String, String) = (work.get_menu().into(), work.get_menu_for().into());
        let next = |name: &str| {
            DESK.with_borrow_mut(|desk| desk.words.clear());
            DESK.with_borrow(|desk| show(&window, desk, name, &subject));
        };
        // These lead to another list, in the same place.
        match (menu.as_str(), id.as_str()) {
            ("thread", "rename") => return next("rename"),
            ("thread", "move") => return next("move"),
            ("thread", "snooze") => return next("snooze"),
            ("project-row", "rename") => return next("rename-project"),
            ("where", "named") => return next("worktree"),
            ("branch", "name") => return next("new-branch"),
            ("add", "chats") => return next("add-chat"),
            ("add", "stash") => return next("stashed"),
            ("stashed", id) if id.starts_with("drop:") => {
                stash::take(&id[5..]);
                work.set_stashed(stash::all().len() as i32);
                return if stash::all().is_empty() { app.set_over(Over::None) } else { next("stashed") };
            }
            _ => {}
        }
        if menu == "branch" {
            let choosing = DESK.with_borrow(|desk| base_mode(desk, &subject));
            let git = DESK.with_borrow(|desk| desk.branches.get(&subject).cloned()).unwrap_or_default();
            let (create, branch) = match id.split_once(':') {
                Some(("new", branch)) => (true, branch.to_string()),
                Some((_, branch)) => (false, branch.to_string()),
                None => return,
            };
            let current = git["current"] == branch.as_str();
            let tree = git["worktrees"].as_array().into_iter().flatten().find(|tree| tree["branch"] == branch.as_str()).and_then(|tree| tree["path"].as_str().map(str::to_string));
            return match tree {
                _ if choosing => {
                    app.set_over(Over::None);
                    tell(Do::Base { root: subject, branch: (!current).then_some(branch) });
                }
                Some(path) if !create => {
                    app.set_over(Over::None);
                    tell(Do::Folder(path));
                }
                _ if current => app.set_over(Over::None),
                _ => switch(weak.clone(), subject, branch, create, tell.clone()),
            };
        }
        let id = id.to_string();
        if super::places::flips(&window, &menu, &subject, &id) { return }
        app.set_over(Over::None);
        if super::environments::pick(&window, &menu, &subject, &id) || super::bring::pick(&window, &menu, &id) || super::bots::pick(&window, &menu, &subject, &id) || super::settings::pick(&window, &menu, &subject, &id) || super::agents::choose(&window, &menu, &id) || super::plugins::pick(&window, &menu, &id) || super::assistant::pick(&window, &menu, &id) || super::canvas::pick(&window, &menu, &id) || super::phone::pick(&window, &menu, &subject, &id) || super::web::pick(&window, &menu, &subject, &id) || super::design::pick(&window, &menu, &subject, &id) || super::places::pick(&window, &menu, &subject, &id) || super::todo::pick(&window, &menu, &subject, &id) || super::github::pick(&window, &menu, &id) || super::files::pick(&window, &menu, &subject, &id) || super::side::pick(&window, &menu, &subject, &id) {
            return;
        }
        match (menu.as_str(), id.as_str()) {
            ("tab", "right" | "down") => tell(Do::MoveTab { tab: subject, down: id == "down" }),
            ("context", "sizes") => { let work = window.global::<Work>(); work.set_ask_model(work.get_ask_model() + 1); }
            ("context", "fresh") => {
                let chat = DESK.with_borrow(|desk| if subject.is_empty() || desk.front.pane == subject { desk.front.chat.clone() } else { String::new() });
                if !chat.is_empty() { tell(Do::Onward(chat)); }
            }
            ("tab", "keep") => tell(Do::KeepTab(subject)),
            ("tab", "close") => close(&window, vec![subject.clone()], Do::CloseTab(subject), &tell),
            ("tab", "others") => {
                let rest = DESK.with_borrow(|desk| desk.panes.iter().find(|pane| pane.tabs.iter().any(|tab| tab.id == subject)).map(|pane| pane.tabs.iter().map(|tab| tab.id.clone()).filter(|tab| *tab != subject).collect::<Vec<_>>()));
                close(&window, rest.unwrap_or_default(), Do::CloseOthers(subject), &tell);
            }
            ("thread", "beside") => tell(Do::OpenBeside(subject)),
            ("thread", "unpin") if app.get_ask_unpin() => {
                let tell = tell.clone();
                super::confirm(&window, super::Question { title: "Unpin this thread?".into(), action: "Unpin".into(), ..Default::default() }, move |_| tell(Do::Pin { chat: subject, pinned: false }));
            }
            ("thread", "delete") if app.get_ask_delete() => {
                let tell = tell.clone();
                let about = "Its history goes too. This can't be undone.".into();
                super::confirm(&window, super::Question { title: "Delete this thread?".into(), about, action: "Delete".into(), danger: true, ..Default::default() }, move |_| tell(Do::Delete(subject)));
            }
            ("thread", "pin" | "unpin") => tell(Do::Pin { chat: subject, pinned: id == "pin" }),
            ("thread", "archive") => tell(Do::Archive { chat: subject, archived: true }),
            ("thread", "delete") => tell(Do::Delete(subject)),
            ("thread", "settle") => tell(Do::Settle(subject)),
            ("thread", "back") => tell(Do::BringBack(subject)),
            ("snooze", at) => if let Some(until) = at.strip_prefix("at:").and_then(|at| at.parse().ok()) { tell(Do::Snooze { chat: subject, until }) },
            ("move", _) => tell(Do::Place { chat: subject, folder: Some(id) }),
            ("project-row", "new") => tell(Do::Start(subject)),
            ("project-row", "move") => super::moves::open(&window, &subject),
            ("project-row", "remove") => tell(Do::RemoveFolder(subject)),
            ("arrange", _) => match id.split_once(':') {
                Some(("group", value)) => tell(Do::Set("sidebarGroup".into(), value.into())),
                Some((_, value)) => tell(Do::Set("projectOrder".into(), value.into())),
                None => {}
            },
            ("project", "add") => pick_folder(tell.clone()),
            ("project", "none") => tell(Do::Draft("-".into())),
            ("project", _) => tell(Do::Draft(id.trim_start_matches("in:").into())),
            ("where", "here") => tell(Do::Set("newThreadWorkspace".into(), "local".into())),
            ("where", "apart") => tell(Do::Set("newThreadWorkspace".into(), "worktree".into())),
            ("mode", _) => tell(Do::PickMode { pane: subject, mode: id }),
            ("add", "files") => pick_files(subject, tell.clone()),
            ("add", "snapshot") => super::snapshot::open(&window),
            ("add", "commands") => {
                let pick = window.global::<super::Pick>();
                pick.set_asked(pick.get_asked().wrapping_add(1));
            }
            ("add-chat", _) => tell(Do::Context { pane: subject, chat: id }),
            ("stashed", _) => if let Some(text) = stash::take(&id) { work.set_stashed(stash::all().len() as i32); tell(Do::PutBack { pane: subject, text }) },
            ("later", _) => tell(Do::Later { pane: subject, at: id.parse().unwrap_or_default() }),
            ("running", _) => {
                app.set_page(Page::Work);
                tell(Do::Open(id));
            }
            _ => tracing::debug!(menu, id, "nothing to do"),
        }
    });

    // ── The model picker ────────────────────────────────────────────────────
    let weak = window.as_weak();
    work.on_show_models(move |shelf, words| {
        let Some(window) = weak.upgrade() else { return };
        DESK.with_borrow_mut(|desk| desk.picks = words.into());
        DESK.with_borrow(|desk| picker(&window.global::<Work>(), desk, Some(&shelf)));
    });
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_pick_model(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let locked = DESK.with_borrow(|desk| desk.lists.models.iter().any(|one| one.id == id.as_str() && !one.included));
        if locked {
            return window.global::<App>().invoke_open_web("/pricing".into());
        }
        let asked = window.global::<Work>().get_menu_for();
        if asked == super::bots::PICKS { return super::bots::choose_model(&window, &id) }
        if asked == super::design::PICKS { return super::design::choose_model(&window, &id) }
        if super::settings::choose_model(&window, &asked, &id) { return }
        tell(Do::PickModel { pane: window.global::<Work>().get_menu_for().into(), model: id.into() });
    });
    let tell = send.clone();
    work.on_star(move |id| tell(Do::Star(id.into())));
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_set_level(move |at| {
        let Some(pane) = weak.upgrade().map(|window| window.global::<Work>().get_menu_for().to_string()) else { return };
        let level = DESK.with_borrow(|desk| chosen_model(desk, &pane).map(|one| levels(one)).and_then(|all| all.get(at.max(0) as usize).cloned()));
        if let Some(effort) = level {
            if pane == super::design::PICKS { super::design::choose_effort(&effort); if let Some(window) = weak.upgrade() { DESK.with_borrow(|desk| picker(&window.global::<Work>(), desk, None)) } return }
            if weak.upgrade().is_some_and(|window| super::settings::tune(&window, &pane, "kodeReasoning", effort.as_str().into())) { return }
            tell(Do::PickEffort { pane, effort });
        }
    });
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_set_ultra(move |on| {
        if let Some(window) = weak.upgrade() {
            tell(Do::Ultra { pane: window.global::<Work>().get_menu_for().into(), on });
        }
    });
    let tell = send.clone();
    work.on_set_fast(move |on| tell(Do::Set("kodeFastMode".into(), on.into())));
    let (weak, tell) = (window.as_weak(), send.clone());
    work.on_set_window(move |at| {
        let Some(pane) = weak.upgrade().map(|window| window.global::<Work>().get_menu_for().to_string()) else { return };
        let size = DESK.with_borrow(|desk| chosen_model(desk, &pane).and_then(|one| one.sizes().get(at.max(0) as usize).copied()));
        if let Some(size) = size {
            if weak.upgrade().is_some_and(|window| super::settings::tune(&window, &pane, "kodeContextWindow", if size < crate::work::models::ALL { size.into() } else { serde_json::Value::Null })) { return }
            tell(Do::PickWindow { pane, size });
        }
    });
    let weak = window.as_weak();
    work.on_mend_agent(move || {
        let Some(window) = weak.upgrade() else { return };
        let (work, app) = (window.global::<Work>(), window.global::<App>());
        let trouble = DESK.with_borrow(|desk| desk.lists.troubles.iter().find(|one| one.agent == work.get_shelf().as_str()).cloned()).unwrap_or_default();
        if trouble.copies.is_empty() {
            return super::settings::open(&window, "providers");
        }
        app.invoke_copy(trouble.copies.into());
        app.set_notice("Copied. Run it in a terminal, then come back.".into());
    });
}

/// What the picker is for: a pane's composer, a bot, or a setting.
fn tuned(desk: &Desk, menu: &str) -> Option<Composer> {
    if menu == super::bots::PICKS { return Some(Composer { model_id: super::bots::model_id(), ..Composer::default() }) }
    if menu == super::design::PICKS { return Some(super::design::tuned(desk)) }
    super::settings::tuned(menu).or_else(|| desk.panes.iter().find(|one| one.id == menu).map(|one| one.composer.clone()))
}

fn chosen_model<'a>(desk: &'a Desk, menu: &str) -> Option<&'a Choice> {
    let id = tuned(desk, menu)?.model_id;
    desk.lists.models.iter().find(|one| one.is(&id))
}

/// The stops of the slider, from "off" to the highest.
fn levels(one: &Choice) -> Vec<String> {
    one.can_disable.then(|| "off".to_string()).into_iter().chain(one.efforts.iter().cloned()).collect()
}

const LABS: [&str; 12] = ["kontinue", "claude", "openai", "google", "xai", "deepseek", "moonshotai", "zai", "alibaba", "minimax", "mistral", "perplexity"];
const TIERS: [(&str, &str); 5] = [("light", "Light"), ("standard", "Standard"), ("frontier", "Frontier"), ("ultra", "Ultra"), ("", "Other")];
const OURS: &str = "kode";

/// "1.5×", "12×"
fn times(uses: f64) -> String {
    if uses < 10.0 { format!("{uses:.1}×").replace(".0×", "×") } else { format!("{uses:.0}×") }
}

/// Fills the picker. `view` is a shelf, "*" for the starred, "" for the one
/// the chosen model is on, None to stay where it is.
pub fn picker(work: &Work, desk: &Desk, view: Option<&str>) {
    let pane = work.get_menu_for().to_string();
    let now = tuned(desk, &pane).unwrap_or_default();
    let shelf_of = |one: &Choice| if one.agent.is_empty() { OURS.to_string() } else { one.agent.clone() };
    let mut ordered: Vec<&Choice> = desk.lists.models.iter().collect();
    // Ours first, the lightest on top; agents keep the order of your list.
    let lab = |one: &Choice| LABS.iter().position(|lab| *lab == one.logo).unwrap_or(LABS.len());
    let tier = |one: &Choice| TIERS.iter().position(|(tier, _)| *tier == one.tier).unwrap_or(TIERS.len() - 1);
    ordered.sort_by_key(|one| if one.agent.is_empty() { (0, tier(one), lab(one)) } else { (1, 0, 0) });
    let mut shelves: Vec<Shelf> = Vec::new();
    for one in &ordered {
        let id = shelf_of(one);
        if !shelves.iter().any(|shelf| shelf.id == id.as_str()) {
            let (logo, name) = if one.agent.is_empty() { ("kontinue", "Kode") } else { (one.logo.as_str(), one.group.as_str()) };
            shelves.push(Shelf { id: id.into(), logo: logo.into(), name: name.into() });
        }
    }
    let home = || desk.lists.models.iter().find(|one| one.is(&now.model_id)).map(shelf_of).or(shelves.first().map(|one| one.id.to_string())).unwrap_or(OURS.into());
    let view = match view {
        Some("") => home(),
        Some(view) => view.to_string(),
        // Opened before the agents were found, it goes to the right one once they are.
        None => Some(work.get_shelf().to_string()).filter(|view| view == "*" || shelves.iter().any(|shelf| shelf.id == view.as_str())).unwrap_or_else(home),
    };
    let words = desk.picks.trim();
    let starred = |id: &str| desk.lists.starred.iter().any(|one| one == id);
    let mut keys = 0;
    let mut rows: Vec<PickRow> = Vec::new();
    let mut add = |rows: &mut Vec<PickRow>, one: &Choice, logo: bool| {
        // ⌘1 to ⌘9 choose the first ones that can run.
        let able = one.issue.is_empty();
        keys += usize::from(able);
        let note = match one {
            _ if !one.agent.is_empty() => String::new(),
            one if !one.included => one.needs.clone(),
            one => one.uses.map(times).unwrap_or_default(),
        };
        rows.push(PickRow {
            id: one.id.as_str().into(),
            name: one.name.strip_prefix("Claude ").unwrap_or(&one.name).into(),
            logo: if logo { one.logo.as_str().into() } else { "".into() },
            about: if able { one.about.as_str().into() } else { one.issue.as_str().into() },
            note: super::capital(&note).into(),
            keys: if able && keys <= 9 { format!("{}{keys}", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl " }).into() } else { "".into() },
            locked: !one.included,
            off: !able,
            starred: starred(&one.id),
            chosen: one.is(&now.model_id),
            ..PickRow::default()
        });
    };
    let mut older = 0;
    if words.is_empty() && view != "*" {
        let mine: Vec<&Choice> = ordered.iter().filter(|one| shelf_of(one) == view).copied().collect();
        if view == OURS {
            for (at, (_, label)) in TIERS.iter().enumerate() {
                let group: Vec<_> = mine.iter().filter(|one| tier(one) == at).collect();
                if !group.is_empty() {
                    rows.push(PickRow { heading: (*label).into(), ..PickRow::default() });
                }
                group.into_iter().for_each(|one| add(&mut rows, one, true));
            }
        } else {
            older = mine.iter().filter(|one| one.older).count();
            // The chosen one is never hidden.
            let all = work.get_all_ages() || mine.iter().any(|one| one.older && one.is(&now.model_id));
            let mut current: Vec<_> = mine.iter().filter(|one| !one.older).collect();
            current.sort_by_key(|one| one.issue.is_empty());
            current.into_iter().chain(mine.iter().filter(|one| one.older && all)).for_each(|one| add(&mut rows, one, false));
        }
    } else {
        for shelf in &shelves {
            let fits = |one: &&&Choice| shelf_of(one) == shelf.id.as_str() && if words.is_empty() { starred(&one.id) } else { has(&format!("{} {} {} {}", one.name, shelf.name, one.logo, one.id), words) };
            let group: Vec<_> = ordered.iter().filter(fits).collect();
            if !group.is_empty() {
                rows.push(PickRow { heading: shelf.name.clone(), ..PickRow::default() });
            }
            group.into_iter().for_each(|one| add(&mut rows, one, false));
        }
    }
    let trouble = desk.lists.troubles.iter().find(|one| one.agent == view && words.is_empty()).cloned().unwrap_or_default();
    work.set_trouble(trouble.said.into());
    work.set_trouble_action(trouble.action.into());
    work.set_shelves(super::kept(work.get_shelves(), shelves));
    work.set_shelf(view.into());
    work.set_pick_search(!words.is_empty());
    work.set_older(older as i32);
    work.set_picks(super::kept(work.get_picks(), rows));

    let one = chosen_model(desk, &pane);
    let stops = one.map(levels).unwrap_or_default();
    let level = one.and_then(|one| one.level(&now.asked));
    let sizes = one.map(Choice::sizes).unwrap_or_default();
    let size = one.and_then(|one| one.size(now.window));
    work.set_level(level.as_ref().and_then(|level| stops.iter().position(|stop| stop == level)).unwrap_or(0) as i32);
    // A bot keeps only which model it is; how hard it thinks is set in its thread.
    work.set_level_name(if !super::settings::tunes(&pane) { "".into() } else { level.as_deref().map_or("Default", effort_name).into() });
    work.set_levels(super::kept(work.get_levels(), stops.iter().map(|stop| effort_name(stop).into())));
    work.set_level_note(if one.is_some() && super::settings::tunes(&pane) { match one { Some(one) if one.guess_effort => "It says which levels it has once it has answered.", _ => "It decides for itself how much to think." }.into() } else { "".into() });
    let fixed = one.and_then(|one| one.window).filter(|_| sizes.len() < 2).map(|size| format!("Up to {}", sizes_name(size)));
    work.set_window_note(fixed.unwrap_or_default().into());
    work.set_pick_name(one.map(|one| one.name.clone()).unwrap_or_default().into());
    work.set_ultra(now.ultra);
    work.set_can_ultra(!pane.starts_with(super::settings::PICKS));
    work.set_can_fast(one.is_some_and(|one| one.fast) && !pane.starts_with(super::settings::PICKS));
    work.set_fast(desk.lists.fast);
    work.set_window(sizes.iter().position(|one| Some(*one) == size).unwrap_or(0) as i32);
    work.set_windows(super::kept(work.get_windows(), sizes.iter().map(|size| sizes_name(*size).into())));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_is_said_shortly() {
        assert_eq!([times(0.4), times(1.0), times(2.54), times(12.3)], ["0.4×", "1×", "2.5×", "12×"]);
    }

    #[test]
    fn a_folder_off_git_has_no_branches() {
        let mut desk = Desk::default();
        desk.branches.insert("/x".into(), serde_json::json!({ "isRepo": false }));
        assert!(branches(&desk, "/x").items[0].off);
        desk.branches.insert("/x".into(), serde_json::json!({ "isRepo": true, "current": "main", "branches": ["main", "fix"], "worktrees": [{ "branch": "fix", "path": "/y" }], "uncommitted": 2 }));
        let list = branches(&desk, "/x");
        assert_eq!((list.items[1].about.as_str(), list.items[2].about.as_str()), ("Uncommitted: 2 files", "In a worktree, opens that folder"));
        desk.words = "new one".into();
        assert!(branches(&desk, "/x").items.last().unwrap().label.contains("new one"));
    }
}
