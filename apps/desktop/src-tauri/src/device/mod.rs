// What the app remembers on this computer: settings, queued prompts, layout,
// drafts. One file per entry under ~/.kontinue/device, readable by you only.
//
// The window reads a copy it takes when it loads and sends its changes here;
// Rust code reads the same entries directly. Sign-in tokens never come here.

pub mod settings;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Left by a finished move from the web view's own storage.
const IMPORTED: &str = "imported";

type Entries = BTreeMap<String, String>;

#[derive(Serialize, Deserialize)]
struct Saved {
    key: String,
    value: String,
}

#[derive(Default)]
struct Inner {
    entries: Entries,
    /// Changed since they were last written.
    dirty: HashSet<String>,
    writing: bool,
}

pub struct Store {
    dir: PathBuf,
    inner: Mutex<Inner>,
    changed: Condvar,
}

/// A name you can recognise in Finder, unique through the hash.
fn file_name(key: &str) -> String {
    let readable: String =
        key.chars().take(48).map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') { c } else { '_' }).collect();
    let hash = Sha256::digest(key.as_bytes()).iter().take(8).map(|byte| format!("{byte:02x}")).collect::<String>();
    format!("{readable}-{hash}.json")
}

/// Written beside the target, then swapped in: a crash leaves the old file whole.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    file.sync_data()?;
    std::fs::rename(&tmp, path)
}

fn read_all(dir: &Path) -> Entries {
    let Ok(files) = std::fs::read_dir(dir) else { return Entries::new() };
    files
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|file| {
            let path = file.path();
            let saved = std::fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok());
            // Kept under another name, so it can be looked at and isn't in the way.
            if saved.is_none() {
                let _ = std::fs::rename(&path, path.with_extension("damaged"));
            }
            saved.map(|saved| (saved.key, saved.value))
        })
        .collect()
}

impl Store {
    fn open(dir: PathBuf) -> Self {
        let made = std::fs::create_dir_all(&dir);
        #[cfg(unix)]
        if made.is_ok() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        if let Err(error) = made {
            eprintln!("Could not make {}: {error}", dir.display());
        }
        let inner = Inner { entries: read_all(&dir), ..Default::default() };
        Self { dir, inner: Mutex::new(inner), changed: Condvar::new() }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.inner.lock().unwrap().entries.get(key).cloned()
    }

    /// How much is kept, in bytes.
    pub fn size(&self) -> u64 {
        self.inner.lock().unwrap().entries.iter().map(|(key, value)| (key.len() + value.len()) as u64).sum()
    }

    /// An entry that holds JSON; missing or unreadable reads as the type's empty value.
    pub fn json<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> T {
        self.get(key).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Set (or with `None` remove) entries, all at once.
    pub fn apply(&self, changes: impl IntoIterator<Item = (String, Option<String>)>) {
        let mut inner = self.inner.lock().unwrap();
        for (key, value) in changes {
            let same = inner.entries.get(&key) == value.as_ref();
            if same {
                continue;
            }
            match value {
                Some(value) => inner.entries.insert(key.clone(), value),
                None => inner.entries.remove(&key),
            };
            inner.dirty.insert(key);
        }
        drop(inner);
        self.changed.notify_all();
    }

    pub fn set(&self, key: &str, value: String) {
        self.apply([(key.to_string(), Some(value))]);
    }

    /// Write what changed. Only one caller writes at a time, so an older value
    /// never lands on top of a newer one.
    pub fn flush(&self) {
        let mut inner = self.inner.lock().unwrap();
        while inner.writing {
            inner = self.changed.wait(inner).unwrap();
        }
        if inner.dirty.is_empty() {
            return;
        }
        inner.writing = true;
        let work: Vec<(String, Option<String>)> = std::mem::take(&mut inner.dirty)
            .into_iter()
            .map(|key| {
                let value = inner.entries.get(&key).cloned();
                (key, value)
            })
            .collect();
        drop(inner);
        for (key, value) in work {
            let path = self.dir.join(file_name(&key));
            let done = match value {
                Some(value) => write_private(&path, &serde_json::to_vec(&Saved { key: key.clone(), value }).unwrap_or_default()),
                None => std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
            };
            if let Err(error) = done {
                eprintln!("Could not save {key}: {error}");
            }
        }
        self.inner.lock().unwrap().writing = false;
        self.changed.notify_all();
    }

    fn keep_written(&self) {
        loop {
            {
                let mut inner = self.inner.lock().unwrap();
                while inner.dirty.is_empty() {
                    inner = self.changed.wait(inner).unwrap();
                }
            }
            // A burst (typing a draft, dragging a divider) becomes one write.
            std::thread::sleep(std::time::Duration::from_millis(150));
            self.flush();
        }
    }

    fn imported(&self) -> bool {
        self.dir.join(IMPORTED).is_file()
    }

    /// Take over what the web view kept. Entries already here win, and it
    /// counts as done only once everything is on disk.
    fn import(&self, entries: Entries) -> Result<(), String> {
        if self.imported() {
            return Ok(());
        }
        let known: HashSet<String> = self.inner.lock().unwrap().entries.keys().cloned().collect();
        self.apply(entries.into_iter().filter(|(key, _)| !known.contains(key)).map(|(key, value)| (key, Some(value))));
        self.flush();
        write_private(&self.dir.join(IMPORTED), b"").map_err(|error| format!("Could not save your settings: {error}"))
    }
}

/// Builds from source keep their own, like the web view's storage did.
fn store_dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    let name = if cfg!(debug_assertions) { "device-dev" } else { "device" };
    PathBuf::from(home).join(".kontinue").join(name)
}

/// Another folder to keep things in, set before the first use: for the native
/// app's tests, which must not touch yours.
#[cfg(feature = "native")]
pub static FOLDER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

static STORE: LazyLock<Store> = LazyLock::new(|| {
    #[cfg(feature = "native")]
    if let Some(dir) = FOLDER.get() {
        return Store::open(dir.clone());
    }
    let dir = if cfg!(test) { std::env::temp_dir().join(format!("kontinue-device-{}", std::process::id())) } else { store_dir() };
    Store::open(dir)
});

pub fn store() -> &'static Store {
    &STORE
}

/// Start writing changes in the background.
pub fn start() {
    std::thread::spawn(|| store().keep_written());
}

/// True for the first app open on this computer. Schedules, automations and
/// checks run in one app only, or each would run twice.
#[cfg(feature = "native")]
pub fn first_open() -> bool {
    static OWNER: LazyLock<Option<std::fs::File>> = LazyLock::new(|| {
        std::fs::create_dir_all(store_dir()).ok()?;
        let file = std::fs::File::create(store_dir().join(".owner")).ok()?;
        file.try_lock().ok().map(|()| file)
    });
    OWNER.is_some()
}

/// Rust changing an entry the window also shows.
pub fn put(app: &tauri::AppHandle, key: &str, value: Option<String>) {
    use tauri::Emitter;
    store().apply([(key.to_string(), value.clone())]);
    let _ = app.emit("device-changed", serde_json::json!({ "key": key, "value": value }));
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    entries: Entries,
    /// False: the window still has to hand over what the web view kept.
    imported: bool,
    settings: Value,
}

fn opened() -> Opened {
    // On its own line: the settings are read through the same lock.
    let entries = store().inner.lock().unwrap().entries.clone();
    Opened { entries, imported: store().imported(), settings: settings::get() }
}

#[tauri::command(async)]
pub fn device_open() -> Opened {
    opened()
}

#[tauri::command(async)]
pub fn device_import(entries: Entries) -> Result<Opened, String> {
    store().import(entries)?;
    Ok(opened())
}

/// Whether what a web view kept before was taken over, or there was nothing.
#[cfg(feature = "native")]
pub fn imported() -> bool {
    store().imported()
}

/// Entries from the version before this one. Those already here win.
#[cfg(feature = "native")]
pub fn take_over(entries: BTreeMap<String, String>) -> Result<(), String> {
    store().import(entries)
}

/// The window's changes; null removes.
#[tauri::command(async)]
pub fn device_apply(changes: BTreeMap<String, Option<String>>) {
    store().apply(changes);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kontinue-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn entries(list: &[(&str, &str)]) -> Entries {
        list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn entries_survive_a_restart_and_removed_ones_do_not() {
        let dir = temp("restart");
        let store = Store::open(dir.clone());
        // Two keys that look the same as file names stay apart.
        store.set("draft:/a/b", "one".into());
        store.set("draft:/a_b", "two".into());
        store.set("gone", "x".into());
        store.flush();
        store.apply([("gone".into(), None), ("draft:/a/b".into(), Some("three".into()))]);
        store.flush();
        assert_eq!(Store::open(dir.clone()).inner.lock().unwrap().entries, entries(&[("draft:/a/b", "three"), ("draft:/a_b", "two")]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_you_can_read_the_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("private");
        let store = Store::open(dir.clone());
        store.set("env", "secret".into());
        store.flush();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join(file_name("env")))), (0o700, 0o600));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_set_aside_and_the_rest_still_loads() {
        let dir = temp("damaged");
        let store = Store::open(dir.clone());
        store.set("good", "1".into());
        store.set("bad", "2".into());
        store.flush();
        std::fs::write(dir.join(file_name("bad")), "{").unwrap();
        assert_eq!(Store::open(dir.clone()).inner.lock().unwrap().entries, entries(&[("good", "1")]));
        assert!(dir.join(file_name("bad")).with_extension("damaged").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_web_views_entries_come_over_once_and_never_replace_newer_ones() {
        let dir = temp("import");
        let store = Store::open(dir.clone());
        store.set("theme", "dark".into());
        store.import(entries(&[("theme", "light"), ("tab", "git")])).unwrap();
        store.import(entries(&[("late", "1")])).unwrap();
        let again = Store::open(dir.clone());
        assert!(again.imported());
        assert_eq!(again.inner.lock().unwrap().entries, entries(&[("theme", "dark"), ("tab", "git")]));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_window_gets_its_answer_when_it_opens() {
        let (done, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(device_open().settings.is_object()));
        assert_eq!(answer.recv_timeout(std::time::Duration::from_secs(10)), Ok(true));
    }

    #[test]
    fn writers_at_the_same_time_leave_the_newest_value() {
        let dir = temp("race");
        let store = Store::open(dir.clone());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| (0..25).for_each(|_| store.flush()));
            }
            for n in 0..100 {
                store.set("n", n.to_string());
            }
        });
        store.flush();
        assert_eq!(Store::open(dir.clone()).get("n").as_deref(), Some("99"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
