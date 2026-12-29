//! What the versions up to 0.2 kept in their web view: settings, drafts, the
//! layout and designs. On the first start a page nobody sees, at the address
//! those had, reads it out once; then the app starts again with all of it.
//! Nothing is taken away there, and sign-ins are left alone: you sign in again.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine::device;
use kontinue_ui::{App, MainWindow};
use serde::Deserialize;
use slint::ComponentHandle;

use crate::design::{Design, Said, Screen, Shelf};
use crate::web::{Kind, Said as Heard, View};

/// Those versions, which this one takes the place of.
const ID: &str = "ai.kontinue.desktop";
/// A damaged store may never answer; the app must not wait for it every time.
const TRIES: &str = "kontinue.native.before";
const MOST: u32 = 2;
const PATIENCE: Duration = Duration::from_secs(20);

const PAGE: &str = r#"<!doctype html><script>
(async () => {
  const stays = ["__clerk", "clerk", "kontinueai.desktop-auth.", "kode-byok-"];
  const entries = {};
  for (let at = 0; at < localStorage.length; at += 1) {
    const key = localStorage.key(at);
    if (!stays.some((start) => key.startsWith(start))) entries[key] = localStorage.getItem(key);
  }
  const answer = (asked) => new Promise((done, failed) => { asked.onsuccess = () => done(asked.result); asked.onerror = () => failed(asked.error); });
  let designs = [];
  try {
    if ((await indexedDB.databases()).some((one) => one.name === "kontinue-designs")) {
      const store = await answer(indexedDB.open("kontinue-designs"));
      if (store.objectStoreNames.contains("designs")) designs = await answer(store.transaction("designs").objectStore("designs").getAll());
    }
  } catch (error) { console.warn(error); }
  window.ipc.postMessage(JSON.stringify({ entries, designs }));
})();
</script>"#;

#[derive(Deserialize)]
struct Found { entries: BTreeMap<String, String>, designs: Vec<Old> }

/// A design as it was kept then.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Old { id: String, name: String, project_path: Option<String>, screens: Vec<Screen>, messages: Vec<Message>, created_at: f64, updated_at: f64 }

#[derive(Default, Deserialize)]
#[serde(default)]
struct Message { role: String, text: String }

impl From<Old> for Design {
    fn from(old: Old) -> Self {
        Self {
            id: old.id,
            name: old.name,
            root: old.project_path.unwrap_or_default(),
            screens: old.screens,
            said: old.messages.into_iter().map(|one| Said { yours: one.role == "user", text: one.text, ..Said::default() }).collect(),
            made: old.created_at,
            changed: old.updated_at,
            ..Self::default()
        }
    }
}

/// Where that web view kept things. A Mac gives each app the folder of its own
/// id, so there this has to be the app that has that id.
fn folder() -> Option<PathBuf> {
    let trying = cfg!(any(debug_assertions, feature = "drive")).then(|| std::env::var("KONTINUE_BEFORE").ok().filter(|what| what != "pretend")).flatten();
    if cfg!(any(debug_assertions, feature = "drive")) && trying.is_none() { return None }
    #[cfg(target_os = "macos")]
    {
        let me = objc2_foundation::NSBundle::mainBundle().bundleIdentifier()?.to_string();
        let folder = PathBuf::from(objc2_foundation::NSHomeDirectory().to_string()).join("Library/WebKit").join(&me).join("WebsiteData");
        (me == ID || trying.is_some()).then_some(folder).filter(|one| one.is_dir())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let folder = dirs::data_local_dir()?.join(ID);
        folder.join(if cfg!(windows) { "EBWebView" } else { "localstorage" }).is_dir().then_some(folder)
    }
}

/// Reads it when there is something to read. The app starts again if it did.
pub fn bring(window: &MainWindow, shelf: PathBuf) {
    if device::imported() { return }
    let tries: u32 = device::store().json(TRIES);
    let Some(folder) = folder().filter(|_| tries < MOST) else {
        // Nobody was here before, or it can't be read.
        if let Err(error) = device::take_over(BTreeMap::new()) { tracing::warn!(%error, "couldn't note that there is nothing to bring over") }
        return;
    };
    device::store().set(TRIES, (tries + 1).to_string());
    window.global::<App>().set_bringing(true);
    thread_local!(static PAGE_OPEN: RefCell<Option<View>> = const { RefCell::new(None) });
    let done = {
        let weak = window.as_weak();
        move |again: bool| {
            // Not from inside the page's own call.
            let weak = weak.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                PAGE_OPEN.take();
                let Some(window) = weak.upgrade() else { return };
                if again { crate::ui::update::restart(&window) } else { window.global::<App>().set_bringing(false) }
            });
        }
    };
    let finish = done;
    when_open(window, Instant::now() + PATIENCE, move |window| {
        let heard = finish.clone();
        let opened = View::open(window, Kind::Before { folder, html: PAGE.into() }, [0.0, 0.0, 1.0, 1.0], move |said| {
            let Heard::Message(text) = said else { return };
            match take(&text, &Shelf::at(shelf.clone())) {
                Ok((entries, designs)) => { tracing::info!(entries, designs, "brought over from the version before"); heard(entries + designs > 0) }
                Err(error) => { tracing::warn!(%error, "what the version before kept couldn't be brought over"); heard(false) }
            }
        });
        match opened {
            Ok(view) => {
                PAGE_OPEN.set(Some(view));
                slint::Timer::single_shot(PATIENCE, move || if PAGE_OPEN.with_borrow(Option::is_some) { tracing::warn!("the version before didn't answer"); finish(false) });
            }
            Err(error) => { tracing::warn!(%error, "the version before can't be read"); finish(false) }
        }
    });
}

/// The page needs a window that is there, and a slow computer takes its time over one.
fn when_open(window: &MainWindow, until: Instant, then: impl FnOnce(&MainWindow) + 'static) {
    use slint::winit_030::WinitWindowAccessor;
    if window.window().has_winit_window() || Instant::now() > until { return then(window) }
    let weak = window.as_weak();
    slint::Timer::single_shot(Duration::from_millis(50), move || if let Some(window) = weak.upgrade() { when_open(&window, until, then) });
}

/// Keeps what the page read. Designs and entries that are here already win.
fn take(text: &str, shelf: &Shelf) -> anyhow::Result<(usize, usize)> {
    let found: Found = serde_json::from_str(text)?;
    let mut designs = 0;
    for old in found.designs {
        let design = Design::from(old);
        if design.id.is_empty() || shelf.open(&design.id).is_ok() { continue }
        shelf.save(&design)?;
        designs += 1;
    }
    let entries = found.entries.len();
    device::take_over(found.entries).map_err(anyhow::Error::msg)?;
    Ok((entries, designs))
}

/// For trying it: puts there what such a version would have kept.
#[cfg(any(debug_assertions, feature = "drive"))]
pub fn pretend(window: &MainWindow) {
    thread_local!(static SEED: RefCell<Option<View>> = const { RefCell::new(None) });
    const SEEDS: &str = r#"<!doctype html><script>
      localStorage.setItem("kontinue-before-test", "kept");
      localStorage.setItem("__clerk_client_jwt", "never");
      const asked = indexedDB.open("kontinue-designs", 1);
      asked.onupgradeneeded = () => asked.result.createObjectStore("designs", { keyPath: "id" });
      asked.onsuccess = () => {
        const work = asked.result.transaction("designs", "readwrite");
        work.objectStore("designs").put({ id: "old-1", name: "Shop", projectPath: null, screens: [{ id: "s1", name: "Home", x: 0, y: 0, width: 390, height: 844, html: "<h1>Shop</h1>" }], messages: [{ id: "m", role: "user", text: "A shop", at: 5 }], createdAt: 5, updatedAt: 9 });
        work.oncomplete = () => window.ipc.postMessage("put");
      };
    </script>"#;
    let folder = dirs::data_local_dir().unwrap_or_default().join(ID);
    match View::open(window, Kind::Before { folder, html: SEEDS.into() }, [0.0, 0.0, 1.0, 1.0], |said| tracing::info!(?said, "pretending")) { Ok(view) => SEED.set(Some(view)), Err(error) => tracing::warn!(%error, "nothing to pretend with") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_from_before_is_kept_and_one_that_is_here_wins() {
        let folder = std::env::temp_dir().join(format!("kontinue-before-{}", std::process::id()));
        let shelf = Shelf::at(folder.clone());
        let old = |name: &str| serde_json::json!({ "entries": {}, "designs": [{ "id": "a-1", "name": name, "projectPath": "/code/shop", "createdAt": 1, "updatedAt": 2,
            "screens": [{ "id": "s", "name": "Home", "x": 4, "y": 0, "width": 390, "height": 844, "html": "<p>Hi</p>" }], "messages": [{ "id": "m", "role": "assistant", "text": "Done", "at": 1 }] }] }).to_string();
        assert_eq!(take(&old("Shop"), &shelf).unwrap().1, 1);
        assert_eq!(take(&old("Other"), &shelf).unwrap().1, 0);
        let design = shelf.open("a-1").unwrap();
        assert_eq!((design.name.as_str(), design.root.as_str(), design.changed, design.screens[0].width, design.screens[0].html.as_str()), ("Shop", "/code/shop", 2.0, 390.0, "<p>Hi</p>"));
        assert!(!design.said[0].yours && design.said[0].text == "Done");
        assert!(take("nothing", &shelf).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
