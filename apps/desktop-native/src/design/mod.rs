//! Designs: screens drawn as real pages, by an agent and by you. A design keeps
//! the styles its screens share, the screens, and what was said about it.
//! This part knows nothing of the window; src/ui/design.rs shows it.

pub mod ask;
pub mod compare;
pub mod handoff;
pub mod project;

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::when;

/// One size a person can draw for: name, width, height.
pub const SIZES: [(&str, u32, u32); 6] = [("Phone", 390, 844), ("Small phone", 360, 740), ("Tablet", 820, 1180), ("Laptop", 1280, 800), ("Desktop", 1440, 900), ("Wide", 1920, 1080)];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Its own `<style>`, then its elements.
    pub html: String,
    /// Other widths it is shown at.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<u32>,
    /// Another try at the screen of this name.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub of: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub html_class: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub body_class: String,
    /// The page it was taken from.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
}

/// Something you changed by hand.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edit { pub screen: String, pub layer: String, pub selector: String, pub what: String, pub from: String, pub to: String, #[serde(rename = "where")] pub place: String }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said { pub yours: bool, pub text: String, /** What it drew or changed. */ #[serde(skip_serializing_if = "Vec::is_empty")] pub drew: Vec<String>, #[serde(skip_serializing_if = "String::is_empty")] pub problem: String }

/// How close what was built came, the last time it was looked at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Match { pub score: f64, pub url: String, pub at: f64, pub notes: Vec<String> }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Design {
    pub id: String,
    pub name: String,
    /// Its project's folder; "" outside one.
    pub root: String,
    /// Tokens and the classes that screens share.
    pub css: String,
    pub screens: Vec<Screen>,
    pub edits: Vec<Edit>,
    pub said: Vec<Said>,
    pub model: String,
    pub effort: String,
    /// You look at it in the dark.
    pub dark: bool,
    /// The agent's own conversation, and which agent.
    pub session: Option<(String, String)>,
    /// What the agent knows each screen (and "" the styles) to be, as a hash.
    pub known: BTreeMap<String, u64>,
    pub made: f64,
    pub changed: f64,
    /// The folder it was handed over in, and the thread that builds it.
    pub handed: String,
    pub matches: BTreeMap<String, Match>,
}

pub fn hash(text: &str) -> u64 {
    // FNV: the same on every start, unlike the standard one.
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))
}

pub fn slug(name: &str) -> String {
    let words = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    if words.is_empty() { "design".into() } else { words.chars().take(48).collect() }
}

impl Design {
    pub fn new(name: &str, root: &str) -> Self {
        Self { id: format!("d{}-{:04x}", when::now() as u64, rand::random::<u16>()), name: name.into(), root: root.into(), made: when::now(), changed: when::now(), ..Self::default() }
    }

    pub fn screen(&self, name: &str) -> Option<&Screen> { self.screens.iter().find(|one| one.name.eq_ignore_ascii_case(name.trim())) }

    /// Remembers what the agent has seen, so it is only told what is new.
    pub fn seen(&mut self) {
        self.known = self.screens.iter().map(|one| (one.name.clone(), hash(&one.html))).chain([(String::new(), hash(&self.css))]).collect();
    }
}

/// New screens stand to the right of the others, another try under its first.
pub fn place(design: &mut Design, had: &[String]) {
    const GAP: f64 = 80.0;
    for at in 0..design.screens.len() {
        let one = design.screens[at].clone();
        if had.contains(&one.id) { continue }
        let others = design.screens.iter().enumerate().filter(|(n, other)| *n < at || had.contains(&other.id)).map(|(_, other)| other);
        let first = (!one.of.is_empty()).then(|| design.screens.iter().find(|other| other.name.eq_ignore_ascii_case(&one.of))).flatten();
        let (x, y) = match first {
            Some(first) => (others.filter(|other| other.of.eq_ignore_ascii_case(&one.of)).map(|other| other.x + other.width + GAP).fold(first.x, f64::max), first.y + first.height + GAP),
            None => (others.filter(|other| other.of.is_empty()).map(|other| other.x + other.width + GAP).fold(0.0, f64::max), 0.0),
        };
        (design.screens[at].x, design.screens[at].y) = (x, y);
    }
}

/// A screen's own CSS, and its elements.
pub fn parts(html: &str) -> (String, String) {
    static STYLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?is)<style[^>]*>(.*?)</style>").expect("a valid pattern"));
    let own = STYLE.captures_iter(html).map(|found| found[1].trim().to_string()).collect::<Vec<_>>().join("\n");
    (own, STYLE.replace_all(html, "").trim().to_string())
}

// ── On disk ─────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct Shelf { folder: PathBuf }

/// What the list shows without reading every design whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed { pub id: String, pub name: String, pub root: String, pub changed: f64, pub screens: usize }

impl Shelf {
    pub fn at(folder: PathBuf) -> Self { Self { folder } }

    pub fn folder(&self, id: &str) -> PathBuf { self.folder.join(id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect::<String>()) }

    pub fn list(&self) -> Vec<Listed> {
        let mut all: Vec<Listed> = std::fs::read_dir(&self.folder).into_iter().flatten().flatten()
            .filter_map(|one| self.open(&one.file_name().to_string_lossy()).ok())
            .map(|one| Listed { id: one.id, name: one.name, root: one.root, changed: one.changed, screens: one.screens.len() }).collect();
        all.sort_by(|a, b| b.changed.total_cmp(&a.changed));
        all
    }

    pub fn open(&self, id: &str) -> anyhow::Result<Design> { Ok(serde_json::from_slice(&std::fs::read(self.folder(id).join("design.json"))?)?) }

    pub fn save(&self, design: &Design) -> anyhow::Result<()> {
        let folder = self.folder(&design.id);
        std::fs::create_dir_all(&folder)?;
        let (file, new) = (folder.join("design.json"), folder.join("design.new"));
        std::fs::write(&new, serde_json::to_vec(design)?)?;
        Ok(std::fs::rename(new, file)?)
    }

    pub fn delete(&self, id: &str) -> anyhow::Result<()> {
        let folder = self.folder(id);
        anyhow::ensure!(folder != self.folder && folder.join("design.json").is_file(), "That design is gone already.");
        Ok(std::fs::remove_dir_all(folder)?)
    }

    pub fn thumb(&self, id: &str) -> PathBuf { self.folder(id).join("thumb.png") }

    /// Keeps a picture with the design; gives the address its pages use.
    pub fn keep(&self, id: &str, name: &str, bytes: &[u8]) -> anyhow::Result<String> {
        let folder = self.folder(id).join("assets");
        std::fs::create_dir_all(&folder)?;
        let (stem, end) = name.rsplit_once('.').unwrap_or((name, "png"));
        let (stem, end) = (slug(stem), end.to_lowercase());
        let mut file = format!("{stem}.{end}");
        for n in 2.. {
            match std::fs::read(folder.join(&file)) { Ok(had) if had != bytes => file = format!("{stem}-{n}.{end}"), _ => break }
        }
        std::fs::write(folder.join(&file), bytes)?;
        Ok(format!("assets/{file}"))
    }

    /// The file behind an address in a design's page: its own, or one of the
    /// project's public ones. Never outside those folders.
    pub fn file(&self, id: &str, root: &str, path: &str) -> Option<PathBuf> {
        let path = percent(path);
        let path = Path::new(path.trim_start_matches('/'));
        if path.components().any(|part| !matches!(part, Component::Normal(_))) { return None }
        let inside = |base: PathBuf, path: &Path| {
            let (base, file) = (base.canonicalize().ok()?, base.join(path).canonicalize().ok()?);
            (file.starts_with(&base) && file.is_file()).then_some(file)
        };
        if let Ok(own) = path.strip_prefix("assets") && let Some(file) = inside(self.folder(id).join("assets"), own) { return Some(file) }
        if root.is_empty() { return None }
        ["public", "static", "src/assets", "app/assets"].iter().find_map(|folder| inside(Path::new(root).join(folder), path))
    }
}

fn percent(path: &str) -> String {
    let (mut out, bytes, mut at) = (Vec::new(), path.as_bytes(), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| path.get(at + 1..at + 3)).flatten().and_then(|two| u8::from_str_radix(two, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A screen as a page of its own, the way the canvas shows it.
pub fn page(design: &Design, screen: &Screen, base: &str, dark: bool) -> String {
    let (own, body) = parts(&screen.html);
    let class = [screen.html_class.as_str(), if dark { "dark" } else { "" }].into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(" ");
    let base = if base.is_empty() { String::new() } else { format!("<base href=\"{base}\">\n") };
    format!(
        "<!doctype html>\n<html lang=\"en\" class=\"{class}\" data-theme=\"{theme}\" style=\"color-scheme: {theme}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n{base}<style>\n{RESET}\n</style>\n<style>\n{css}\n</style>\n<style>\n{own}\n</style>\n</head>\n<body class=\"{body_class}\">\n{body}\n</body>\n</html>\n",
        theme = if dark { "dark" } else { "light" }, title = escape(&screen.name), css = design.css.trim(), body_class = escape(&screen.body_class),
    )
}

pub fn escape(text: &str) -> String { text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;") }

/// What the canvas puts under every screen; the same text as RESET in canvas.js.
pub const RESET: &str = r#"*,*::before,*::after{box-sizing:border-box}html,body{margin:0;min-height:100%}body{font-family:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;-webkit-font-smoothing:antialiased;background:var(--background,#fff);color:var(--foreground,inherit)}button,input,textarea,select{font:inherit;color:inherit}img,svg,video{max-width:100%}body>:only-child{min-height:100vh}[data-hidden]{display:none!important}"#;

/// The page the canvas is, whole.
pub fn canvas() -> String {
    include_str!("canvas.html")
        .replace("/*MEASURE*/", include_str!("measure.js"))
        .replace("/*CSS*/", include_str!("css.js"))
        .replace("/*CANVAS*/", &include_str!("canvas.js").replace("/*FILES*/", crate::web::FILES))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("kontinue-design-{name}-{:08x}", rand::random::<u32>()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_design_comes_back_as_it_was_saved_and_is_listed() {
        let home = folder("saved");
        let shelf = Shelf::at(home.clone());
        let mut design = Design::new("Shop", "/work/shop");
        design.screens.push(Screen { id: "a".into(), name: "Home".into(), width: 390.0, height: 844.0, html: "<style>.a{color:red}</style><p>Hi</p>".into(), ..Screen::default() });
        design.seen();
        shelf.save(&design).unwrap();
        assert_eq!(shelf.open(&design.id).unwrap(), design);
        assert_eq!(shelf.list()[0].screens, 1);
        shelf.delete(&design.id).unwrap();
        assert!(shelf.list().is_empty() && shelf.delete(&design.id).is_err() && shelf.delete("..").is_err() && home.is_dir());
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn pages_reach_their_own_pictures_and_the_projects_public_ones_only() {
        let (home, root) = (folder("home"), folder("root"));
        std::fs::create_dir_all(root.join("public")).unwrap();
        std::fs::write(root.join("public/logo one.svg"), "<svg/>").unwrap();
        std::fs::write(root.join(".env"), "SECRET=1").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join(".env"), root.join("public/link.txt")).unwrap();
        let shelf = Shelf::at(home.clone());
        assert_eq!(shelf.keep("d1", "My Photo.PNG", b"one").unwrap(), "assets/my-photo.png");
        assert_eq!(shelf.keep("d1", "My Photo.PNG", b"one").unwrap(), "assets/my-photo.png", "the same picture is kept once");
        assert_eq!(shelf.keep("d1", "My Photo.PNG", b"two").unwrap(), "assets/my-photo-2.png");
        let at = root.to_string_lossy().into_owned();
        assert!(shelf.file("d1", &at, "/assets/my-photo.png").is_some() && shelf.file("d1", &at, "logo%20one.svg").is_some());
        for bad in ["../.env", "%2e%2e/.env", "link.txt", "/etc/passwd", "assets/../design.json", "nothing.png"] { assert_eq!(shelf.file("d1", &at, bad), None, "{bad}"); }
        std::fs::remove_dir_all(home).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_canvas_and_the_pages_share_their_ground_rules() {
        let canvas = canvas();
        assert!(!canvas.contains("/*MEASURE*/") && !canvas.contains("/*CANVAS*/") && !canvas.contains("/*FILES*/"));
        let (reset, hide) = RESET.split_at(RESET.find("[data-hidden]").unwrap());
        assert!(canvas.contains(reset) && canvas.contains(hide), "RESET differs from canvas.js");
    }
}
