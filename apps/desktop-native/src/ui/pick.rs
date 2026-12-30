// The lists above a message box: `/` for commands and skills, `@` for files.
// The box says what is in it on every edit and move of the caret.

use std::cell::RefCell;

use kontinue_ui::{Pick, PickLine, PickedChip, Placed};
use slint::{ComponentHandle, ModelRc, SharedString};

use super::work::DESK;
use super::{MainWindow, model};
use crate::composer::slash::{self, Entry, Kind};
use crate::composer::{self, Asked, lines, mentions, stash};
use crate::work::Do;
use crate::work::view::PaneView;

const ROW: f32 = 32.0;
const HEADING: f32 = 28.0;
const GAP: f32 = 4.0;

enum Choice { Slash(Entry), File(mentions::Entry) }

#[derive(Default)]
struct Open { asked: Option<Asked>, choices: Vec<Choice> }

thread_local!(static OPEN: RefCell<Open> = RefCell::default());

pub fn chip(entry: &Entry) -> PickedChip {
    PickedChip { title: slash::title(entry).into(), about: entry.about.as_str().into(), skill: entry.kind == Kind::Skill }
}

fn hide(window: &MainWindow) {
    OPEN.take();
    let pick = window.global::<Pick>();
    if !pick.get_owner().is_empty() {
        pick.set_owner(SharedString::default());
        pick.set_lines(ModelRc::default());
    }
}

fn of_pane<T>(owner: &str, read: impl FnOnce(&PaneView) -> T) -> Option<T> {
    DESK.with_borrow(|desk| desk.panes.iter().find(|pane| pane.id == owner).map(read))
}

fn look(window: &MainWindow, owner: &str, text: &str, caret: usize) {
    let pick = window.global::<Pick>();
    let Some(now) = composer::asked(text, caret) else {
        if pick.get_owner() == owner { hide(window); }
        return;
    };
    let same = pick.get_owner() == owner && OPEN.with_borrow(|open| open.asked.as_ref().is_some_and(|was| was.words == now.words && was.mention == now.mention));
    // What there is to choose from may have changed since the list last opened.
    if !now.mention && pick.get_owner() != owner { super::files::tell(Do::Guides(owner.into())); }
    if !same { pick.set_active(0); }
    OPEN.with_borrow_mut(|open| open.asked = Some(now));
    fill(window, owner);
}

fn fill(window: &MainWindow, owner: &str) {
    let Some(now) = OPEN.with_borrow(|open| open.asked.clone()) else { return };
    let mut rows = Vec::new();
    let mut tall = 0.0;
    let mut choices = Vec::new();
    let folder = mentions::folder(&now.words);
    if now.mention {
        let root = of_pane(owner, |pane| pane.folder.clone()).unwrap_or_default();
        let files = if root.is_empty() { None } else { super::quick::of(window, &root, again) };
        for one in files.map(|files| mentions::entries(&files, &now.words)).unwrap_or_default() {
            rows.push(PickLine { name: one.name.as_str().into(), about: if one.parent == folder { SharedString::default() } else { one.parent.as_str().into() }, folder: one.folder, y: tall, ..PickLine::default() });
            tall += ROW;
            choices.push(Choice::File(one));
        }
    } else if now.at == 0 {
        // Commands and skills only count at the start of a message.
        let all = of_pane(owner, |pane| pane.composer.slash.clone()).unwrap_or_default();
        let found = slash::matching(&all, &now.words);
        for (kind, label) in [(Kind::Command, "Commands"), (Kind::Skill, "Skills")] {
            for (at, one) in found.iter().filter(|one| one.kind == kind).enumerate() {
                let heading = if at == 0 { label } else { "" };
                if at == 0 { tall += HEADING + if rows.is_empty() { 0.0 } else { GAP }; }
                rows.push(PickLine { heading: heading.into(), name: format!("/{}", one.name).into(), about: one.about.lines().next().unwrap_or_default().into(), tag: one.tag.as_str().into(), y: tall, folder: false });
                tall += ROW;
                choices.push(Choice::Slash((*one).clone()));
            }
        }
    }
    let pick = window.global::<Pick>();
    if rows.is_empty() {
        // Typing a path like " /usr" shouldn't open an empty box. The words are
        // kept: files may still come.
        pick.set_owner(SharedString::default());
        pick.set_lines(ModelRc::default());
        OPEN.with_borrow_mut(|open| open.choices.clear());
        WAITING.with_borrow_mut(|waiting| *waiting = owner.into());
        return;
    }
    pick.set_mention(now.mention);
    pick.set_folder(if folder.is_empty() { SharedString::default() } else { format!("{folder}/").into() });
    pick.set_tall(tall);
    pick.set_active(pick.get_active().clamp(0, rows.len() as i32 - 1));
    pick.set_lines(model(rows));
    pick.set_owner(owner.into());
    OPEN.with_borrow_mut(|open| open.choices = choices);
}

thread_local!(static WAITING: RefCell<String> = RefCell::default());

/// What the open list shows may be different now.
pub fn again(window: &MainWindow) {
    let owner = window.global::<Pick>().get_owner().to_string();
    let owner = if owner.is_empty() { WAITING.with_borrow(Clone::clone) } else { owner };
    if OPEN.with_borrow(|open| open.asked.is_none()) { return }
    // Drawn while the panes are being changed, so it waits for that to end.
    let weak = window.as_weak();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || if let Some(window) = weak.upgrade() {
        if of_pane(&owner, |_| ()).is_some() { fill(&window, &owner) } else { hide(&window) }
    });
}

fn placed(text: String, caret: usize) -> Placed { Placed { text: text.into(), anchor: caret as i32, cursor: caret as i32 } }

/// Puts the chosen one in: a command as a chip, a file beside the message, a
/// folder as the place to look next.
fn choose(window: &MainWindow, owner: &str, text: &str, at: usize) -> Placed {
    let same = || placed(text.into(), text.len());
    let (asked, chosen) = OPEN.with_borrow_mut(|open| (open.asked.clone(), (at < open.choices.len()).then(|| open.choices.swap_remove(at))));
    let (Some(asked), Some(chosen)) = (asked, chosen) else { return same() };
    let end = asked.at + 1 + asked.words.len();
    let (Some(before), Some(after)) = (text.get(..asked.at), text.get(end..)) else { return same() };
    if let Choice::File(one) = &chosen && one.folder {
        let words = format!("{}/", one.path);
        let caret = asked.at + 1 + words.len();
        let text = format!("{before}@{words}{after}");
        look(window, owner, &text, caret);
        return placed(text, caret);
    }
    hide(window);
    match chosen {
        Choice::File(one) => {
            super::files::tell(Do::Mention { pane: owner.into(), path: one.path });
            placed(format!("{before}{after}"), before.len())
        }
        Choice::Slash(entry) => {
            super::files::tell(Do::Chip { pane: owner.into(), entry });
            placed(format!("{before}{}", after.strip_prefix(' ').unwrap_or(after)), before.len())
        }
    }
}

pub fn wire(window: &MainWindow) {
    let pick = window.global::<Pick>();
    let weak = window.as_weak();
    pick.on_look(move |owner, text, caret| if let Some(window) = weak.upgrade() { look(&window, &owner, &text, caret.max(0) as usize) });
    let weak = window.as_weak();
    pick.on_choose(move |owner, text, at| match weak.upgrade() {
        Some(window) => choose(&window, &owner, &text, at.max(0) as usize),
        None => Placed::default(),
    });
    let weak = window.as_weak();
    pick.on_shut(move |text, caret| {
        // Opened from the + menu and left untouched: its "/ " goes again.
        let untouched = OPEN.with_borrow(|open| open.asked.as_ref().is_some_and(|one| !one.mention && one.at == 0 && one.words.is_empty()));
        if let Some(window) = weak.upgrade() { hide(&window); }
        match text.strip_prefix("/ ").filter(|_| untouched) {
            Some(rest) => placed(rest.into(), 0),
            None => placed(text.into(), caret.max(0) as usize),
        }
    });
    pick.on_new_line(|text, anchor, cursor| {
        let (from, to) = (anchor.min(cursor).max(0) as usize, anchor.max(cursor).max(0) as usize);
        match lines::go_on(&text, from, to) {
            Some(edit) => placed(format!("{}{}{}", &text[..edit.from], edit.insert, &text[edit.to..]), edit.caret),
            None => Placed { anchor: -1, ..Placed::default() },
        }
    });
    let count = {
        let weak = window.as_weak();
        move || if let Some(window) = weak.upgrade() { window.global::<super::Work>().set_stashed(stash::all().len() as i32) }
    };
    count();
    pick.on_stash(move |text| { stash::keep(&text); count(); });
    pick.on_unchip(|owner| super::files::tell(Do::Unchip(owner.into())));
}
