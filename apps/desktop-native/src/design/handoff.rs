//! What the agent that builds a design gets: a folder in the project with the
//! pictures, the real HTML and CSS, every measure, and how to check the result.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::compare::Seen;
use super::project::Style;
use super::{Design, Screen, Shelf, page, slug};

/// A page as it was seen: its picture and its measures.
#[derive(Debug, Clone, Default)]
pub struct Shot { pub png: Vec<u8>, pub seen: Vec<Seen>, pub height: f64 }

/// One picture of a design to take before it is handed over.
#[derive(Debug, Clone, PartialEq)]
pub struct View { pub screen: String, pub width: u32, pub height: u32, pub dark: bool }

impl View {
    /// "home", "home-768", "home-dark".
    pub fn file(&self, own: f64) -> String { format!("{}{}{}", slug(&self.screen), if f64::from(self.width) == own { String::new() } else { format!("-{}", self.width) }, if self.dark { "-dark" } else { "" }) }
}

pub struct Handed {
    /// From the project's folder.
    pub folder: String,
    pub prompt: String,
    /// Pictures that go with the message.
    pub pictures: Vec<PathBuf>,
}

/// Pictures sent with the message; the others are named in it.
const WITH_IT: usize = 6;

/// Every way each screen has to look right: its own size, the other widths it
/// was drawn at, and in the dark when the design has dark colours.
pub fn views(design: &Design) -> Vec<View> {
    let night = has_dark(design);
    chosen(design).into_iter().flat_map(|screen| {
        let one = |width: u32, dark| View { screen: screen.name.clone(), width, height: screen.height as u32, dark };
        let own = screen.width as u32;
        std::iter::once(one(own, false)).chain(screen.also.iter().filter(move |width| **width != own).map(move |width| one(*width, false))).chain(night.then(|| one(own, true))).collect::<Vec<_>>()
    }).collect()
}

/// Tries that weren't chosen aren't built.
pub fn chosen(design: &Design) -> Vec<&Screen> { design.screens.iter().filter(|one| one.of.is_empty()).collect() }

fn has_dark(design: &Design) -> bool { design.css.contains(".dark") || design.css.contains("data-theme") || design.css.contains("prefers-color-scheme") }

/// Files a page asks for from the design's own folder.
fn assets(text: &str) -> Vec<String> {
    static USED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"/?assets/([\w][\w.-]*)"#).expect("a valid pattern"));
    let mut all: Vec<String> = USED.captures_iter(text).map(|one| one[1].to_string()).collect();
    all.sort();
    all.dedup();
    all
}

fn table(rows: impl IntoIterator<Item = Vec<String>>, heads: &[&str]) -> String {
    let line = |cells: &[String]| format!("| {} |", cells.iter().map(|cell| cell.replace('|', "\\|").replace('\n', " ")).collect::<Vec<_>>().join(" | "));
    std::iter::once(line(&heads.iter().map(|one| one.to_string()).collect::<Vec<_>>())).chain([format!("|{}", " --- |".repeat(heads.len()))]).chain(rows.into_iter().map(|row| line(&row))).collect::<Vec<_>>().join("\n")
}

fn guide(design: &Design, style: &Style, name: &str) -> String {
    let screens = chosen(design);
    let mut out = vec![format!("# {}\n\nDrawn in Kontinue's Design mode. What you build has to look the same as the pictures here, down to the pixel, and use this project's own code: its framework, its components, its tokens.", design.name)];
    out.push(format!("## What is here\n\n{}", table(screens.iter().map(|screen| {
        let own = View { screen: screen.name.clone(), width: screen.width as u32, height: screen.height as u32, dark: false }.file(screen.width);
        let others: Vec<String> = views(design).iter().filter(|one| one.screen == screen.name).map(|one| one.file(screen.width)).filter(|file| *file != own).map(|file| format!("`{file}.png`")).collect();
        vec![screen.name.clone(), format!("{} x {}", screen.width, screen.height), format!("`{own}.png`"), format!("`{own}.html`"), format!("`{own}.json`"), others.join(", ")]
    }), &["Screen", "Size", "Picture", "Code", "Measures", "Also has to look like"])));
    out.push("- The **picture** is what it must look like.\n- The **code** is the real HTML and CSS behind the picture, not a sketch. Take structure, class names, words, icons (inline SVG) and every value from it.\n- The **measures** list every element with its place, size, font, colours, corners and shadow.\n- `styles.css` has the tokens and the classes that screens share.".into());
    let mut code = vec![format!("- Project: {}{}", if style.framework.is_empty() { "read its files to see what it uses".to_string() } else { style.framework.clone() }, if style.styling.is_empty() { String::new() } else { format!(", styled with {}", style.styling.join(", ")) })];
    if !style.file.is_empty() { code.push(format!("- Its tokens live in `{}`. The design uses the same names: use them the way the project does, and add the new ones below there.", style.file)); }
    if style.tokens.iter().any(|one| one.bare) { code.push("- The project keeps its colours as bare HSL numbers and uses them as `hsl(var(--name))`. In `styles.css` they are written out as whole colours. Keep the project's way.".into()); }
    if !style.components.is_empty() { code.push(format!("- Its components in `{}`: {}. Use the ones that fit and give them the design's values, instead of writing new ones.", style.components_at, style.components.join(", "))); }
    code.push("- Write it the way the files around it are written: same naming, same file layout, same way to style. Turn the design's CSS into that way; don't paste it in as it is unless the project uses plain CSS.".into());
    out.push(format!("## How this project is written\n\n{}", code.join("\n")));
    let new: Vec<Vec<String>> = super::project::tokens(&design.css).into_iter().filter(|one| style.tokens.iter().find(|had| had.name == one.name).is_none_or(|had| had.value != one.value || had.dark != one.dark))
        .map(|one| { let had = style.tokens.iter().find(|had| had.name == one.name); vec![format!("`{}`", one.name), one.value.clone(), one.dark.clone(), had.map_or("new".into(), |had| format!("was {}", had.value))] }).collect();
    if !new.is_empty() { out.push(format!("## Tokens to add or change\n\n{}", table(new, &["Name", "Light", "Dark", "In the project"]))); }
    let goes = links(design);
    if !goes.is_empty() { out.push(format!("## What leads where\n\n{}", goes.iter().map(|(from, what, to)| format!("- {from}: \"{what}\" opens {to}")).collect::<Vec<_>>().join("\n"))); }
    let by_hand: Vec<String> = design.edits.iter().map(|one| format!("- {}{}: {} {}{}", if one.screen.is_empty() { String::new() } else { format!("{}, ", one.screen) }, one.layer, one.what, if one.from.is_empty() { one.to.clone() } else { format!("from {} to {}", one.from, one.to) }, if one.place.is_empty() { String::new() } else { format!(" ({})", one.place) })).collect();
    if !by_hand.is_empty() { out.push(format!("## Set by hand\n\nThe person chose these themself, so they matter most. They are in the code already.\n\n{}", by_hand.join("\n"))); }
    out.push(format!("## Check it\n\nDon't judge by eye. With the project's server running, call the `design_check` tool of the `kontinue` MCP server:\n\n```json\n{}\n```\n\nIt opens your page in a real browser at the design's size, compares it with the design and gives a score out of 100 with every difference in numbers. Fix them and check again until it says it matches, for each screen, each other width (`width`) and in the dark (`dark`). Real content instead of the design's words is a fine difference; sizes, spacing, colours and type are not. If a page needs a sign-in or data first, say so to the person instead of guessing.", json!({ "design": name, "screen": screens.first().map(|one| one.name.as_str()).unwrap_or("Home"), "url": "http://localhost:3000/the-page" })));
    out.join("\n\n") + "\n"
}

/// What stands before the end of this element, with others of its kind in it.
fn inside<'a>(html: &'a str, tag: &str) -> &'a str {
    let (open, close, mut depth, mut at) = (format!("<{tag}"), format!("</{tag}"), 0, 0);
    while let Some(next) = html[at..].find('<').map(|found| at + found) {
        let rest = &html[next..];
        if rest.starts_with(&close) { if depth == 0 { return &html[..next] } depth -= 1 } else if rest.starts_with(&open) && !rest[open.len()..].starts_with(|one: char| one.is_alphanumeric() || one == '-') { depth += 1 }
        at = next + 1;
    }
    html
}

/// Which layer opens which screen when the design is played.
fn links(design: &Design) -> Vec<(String, String, String)> {
    static GO: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"(?s)<(\w+)[^>]*\bdata-go="([^"]+)"[^>]*>"#).expect("a valid pattern"));
    static TAGS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"<[^>]*>").expect("a valid pattern"));
    chosen(design).into_iter().flat_map(|screen| GO.captures_iter(&screen.html).map(|one| {
        let said = TAGS.replace_all(inside(&screen.html[one.get(0).expect("the match").end()..], &one[1]), " ").split_whitespace().collect::<Vec<_>>().join(" ");
        (screen.name.clone(), if said.is_empty() { one[1].to_string() } else { said.chars().take(50).collect() }, one[2].replace("&amp;", "&"))
    }).collect::<Vec<_>>()).collect()
}

/// Writes the folder. `shots` has one for each of `views`.
pub fn write(shelf: &Shelf, design: &Design, style: &Style, root: &Path, shots: &[(View, Shot)]) -> Result<Handed> {
    anyhow::ensure!(!chosen(design).is_empty(), "Draw a screen first.");
    // Two designs with one name don't write over each other.
    let base = root.join(".kode").join("designs");
    let mine = |name: &str| std::fs::read(base.join(name).join("design.json")).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok()).is_none_or(|had| had["id"] == design.id.as_str());
    let name = std::iter::once(slug(&design.name)).chain((2..).map(|n| format!("{}-{n}", slug(&design.name)))).find(|name| mine(name)).expect("one is free");
    let folder = base.join(&name);
    std::fs::create_dir_all(&folder).with_context(|| format!("Kontinue can't write in {}.", root.display()))?;
    let put = |file: &str, bytes: &[u8]| std::fs::write(folder.join(file), bytes).with_context(|| format!("{file} couldn't be written."));
    put("README.md", guide(design, style, &name).as_bytes())?;
    put("styles.css", design.css.trim().as_bytes())?;
    let mut used = assets(&design.css);
    let mut about = Vec::new();
    for screen in chosen(design) {
        let own = slug(&screen.name);
        // Its pictures are next to it.
        let html = page(design, screen, "", false).replace("\"/assets/", "\"assets/").replace("(/assets/", "(assets/");
        put(&format!("{own}.html"), html.as_bytes())?;
        used.extend(assets(&screen.html));
        about.push(json!({ "name": screen.name, "width": screen.width, "height": screen.height, "also": screen.also }));
    }
    put("design.json", serde_json::to_string_pretty(&json!({ "id": design.id, "name": design.name, "screens": about }))?.as_bytes())?;
    used.sort();
    used.dedup();
    if !used.is_empty() { std::fs::create_dir_all(folder.join("assets"))?; }
    for file in used { if let Some(from) = shelf.file(&design.id, "", &format!("assets/{file}")) { std::fs::copy(from, folder.join("assets").join(&file))?; } }
    let mut pictures = Vec::new();
    for (view, shot) in shots {
        let own = design.screen(&view.screen).map_or(0.0, |one| one.width);
        let file = view.file(own);
        put(&format!("{file}.png"), &shot.png)?;
        let spec = json!({ "screen": view.screen, "width": view.width, "height": shot.height, "dark": view.dark, "elements": shot.seen });
        put(&format!("{file}.json"), one_a_line(&spec).as_bytes())?;
        pictures.push((view.dark, f64::from(view.width) != own, folder.join(format!("{file}.png"))));
    }
    // Each screen once before its other sizes.
    pictures.sort_by_key(|one| (one.0, one.1));
    let folder = format!(".kode/designs/{name}");
    let screens: Vec<&str> = chosen(design).iter().map(|one| one.name.as_str()).collect();
    let prompt = format!(
        "Build the design \"{}\" in this project: {}.\n\nThe pictures show how it has to look. `{folder}/README.md` has its HTML and CSS, every measure, this project's code style and what I set by hand: read it first, and use the project's own framework, components and tokens.\n\nThen check each screen with `design_check` (from the `kontinue` MCP server), fix what it finds until it matches, and tell me the address and the scores.",
        design.name, if screens.len() == 1 { format!("the screen {}", screens[0]) } else { format!("the screens {}", screens.join(", ")) }
    );
    Ok(Handed { folder, prompt, pictures: pictures.into_iter().take(WITH_IT).map(|one| one.2).collect() })
}

/// A thread may work in a worktree of its own: the design it is about goes there too.
pub fn carry(from: &Path, to: &Path, text: &str) {
    const FOLDER: &str = ".kode/designs/";
    let Some(name) = text.split_once(FOLDER).map(|(_, rest)| rest.chars().take_while(|one| one.is_alphanumeric() || *one == '-').collect::<String>()).filter(|name| !name.is_empty()) else { return };
    let (from, to) = (from.join(FOLDER).join(&name), to.join(FOLDER).join(&name));
    if !from.is_dir() || to.exists() { return }
    for folder in ["", "assets"] {
        for one in std::fs::read_dir(from.join(folder)).into_iter().flatten().flatten().filter(|one| one.path().is_file()) {
            let done = std::fs::create_dir_all(to.join(folder)).and_then(|()| std::fs::copy(one.path(), to.join(folder).join(one.file_name())));
            if let Err(error) = done { tracing::warn!(%error, "a design wasn't copied to the worktree"); }
        }
    }
}

/// JSON an agent can search: one element on each line.
fn one_a_line(spec: &Value) -> String {
    let list = spec["elements"].as_array().map(|all| all.iter().map(|one| format!("    {one}")).collect::<Vec<_>>().join(",\n")).unwrap_or_default();
    format!("{{\n  \"screen\": {}, \"width\": {}, \"height\": {}, \"dark\": {},\n  \"elements\": [\n{list}\n  ]\n}}\n", spec["screen"], spec["width"], spec["height"], spec["dark"])
}

/// What was handed over for one view, to compare a built page with.
pub struct Wanted { pub folder: PathBuf, pub id: String, pub view: View, pub file: String, pub shot: Shot }

/// Finds a design in a project by its name or folder, and one view of it.
pub fn wanted(root: &Path, design: &str, screen: &str, width: Option<u32>, dark: bool) -> Result<Wanted> {
    let base = root.join(".kode").join("designs");
    let all: Vec<(PathBuf, Value)> = std::fs::read_dir(&base).into_iter().flatten().flatten().filter_map(|one| { let about = serde_json::from_slice(&std::fs::read(one.path().join("design.json")).ok()?).ok()?; Some((one.path(), about)) }).collect();
    let named = |about: &Value| about["name"].as_str().unwrap_or_default().to_string();
    let asked = design.trim().trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_lowercase();
    let (folder, about) = all.iter().find(|(path, about)| path.file_name().is_some_and(|name| name.to_string_lossy() == asked) || named(about).to_lowercase() == asked).or_else(|| all.first().filter(|_| all.len() == 1 && asked.is_empty()))
        .with_context(|| if all.is_empty() { "No design was handed over in this project.".to_string() } else { format!("No design \"{design}\" here. There is: {}.", all.iter().map(|one| named(&one.1)).collect::<Vec<_>>().join(", ")) })?;
    let screens = about["screens"].as_array().cloned().unwrap_or_default();
    let one = screens.iter().find(|one| one["name"].as_str().is_some_and(|name| name.eq_ignore_ascii_case(screen.trim()) || slug(name) == slug(screen))).or_else(|| screens.first().filter(|_| screens.len() == 1))
        .with_context(|| format!("No screen \"{screen}\". It has: {}.", screens.iter().filter_map(|one| one["name"].as_str()).collect::<Vec<_>>().join(", ")))?;
    let own = one["width"].as_f64().unwrap_or(390.0);
    let view = View { screen: one["name"].as_str().unwrap_or_default().into(), width: width.unwrap_or(own as u32), height: one["height"].as_f64().unwrap_or(844.0) as u32, dark };
    let file = view.file(own);
    let spec: Value = serde_json::from_slice(&std::fs::read(folder.join(format!("{file}.json"))).with_context(|| format!("The design wasn't drawn at {}px{}. It has: {}.", view.width, if dark { " in the dark" } else { "" }, std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|one| Some(one.file_name().to_string_lossy().strip_suffix(".png")?.to_string())).collect::<Vec<_>>().join(", ")))?)?;
    let shot = Shot { png: std::fs::read(folder.join(format!("{file}.png")))?, seen: serde_json::from_value(spec["elements"].clone())?, height: spec["height"].as_f64().unwrap_or_default() };
    Ok(Wanted { folder: folder.clone(), id: about["id"].as_str().unwrap_or_default().into(), view, file, shot })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design() -> Design {
        let mut design = Design::new("Shop front", "");
        design.css = ":root { --accent: #0f766e; --new: 4px }\n.dark { --accent: #2dd4bf }".into();
        let screen = |name: &str, of: &str, html: &str| Screen { id: name.into(), name: name.into(), of: of.into(), width: 390.0, height: 844.0, html: html.into(), ..Screen::default() };
        design.screens = vec![Screen { also: vec![768], ..screen("Home", "", "<style>.hero { background: url(assets/hero.png) }</style><main><a class=\"go\" data-go=\"Cart\"><b>Open</b> cart</a></main>") }, screen("Home 2", "Home", "<p>Other</p>"), screen("Cart", "", "<main>Cart</main>")];
        design.edits = vec![super::super::Edit { screen: "Home".into(), layer: "Open cart".into(), what: "padding".into(), from: "8px".into(), to: "12px".into(), ..Default::default() }];
        design
    }

    #[test]
    fn the_agent_gets_pictures_code_measures_and_the_projects_style() {
        let root = std::env::temp_dir().join(format!("kontinue-hand-{:08x}", rand::random::<u32>()));
        let (project, shelf) = (root.join("project"), Shelf::at(root.join("designs")));
        std::fs::create_dir_all(&project).unwrap();
        let design = design();
        shelf.keep(&design.id, "hero.png", b"png").unwrap();
        let views = views(&design);
        assert_eq!(views.iter().map(|one| one.file(390.0)).collect::<Vec<_>>(), ["home", "home-768", "home-dark", "cart", "cart-dark"]);
        let shots: Vec<_> = views.into_iter().map(|view| (view, Shot { png: b"picture".to_vec(), seen: vec![Seen { tag: "a".into(), text: "Open cart".into(), w: 80.0, h: 20.0, ..Seen::default() }], height: 844.0 })).collect();
        let style = Style { framework: "Next.js 16".into(), styling: vec!["Tailwind CSS 4".into()], file: "src/app/globals.css".into(), tokens: vec![super::super::project::Token { name: "--accent".into(), value: "#0f766e".into(), dark: "#2dd4bf".into(), bare: false }], components: vec!["button".into()], components_at: "src/components/ui".into(), ..Style::default() };
        let handed = write(&shelf, &design, &style, &project, &shots).unwrap();
        assert_eq!(handed.folder, ".kode/designs/shop-front");
        let folder = project.join(&handed.folder);
        let guide = std::fs::read_to_string(folder.join("README.md")).unwrap();
        for part in ["Next.js 16, styled with Tailwind CSS 4", "`src/app/globals.css`", "| `--new` | 4px |", "Home: \"Open cart\" opens Cart", "padding from 8px to 12px", "design_check", "`home-768.png`"] { assert!(guide.contains(part), "{part} isn't in:\n{guide}"); }
        assert!(!guide.contains("| `--accent`") && !guide.contains("Home 2"), "what is the project's already, and tries not chosen, stay out");
        assert!(folder.join("assets/hero.png").is_file() && !folder.join("home-2.html").exists());
        assert_eq!(handed.pictures.len(), 5);
        assert!(handed.pictures[0].ends_with("home.png") && handed.pictures[1].ends_with("cart.png"));
        // Again writes the same folder; another design with that name gets its own.
        assert_eq!(write(&shelf, &design, &style, &project, &shots).unwrap().folder, handed.folder);
        assert_eq!(write(&shelf, &Design { id: "other".into(), ..design.clone() }, &style, &project, &shots).unwrap().folder, ".kode/designs/shop-front-2");
        let apart = root.join("worktree");
        carry(&project, &apart, &handed.prompt);
        assert!(apart.join(&handed.folder).join("home.png").is_file() && apart.join(&handed.folder).join("assets/hero.png").is_file());
        carry(&project, &apart, "nothing about a design");
        let found = wanted(&project, "Shop front", "home", Some(768), false).unwrap();
        assert_eq!((found.file.as_str(), found.shot.seen.len(), found.view.width), ("home-768", 1, 768));
        assert!(wanted(&project, "shop-front", "Cart", Some(500), false).err().unwrap().to_string().contains("wasn't drawn at 500px"));
        assert!(wanted(&project, "nope", "Cart", None, false).err().unwrap().to_string().contains("Shop front"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
