// Drafts put aside with ⌘S, to use in another chat later. Every chat shares
// them, and they are kept across restarts.

use engine::device;
use serde::{Deserialize, Serialize};

const KEY: &str = "kode.stash";
const MOST: usize = 30;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft { pub id: String, pub text: String, pub created_at: f64 }

pub fn all() -> Vec<Draft> { device::store().json(KEY) }

fn save(drafts: &[Draft]) { device::store().set(KEY, serde_json::to_string(drafts).unwrap_or_default()); }

/// Newest first; the same words again move to the top.
fn with(mut drafts: Vec<Draft>, text: &str, now: f64) -> Vec<Draft> {
    drafts.retain(|one| one.text.trim() != text.trim());
    drafts.insert(0, Draft { id: format!("stash-{now}-{:04x}", rand::random::<u16>()), text: text.into(), created_at: now });
    drafts.truncate(MOST);
    drafts
}

pub fn keep(text: &str) {
    if !text.trim().is_empty() { save(&with(all(), text, crate::when::now())); }
}

/// Gives the draft back and takes it off the list.
pub fn take(id: &str) -> Option<String> {
    let mut drafts = all();
    let at = drafts.iter().position(|one| one.id == id)?;
    let text = drafts.remove(at).text;
    save(&drafts);
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_draft_is_kept_once() {
        let drafts = with(with(with(Vec::new(), "one", 1.0), "two", 2.0), " one ", 3.0);
        assert_eq!(drafts.iter().map(|one| one.text.as_str()).collect::<Vec<_>>(), [" one ", "two"]);
        let many = (0..40).fold(Vec::new(), |all, at| with(all, &at.to_string(), 0.0));
        assert_eq!((many.len(), many[0].text.as_str()), (MOST, "39"));
    }
}
