// The project's files around a turn: how they were before it, what it changed,
// and the way back. "Rewind" puts the files back as well as the thread.

use std::collections::HashMap;

use engine::device::store;
use serde::{Deserialize, Serialize};

use super::view::TurnView;
use super::{Do, Event, Show, Work};
use crate::backend::{args, text};
use crate::when;

/// By the message that started the turn. The old app reads the same entry.
const KEY: &str = "kontinue.kode.checkpoints.v1";
const KEPT: usize = 600;
const MOST: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Change { pub path: String, pub additions: u32, pub deletions: u32 }

/// The files as they were at one moment, as a git tree.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub root: String,
    pub tree: String,
    pub at: f64,
    /// What the turn changed, once it is over.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
}

/// What going back does to files: written again, or deleted because they are newer.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Restore { pub restored: Vec<String>, pub removed: Vec<String> }

impl Restore {
    pub fn count(&self) -> usize { self.restored.len() + self.removed.len() }
}

/// What a dialog asks before a thread goes back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Back {
    /// Each file, and whether it would be deleted.
    pub files: Vec<(String, bool)>,
    /// Why the files can't go back.
    pub problem: String,
    /// Another thread that works in the same folder right now.
    pub beside: String,
}

/// A thread that is about to go back to before `message`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Going { pub chat: String, pub message: String, pub words: String }

#[derive(Default)]
pub struct Points(HashMap<String, Point>);

impl Points {
    pub fn read() -> Self { Self(store().json(KEY)) }

    pub fn of(&self, message: &str) -> Option<&Point> { self.0.get(message) }

    pub fn add(&mut self, message: String, root: String, tree: String) {
        self.0.insert(message, Point { root, tree, at: when::now(), changes: Vec::new() });
        while self.0.len() > KEPT {
            let Some(oldest) = self.0.iter().min_by(|a, b| a.1.at.total_cmp(&b.1.at)).map(|(id, _)| id.clone()) else { break };
            self.0.remove(&oldest);
        }
        self.save();
    }

    /// True when that says something new.
    pub fn changed(&mut self, message: &str, mut changes: Vec<Change>) -> bool {
        changes.truncate(MOST);
        let Some(point) = self.0.get_mut(message).filter(|point| point.changes != changes) else { return false };
        point.changes = changes;
        self.save();
        true
    }

    fn save(&self) { store().set(KEY, serde_json::to_string(&self.0).unwrap_or_default()); }

    /// Puts what a turn changed under the last words of its reply.
    pub fn put(&self, turns: &mut [TurnView]) {
        let mut asked = None;
        for at in 0..turns.len() {
            if turns[at].yours { asked = self.of(&turns[at].id); }
            let last = !turns[at].yours && turns.get(at + 1).is_none_or(|next| next.yours);
            turns[at].changes = asked.filter(|_| last).map(|point| point.changes.clone()).unwrap_or_default();
        }
    }
}

impl Work {
    /// What changed since `before`'s message was sent; then keeps the files as
    /// they are now for `next`, a message that was read halfway.
    pub(super) fn look_at_files(&self, before: Option<String>, next: Option<(String, String)>) {
        let Some(agents) = self.agents.clone() else { return };
        let before = before.and_then(|message| self.points.of(&message).map(|point| (message.clone(), point.clone())));
        let tell = self.tell.clone();
        tokio::spawn(async move {
            if let Some((message, point)) = before {
                let changes = agents.changes(point.root, point.tree).await;
                let _ = tell.send(Event::Changed { message, changes });
            }
            if let Some((message, root)) = next && let Some(tree) = agents.checkpoint(root.clone()).await {
                let _ = tell.send(Event::Before { message, root, tree });
            }
        });
    }

    pub(super) fn files_changed(&mut self, message: &str, changes: Vec<Change>) {
        if changes.is_empty() || !self.points.changed(message, changes) { return }
        let chats: Vec<String> = self.threads.iter().filter(|(_, thread)| thread.messages.iter().any(|one| one.id == message)).map(|(chat, _)| chat.clone()).collect();
        chats.iter().for_each(|chat| self.read_again(chat));
        if let Some(root) = self.points.of(message).map(|point| point.root.clone()) {
            self.screen.show(Show::Changed { chat: chats.into_iter().next().unwrap_or_default(), root });
        }
    }

    /// Back to before a message. Asks first when files changed since.
    pub(super) fn rewind(&mut self, chat: String, message: String) {
        if self.data.is_none() { return self.notice("You're offline. Try again when you're connected.") }
        if self.thread(&chat).busy() { return self.notice("Stop the reply first.") }
        // From a reply, it goes back to what you asked.
        let turns = &self.thread(&chat).turns;
        let asked = turns.iter().position(|turn| turn.id == message).and_then(|at| turns[..=at].iter().rfind(|turn| turn.yours));
        let (message, words) = asked.map_or((message, String::new()), |turn| (turn.id.clone(), turn.text.clone()));
        let going = Going { chat, message, words };
        let (Some(point), Some(agents)) = (self.points.of(&going.message).cloned(), self.agents.clone()) else { return self.go_back(going, false) };
        let tell = self.tell.clone();
        tokio::spawn(async move {
            let plan = agents.restore(point.root, point.tree, true).await;
            let _ = tell.send(Event::Plan { going, plan });
        });
    }

    pub(super) fn planned(&mut self, going: Going, plan: Result<Restore, String>) {
        let back = match plan {
            Ok(plan) if plan.count() == 0 => return self.go_back(going, false),
            Ok(plan) => Back { files: plan.restored.into_iter().map(|path| (path, false)).chain(plan.removed.into_iter().map(|path| (path, true))).collect(), ..Back::default() },
            Err(problem) => Back { problem, ..Back::default() },
        };
        let root = self.points.of(&going.message).map(|point| point.root.clone());
        let beside = self.threads.iter().find(|(chat, thread)| **chat != going.chat && thread.busy() && self.root(chat) == root).map(|(chat, _)| self.title(chat).to_string()).unwrap_or_default();
        self.going = Some(going);
        self.screen.show(Show::Back(Back { beside, ..back }));
    }

    /// `code` puts the files back too, and only then the thread.
    pub(super) fn go_back(&mut self, going: Going, code: bool) {
        let (Some(data), Some(agents)) = (self.data.clone(), self.agents.clone()) else { return };
        let point = self.points.of(&going.message).filter(|_| code).cloned();
        let tell = self.tell.clone();
        tokio::spawn(async move {
            let done = async {
                let root = point.as_ref().map(|point| point.root.clone());
                let files = match point {
                    Some(point) => agents.restore(point.root, point.tree, false).await.map_err(anyhow::Error::msg)?.count(),
                    None => 0,
                };
                data.change("kode:deleteMessagesAfter", args([("messageId", text(&going.message)), ("inclusive", true.into())])).await?;
                Ok((files, root))
            }.await;
            let _ = tell.send(Event::Rewound { chat: going.chat, text: going.words, done });
        });
    }

    pub(super) fn rewound(&mut self, chat: String, words: String, done: anyhow::Result<(usize, Option<String>)>) {
        let (files, root) = match done { Ok(done) => done, Err(error) => return self.notice(error) };
        // The agent would still remember what was taken back.
        self.shelf.save_session(&chat, "", None);
        self.thread(&chat).put_draft(words);
        if files > 0 {
            self.notice(format!("Put {files} file{} back as {} before that message.", if files == 1 { "" } else { "s" }, if files == 1 { "it was" } else { "they were" }));
        }
        if let Some(root) = root { self.act(Do::Look(root)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changed_stands_under_the_end_of_the_reply() {
        let turn = |id: &str, yours: bool| TurnView { id: id.into(), yours, ..TurnView::default() };
        let change = Change { path: "cart.ts".into(), additions: 3, deletions: 1 };
        let point = |changes: Vec<Change>| Point { root: "/shop".into(), tree: "t".into(), at: 0.0, changes };
        let points = Points([("a".to_string(), point(vec![change.clone()])), ("d".to_string(), point(Vec::new()))].into_iter().collect());
        let mut turns = [turn("a", true), turn("b", false), turn("c", false), turn("d", true), turn("e", false)];
        points.put(&mut turns);
        assert_eq!(turns.iter().map(|turn| turn.changes.len()).collect::<Vec<_>>(), [0, 0, 1, 0, 0]);
        assert_eq!(turns[2].changes, [change]);
    }

    #[test]
    fn what_the_old_app_kept_reads() {
        let old: HashMap<String, Point> = serde_json::from_str(r#"{"m1":{"root":"/a","tree":"t","at":5},"m2":{"root":"/a","tree":"t","at":5,"changes":[{"path":"a.ts","additions":1,"deletions":0}]}}"#).unwrap();
        assert_eq!((old["m1"].changes.len(), old["m2"].changes[0].path.as_str()), (0, "a.ts"));
    }
}
