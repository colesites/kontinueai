// What your threads reported while you may have been elsewhere, newest first.
// Kept on this computer, for the Notifications screen.

use engine::device;
use serde::{Deserialize, Serialize};

const KEY: &str = "kontinue.notices";
const MOST: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind { Finished, Failed, Limit, Awaiting }

impl Kind {
    fn says(self) -> &'static str {
        match self {
            Self::Finished => "Finished",
            Self::Failed => "Failed",
            Self::Limit => "Hit a usage limit",
            Self::Awaiting => "Needs your input",
        }
    }

    pub fn told(self, detail: &str) -> String { if detail.is_empty() { self.says().into() } else { format!("{}: {detail}", self.says()) } }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice { pub id: String, pub chat_id: Option<String>, pub title: String, pub body: String, pub kind: Kind, pub at: f64, pub read: bool, /** The end of the reply, in plain words. */ #[serde(default)] pub said: String, /** Whose logo it carries. */ #[serde(default)] pub logo: String }

pub fn all() -> Vec<Notice> {
    // One that can't be read is skipped, not the whole list.
    let saved: Vec<serde_json::Value> = device::store().json(KEY);
    saved.into_iter().filter_map(|one| serde_json::from_value(one).ok()).collect()
}

fn save(all: &[Notice]) { device::store().set(KEY, serde_json::to_string(all).unwrap_or_default()); }

/// A newer one replaces the thread's older ones of its kind, so a busy thread
/// is one line.
fn with(mut all: Vec<Notice>, new: Notice) -> Vec<Notice> {
    all.retain(|one| one.chat_id != new.chat_id || one.kind != new.kind);
    all.insert(0, new);
    all.truncate(MOST);
    all
}

pub fn add(chat: &str, title: &str, body: &str, kind: Kind, read: bool, said: &str, logo: &str) {
    let id = format!("notice-{:016x}", rand::random::<u64>());
    save(&with(all(), Notice { id, chat_id: Some(chat.into()), title: title.into(), body: body.into(), kind, at: crate::when::now(), read, said: said.into(), logo: logo.into() }));
}

/// Marks those as read that fit.
pub fn read(fits: impl Fn(&Notice) -> bool) {
    let mut all = all();
    if !all.iter().any(|one| !one.read && fits(one)) { return }
    all.iter_mut().filter(|one| fits(one)).for_each(|one| one.read = true);
    save(&all);
}

pub fn remove(id: &str) { let mut all = all(); all.retain(|one| one.id != id); save(&all) }

pub fn clear() { save(&[]); }

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(chat: &str, kind: Kind, at: f64) -> Notice { Notice { id: at.to_string(), chat_id: Some(chat.into()), title: String::new(), body: kind.told(""), kind, at, read: false, said: String::new(), logo: String::new() } }

    #[test]
    fn a_busy_thread_is_one_line() {
        let all = [notice("a", Kind::Finished, 1.0), notice("b", Kind::Finished, 2.0), notice("a", Kind::Awaiting, 3.0), notice("a", Kind::Finished, 4.0)].into_iter().fold(Vec::new(), with);
        assert_eq!(all.iter().map(|one| one.at).collect::<Vec<_>>(), [4.0, 3.0, 2.0]);
        assert_eq!(Kind::Failed.told("no network"), "Failed: no network");
    }
}
