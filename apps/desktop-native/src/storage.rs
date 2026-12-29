// What the app keeps on this computer: preferences, and a copy of your chats
// so they show before the network answers. Sign-in is in the keychain instead.

use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

/// Conversations kept for reading offline.
const KEPT_CHATS: usize = 100;

#[derive(Clone)]
pub struct Store(Arc<Mutex<Connection>>);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let store = Self::with(Connection::open(path)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(store)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(db: Connection) -> Result<Self> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS preferences (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS copies (
               user TEXT NOT NULL, kind TEXT NOT NULL, value TEXT NOT NULL, used INTEGER NOT NULL,
               PRIMARY KEY (user, kind)
             );",
        )?;
        Ok(Self(Arc::new(Mutex::new(db))))
    }

    pub fn preference(&self, key: &str) -> Option<String> {
        let db = self.0.lock().unwrap();
        db.query_row("SELECT value FROM preferences WHERE key = ?1", [key], |row| row.get(0)).optional().ok().flatten()
    }

    pub fn set_preference(&self, key: &str, value: &str) {
        let db = self.0.lock().unwrap();
        let done = db.execute("INSERT INTO preferences VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2", [key, value]);
        if let Err(error) = done {
            tracing::warn!(%error, key, "could not save a preference");
        }
    }

    /// The last copy of something from your account; None when there is none or it can't be read.
    pub fn copy<T: DeserializeOwned>(&self, user: &str, kind: &str) -> Option<T> {
        let db = self.0.lock().unwrap();
        let text: Option<String> =
            db.query_row("SELECT value FROM copies WHERE user = ?1 AND kind = ?2", [user, kind], |row| row.get(0)).optional().ok().flatten();
        serde_json::from_str(&text?).ok()
    }

    pub fn keep_copy<T: Serialize>(&self, user: &str, kind: &str, value: &T) {
        let Ok(text) = serde_json::to_string(value) else { return };
        let db = self.0.lock().unwrap();
        let done = db
            .execute(
                "INSERT INTO copies VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(used), 0) + 1 FROM copies))
                 ON CONFLICT (user, kind) DO UPDATE SET value = excluded.value, used = excluded.used",
                params![user, kind, text],
            )
            .and_then(|_| {
                db.execute(
                    "DELETE FROM copies WHERE user = ?1 AND kind LIKE 'messages:%' AND kind NOT IN
                     (SELECT kind FROM copies WHERE user = ?1 AND kind LIKE 'messages:%' ORDER BY used DESC LIMIT ?2)",
                    params![user, KEPT_CHATS as i64],
                )
            });
        if let Err(error) = done {
            tracing::warn!(%error, kind, "could not keep a copy");
        }
    }

    /// The copies of a kind that have all of these words, last used first. `words` are in lower case.
    pub fn copies_with(&self, user: &str, kind: &str, words: &[String]) -> Vec<(String, String)> {
        let db = self.0.lock().unwrap();
        let wants = " AND instr(lower(value), ?) > 0".repeat(words.len());
        let Ok(mut query) = db.prepare(&format!("SELECT kind, value FROM copies WHERE user = ? AND kind LIKE ?{wants} ORDER BY used DESC")) else { return Vec::new() };
        // Letters SQLite can't lower, and quotes, are looked at again by who asks.
        let plain = words.iter().map(|word| if word.is_ascii() && !word.contains(['"', '\\']) { word.clone() } else { String::new() });
        let given = [user.to_string(), format!("{kind}%")].into_iter().chain(plain.map(|word| if word.is_empty() { "{".into() } else { word }));
        query.query_map(rusqlite::params_from_iter(given), |row| Ok((row.get(0)?, row.get(1)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    /// Signing out leaves nothing of the account behind.
    pub fn forget(&self, user: &str) {
        let _ = self.0.lock().unwrap().execute("DELETE FROM copies WHERE user = ?1", [user]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_belong_to_one_account_and_go_when_it_signs_out() {
        let store = Store::in_memory().unwrap();
        store.keep_copy("a", "chats", &vec!["one"]);
        store.keep_copy("b", "chats", &vec!["two"]);
        store.forget("a");
        assert_eq!(store.copy::<Vec<String>>("a", "chats"), None);
        assert_eq!(store.copy::<Vec<String>>("b", "chats").unwrap(), ["two"]);
    }

    #[test]
    fn only_the_latest_conversations_are_kept() {
        let store = Store::in_memory().unwrap();
        store.keep_copy("a", "chats", &1);
        for n in 0..KEPT_CHATS + 5 {
            store.keep_copy("a", &format!("messages:{n}"), &n);
        }
        assert_eq!(store.copy::<usize>("a", "messages:4"), None);
        assert_eq!(store.copy::<usize>("a", "messages:5"), Some(5));
        assert_eq!(store.copy::<usize>("a", "chats"), Some(1));
    }

    #[test]
    fn preferences_survive_a_restart() {
        let path = std::env::temp_dir().join(format!("kontinue-native-{}/data.db", std::process::id()));
        Store::open(&path).unwrap().set_preference("theme", "dark");
        let again = Store::open(&path).unwrap();
        assert_eq!(again.preference("theme").as_deref(), Some("dark"));
        // Windows keeps a file that is open.
        drop(again);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
