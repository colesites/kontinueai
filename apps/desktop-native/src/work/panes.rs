// The panes of Workspaces: the window can be split right and down, and every
// pane has its own tabs. A thread or file you only looked at is a preview the
// next one replaces; sending, editing or double-clicking its tab keeps it.
//
// Plain data, saved the way every version of the desktop app reads it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

pub const KEY: &str = "kontinue.kode.panes";
pub const DRAFT: &str = "draft";
const MAX_THREADS: usize = 16;
const MAX_CLOSED: usize = 20;
const MIN_SHARE: f64 = 0.15;
/// What the thread keeps when a phone opens beside it.
const PHONE: f64 = 0.62;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", rename_all_fields = "camelCase")]
pub enum Tab {
    Thread { chat_id: String, #[serde(default)] kept: bool },
    Draft { project_id: Option<String> },
    File { root: String, path: String, #[serde(default)] kept: bool },
    Diff { path: Option<String> },
    Browser { initial_url: Option<String>, url: Option<String> },
    /// Your designs, or the one that is open. There is one canvas.
    Design {},
    /// A phone: a simulator, an emulator or a real one.
    Phone { device: Option<String> },
    Terminal { root: Option<String>, name: String, #[serde(default)] command: Option<String>, #[serde(default)] logo: Option<String> },
    /// From a version that knows more kinds.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir { Row, Column }

/// Where in a pane a tab is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side { Among, Left, Right, Top, Bottom }

/// A pane, or two halves with the divider `at` a share of the space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Layout {
    Pane(String),
    Split { id: String, dir: Dir, at: f64, a: Box<Layout>, b: Box<Layout> },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pane {
    pub tabs: Vec<String>,
    pub active: Option<String>,
    /// The thread or draft it holds, even behind another tab.
    pub chat: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Closed { id: String, info: Tab }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panes {
    pub layout: Layout,
    pub panes: BTreeMap<String, Pane>,
    pub focused: String,
    pub tabs: BTreeMap<String, Tab>,
    #[serde(default)]
    pub closed: Vec<Closed>,
    /// The pane whose thread you were in last.
    #[serde(skip)]
    spoke: String,
    /// The pane that has all the space for now; the others wait behind it.
    #[serde(skip)]
    wide: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

pub fn thread_tab(chat: &str) -> String { format!("thread:{chat}") }
pub const DIFF: &str = "diff";
pub const DESIGN: &str = "design";
pub fn file_tab(root: &str, path: &str) -> String { format!("file:{root}/{path}") }
fn is_chat(id: &str) -> bool { id == DRAFT || id.starts_with("thread:") }

pub fn new_id(kind: &str) -> String {
    static MADE: AtomicU32 = AtomicU32::new(0);
    format!("{kind}-{:x}-{}", crate::when::now() as u64, MADE.fetch_add(1, Ordering::Relaxed))
}

impl Layout {
    pub fn leaves(&self) -> Vec<&str> {
        match self {
            Self::Pane(id) => vec![id],
            Self::Split { a, b, .. } => a.leaves().into_iter().chain(b.leaves()).collect(),
        }
    }

    fn without(&self, pane: &str) -> Option<Self> {
        match self {
            Self::Pane(id) => (id != pane).then(|| self.clone()),
            Self::Split { id, dir, at, a, b } => match (a.without(pane), b.without(pane)) {
                (None, rest) | (rest, None) => rest,
                (Some(a), Some(b)) => Some(Self::Split { id: id.clone(), dir: *dir, at: *at, a: a.into(), b: b.into() }),
            },
        }
    }

    fn split_at(&mut self, pane: &str, way: Dir, added: &str, before: bool) {
        match self {
            Self::Pane(id) if id == pane => {
                let (old, new) = (Self::Pane(id.clone()), Self::Pane(added.into()));
                let (a, b) = if before { (new, old) } else { (old, new) };
                *self = Self::Split { id: new_id("split"), dir: way, at: 0.5, a: a.into(), b: b.into() };
            }
            Self::Pane(_) => {}
            Self::Split { a, b, .. } => {
                a.split_at(pane, way, added, before);
                b.split_at(pane, way, added, before);
            }
        }
    }

    /// How much the pane before `pane` keeps, where the two are the halves of a split.
    fn share(&mut self, pane: &str, kept: f64) {
        let Self::Split { at, a, b, .. } = self else { return };
        if **b == Self::Pane(pane.into()) { *at = kept; } else { a.share(pane, kept); b.share(pane, kept); }
    }

    /// How many panes sit next to each other along one direction.
    fn across(&self, way: Dir) -> f64 {
        match self {
            Self::Pane(_) => 1.0,
            Self::Split { dir, a, b, .. } => {
                let (a, b) = (a.across(way), b.across(way));
                if *dir == way { a + b } else { a.max(b) }
            }
        }
    }

    /// Where each pane goes, as shares of the whole. `min` is the smallest
    /// usable share: a narrower window takes the space from the bigger side.
    pub fn place(&self, space: Rect, min: (f64, f64), out: &mut Vec<(String, Rect)>) {
        let (dir, a, b) = match self {
            Self::Pane(id) => return out.push((id.clone(), space)),
            Self::Split { dir, a, b, .. } => (*dir, a, b),
        };
        let Self::Split { at, .. } = self else { return };
        let row = dir == Dir::Row;
        let (size, least) = if row { (space.w, min.0) } else { (space.h, min.1) };
        let (need_a, need_b) = (a.across(dir) * least / size, b.across(dir) * least / size);
        let at = if need_a + need_b >= 1.0 { need_a / (need_a + need_b) } else { at.max(need_a).min(1.0 - need_b) };
        let (first, second) = if row {
            (Rect { w: space.w * at, ..space }, Rect { x: space.x + space.w * at, w: space.w * (1.0 - at), ..space })
        } else {
            (Rect { h: space.h * at, ..space }, Rect { y: space.y + space.h * at, h: space.h * (1.0 - at), ..space })
        };
        a.place(first, min, out);
        b.place(second, min, out);
    }

    /// Moves the divider before `pane` by a share of the whole window.
    fn nudge(&mut self, pane: &str, way: Dir, by: f64, size: f64) -> bool {
        let Self::Split { dir, at, a, b, .. } = self else { return false };
        let (in_a, in_b) = if *dir == way { (size * *at, size * (1.0 - *at)) } else { (size, size) };
        if a.nudge(pane, way, by, in_a) || b.nudge(pane, way, by, in_b) {
            return true;
        }
        // The divider before a pane belongs to the closest split it is second in.
        if *dir != way || !b.leaves().contains(&pane) {
            return false;
        }
        *at = (*at + by / size).clamp(MIN_SHARE, 1.0 - MIN_SHARE);
        true
    }
}

impl Default for Panes {
    fn default() -> Self {
        let main = Pane { tabs: vec![DRAFT.into()], active: Some(DRAFT.into()), chat: Some(DRAFT.into()) };
        Self {
            layout: Layout::Pane("main".into()),
            panes: [("main".into(), main)].into(),
            focused: "main".into(),
            tabs: [(DRAFT.into(), Tab::Draft { project_id: None })].into(),
            closed: Vec::new(),
            spoke: String::new(),
            wide: None,
        }
    }
}

impl Panes {
    pub fn pane_of(&self, tab: &str) -> Option<String> {
        self.panes.iter().find(|(_, pane)| pane.tabs.iter().any(|one| one == tab)).map(|(id, _)| id.clone())
    }

    fn pane(&mut self, id: &str) -> &mut Pane {
        self.panes.entry(id.into()).or_default()
    }

    pub fn active(&self, pane: &str) -> Option<&Tab> {
        self.tabs.get(self.panes.get(pane)?.active.as_ref()?)
    }

    /// The thread a pane holds.
    pub fn chat_in(&self, pane: &str) -> Option<&str> {
        self.panes.get(pane)?.chat.as_deref()?.strip_prefix("thread:")
    }

    /// The thread a pane belongs to: its own, or beside a page or a terminal on
    /// its own the one you were in last.
    pub fn thread_of(&self, pane: &str) -> Option<&str> {
        self.chat_in(pane).or_else(|| self.chat_in(&self.spoke)).or_else(|| self.layout.leaves().into_iter().find_map(|pane| self.chat_in(pane)))
    }

    pub fn draft_project(&self) -> Option<&str> {
        match self.tabs.get(DRAFT) {
            Some(Tab::Draft { project_id }) => project_id.as_deref(),
            _ => None,
        }
    }

    pub fn activate(&mut self, tab: &str) {
        let Some(id) = self.pane_of(tab) else { return };
        let pane = self.pane(&id);
        pane.active = Some(tab.into());
        if is_chat(tab) {
            pane.chat = Some(tab.into());
        }
        self.focus(&id);
    }

    /// Takes a tab out of its pane, moving on to its neighbour. The pane stays.
    fn take_out(&mut self, tab: &str) {
        let Some(id) = self.pane_of(tab) else { return };
        let pane = self.pane(&id);
        let at = pane.tabs.iter().position(|one| one == tab).unwrap_or_default();
        pane.tabs.remove(at);
        if pane.active.as_deref() == Some(tab) {
            pane.active = pane.tabs.get(at).or(at.checked_sub(1).and_then(|before| pane.tabs.get(before))).cloned();
        }
        let front = pane.active.clone().filter(|id| is_chat(id));
        if front.is_some() || pane.chat.as_deref() == Some(tab) {
            pane.chat = front.or_else(|| pane.tabs.iter().rfind(|id| is_chat(id)).cloned());
        }
    }

    /// Panes with nothing left close; the last one shows a new thread.
    fn tidy(&mut self) {
        let ids: Vec<String> = self.layout.leaves().into_iter().map(str::to_string).collect();
        for id in ids {
            if !self.pane(&id).tabs.is_empty() {
                continue;
            }
            match self.layout.without(&id) {
                None => {
                    self.panes.insert(id, Pane { tabs: vec![DRAFT.into()], active: Some(DRAFT.into()), chat: Some(DRAFT.into()) });
                    self.tabs.entry(DRAFT.into()).or_insert(Tab::Draft { project_id: None });
                }
                Some(layout) => {
                    self.panes.remove(&id);
                    if self.focused == id {
                        self.focused = layout.leaves()[0].into();
                    }
                    self.layout = layout;
                }
            }
        }
    }

    /// Adds a tab at the end of a pane, or shows it if it is open.
    pub fn show(&mut self, id: &str, info: Tab, pane: Option<&str>) {
        self.tabs.insert(id.into(), info);
        if self.pane_of(id).is_none() {
            let target = pane.filter(|pane| self.panes.contains_key(*pane)).unwrap_or(&self.focused).to_string();
            self.pane(&target).tabs.push(id.into());
        }
        self.activate(id);
    }

    fn replace(&mut self, old: &str, new: &str, info: Tab) {
        let Some(pane) = self.pane_of(old) else { return };
        self.tabs.remove(old);
        self.tabs.insert(new.into(), info);
        let pane = self.pane(&pane);
        let swap = |tab: &mut String| if tab == old { *tab = new.into() };
        pane.tabs.iter_mut().for_each(swap);
        pane.active.iter_mut().for_each(swap);
        pane.chat.iter_mut().for_each(swap);
    }

    /// Opens a thread: where it is, else in place of the focused pane's preview or draft.
    pub fn show_thread(&mut self, chat: &str, busy: impl Fn(&str) -> bool) {
        let id = thread_tab(chat);
        if self.pane_of(&id).is_some() {
            return self.activate(&id);
        }
        let open = &self.panes[&self.focused].tabs;
        let preview = |tab: &&String| matches!(self.tabs.get(*tab), Some(Tab::Thread { chat_id, kept: false }) if !busy(chat_id));
        let old = open.iter().find(|tab| *tab == DRAFT).or_else(|| open.iter().find(preview)).cloned();
        let info = Tab::Thread { chat_id: chat.into(), kept: false };
        if let Some(old) = old {
            self.replace(&old, &id, info);
            return self.activate(&id);
        }
        self.show(&id, info, None);
        let threads: Vec<&String> = self.panes[&self.focused].tabs.iter().filter(|tab| tab.starts_with("thread:")).collect();
        if threads.len() > MAX_THREADS {
            let oldest = threads.into_iter().find(|tab| **tab != id && !busy(&tab[7..])).cloned();
            if let Some(oldest) = oldest {
                self.close(&oldest, false, None);
            }
        }
    }

    /// Opens a file: where it is, else in place of the one you only looked at.
    pub fn show_file(&mut self, root: &str, path: &str, kept: bool) {
        let id = file_tab(root, path);
        if self.pane_of(&id).is_some() {
            if kept {
                self.keep(&id);
            }
            return self.activate(&id);
        }
        let info = Tab::File { root: root.into(), path: path.into(), kept };
        let preview = self.panes[&self.focused].tabs.iter().find(|tab| matches!(self.tabs.get(*tab), Some(Tab::File { kept: false, .. }))).cloned();
        match preview {
            Some(old) => {
                self.replace(&old, &id, info);
                self.activate(&id);
            }
            None => self.show(&id, info, None),
        }
    }

    /// One tab shows all changes; asking for a file goes to it there.
    pub fn show_diff(&mut self, path: Option<String>) {
        let info = Tab::Diff { path };
        if self.pane_of(DIFF).is_some() {
            self.tabs.insert(DIFF.into(), info);
            return self.activate(DIFF);
        }
        self.show(DIFF, info, None);
    }

    /// Open files follow when they, or a folder above them, get another name.
    pub fn rename_files(&mut self, root: &str, from: &str, to: &str) {
        let moved: Vec<(String, String, bool)> = self.tabs.iter().filter_map(|(id, tab)| {
            let Tab::File { root: place, path, kept } = tab else { return None };
            let rest = path.strip_prefix(from).filter(|rest| place == root && (rest.is_empty() || rest.starts_with('/')))?;
            Some((id.clone(), format!("{to}{rest}"), *kept))
        }).collect();
        for (old, path, kept) in moved {
            self.replace(&old, &file_tab(root, &path), Tab::File { root: root.into(), path, kept });
        }
    }

    /// The new thread was sent and is now a real one: same tab, focus left alone.
    pub fn adopt(&mut self, chat: &str) {
        let id = thread_tab(chat);
        if !self.tabs.contains_key(&id) {
            self.replace(DRAFT, &id, Tab::Thread { chat_id: chat.into(), kept: true });
        }
    }

    pub fn show_beside(&mut self, id: &str, info: Tab) {
        let from = self.focused.clone();
        if self.pane_of(id).is_some_and(|pane| pane != from) {
            return self.activate(id);
        }
        self.show(id, info, None);
        self.split_with(&from, Dir::Row, id, false);
    }

    /// Beside what you are in: with the other pages, else in another pane, else in a new half.
    pub fn show_near(&mut self, id: &str, info: Tab) {
        let from = self.focused.clone();
        let pages = self.panes.iter().find(|(pane, one)| **pane != from && one.tabs.iter().any(|tab| matches!(self.tabs.get(tab), Some(Tab::Browser { .. } | Tab::Phone { .. })))).map(|(pane, _)| pane.clone());
        let other = pages.or_else(|| self.layout.leaves().into_iter().rfind(|pane| **pane != from).map(Into::into));
        match other {
            Some(pane) => self.show(id, info, Some(&pane)),
            None => self.show_beside(id, info),
        }
    }

    /// The same for a phone, which needs less room than a page.
    pub fn show_phone(&mut self, id: &str, info: Tab) {
        let before = self.panes.len();
        self.show_near(id, info);
        if self.panes.len() > before && let Some(pane) = self.pane_of(id) { self.layout.share(&pane, PHONE); }
    }

    /// You let go of a tab over a pane: among its tabs, before the one at `at`,
    /// or in a new half of it.
    pub fn drop_tab(&mut self, tab: &str, pane: &str, side: Side, at: Option<usize>) {
        if !self.tabs.contains_key(tab) || !self.panes.contains_key(pane) { return }
        let (way, before) = match side {
            Side::Left => (Dir::Row, true),
            Side::Right => (Dir::Row, false),
            Side::Top => (Dir::Column, true),
            Side::Bottom => (Dir::Column, false),
            Side::Among => {
                let from = self.pane_of(tab);
                let was = self.panes[pane].tabs.iter().position(|one| one == tab);
                let mut to = at.unwrap_or(usize::MAX);
                // Its own place is gone once it is lifted out.
                if was.is_some_and(|was| was < to) { to -= 1; }
                if from.as_deref() == Some(pane) {
                    self.pane(pane).tabs.retain(|one| one != tab);
                } else {
                    self.take_out(tab);
                }
                let tabs = &mut self.pane(pane).tabs;
                tabs.insert(to.min(tabs.len()), tab.into());
                self.activate(tab);
                return self.tidy();
            }
        };
        self.split_with(pane, way, tab, before);
    }

    pub fn show_draft(&mut self, project: Option<&str>) {
        self.show(DRAFT, Tab::Draft { project_id: project.map(Into::into) }, None);
    }

    /// `project` is where a new thread starts when the last tab goes.
    pub fn close(&mut self, tab: &str, remember: bool, project: Option<&str>) {
        if self.pane_of(tab).is_none() {
            return;
        }
        self.take_out(tab);
        let Some(info) = self.tabs.remove(tab) else { return };
        if remember && !matches!(info, Tab::Draft { .. }) {
            self.closed.push(Closed { id: tab.into(), info });
            let extra = self.closed.len().saturating_sub(MAX_CLOSED);
            self.closed.drain(..extra);
        }
        let had = self.tabs.contains_key(DRAFT);
        self.tidy();
        if !had && let Some(Tab::Draft { project_id }) = self.tabs.get_mut(DRAFT) {
            *project_id = project.map(Into::into);
        }
    }

    /// Brings back the last closed tab. `usable` leaves out deleted threads.
    pub fn reopen(&mut self, usable: impl Fn(&Tab) -> bool) {
        let Some(at) = self.closed.iter().rposition(|gone| !self.tabs.contains_key(&gone.id) && usable(&gone.info)) else { return };
        let Closed { id, info } = self.closed.swap_remove(at);
        self.closed.truncate(at);
        self.show(&id, info, None);
        self.keep(&id);
    }

    pub fn focus(&mut self, pane: &str) {
        if let Some(one) = self.panes.get(pane) {
            if one.chat.is_some() { self.spoke = pane.into(); }
            self.focused = pane.into();
            // Going anywhere else brings the others back.
            if self.wide.as_deref() != Some(pane) { self.wide = None; }
        }
    }

    /// Gives a pane all the space, or puts it back beside the others.
    pub fn widen(&mut self, pane: &str) {
        let on = self.wide.as_deref() != Some(pane);
        self.focus(pane);
        self.wide = (on && self.panes.len() > 1 && self.panes.contains_key(pane)).then(|| pane.into());
    }

    pub fn is_wide(&self, pane: &str) -> bool { self.wide.as_deref() == Some(pane) }

    /// Splits a pane and puts `tab` in the new half.
    pub fn split_with(&mut self, pane: &str, way: Dir, tab: &str, before: bool) {
        let Some(from) = self.pane_of(tab) else { return };
        if self.panes.get(pane).is_none_or(|one| from == pane && one.tabs.len() < 2) {
            return;
        }
        let id = new_id("pane");
        self.take_out(tab);
        self.layout.split_at(pane, way, &id, before);
        self.panes.insert(id, Pane { tabs: vec![tab.into()], active: None, chat: None });
        self.activate(tab);
        self.tidy();
    }

    /// The tab in front moves over; one on its own gets `other` beside it.
    pub fn split(&mut self, pane: &str, way: Dir, other: (String, Tab)) {
        let Some(current) = self.panes.get(pane) else { return };
        let Some(active) = current.active.clone() else { return };
        if current.tabs.len() > 1 {
            return self.split_with(pane, way, &active, false);
        }
        self.show(&other.0, other.1, Some(pane));
        self.split_with(pane, way, &other.0, false);
    }

    pub fn keep(&mut self, tab: &str) {
        if let Some(Tab::Thread { kept, .. } | Tab::File { kept, .. }) = self.tabs.get_mut(tab) {
            *kept = true;
        }
    }

    /// Moves the divider left of or above a pane by a share of the window.
    pub fn resize(&mut self, pane: &str, across: f64, down: f64) {
        for (way, by) in [(Dir::Row, across), (Dir::Column, down)] {
            if by != 0.0 {
                self.layout.nudge(pane, way, by, 1.0);
            }
        }
    }

    pub fn placed(&self, min: (f64, f64)) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        if let Some(pane) = self.wide.as_ref().filter(|pane| self.panes.contains_key(*pane)) {
            return vec![(pane.clone(), Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 })];
        }
        self.layout.place(Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, min, &mut out);
        out
    }

    /// Threads you can see right now, one per pane at most.
    pub fn on_screen(&self) -> Vec<&str> {
        let front = self.panes.values().filter_map(|pane| self.tabs.get(pane.active.as_ref()?));
        front.filter_map(|tab| if let Tab::Thread { chat_id, .. } = tab { Some(chat_id.as_str()) } else { None }).collect()
    }

    fn close_where(&mut self, gone: impl Fn(&Tab) -> bool) {
        let ids: Vec<String> = self.tabs.iter().filter(|(_, info)| gone(info)).map(|(id, _)| id.clone()).collect();
        ids.iter().for_each(|id| self.close(id, false, None));
    }

    /// Only what makes sense after a restart: shells are gone by then, and so are empty pages.
    pub fn to_disk(&self) -> String {
        let mut kept = Self { closed: Vec::new(), ..self.clone() };
        kept.close_where(|info| matches!(info, Tab::Terminal { .. } | Tab::Browser { url: None, .. } | Tab::Phone { device: None }));
        serde_json::to_string(&kept).unwrap_or_default()
    }

    pub fn from_disk(saved: &str) -> Self {
        let Ok(mut state) = serde_json::from_str::<Self>(saved) else { return Self::default() };
        let ids: Vec<String> = state.layout.leaves().into_iter().map(str::to_string).collect();
        let whole = ids.iter().all(|id| state.panes.get(id).is_some_and(|pane| !pane.tabs.is_empty() && pane.tabs.iter().all(|tab| state.tabs.contains_key(tab))));
        if !whole {
            return Self::default();
        }
        state.panes.retain(|id, _| ids.contains(id));
        if !ids.contains(&state.focused) {
            state.focused = ids[0].clone();
        }
        state.closed.clear();
        state.close_where(|info| matches!(info, Tab::Terminal { .. } | Tab::Browser { url: None, .. } | Tab::Phone { device: None } | Tab::Unknown));
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle(_: &str) -> bool { false }

    #[test]
    fn a_thread_you_only_looked_at_makes_room_for_the_next() {
        let mut panes = Panes::default();
        panes.show_thread("a", idle);
        panes.show_thread("b", idle);
        assert_eq!(panes.panes["main"].tabs, ["thread:b"]);
        panes.keep("thread:b");
        panes.show_thread("c", idle);
        assert_eq!(panes.panes["main"].tabs, ["thread:b", "thread:c"]);
        panes.show_thread("d", |chat| chat == "c");
        assert_eq!(panes.panes["main"].tabs.len(), 3);
        assert_eq!(panes.chat_in("main"), Some("d"));
    }

    #[test]
    fn closing_moves_on_and_the_last_tab_leaves_a_new_thread() {
        let mut panes = Panes::default();
        panes.show_thread("a", idle);
        panes.keep("thread:a");
        panes.show_thread("b", idle);
        panes.close("thread:b", true, None);
        assert_eq!(panes.panes["main"].active.as_deref(), Some("thread:a"));
        panes.close("thread:a", true, Some("p"));
        assert_eq!((panes.panes["main"].active.as_deref(), panes.draft_project()), (Some(DRAFT), Some("p")));
        panes.reopen(|_| true);
        assert_eq!(panes.chat_in("main"), Some("a"));
    }

    #[test]
    fn splitting_shares_the_space_and_an_empty_half_closes() {
        let mut panes = Panes::default();
        panes.show_thread("a", idle);
        panes.split("main", Dir::Row, (DRAFT.into(), Tab::Draft { project_id: None }));
        let placed = panes.placed((0.0, 0.0));
        assert_eq!((placed.len(), placed[0].1.w, placed[1].1.x), (2, 0.5, 0.5));
        let right = placed[1].0.clone();
        panes.resize(&right, 0.2, 0.0);
        assert!((panes.placed((0.0, 0.0))[0].1.w - 0.7).abs() < 1e-9);
        // Too narrow for that: both keep a usable share.
        assert!((panes.placed((0.45, 0.0))[1].1.w - 0.45).abs() < 1e-9);
        panes.close(DRAFT, true, None);
        assert_eq!((panes.placed((0.0, 0.0)).len(), panes.focused.as_str()), (1, "main"));
    }

    #[test]
    fn a_tab_goes_where_it_is_let_go() {
        let mut panes = Panes::default();
        for chat in ["a", "b", "c"] { panes.show(&thread_tab(chat), Tab::Thread { chat_id: chat.into(), kept: true }, None); }
        panes.close(DRAFT, false, None);
        // Along its own row, to the right and back.
        panes.drop_tab("thread:a", "main", Side::Among, Some(2));
        assert_eq!(panes.panes["main"].tabs, ["thread:b", "thread:a", "thread:c"]);
        panes.drop_tab("thread:c", "main", Side::Among, Some(0));
        assert_eq!(panes.panes["main"].tabs, ["thread:c", "thread:b", "thread:a"]);
        // To the left half, and among the others again: the empty half closes.
        panes.drop_tab("thread:b", "main", Side::Left, None);
        let placed = panes.placed((0.0, 0.0));
        assert_eq!((placed.len(), panes.pane_of("thread:b"), panes.focused.clone()), (2, Some(placed[0].0.clone()), placed[0].0.clone()));
        panes.drop_tab("thread:b", "main", Side::Among, None);
        assert_eq!((panes.placed((0.0, 0.0)).len(), panes.panes["main"].tabs.last().map(String::as_str)), (1, Some("thread:b")));
        // The only tab of a pane has nothing to split from.
        for chat in ["b", "c"] { panes.close(&thread_tab(chat), false, None); }
        panes.drop_tab("thread:a", "main", Side::Right, None);
        assert_eq!(panes.placed((0.0, 0.0)).len(), 1);
    }

    #[test]
    fn a_page_opens_beside_the_thread_and_the_next_one_with_it() {
        let mut panes = Panes::default();
        let page = || Tab::Browser { initial_url: None, url: Some("http://localhost:3000".into()) };
        panes.show_near("browser-1", page());
        assert_eq!(panes.placed((0.0, 0.0)).len(), 2);
        panes.focus("main");
        panes.show_near("browser-2", page());
        assert_eq!((panes.placed((0.0, 0.0)).len(), panes.pane_of("browser-1")), (2, panes.pane_of("browser-2")));
        assert!(Panes::from_disk(&panes.to_disk()).tabs.contains_key("browser-1"));
    }

    #[test]
    fn a_phone_opens_at_the_side_and_can_have_all_the_space() {
        let mut panes = Panes::default();
        panes.show_phone("phone-1", Tab::Phone { device: None });
        let placed = panes.placed((0.0, 0.0));
        assert_eq!((placed.len(), placed[0].0.as_str(), (placed[0].1.w * 100.0).round()), (2, "main", 62.0));
        let side = placed[1].0.clone();
        panes.widen(&side);
        assert_eq!(panes.placed((0.0, 0.0)), [(side.clone(), Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 })]);
        panes.widen(&side);
        assert_eq!(panes.placed((0.0, 0.0)).len(), 2);
        // Opening a thread brings the others back, and so does closing it.
        panes.widen(&side);
        panes.focus("main");
        assert_eq!(panes.placed((0.0, 0.0)).len(), 2);
        panes.widen(&side);
        panes.close("phone-1", false, None);
        assert_eq!(panes.placed((0.0, 0.0)).len(), 1);
        // One pane alone has it all already.
        panes.widen("main");
        assert!(!panes.is_wide("main"));
    }

    #[test]
    fn a_sent_draft_keeps_its_place() {
        let mut panes = Panes::default();
        panes.adopt("new");
        assert_eq!(panes.tabs["thread:new"], Tab::Thread { chat_id: "new".into(), kept: true });
        assert_eq!(panes.chat_in("main"), Some("new"));
    }

    #[test]
    fn what_the_current_app_saved_reads_and_shells_are_left_out() {
        let saved = r#"{"layout":{"id":"s","dir":"row","at":0.4,"a":"main","b":"p2"},"panes":{"main":{"tabs":["thread:a","t"],"active":"t","chat":"thread:a"},"p2":{"tabs":["x"],"active":"x","chat":null}},"focused":"p2","tabs":{"thread:a":{"kind":"thread","chatId":"a","kept":true},"t":{"kind":"terminal","root":null,"name":"zsh"},"x":{"kind":"hologram"}},"closed":[]}"#;
        let panes = Panes::from_disk(saved);
        assert_eq!((panes.layout.clone(), panes.focused.as_str()), (Layout::Pane("main".into()), "main"));
        assert_eq!(panes.panes["main"].tabs, ["thread:a"]);
        assert_eq!(Panes::from_disk(&panes.to_disk()), panes);
        assert_eq!(Panes::from_disk("null"), Panes::default());
    }
}
