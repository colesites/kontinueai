// Design: what the screen in ui/design.slint shows and does. The canvas is a web
// page of ours (src/design/canvas.js); it holds what you see and says what
// changed, and this keeps it. Agents draw through the same runs that Workspaces
// uses, but may only read (src/design/ask.rs).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kontinue_ui::{DesignCard, DesignFacts, DesignLayer, DesignMatch, DesignPicture, DesignSaid, DesignToken, DesignUi};
use serde_json::{Value, json};
use slint::{Color, ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer};

use super::menus::{List, MenuLineItem, Mark, chosen, danger, heading, item, off, plain, rule, say as words_only};
use super::settings::later;
use super::work::DESK;
use super::{App, MainWindow, Over, Page, Question, Work, confirm, kept, model as rows, web};
use crate::backend::Data;
use crate::design::ask::{self, Ask, Picked};
use crate::design::handoff::{self, Shot, View as Wants};
use crate::design::project::{self, Style};
use crate::design::{self, Design, Listed, Match, SIZES, Said, Screen, Shelf, compare};
use crate::web::{FILES, Files, Kind, Said as Heard, View};
use crate::work::run::{Agents, Heard as Run, Running, Turn};
use crate::work::view::Composer;
use crate::work::{Do, Hire, models};
use crate::{attachments, when};

/// The model menu of Design.
pub const PICKS: &str = "design";
const MODEL: &str = "design.model";
const EFFORT: &str = "design.effort";
const ROOT: &str = "design.project";
/// The longest side of a picture an agent gets.
const PICTURE: u32 = 1_568;

/// What an agent draws now.
struct Job { run: u64, running: Option<Arc<dyn Running>>, /** The design when it began. */ base: Design, /** What the canvas shows of it. */ shown: Design, /** It was asked a second time for lines it got wrong. */ again: bool, drew: Vec<String>, agent: Option<String> }
struct Live { design: Design, style: Option<Arc<Style>>, job: Option<Job> }
struct Added { name: String, bytes: Vec<u8>, url: String, image: Image, size: (u32, u32) }

#[derive(Default)]
struct State {
    window: slint::Weak<MainWindow>,
    hire: Option<Hire>,
    /// Agents run there; this thread only draws.
    runtime: Option<tokio::runtime::Handle>,
    agents: Option<Arc<dyn Agents>>,
    tell: Option<Box<dyn Fn(Do)>>,
    shelf: Option<Shelf>,
    listed: Vec<Listed>,
    thumbs: HashMap<String, (f64, Image)>,
    live: HashMap<String, Live>,
    open: String,
    view: Option<Rc<View>>,
    ready: bool,
    /// What the canvas said last about the selection.
    selection: Value,
    tokens: Vec<Value>,
    pictures: Vec<Added>,
    root: String,
    runs: u64,
    dirty: bool,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn text<'a>(value: &'a Value, key: &str) -> &'a str { value[key].as_str().unwrap_or_default() }
fn notice(window: &MainWindow, what: impl Into<SharedString>) { window.global::<App>().set_notice(what.into()); }
fn shelf() -> Option<Shelf> { STATE.with_borrow(|state| state.shelf.clone()) }
fn open_id() -> String { STATE.with_borrow(|state| state.open.clone()) }
/// Reads or changes the design that is open.
fn now<T>(act: impl FnOnce(&mut Live) -> T) -> Option<T> { STATE.with_borrow_mut(|state| { let id = state.open.clone(); state.live.get_mut(&id).map(act) }) }

fn picture(from: image::RgbaImage) -> Image { Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(from.as_raw(), from.width(), from.height())) }

/// Asks the canvas to do something.
fn canvas(call: &str) {
    let view = STATE.with_borrow(|state| state.view.clone().filter(|_| state.ready));
    if let Some(view) = view { view.run(&format!("K.{call}")) }
}

/// What the canvas's page may show.
fn files(id: &str, root: &str) -> Files {
    let (shelf, id, root) = (shelf(), id.to_string(), root.to_string());
    Box::new(move |path| shelf.as_ref()?.file(&id, &root, path))
}

// ── The list ────────────────────────────────────────────────────────────────

fn project_name(root: &str) -> String {
    if root.is_empty() { return String::new() }
    DESK.with_borrow(|desk| desk.lists.projects.iter().find(|one| one.path == root).map(|one| one.name.clone())).unwrap_or_else(|| crate::side::tree::name(root).into())
}

fn look(window: &MainWindow) {
    // The project you are in, until you chose one here.
    if engine::device::store().get(ROOT).is_none() { let front = super::work::front_root(); STATE.with_borrow_mut(|state| state.root = front); }
    let Some(shelf) = shelf() else { return };
    let read = async move { tokio::task::spawn_blocking(move || shelf.list()).await.unwrap_or_default() };
    later(window, read, |window, listed| {
        STATE.with_borrow_mut(|state| state.listed = listed);
        cards(window);
    });
}

fn cards(window: &MainWindow) {
    let ui = window.global::<DesignUi>();
    let missing = STATE.with_borrow(|state| {
        let cards = state.listed.iter().map(|one| {
            let thumb = state.thumbs.get(&one.id).map(|(_, image)| image.clone()).filter(|image| image.size().width > 0);
            let about = [project_name(&one.root), match one.screens { 0 => "Empty".into(), 1 => "1 screen".into(), many => format!("{many} screens") }, when::ago(one.changed, when::now())];
            DesignCard { id: one.id.as_str().into(), name: one.name.as_str().into(), about: about.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ").into(), has_thumb: thumb.is_some(), thumb: thumb.unwrap_or_default(), busy: state.live.get(&one.id).is_some_and(|live| live.job.is_some()) }
        }).collect::<Vec<_>>();
        ui.set_designs(kept(ui.get_designs(), cards));
        ui.set_project(project_name(&if state.open.is_empty() { state.root.clone() } else { state.live.get(&state.open).map(|live| live.design.root.clone()).unwrap_or_default() }).into());
        state.listed.iter().filter(|one| state.thumbs.get(&one.id).is_none_or(|(at, _)| *at < one.changed)).map(|one| (one.id.clone(), one.changed)).collect::<Vec<_>>()
    });
    let Some(shelf) = shelf() else { return };
    for (id, changed) in missing {
        STATE.with_borrow_mut(|state| { let had = state.thumbs.get(&id).map(|one| one.1.clone()).unwrap_or_default(); state.thumbs.insert(id.clone(), (changed, had)); });
        let file = shelf.thumb(&id);
        later(window, async move { tokio::task::spawn_blocking(move || image::open(file).ok().map(image::DynamicImage::into_rgba8)).await.ok().flatten() }, move |window, came| if let Some(came) = came {
            STATE.with_borrow_mut(|state| state.thumbs.insert(id, (changed, picture(came))));
            cards(window);
        });
    }
}

/// A small picture of the first screen, for the list.
async fn thumb(window: MainWindow, id: String) {
    let Some((kind, wide, tall)) = STATE.with_borrow(|state| {
        let design = &state.live.get(&id)?.design;
        let first = design.screens.iter().filter(|one| one.of.is_empty()).min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal))?;
        Some((Kind::Drawn { html: design::page(design, first, FILES, false), files: Box::new(|_| None) }, first.width, first.width * 0.68))
    }) else { return };
    let kind = match kind { Kind::Drawn { html, .. } => { let root = STATE.with_borrow(|state| state.live.get(&id).map(|live| live.design.root.clone()).unwrap_or_default()); Kind::Drawn { html, files: files(&id, &root) } } other => other };
    let Ok(taken) = web::take(&window, kind, wide, tall, false).await else { return };
    let Some(file) = shelf().map(|shelf| shelf.thumb(&id)) else { return };
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let (w, h) = taken.picture.dimensions();
        let top = image::imageops::crop_imm(&taken.picture, 0, 0, w, h.min((f64::from(w) * 0.68) as u32)).to_image();
        let _ = image::DynamicImage::from(top).thumbnail(720, 720).save(file);
    }).await;
    STATE.with_borrow_mut(|state| state.thumbs.remove(&id));
    cards(&window);
}

// ── Opening one ─────────────────────────────────────────────────────────────

fn load(id: &str) -> bool {
    if STATE.with_borrow(|state| state.live.contains_key(id)) { return true }
    let Some(design) = shelf().and_then(|shelf| shelf.open(id).ok()) else { return false };
    STATE.with_borrow_mut(|state| state.live.insert(id.into(), Live { design, style: None, job: None }));
    true
}

fn open(window: &MainWindow, id: &str) {
    if !load(id) { return notice(window, "That design couldn't be opened.") }
    let root = STATE.with_borrow_mut(|state| {
        (state.open, state.ready, state.view, state.selection, state.tokens) = (id.into(), false, None, Value::Null, Vec::new());
        state.live[id].design.root.clone()
    });
    let ui = window.global::<DesignUi>();
    ui.set_ready(false);
    ui.set_comparing(false);
    ui.set_has_built(false);
    ui.set_check_problem("".into());
    ui.set_page_url(STATE.with_borrow(|state| state.live[id].design.matches.values().map(|one| one.url.clone()).next()).unwrap_or_default().into());
    ui.set_layers(rows(Vec::<DesignLayer>::new()));
    ui.set_tokens(rows(Vec::<DesignToken>::new()));
    ui.set_chosen(0);
    ui.set_tool("select".into());
    ui.set_playing("".into());
    (ui.set_undo(false), ui.set_redo(false));
    if !root.is_empty() && STATE.with_borrow(|state| state.live[id].style.is_none()) {
        let (folder, id) = (root.clone(), id.to_string());
        later(window, async move { tokio::task::spawn_blocking(move || project::read(folder.as_ref())).await.ok() }, move |_, style| STATE.with_borrow_mut(|state| if let Some(live) = state.live.get_mut(&id) { live.style = style.map(Arc::new) }));
    }
    let (weak, mine) = (window.as_weak(), id.to_string());
    let hear = move |said| if let Heard::Message(text) = said {
        let (weak, mine) = (weak.clone(), mine.clone());
        let _ = slint::invoke_from_event_loop(move || if let Some(window) = weak.upgrade() && open_id() == mine && let Ok(said) = serde_json::from_str::<Value>(&text) { heard(&window, &mine, &said) });
    };
    match View::open(window, Kind::Ours { html: design::canvas(), files: files(id, &root) }, web::canvas_place(), hear) {
        Ok(view) => { let view = Rc::new(view); STATE.with_borrow_mut(|state| state.view = Some(view.clone())); ui.set_open(id.into()); web::canvas(window, Some(view)); }
        Err(error) => { ui.set_open(id.into()); notice(window, error.to_string()); }
    }
    talk(window);
}

/// Back to the list. What an agent draws goes on.
fn leave(window: &MainWindow) {
    let id = open_id();
    save(true);
    STATE.with_borrow_mut(|state| { state.open.clear(); state.view = None; state.ready = false; });
    window.global::<DesignUi>().set_open("".into());
    web::canvas(window, None);
    look(window);
    let window = window.clone_strong();
    let _ = slint::spawn_local(async move {
        thumb(window, id.clone()).await;
        STATE.with_borrow_mut(|state| if state.open != id && state.live.get(&id).is_some_and(|live| live.job.is_none()) { state.live.remove(&id); });
    });
}

/// Writes the open design, now or soon.
fn save(now: bool) {
    let write = || STATE.with_borrow_mut(|state| {
        if !std::mem::take(&mut state.dirty) { return }
        if let (Some(shelf), Some(live)) = (&state.shelf, state.live.get(&state.open)) && let Err(error) = shelf.save(&live.design) { tracing::error!(%error, "a design wasn't saved"); }
    });
    if now { return write() }
    let first = STATE.with_borrow_mut(|state| !std::mem::replace(&mut state.dirty, true));
    if first { Timer::single_shot(Duration::from_millis(500), write); }
}

fn changed() { now(|live| live.design.changed = when::now()); save(false); }

fn heard(window: &MainWindow, id: &str, said: &Value) {
    let ui = window.global::<DesignUi>();
    match text(said, "type") {
        "ready" => {
            STATE.with_borrow_mut(|state| state.ready = true);
            let Some(shown) = now(|live| live.job.as_ref().map_or_else(|| live.design.clone(), |job| job.shown.clone())) else { return };
            canvas(&format!("theme({})", window.global::<super::Theme>().get_dark()));
            canvas(&format!("load({})", json!({ "css": shown.css, "screens": shown.screens, "edits": shown.edits })));
canvas(&format!("dark({})", shown.dark));
            ui.set_dark(shown.dark);
            ui.set_ready(true);
        }
        "changed" => {
            let Ok(screens) = serde_json::from_value::<Vec<Screen>>(said["screens"].clone()) else { return };
            now(|live| {
                let design = &mut live.design;
                if let Some(css) = said["css"].as_str() { design.css = css.into(); }
                for one in screens { match design.screens.iter_mut().find(|had| had.id == one.id) { Some(had) => *had = one, None => design.screens.push(one) } }
                let order: Vec<&str> = said["order"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                design.screens.retain(|one| order.contains(&one.id.as_str()));
                design.screens.sort_by_key(|one| order.iter().position(|id| *id == one.id));
                if let Ok(edits) = serde_json::from_value(said["edits"].clone()) { design.edits = edits; }
                ui.set_screens(design.screens.len() as i32);
            });
            ui.set_undo(said["undo"] == true);
            ui.set_redo(said["redo"] == true);
            changed();
        }
        "selection" => selected(window, said),
        "layers" => {
            let layers = said["rows"].as_array().into_iter().flatten().map(|one| DesignLayer {
                id: text(one, "id").into(), name: text(one, "name").into(), kind: text(one, "kind").into(), depth: one["depth"].as_i64().unwrap_or_default() as i32,
                opens: one["kids"] == true, open: one["open"] == true, hidden: one["hidden"] == true, locked: one["locked"] == true, on: one["on"] == true,
            }).collect::<Vec<_>>();
            ui.set_layers(kept(ui.get_layers(), layers));
        }
        "tokens" => {
            let list = said["list"].as_array().cloned().unwrap_or_default();
            let shown = list.iter().map(|one| DesignToken {
                name: text(one, "name").into(), value: text(one, "value").into(), night: text(one, "dark").into(), is_color: !text(one, "light").is_empty(), color: color(text(one, "light")), dark: color(text(one, "night")), has_night: !text(one, "night").is_empty(), uses: one["uses"].as_i64().unwrap_or_default() as i32,
            }).collect::<Vec<_>>();
            ui.set_tokens(kept(ui.get_tokens(), shown));
            STATE.with_borrow_mut(|state| state.tokens = list);
        }
        "tool" => ui.set_tool(text(said, "name").into()),
        "playing" => ui.set_playing(text(said, "name").into()),
        "copied" => window.global::<App>().invoke_copy(text(said, "text").into()),
        "paste" => paste(window),
        "picture" => choose_picture(window),
        "rename" => { ui.set_tab(1); ui.set_left(true); menu(window, "design-name", text(said, "id"), None); }
        "menu" => {
            let place = web::canvas_place();
            let per = web::per_point(window);
            let at = (place[0] + said["x"].as_f64().unwrap_or_default() / per, place[1] + said["y"].as_f64().unwrap_or_default() / per);
            menu(window, if said["layer"] == true { "design-layer" } else if said["screen"] == true { "design-screen" } else { "design-ground" }, id, Some(at));
        }
        _ => {}
    }
}

/// Opens one of our menus at a place in the window.
fn menu(window: &MainWindow, name: &str, subject: &str, at: Option<(f64, f64)>) {
    let place = web::canvas_place();
    let (x, y) = at.unwrap_or((place[0] + 24.0, place[1] + 24.0));
    window.global::<Work>().invoke_list_menu(name.into(), subject.into());
    window.global::<App>().invoke_show(Over::Work, slint::LogicalPosition::new(x as f32, y as f32));
}

// ── What is selected ────────────────────────────────────────────────────────

/// "#rrggbb" or "#rrggbbaa"; see-through for anything else.
fn color(hex: &str) -> Color {
    let digits = hex.trim_start_matches('#');
    let part = |at: usize| digits.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok());
    match (part(0), part(2), part(4)) { (Some(r), Some(g), Some(b)) => Color::from_argb_u8(part(6).unwrap_or(255), r, g, b), _ => Color::from_argb_u8(0, 0, 0, 0) }
}

fn number(value: &Value) -> SharedString {
    let n = (value.as_f64().unwrap_or_default() * 100.0).round() / 100.0;
    if n.fract() == 0.0 { format!("{}", n as i64) } else { n.to_string() }.into()
}

const WEIGHTS: [(u32, &str); 9] = [(100, "Thin"), (200, "Extra light"), (300, "Light"), (400, "Regular"), (500, "Medium"), (600, "Semibold"), (700, "Bold"), (800, "Extra bold"), (900, "Black")];
const SHADOWS: [&str; 5] = ["No shadow", "Small shadow", "Soft shadow", "Large shadow", "Own shadow"];
const STATES: [(&str, &str); 5] = [("", "Normal"), (":hover", "Pointed at"), (":focus-visible", "Has the keyboard"), (":active", "Pressed"), (":disabled", "Can't be used")];

fn facts(said: &Value) -> DesignFacts {
    let f = &said["facts"];
    let sizing = |key: &str| match text(f, key) { "fill" => 1, "hug" => 2, _ => 0 };
    let along = |value: &str| match value { "center" => 1, "flex-end" | "end" => 2, "stretch" | "space-between" => 3, _ => 0 };
    let named = |token: &str, hex: &str| if text(f, token).is_empty() { text(f, hex).to_string() } else { text(f, token).trim_start_matches("--").to_string() }.into();
    let like: Vec<(String, u64)> = f["like"].as_array().into_iter().flatten().map(|one| (text(one, "name").into(), one["count"].as_u64().unwrap_or_default())).collect();
    let all = text(said, "all");
    let count = said["count"].as_u64().unwrap_or_default();
    DesignFacts {
        name: text(said, "name").into(), kind: SharedString::new(), w: number(&f["w"]), h: number(&f["h"]), w_mode: sizing("wmode"), h_mode: sizing("hmode"),
        free: f["free"] == true, x: number(&f["x"]), y: number(&f["y"]), holds: f["holds"] == true,
        layout: match text(f, "layout") { "row" => 1, "column" => 2, "grid" => 3, _ => 0 }, wrap: f["wrap"] == true, gap: number(&f["gap"]), columns: number(&f["columns"]),
        align: along(text(f, "align")), justify: along(text(f, "justify")), pt: number(&f["pt"]), pr: number(&f["pr"]), pb: number(&f["pb"]), pl: number(&f["pl"]),
        is_text: f["text"] == true, is_picture: f["picture"] == true, font: text(f, "font").into(), size: number(&f["size"]),
        weight: WEIGHTS.iter().min_by_key(|one| one.0.abs_diff(f["weight"].as_f64().unwrap_or(400.0) as u32)).map_or("Regular", |one| one.1).into(),
        line: if f["line"].as_f64().unwrap_or_default() == 0.0 { SharedString::new() } else { number(&f["line"]) }, spacing: number(&f["spacing"]),
        side: match text(f, "side") { "center" => 1, "right" | "end" => 2, _ => 0 },
        ink: color(text(f, "inkHex")), ink_name: named("colorToken", "inkHex"), fill: color(text(f, "fillHex")), fill_name: named("fillToken", "fillHex"), has_fill: !text(f, "fillHex").is_empty() || f["image"] == true, image: f["image"] == true,
        border: number(&f["line_"]), edge: color(text(f, "lineHex")), edge_name: named("lineToken", "lineHex"),
        radius: number(&f["radius"]), shadow: SHADOWS[f["shadow"].as_u64().unwrap_or_default().min(4) as usize].into(), opacity: number(&f["opacity"]), blur: number(&f["blur"]), clips: f["clips"] == true,
        reach_at: like.iter().position(|(name, _)| name == all).map_or(0, |at| at as i32 + 1),
        reach: rows(std::iter::once(if count > 1 { "Only these".to_string() } else { "Only this".into() }).chain(like.iter().map(|(name, count)| format!("All {count} {name}"))).map(SharedString::from).collect::<Vec<_>>()),
        state: STATES.iter().find(|one| one.0 == text(said, "state")).map_or("Normal", |one| one.1).into(),
        goes: text(f, "go").into(), locked: f["locked"] == true, hidden: f["hidden"] == true, css: text(f, "css").into(),
    }
}

fn selected(window: &MainWindow, said: &Value) {
    let ui = window.global::<DesignUi>();
    let app = window.global::<App>();
    let (count, screen) = (said["count"].as_i64().unwrap_or_default(), &said["screen"]);
    let layer = said["facts"].is_object();
    let was = STATE.with_borrow_mut(|state| std::mem::replace(&mut state.selection, said.clone()));
    // The colours that are open were for something else.
    if app.get_over() == Over::DesignColour && !ui.get_colour_for().contains(':') && (text(&was, "name"), text(&was["screen"], "id")) != (text(said, "name"), text(screen, "id")) { app.set_over(Over::None) }
    ui.set_zoom(format!("{}%", said["zoom"].as_i64().unwrap_or(100)).into());
    ui.set_chosen(match (count, layer) { (0, _) => 0, (_, false) => 1, (1, true) => 2, _ => 3 });
    if layer { ui.set_facts(facts(said)); }
    ui.set_about(match (count, layer) { (0, _) => String::new(), (1, false) => text(screen, "name").into(), (many, false) => format!("{many} screens"), _ => format!("{} on {}", text(said, "name"), text(screen, "name")) }.into());
    ui.set_screen_name(text(screen, "name").into());
    ui.set_screen_width(number(&screen["width"]));
    ui.set_screen_height(number(&screen["height"]));
    ui.set_screen_of(text(screen, "of").into());
    ui.set_screen_source(text(screen, "source").into());
    let (wide, tall) = (screen["width"].as_u64().unwrap_or_default() as u32, screen["height"].as_u64().unwrap_or_default() as u32);
    ui.set_screen_size(SIZES.iter().find(|one| (one.1, one.2) == (wide, tall)).map_or("Own size", |one| one.0).into());
    ui.set_screen_also(screen["also"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|one| one.to_string()).collect::<Vec<_>>().join(", ").into());
}

/// What you typed, as CSS: a bare number is in points.
fn css(value: &str) -> Option<String> {
    let value = value.trim();
    if value.parse::<f64>().is_ok() { return Some(format!("{value}px")) }
    (!value.is_empty() && value.len() < 120 && !value.contains([';', '{', '}', '<'])).then(|| value.into())
}

fn set(what: &str, value: &str) {
    let style = |set: Value| canvas(&format!("style({set}, {})", json!(what)));
    let at = value.parse::<usize>().unwrap_or_default();
    match what {
        "w" | "h" => { let side = if what == "w" { "width" } else { "height" }; match value.trim().parse::<f64>() { Ok(n) => canvas(&format!("size({}, \"fixed\", {n})", json!(side))), Err(_) => if let Some(value) = css(value) { style(json!({ side: value })) } } }
        "w-mode" | "h-mode" => canvas(&format!("size({}, {}, null)", json!(if what == "w-mode" { "width" } else { "height" }), json!(["fixed", "fill", "hug"][at.min(2)]))),
        "layout" => style(match at { 1 => json!({ "display": "flex", "flex-direction": "row" }), 2 => json!({ "display": "flex", "flex-direction": "column" }), 3 => json!({ "display": "grid", "grid-template-columns": "repeat(2, minmax(0, 1fr))" }), _ => json!({ "display": "block" }) }),
        "columns" => style(json!({ "grid-template-columns": format!("repeat({}, minmax(0, 1fr))", at.clamp(1, 24)) })),
        "align" => style(json!({ "align-items": (["flex-start", "center", "flex-end", "stretch"][at.min(3)]) })),
        "justify" => style(json!({ "justify-content": (["flex-start", "center", "flex-end", "space-between"][at.min(3)]) })),
        "text-align" => style(json!({ "text-align": (["left", "center", "right"][at.min(2)]) })),
        "line-height" => style(json!({ what: if value.trim().is_empty() { "normal".into() } else if value.trim().parse::<f64>().is_ok_and(|n| n < 5.0) { value.trim().to_string() } else { css(value).unwrap_or("normal".into()) } })),
        "border-width" => if let Some(value) = css(value) { style(json!({ what: value, "border-style": "solid" })) },
        "opacity" => if let Ok(n) = value.trim_end_matches('%').trim().parse::<f64>() { style(json!({ what: ((n.clamp(0.0, 100.0)) / 100.0).to_string() })) },
        "blur" => if let Ok(n) = value.trim().parse::<f64>() { let by = if n > 0.0 { format!("blur({n}px)") } else { "none".into() }; style(json!({ "backdrop-filter": by, "-webkit-backdrop-filter": by })) },
        "clips" => style(json!({ "overflow": if value == "1" { "hidden" } else { "visible" } })),
        "screen-width" | "screen-height" => if let Ok(n) = value.trim().parse::<f64>() && let Some(id) = screen_id() { canvas(&format!("screen({}, {})", json!(id), json!({ (if what == "screen-width" { "width" } else { "height" }): n.clamp(120.0, 6_000.0) }))) },
        _ => if let Some(value) = css(value) { style(json!({ what: value })) },
    }
}

fn screen_id() -> Option<String> { STATE.with_borrow(|state| state.selection["screen"]["id"].as_str().map(str::to_string)) }

fn colours(window: &MainWindow, what: &str, x: f32, y: f32) {
    let ui = window.global::<DesignUi>();
    let (shown, words) = STATE.with_borrow(|state| {
        let f = &state.selection["facts"];
        match what.split_once(':') {
            Some((side, name)) => { let one = state.tokens.iter().find(|one| text(one, "name") == name).cloned().unwrap_or_default(); let dark = side == "dark"; (text(&one, if dark && !text(&one, "night").is_empty() { "night" } else { "light" }).to_string(), text(&one, if dark && !text(&one, "dark").is_empty() { "dark" } else { "value" }).to_string()) }
            None => { let (hex, token) = match what { "color" => ("inkHex", "colorToken"), "background" => ("fillHex", "fillToken"), _ => ("lineHex", "lineToken") }; (text(f, hex).to_string(), if text(f, token).is_empty() { text(f, hex).to_string() } else { format!("var({})", text(f, token)) }) }
        }
    });
    ui.set_colour(if shown.is_empty() { Color::from_rgb_u8(0x80, 0x80, 0x80) } else { color(&shown) });
    ui.set_colour_text(words.into());
    ui.set_colour_none(matches!(what, "background" | "border-color") || what.starts_with("dark:"));
    ui.set_colour_for(what.into());
    window.global::<App>().invoke_show(Over::DesignColour, slint::LogicalPosition::new(x, y));
}

fn pick_colour(window: &MainWindow, value: &str) {
    let what = window.global::<DesignUi>().get_colour_for();
    if !value.is_empty() && css(value).is_none() { return }
    if let Some((side, name)) = what.split_once(':') { return canvas(&format!("token({}, {}, {})", json!(name), if value.is_empty() { Value::Null } else { json!(value) }, side == "dark")) }
    let set = match (what.as_str(), value) {
        ("border-color", "") => json!({ "border-width": "0" }),
        ("border-color", value) => if window.global::<DesignUi>().get_facts().border == "0" { json!({ "border-color": value, "border-width": "1px", "border-style": "solid" }) } else { json!({ "border-color": value }) },
        ("background", "") => json!({ "background": "none" }),
        (what, value) => json!({ what: value }),
    };
    canvas(&format!("style({set}, {})", json!(format!("colour{what}"))));
}

// ── The talk ────────────────────────────────────────────────────────────────

fn talk(window: &MainWindow) {
    let ui = window.global::<DesignUi>();
    let Some((said, name, root, busy, screens, built, matches)) = now(|live| {
        let said = live.design.said.iter().map(|one| DesignSaid { yours: one.yours, text: one.text.as_str().into(), drew: one.drew.join(", ").into(), problem: one.problem.as_str().into() }).collect::<Vec<_>>();
        let matches = live.design.matches.iter().map(|(screen, one)| DesignMatch { screen: screen.as_str().into(), score: format!("{:.0}", one.score.floor()).into(), good: one.score >= compare::SAME, about: when::ago(one.at, when::now()).into() }).collect::<Vec<_>>();
        (said, live.design.name.clone(), live.design.root.clone(), live.job.is_some(), live.design.screens.len(), !live.design.handed.is_empty(), matches)
    }) else { return };
    ui.set_said(kept(ui.get_said(), said));
    ui.set_name(name.into());
    ui.set_project(project_name(&root).into());
    ui.set_busy(busy);
    ui.set_screens(screens as i32);
    ui.set_building(built);
    ui.set_matches(kept(ui.get_matches(), matches));
}

fn model_now() -> String { DESK.with_borrow(model_in) }

/// The picker already holds the list when it asks.
fn model_in(desk: &super::work::Desk) -> String {
    let store = engine::device::store();
    let wanted = store.get(MODEL).filter(|id| !id.is_empty()).or_else(|| Some(engine::device::settings::read().text("defaultKodeModel").to_string()).filter(|id| !id.is_empty()));
    let usable = |id: &str| desk.lists.models.iter().any(|one| one.id == id && one.included);
    match wanted { Some(id) if usable(&id) || desk.lists.models.is_empty() => id, _ => if usable(engine::api::KODE_MODEL) { engine::api::KODE_MODEL.into() } else { desk.lists.models.iter().find(|one| one.included).map_or(engine::api::KODE_MODEL.into(), |one| one.id.clone()) } }
}

/// The name on the button; the models may have come since.
pub fn model_shown(window: &MainWindow) {
    let (ui, id) = (window.global::<DesignUi>(), model_now());
    DESK.with_borrow(|desk| {
        let one = desk.lists.models.iter().find(|one| one.id == id);
        ui.set_model(one.map_or("Kode 1.0", |one| one.name.as_str()).into());
        ui.set_model_logo(one.map_or("kontinue", |one| one.logo.as_str()).into());
    });
}

pub fn choose_model(window: &MainWindow, id: &str) { engine::device::store().set(MODEL, id.into()); model_shown(window); }
pub fn choose_effort(effort: &str) { engine::device::store().set(EFFORT, effort.into()); }
pub fn tuned(desk: &super::work::Desk) -> Composer { let effort = engine::device::store().get(EFFORT).unwrap_or_default(); Composer { model_id: model_in(desk), asked: effort.clone(), effort, ..Composer::default() } }

/// "A checkout for a flower shop" from what you asked.
fn title(words: &str) -> String {
    let first = words.lines().find(|line| !line.trim().is_empty()).unwrap_or("Design").trim();
    let bare = ["design me", "design", "create", "make me", "make", "draw me", "draw", "build", "i want", "i need"].iter().find_map(|start| first.to_lowercase().starts_with(&format!("{start} ")).then(|| first[start.len()..].trim())).unwrap_or(first);
    // Six words at most, and not cut in the middle of "for a small shop".
    let mut words: Vec<&str> = bare.split([',', '.', ':', ';']).next().unwrap_or(bare).split_whitespace().collect();
    if words.len() > 6 {
        const JOINS: [&str; 12] = ["for", "with", "of", "to", "in", "on", "and", "that", "where", "which", "from", "like"];
        let end = words.iter().take(7).rposition(|word| JOINS.contains(&word.to_lowercase().as_str())).filter(|at| *at > 1).unwrap_or(6);
        words.truncate(end);
    }
    let short: String = words.join(" ").chars().take(42).collect();
    let mut letters = short.trim().chars();
    letters.next().map_or("Design".into(), |one| one.to_uppercase().collect::<String>() + letters.as_str())
}

fn begin(window: &MainWindow, root: &str, name: &str, then: impl FnOnce(&MainWindow, String) + Send + 'static) {
    let (design, folder) = (Design::new(name, root), root.to_string());
    let read = async move { if folder.is_empty() { None } else { tokio::task::spawn_blocking(move || project::read(folder.as_ref())).await.ok() } };
    later(window, read, move |window, style| {
        let mut design = design;
        design.css = style.as_ref().map(Style::seed).unwrap_or_default();
        let id = design.id.clone();
        if let Some(error) = shelf().and_then(|shelf| shelf.save(&design).err()) { return notice(window, format!("The design couldn't be saved: {error}")) }
        STATE.with_borrow_mut(|state| state.live.insert(id.clone(), Live { design, style: style.map(Arc::new), job: None }));
        open(window, &id);
        then(window, id);
    });
}

fn send(window: &MainWindow) {
    let ui = window.global::<DesignUi>();
    let words = ui.get_draft().trim().to_string();
    if words.is_empty() || ui.get_busy() { return }
    if STATE.with_borrow(|state| state.agents.is_none()) { return notice(window, "You're offline. Try again when you're connected.") }
    ui.set_draft("".into());
    let tries = ui.get_tries().max(1) as u32;
    ui.set_tries(1);
    let root = STATE.with_borrow(|state| state.root.clone());
    if open_id().is_empty() { return begin(window, &root, &title(&words), move |window, id| ask_for(window, &id, words, None, tries)) }
    let (id, window) = (open_id(), window.clone_strong());
    let _ = slint::spawn_local(async move {
        let view = STATE.with_borrow(|state| state.view.clone().filter(|_| state.ready && state.selection["count"].as_i64().unwrap_or_default() > 0));
        let picked = match view { Some(view) => serde_json::from_value::<Value>(web::ask(&view, "K.context()").await).ok().filter(Value::is_object), None => None };
        let picked = picked.map(|one| Picked { screen: text(&one, "screen").into(), width: one["width"].as_u64().unwrap_or_default() as u32, html: text(&one, "html").into(), css: text(&one, "css").into() });
        ask_for(&window, &id, words, picked, tries);
    });
}

fn ask_for(window: &MainWindow, id: &str, words: String, picked: Option<Picked>, tries: u32) {
    let added = STATE.with_borrow_mut(|state| std::mem::take(&mut state.pictures));
    pictures(window);
    let (mut paths, mut urls) = (Vec::new(), Vec::new());
    for one in added {
        match shelf().map(|shelf| shelf.keep(id, &one.name, &one.bytes)) {
            Some(Ok(path)) => { paths.push(format!("{path} ({} by {})", one.size.0, one.size.1)); urls.push(one.url); }
            _ => notice(window, format!("{} couldn't be kept.", one.name)),
        }
    }
    let asked = if paths.is_empty() { words.clone() } else { format!("{words}\n\nPictures that come with this, by the paths a screen can use: {}. Look at them first. When they show how something should look, follow them closely.", paths.join(", ")) };
    STATE.with_borrow_mut(|state| if let Some(live) = state.live.get_mut(id) { live.design.said.push(Said { yours: true, text: words, ..Said::default() }); live.design.said.push(Said::default()); });
    let model = model_now();
    let agent = models::agent_model(&model).map(|(agent, _)| agent.to_string());
    let prompt = STATE.with_borrow(|state| {
        let live = state.live.get(id)?;
        // What stands last in the talk is the place for the answer.
        let mut design = live.design.clone();
        design.said.pop();
        let goes_on = agent.is_some() && live.design.session.as_ref().is_some_and(|(had, _)| Some(had) == agent.as_ref()) && !live.design.known.is_empty();
        Some(ask::prompt(&Ask { design: &design, text: &asked, picked: picked.as_ref(), style: live.style.as_deref(), goes_on, tries }))
    });
    if let Some(prompt) = prompt { turn(window, id, prompt, urls, model, false, Vec::new()); }
}

/// One run of the agent. It may only read; what it draws is in its answer.
fn turn(window: &MainWindow, id: &str, prompt: String, pictures: Vec<String>, model: String, again: bool, drew: Vec<String>) {
    let agent = models::agent_model(&model).map(|(agent, _)| agent.to_string());
    let Some((agents, run, root, session)) = STATE.with_borrow_mut(|state| {
        state.runs += 1;
        let (run, agents) = (state.runs, state.agents.clone()?);
        let live = state.live.get_mut(id)?;
        let session = live.design.session.clone().filter(|(had, _)| Some(had) == agent.as_ref()).map(|one| one.1);
        live.job = Some(Job { run, running: None, base: live.design.clone(), shown: live.design.clone(), again, drew, agent: agent.clone() });
        Some((agents, run, live.design.root.clone(), session))
    }) else { return };
    let effort = engine::device::store().get(EFFORT).filter(|one| !one.is_empty());
    let turn = Turn { root: Some(root).filter(|root| !root.is_empty()), model, mode: if agent.is_some() { "supervised" } else { "plan" }.into(), text: prompt, pictures, session, effort, ..Turn::default() };
    let (weak, whole, posted) = (window.as_weak(), Arc::new(Mutex::new(String::new())), Arc::new(AtomicBool::new(false)));
    let mine = id.to_string();
    let on = move |act: Box<dyn FnOnce(&MainWindow, &str) + Send>| { let mine = mine.clone(); let _ = weak.upgrade_in_event_loop(move |window| act(&window, &mine)); };
    let handle = STATE.with_borrow(|state| state.runtime.clone());
    let _inside = handle.as_ref().map(tokio::runtime::Handle::enter);
    let running = agents.run(turn, Arc::new(move |heard| match heard {
        Run::Text(more) => {
            whole.lock().unwrap().push_str(&more);
            if posted.swap(true, Ordering::Relaxed) { return }
            let (whole, posted) = (whole.clone(), posted.clone());
            // A few times a second is enough to watch it draw.
            on(Box::new(move |window, id| { let (weak, id) = (window.as_weak(), id.to_string()); Timer::single_shot(Duration::from_millis(140), move || { posted.store(false, Ordering::Relaxed); let said = whole.lock().unwrap().clone(); if let Some(window) = weak.upgrade() { came(&window, &id, run, &said) } }) }));
        }
        Run::Thought(_) => on(Box::new(move |window, id| doing(window, id, run, "Thinking about it"))),
        Run::Step(step) if step.running() => on(Box::new(move |window, id| doing(window, id, run, &step.description))),
        Run::Session(session) => on(Box::new(move |_, id| STATE.with_borrow_mut(|state| if let Some(live) = state.live.get_mut(id) && let Some(agent) = live.job.as_ref().and_then(|job| job.agent.clone()) { live.design.session = Some((agent, session)) }))),
        Run::Approve(_, reply) => drop(reply.send(false)),
        Run::Choose(_, reply) => drop(reply.send(Vec::new())),
        Run::Ended(end) => {
            let said = whole.lock().unwrap().clone();
            // Some say it all again at the end; some only there.
            let said = if ask::read(&end.text).screens.len() + ask::read(&end.text).changes.len() > 0 || said.trim().is_empty() { end.text.clone() } else { said };
            on(Box::new(move |window, id| ended(window, id, run, said, end.stopped, end.error)));
        }
        _ => {}
    }));
    STATE.with_borrow_mut(|state| if let Some(job) = state.live.get_mut(id).and_then(|live| live.job.as_mut()).filter(|job| job.run == run) { job.running = Some(running) });
    if open_id() == id { window.global::<DesignUi>().set_doing(if again { "Trying those lines again" } else { "Starting" }.into()); talk(window); } else { cards(window) }
}

fn doing(window: &MainWindow, id: &str, run: u64, what: &str) {
    if open_id() == id && now(|live| live.job.as_ref().is_some_and(|job| job.run == run)) == Some(true) { window.global::<DesignUi>().set_doing(what.lines().next().unwrap_or_default().into()) }
}

fn stop(running: Option<Arc<dyn Running>>) {
    let handle = STATE.with_borrow(|state| state.runtime.clone());
    let _inside = handle.as_ref().map(tokio::runtime::Handle::enter);
    if let Some(running) = running { running.stop() }
}

/// What the canvas has to draw to get from one to the other.
fn between(from: &Design, to: &Design, drawing: &str, done: bool) -> Option<String> {
    let screens: Vec<Value> = to.screens.iter().filter(|one| from.screen(&one.name).is_none_or(|had| (&had.html, had.width, had.height) != (&one.html, one.width, one.height)))
        .map(|one| json!({ "name": one.name, "of": one.of, "width": one.width, "height": one.height, "html": one.html })).collect();
    let gone: Vec<&str> = from.screens.iter().filter(|one| to.screen(&one.name).is_none()).map(|one| one.name.as_str()).collect();
    if !done && screens.is_empty() && gone.is_empty() && from.css == to.css { return None }
    Some(format!("draw({})", json!({ "css": if from.css == to.css { Value::Null } else { json!(to.css) }, "screens": screens, "gone": gone, "drawing": drawing, "done": done })))
}

/// More of the answer: what is whole of it shows already.
fn came(window: &MainWindow, id: &str, run: u64, said: &str) {
    let reply = ask::read(said);
    let call = STATE.with_borrow_mut(|state| {
        let live = state.live.get_mut(id)?;
        let job = live.job.as_mut().filter(|job| job.run == run)?;
        let mut next = job.base.clone();
        ask::apply(&mut next, &reply);
        let call = between(&job.shown, &next, &reply.at, false);
        job.shown = next;
        if !job.again && let Some(last) = live.design.said.last_mut() { last.text = reply.text.clone(); }
        call
    });
    if open_id() != id { return }
    if let Some(call) = call { canvas(&call) }
    window.global::<DesignUi>().set_doing(if reply.at.is_empty() { "Writing".into() } else { format!("Drawing {}", reply.at) }.into());
    talk(window);
}

fn ended(window: &MainWindow, id: &str, run: u64, said: String, stopped: bool, error: Option<String>) {
    let reply = ask::read(&said);
    let shown = open_id() == id && STATE.with_borrow(|state| state.ready);
    let Some((call, lost, name)) = STATE.with_borrow_mut(|state| {
        let live = state.live.get_mut(id)?;
        let job = live.job.take_if(|job| job.run == run)?;
        let mut next = job.base.clone();
        let (new, lost) = ask::apply(&mut next, &reply);
        // The canvas may hold more than the end of it: half a screen, when it was stopped.
        let call = between(&job.shown, &next, "", true);
        let had: Vec<String> = live.design.screens.iter().map(|one| one.id.clone()).collect();
        // What you changed meanwhile stays, except where it drew.
        if next.css != job.base.css { live.design.css = next.css.clone(); }
        for one in &next.screens {
            if job.base.screen(&one.name).is_some_and(|was| was.html == one.html && (was.width, was.height) == (one.width, one.height)) { continue }
            match live.design.screens.iter_mut().find(|had| had.name.eq_ignore_ascii_case(&one.name)) { Some(had) => { had.html = one.html.clone(); (had.width, had.height) = (one.width, one.height) } None => live.design.screens.push(one.clone()) }
        }
        live.design.screens.retain(|one| next.screen(&one.name).is_some() || job.base.screen(&one.name).is_none());
        design::place(&mut live.design, &had);
        let mut drew = job.drew;
        for one in new { if !drew.contains(&one) { drew.push(one) } }
        let again = !lost.is_empty() && !job.again && !stopped && error.is_none();
        let nothing = drew.is_empty() && reply.text.is_empty();
        if let Some(last) = live.design.said.last_mut() {
            if !job.again || last.text.is_empty() { last.text = reply.text.clone(); }
            last.drew = drew.clone();
            last.problem = if let Some(error) = &error { error.clone() } else if stopped { "Stopped before it was done.".into() } else if !lost.is_empty() && !again { "Some changes couldn't be placed. Ask for them again.".into() } else if nothing { "It answered with nothing.".into() } else { String::new() };
        }
        if live.design.session.is_some() { live.design.seen(); }
        live.design.changed = when::now();
        if let Some(shelf) = &state.shelf && let Err(error) = shelf.save(&live.design) { tracing::error!(%error, "a design wasn't saved"); }
        Some((call, if again { Some((ask::again(&lost), drew)) } else { None }, live.design.name.clone()))
    }) else { return };
    if shown && let Some(call) = call { canvas(&call) }
    if let Some((asked, drew)) = lost {
        let model = model_now();
        // Its own memory has the rest; one without gets the whole design again.
        let prompt = STATE.with_borrow(|state| state.live.get(id).map(|live| if live.design.session.is_some() && models::agent_model(&model).is_some() { asked.clone() } else { ask::prompt(&Ask { design: &live.design, text: &asked, picked: None, style: live.style.as_deref(), goes_on: false, tries: 1 }) }));
        if let Some(prompt) = prompt { return turn(window, id, prompt, Vec::new(), model, true, drew) }
    }
    if open_id() == id { talk(window) } else { cards(window) }
    if error.is_none() && !stopped && (open_id() != id || !in_front(window)) { notice(window, format!("{name} is drawn.")) }
    let _ = slint::spawn_local(thumb(window.clone_strong(), id.into()));
}

// ── Pictures ────────────────────────────────────────────────────────────────

fn pictures(window: &MainWindow) {
    let shown = STATE.with_borrow(|state| state.pictures.iter().map(|one| DesignPicture { name: one.name.as_str().into(), picture: one.image.clone() }).collect::<Vec<_>>());
    window.global::<DesignUi>().set_pictures(rows(shown));
}

fn read_picture(name: String, bytes: Vec<u8>) -> Option<(String, Vec<u8>, String, image::RgbaImage, (u32, u32))> {
    use base64::Engine as _;
    let whole = image::load_from_memory(&bytes).ok()?;
    let size = (whole.width(), whole.height());
    let small = if size.0.max(size.1) > PICTURE { whole.thumbnail(PICTURE, PICTURE) } else { whole.clone() };
    let mut png = std::io::Cursor::new(Vec::new());
    small.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png.into_inner()));
    // What a browser can't show is kept as PNG.
    let known = matches!(image::guess_format(&bytes), Ok(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP | image::ImageFormat::Gif));
    let (name, bytes) = if known { (name, bytes) } else { let mut png = std::io::Cursor::new(Vec::new()); whole.write_to(&mut png, image::ImageFormat::Png).ok()?; (format!("{}.png", name.rsplit_once('.').map_or(name.as_str(), |one| one.0)), png.into_inner()) };
    Some((name, bytes, url, whole.thumbnail(160, 160).into_rgba8(), size))
}

/// Pictures for your next message.
fn add(window: &MainWindow, found: Vec<(String, Vec<u8>)>) {
    let read = async move { tokio::task::spawn_blocking(move || found.into_iter().map(|(name, bytes)| read_picture(name.clone(), bytes).ok_or(name)).collect::<Vec<_>>()).await.unwrap_or_default() };
    later(window, read, |window, all| {
        for one in all {
            match one {
                Ok((name, bytes, url, small, size)) => STATE.with_borrow_mut(|state| if state.pictures.len() < 8 { state.pictures.push(Added { name, bytes, url, image: picture(small), size }) }),
                Err(name) => notice(window, format!("{name} isn't a picture.")),
            }
        }
        pictures(window);
    });
}

fn choose_pictures(window: &MainWindow, many: impl FnOnce(&MainWindow, Vec<(String, Vec<u8>)>) + 'static) {
    let weak = window.as_weak();
    let asked = rfd::AsyncFileDialog::new().set_title("Add pictures").add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "gif"]).pick_files();
    let _ = slint::spawn_local(async move {
        let mut found = Vec::new();
        for one in asked.await.unwrap_or_default() { found.push((one.file_name(), one.read().await)); }
        if let (Some(window), false) = (weak.upgrade(), found.is_empty()) { many(&window, found) }
    });
}

/// Puts a picture on the canvas.
fn put(window: &MainWindow, name: String, bytes: Vec<u8>) {
    let id = open_id();
    let read = async move { tokio::task::spawn_blocking(move || read_picture(name, bytes)).await.ok().flatten() };
    later(window, read, move |window, came| {
        let Some((name, bytes, _, _, (w, h))) = came else { return notice(window, "That isn't a picture.") };
        match shelf().map(|shelf| shelf.keep(&id, &name, &bytes)) {
            Some(Ok(path)) => canvas(&format!("picture({}, {w}, {h})", json!(path))),
            _ => notice(window, "The picture couldn't be kept."),
        }
    });
}

fn choose_picture(window: &MainWindow) { choose_pictures(window, |window, found| if let Some((name, bytes)) = found.into_iter().next() { put(window, name, bytes) }) }

/// What was copied in the canvas, or a picture from elsewhere.
fn paste(window: &MainWindow) {
    let copied = arboard::Clipboard::new().ok().and_then(|mut board| board.get_image().ok());
    match copied.and_then(|one| image::RgbaImage::from_raw(one.width as u32, one.height as u32, one.bytes.into_owned())) {
        Some(one) => { let mut png = std::io::Cursor::new(Vec::new()); if image::DynamicImage::from(one).write_to(&mut png, image::ImageFormat::Png).is_ok() { put(window, "Pasted.png".into(), png.into_inner()) } }
        None => canvas("paste()"),
    }
}

// ── Building it ─────────────────────────────────────────────────────────────

fn kind_of(id: &str, design: &Design, screen: &str, dark: bool) -> Option<Kind> { Some(Kind::Drawn { html: design::page(design, design.screen(screen)?, FILES, dark), files: files(id, &design.root) }) }

fn png(from: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::from(from.clone()).into_rgb8().write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Takes every picture and measure, writes them into the project, and starts an
/// agent there with all of it.
fn build(window: &MainWindow) {
    let id = open_id();
    let Some(design) = now(|live| live.design.clone()) else { return };
    if design.root.is_empty() { return menu(window, "design-root", &id, None) }
    let wants = handoff::views(&design);
    if wants.is_empty() { return notice(window, "Draw a screen first.") }
    let ui = window.global::<DesignUi>();
    ui.set_preparing(true);
    notice(window, format!("Taking {} for the agent.", if wants.len() == 1 { "a picture".into() } else { format!("{} pictures", wants.len()) }));
    let window = window.clone_strong();
    let _ = slint::spawn_local(async move {
        let done = hand_over(&window, &id, &design, wants).await;
        window.global::<DesignUi>().set_preparing(false);
        match done {
            Ok(()) => notice(&window, "The agent has the design: its pictures, code, measures and your project's style."),
            Err(problem) => notice(&window, problem),
        }
    });
}

async fn hand_over(window: &MainWindow, id: &str, design: &Design, wants: Vec<Wants>) -> Result<(), String> {
    let mut shots = Vec::new();
    for one in wants {
        let kind = kind_of(id, design, &one.screen, one.dark).ok_or("A screen is gone.")?;
        let taken = web::take(window, kind, f64::from(one.width), f64::from(one.height), one.dark).await?;
        let png = png(&taken.picture).ok_or("A picture couldn't be made.")?;
        shots.push((one, Shot { png, seen: taken.seen, height: taken.height }));
    }
    let (style, shelf) = (STATE.with_borrow(|state| state.live.get(id).and_then(|live| live.style.clone())), shelf().ok_or("The design couldn't be found.")?);
    let (design, root) = (design.clone(), design.root.clone());
    let handed = tauri::async_runtime::spawn_blocking(move || {
        let style = style.unwrap_or_else(|| Arc::new(project::read(design.root.as_ref())));
        let handed = handoff::write(&shelf, &design, &style, design.root.as_ref(), &shots).map_err(|error| format!("{error:#}"))?;
        // Sharp enough to read, small enough to send.
        let mut files = Vec::new();
        for file in &handed.pictures {
            let Ok(picture) = image::open(file) else { continue };
            let picture = picture.into_rgba8();
            if let Ok(one) = attachments::pasted(picture.width() as usize, picture.height() as usize, picture.into_raw()) { files.push(one.called(&file.file_stem().unwrap_or_default().to_string_lossy())); }
            if !attachments::fit(&files) { files.pop(); break }
        }
        Ok::<_, String>((handed, files))
    }).await.map_err(|error| error.to_string())??;
    let (handed, files) = handed;
    STATE.with_borrow_mut(|state| if let Some(live) = state.live.get_mut(id) { live.design.handed = handed.folder; if let Some(shelf) = &state.shelf { let _ = shelf.save(&live.design); } if let Some(tell) = &state.tell { tell(Do::Build { root, text: handed.prompt, files }) } });
    talk(window);
    window.global::<App>().set_page(Page::Work);
    Ok(())
}

/// Shows how close a built page is to a screen.
fn compare_with(window: &MainWindow, screen: &str) {
    let ui = window.global::<DesignUi>();
    // The one that is selected, when none is named.
    let selected = STATE.with_borrow(|state| text(&state.selection["screen"], "name").to_string());
    let Some((first, url)) = now(|live| {
        let design = &live.design;
        let first = design.screen(screen).or_else(|| design.screen(&selected)).or_else(|| handoff::chosen(design).first().copied()).map(|one| one.name.clone()).unwrap_or_default();
        let url = design.matches.get(&first).map(|one| one.url.clone()).unwrap_or_default();
        (first, url)
    }) else { return };
    if ui.get_compare_screen() != first.as_str() { ui.set_has_built(false); ui.set_check_problem("".into()); }
    if !url.is_empty() { ui.set_page_url(url.into()); }
    ui.set_compare_screen(first.into());
    ui.set_comparing(true);
}

fn check(window: &MainWindow) {
    let ui = window.global::<DesignUi>();
    let (id, name, url) = (open_id(), ui.get_compare_screen().to_string(), crate::web::address(&ui.get_page_url()));
    let Some(design) = now(|live| live.design.clone()) else { return };
    let Some(screen) = design.screen(&name).cloned() else { return };
    ui.set_page_url(url.as_str().into());
    ui.set_checking(true);
    ui.set_check_problem("".into());
    let (window, dark) = (window.clone_strong(), ui.get_dark());
    let _ = slint::spawn_local(async move {
        let done = async {
            let kind = kind_of(&id, &design, &name, dark).ok_or("That screen is gone.")?;
            let drawn = web::take(&window, kind, screen.width, screen.height, dark).await?;
            let built = web::take(&window, Kind::Unseen(url.clone()), screen.width, screen.height, dark).await?;
            let wide = screen.width as u32;
            tauri::async_runtime::spawn_blocking(move || {
                let (picture, marked) = compare::pictures(&drawn.picture, &built.picture, wide);
                (compare::report(&drawn.seen, &built.seen, picture), drawn.picture, built.picture, marked)
            }).await.map_err(|error| error.to_string())
        }.await;
        let ui = window.global::<DesignUi>();
        ui.set_checking(false);
        match done {
            Ok((report, drawn, built, marked)) => {
                ui.set_score(format!("{:.0}", report.score.floor()).into());
                ui.set_good(report.score >= compare::SAME);
                ui.set_notes(rows(report.notes.iter().map(SharedString::from).collect::<Vec<_>>()));
                (ui.set_drawn(picture(drawn)), ui.set_built(picture(built)), ui.set_marked(picture(marked)));
                ui.set_has_built(true);
                matched(&id, &name, Match { score: report.score, url, at: when::now(), notes: report.notes });
                talk(&window);
            }
            Err(problem) => { ui.set_has_built(false); ui.set_check_problem(problem.into()); }
        }
    });
}

fn matched(id: &str, screen: &str, one: Match) {
    if !load(id) { return }
    STATE.with_borrow_mut(|state| {
        let Some(live) = state.live.get_mut(id) else { return };
        live.design.matches.insert(screen.into(), one);
        if let Some(shelf) = &state.shelf { let _ = shelf.save(&live.design); }
        // It was only opened for this.
        if state.open != id && state.live.get(id).is_some_and(|live| live.job.is_none()) { state.live.remove(id); }
    });
}

/// The agent that builds checks its own page: the same check, answered in words.
pub async fn judge(window: MainWindow, args: Value, root: String) -> Result<Value, String> {
    let url = crate::web::address(text(&args, "url"));
    if text(&args, "url").trim().is_empty() || !crate::web::is_page(&url) { return Err("url is required: the address of the built page, like \"localhost:3000/login\".".into()) }
    let wanted = handoff::wanted(root.as_ref(), text(&args, "design"), text(&args, "screen"), args["width"].as_u64().map(|one| one as u32), args["dark"] == true).map_err(|error| format!("{error:#}"))?;
    let view = wanted.view.clone();
    web::may_use(&window, &url).await?;
    let began = std::time::Instant::now();
    let built = web::take(&window, Kind::Unseen(url.clone()), f64::from(view.width), f64::from(view.height), view.dark).await?;
    let took = began.elapsed();
    let (id, screen, own) = (wanted.id.clone(), view.screen.clone(), !view.dark && !wanted.file.ends_with(&format!("-{}", view.width)));
    let (report, file) = tauri::async_runtime::spawn_blocking(move || {
        let drawn = image::load_from_memory(&wanted.shot.png).map_err(|error| error.to_string())?.into_rgba8();
        let (score, marked) = compare::pictures(&drawn, &built.picture, view.width);
        let report = compare::report(&wanted.shot.seen, &built.seen, score);
        let folder = wanted.folder.join("checks");
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        for (name, one) in [("built", &built.picture), ("differences", &marked)] { image::DynamicImage::from(one.clone()).thumbnail(1_400, 4_000).into_rgb8().save(folder.join(format!("{}-{name}.png", wanted.file))).map_err(|error| error.to_string())?; }
        Ok::<_, String>((report, folder.join(format!("{}-differences.png", wanted.file))))
    }).await.map_err(|error| error.to_string())??;
    tracing::info!(opened = took.as_millis(), compared = (began.elapsed() - took).as_millis(), score = report.score, "checked a page against its design");
    if own { matched(&id, &screen, Match { score: report.score, url: url.clone(), at: when::now(), notes: report.notes.clone() }); if open_id() == id { talk(&window) } }
    let head = format!("{screen} at {}px{}: {:.1} of 100 (layout and styles {:.1}, picture {:.1}).", view.width, if view.dark { " in the dark" } else { "" }, report.score, report.layout, report.picture);
    let next = if report.score >= compare::SAME { "It matches the design. Check the next screen, or finish.".to_string() } else { format!("Fix these, then check again. It matches from {:.0}.", compare::SAME) };
    Ok(json!({ "text": format!("{head}\n{next}{}", if report.notes.is_empty() { String::new() } else { format!("\n\n{}", report.notes.iter().map(|one| format!("- {one}")).collect::<Vec<_>>().join("\n")) }), "picture": file }))
}

/// Has the thread that builds it fix what differs.
fn fix(window: &MainWindow) {
    let ui = window.global::<DesignUi>();
    let (screen, url) = (ui.get_compare_screen(), ui.get_page_url());
    let Some((folder, root)) = now(|live| (live.design.handed.clone(), live.design.root.clone())) else { return };
    let notes: Vec<String> = { use slint::Model; ui.get_notes().iter().map(|one| format!("- {one}")).collect() };
    let said = format!("The built page {url} doesn't match the screen \"{screen}\" of the design in `{folder}` yet ({} of 100). What differs:\n\n{}\n\nFix these, then run `design_check` for this screen until it matches.", ui.get_score(), notes.join("\n"));
    STATE.with_borrow(|state| if let Some(tell) = &state.tell { tell(Do::Compose { chat: None, root, text: said, send: true }) });
    window.global::<App>().set_page(Page::Work);
}

// ── From a page ─────────────────────────────────────────────────────────────

fn in_front(window: &MainWindow) -> bool { window.global::<App>().get_page() == Page::Work && window.global::<super::Work>().get_drawing() }

/// Brings its tab to the front. It needs the width more than the side panel does.
pub fn show(window: &MainWindow) {
    super::places::tell(crate::work::Do::Design(None));
    window.global::<App>().set_page(Page::Work);
    window.global::<super::Work>().set_panel(false);
}

/// What its tab is called: the open design's name.
pub fn tab_title(window: &MainWindow) -> Option<String> {
    let ui = window.global::<DesignUi>();
    (!ui.get_open().is_empty()).then(|| ui.get_name().to_string()).filter(|name| !name.is_empty())
}

/// The page in the browser becomes a design: its real HTML and the CSS it uses.
pub fn take(window: &MainWindow, view: Rc<View>, url: String) {
    let window = window.clone_strong();
    let _ = slint::spawn_local(async move { let came = web::ask(&view, "window.__kontinue.take()").await; taken(&window, &came, &url) });
}

fn taken(window: &MainWindow, came: &Value, url: &str) {
    if text(came, "html").is_empty() { return notice(window, "That page couldn't be read.") }
    let local = url.contains("://localhost") || url.contains("://127.0.0.1");
    let root = if local { super::work::front_root() } else { STATE.with_borrow(|state| state.root.clone()) };
    let name = Some(text(came, "title").split([ '|', '·', '•']).next().unwrap_or_default().trim().to_string()).filter(|name| !name.is_empty()).unwrap_or("Page".into());
    let (wide, tall) = (came["width"].as_f64().unwrap_or(1440.0).round(), came["height"].as_f64().unwrap_or(900.0).round());
    let screen = Screen { id: "page".into(), name: name.chars().take(40).collect(), width: wide, height: tall, html: ask::clean(text(came, "html")), html_class: text(came, "htmlClass").into(), body_class: text(came, "bodyClass").into(), source: url.into(), ..Screen::default() };
    let (mut design, css) = (Design::new(&screen.name, &root), ask::clean_css(text(came, "css")));
    (design.css, design.screens) = (css, vec![screen]);
    let id = design.id.clone();
    if let Some(error) = shelf().and_then(|shelf| shelf.save(&design).err()) { return notice(window, format!("The design couldn't be saved: {error}")) }
    STATE.with_borrow_mut(|state| state.live.insert(id.clone(), Live { design, style: None, job: None }));
    show(window);
    open(window, &id);
}

/// Opens an address nobody sees and makes a design of it.
fn from_address(window: &MainWindow, typed: &str) {
    let url = crate::web::address(typed);
    notice(window, format!("Opening {url}"));
    let window = window.clone_strong();
    let _ = slint::spawn_local(async move {
        let came = async {
            web::reach(&url).await?;
            let loaded = Rc::new(std::cell::Cell::new(false));
            let hear = { let loaded = loaded.clone(); move |said| if matches!(said, Heard::Loaded(_)) { loaded.set(true) } };
            let per = web::per_point(&window);
            let view = View::open(&window, Kind::Unseen(url.clone()), [-20_000.0, 0.0, 1440.0 / per, 900.0 / per], hear).map_err(|error| error.to_string())?;
            for _ in 0..200 { if loaded.get() { break } web::rest(100).await; }
            web::rest(900).await;
            Ok::<_, String>(web::ask(&view, "window.__kontinue.take()").await)
        }.await;
        match came { Ok(came) => { window.global::<App>().set_notice("".into()); taken(&window, &came, &url) } Err(problem) => notice(&window, problem) }
    });
}

// ── Menus ───────────────────────────────────────────────────────────────────

fn bare(id: &str, label: &str) -> MenuLineItem { MenuLineItem { id: id.into(), label: label.into(), ..plain() } }
fn typed(id: &str, now: &str, hint: &str, action: &str) -> MenuLineItem { MenuLineItem { id: id.into(), label: now.into(), note: hint.into(), about: action.into(), field: true, ..plain() } }

/// The menus of Design.
pub fn list(desk: &super::work::Desk, name: &str, subject: &str) -> Option<List> {
    if !name.starts_with("design-") { return None }
    let places = |root: &str| desk.lists.projects.iter().map(|one| chosen(item(&format!("in:{}", one.path), &one.name, Mark::Folder), one.path == root)).collect::<Vec<_>>();
    let mut wide = 232.0;
    let items = STATE.with_borrow(|state| {
        let (said, design) = (&state.selection, state.live.get(&state.open).map(|live| &live.design));
        let f = &said["facts"];
        match name {
            "design-reach" => std::iter::once(chosen(bare("", "Only this"), text(said, "all").is_empty())).chain(f["like"].as_array().into_iter().flatten().map(|one| chosen(bare(text(one, "name"), &format!("All {} {}", one["count"], text(one, "name"))), text(said, "all") == text(one, "name")))).collect(),
            "design-state" => STATES.iter().map(|(id, label)| chosen(bare(id, label), text(said, "state") == *id)).collect(),
            "design-weight" => WEIGHTS.iter().map(|(id, label)| chosen(bare(&id.to_string(), label), f["weight"].as_u64() == Some(u64::from(*id)))).collect(),
            "design-shadow" => SHADOWS.iter().take(4).enumerate().map(|(at, label)| chosen(bare(&at.to_string(), label), f["shadow"].as_u64() == Some(at as u64))).collect(),
            "design-font" => {
                let mut all: Vec<(String, String)> = state.tokens.iter().filter(|one| text(one, "name").contains("font") && !text(one, "value").is_empty() && text(one, "value").parse::<f64>().is_err()).map(|one| (format!("var({})", text(one, "name")), text(one, "name").trim_start_matches("--").to_string())).collect();
                all.extend([("system-ui, sans-serif", "System"), ("ui-serif, Georgia, serif", "Serif"), ("ui-monospace, Menlo, monospace", "Monospace"), ("ui-rounded, system-ui, sans-serif", "Rounded")].map(|(id, label)| (id.into(), label.into())));
                let mut items: Vec<MenuLineItem> = all.iter().map(|(id, label)| bare(id, label)).collect();
                items.extend([rule(), typed("font", text(f, "font"), "Another font", "Use")]);
                items
            }
            "design-goes" => std::iter::once(chosen(bare("", "Nothing"), text(f, "go").is_empty())).chain(design.into_iter().flat_map(|design| design.screens.iter()).filter(|one| one.of.is_empty()).map(|one| chosen(bare(&one.name, &one.name), text(f, "go") == one.name))).collect(),
            "design-size" => SIZES.iter().map(|(label, w, h)| chosen(MenuLineItem { note: format!("{w} by {h}").into(), ..bare(&format!("{w}x{h}"), label) }, said["screen"]["width"].as_u64() == Some(u64::from(*w)) && said["screen"]["height"].as_u64() == Some(u64::from(*h)))).collect(),
            "design-also" => [390u32, 640, 768, 1024, 1280, 1440, 1920].iter().map(|one| chosen(bare(&one.to_string(), &format!("{one} wide")), said["screen"]["also"].as_array().is_some_and(|all| all.iter().any(|had| had.as_u64() == Some(u64::from(*one)))))).filter(|one| said["screen"]["width"].as_u64().is_none_or(|own| own.to_string() != one.id.as_str())).collect(),
            "design-zoom" => vec![item("in", "Zoom in", Mark::Add), bare("out", "Zoom out"), rule(), MenuLineItem { note: "1".into(), ..bare("fit", "Show everything") }, MenuLineItem { note: "2".into(), ..bare("selection", "Show the selection") }, bare("one", "100%"), bare("0.5", "50%"), bare("2", "200%")],
            "design-compare" => design.into_iter().flat_map(handoff::chosen).map(|one| MenuLineItem { note: design.and_then(|design| design.matches.get(&one.name)).map(|had| format!("{:.0}", had.score.floor())).unwrap_or_default().into(), ..bare(&one.name, &one.name) }).collect(),
            "design-project" => { let mut all = vec![chosen(bare("in:", "No project"), state.root.is_empty())]; all.extend(places(&state.root)); all.extend([rule(), item("add", "Add a folder", Mark::FolderNew)]); all }
            "design-root" => { let mut all = vec![heading("Build it in")]; all.extend(places("")); all.extend([rule(), item("add", "Add a folder", Mark::FolderNew)]); all }
            "design-page" => { wide = 320.0; vec![typed("url", "", "localhost:3000 or a site", "Open")] }
            "design-name" => { let now = design.and_then(|design| design.screens.iter().find(|one| one.id == subject)).map(|one| one.name.clone()).unwrap_or_default(); vec![typed("name", &now, "Name", "Save")] }
            "design-title" => { let now = design.filter(|design| design.id == subject).map(|design| design.name.clone()).or_else(|| state.listed.iter().find(|one| one.id == subject).map(|one| one.name.clone())).unwrap_or_default(); vec![typed("title", &now, "Name", "Save")] }
            "design-open" => { let handed = design.is_some_and(|design| !design.handed.is_empty()); vec![item("all", "All designs", Mark::Back), rule(), item("rename", "Rename", Mark::Rename), item("copy", "Duplicate", Mark::Copy), item("root", "Change the project", Mark::Folder), off(item("handed", "Show what the agent got", Mark::Outside), !handed), rule(), danger(item("delete", "Delete", Mark::Delete))] }
            "design-card" => vec![item("rename", "Rename", Mark::Rename), item("copy", "Duplicate", Mark::Copy), rule(), danger(item("delete", "Delete", Mark::Delete))],
            "design-ground" => vec![bare("run:paste()", "Paste"), bare("run:all()", "Select all"), rule(), bare("run:zoom(\"fit\")", "Show everything")],
            "design-screen" => {
                let mut all = if text(&said["screen"], "of").is_empty() { Vec::new() } else { vec![bare("choose", "Keep this version"), rule()] };
                all.extend([bare("more", "Draw 3 more versions"), bare("run:zoom(\"selection\")", "Zoom to it"), rule(), item("name", "Rename", Mark::Rename), item("run:duplicate()", "Duplicate", Mark::Copy), item("run:copy()", "Copy its code", Mark::Code), bare("save", "Save as a picture"), rule(), danger(item("run:remove()", "Delete", Mark::Delete))]);
                all
            }
            "design-layer" => vec![bare("run:type()", "Edit text"), item("run:duplicate()", "Duplicate", Mark::Copy), item("run:copy()", "Copy", Mark::Copy), rule(), bare("run:copyLook()", "Copy its look"), bare("run:pasteLook()", "Paste the look"), rule(), bare("run:group()", "Group"), bare("run:ungroup()", "Ungroup"), bare("run:mark(\"hidden\")", "Hide or show"), item("run:mark(\"locked\")", "Lock or unlock", Mark::Locked), rule(), danger(item("run:remove()", "Delete", Mark::Delete))],
            _ => Vec::new(),
        }
    });
    let items = if items.is_empty() { vec![words_only("Nothing here yet.")] } else { items };
    Some(List { items, wide, ..List::default() })
}

/// A name or an address typed into a menu.
pub fn named(window: &MainWindow, menu: &str, subject: &str, words: &str) -> bool {
    match menu {
        "design-page" => if !words.is_empty() { from_address(window, words) },
        "design-name" => canvas(&format!("name({}, {})", json!(subject), json!(words))),
        "design-font" => if css(words).is_some() { canvas(&format!("style({})", json!({ "font-family": format!("\"{}\", system-ui, sans-serif", words.replace('"', "")) }))) },
        "design-title" => if !words.is_empty() && load(subject) {
            STATE.with_borrow_mut(|state| if let Some(live) = state.live.get_mut(subject) { live.design.name = words.into(); if let Some(shelf) = &state.shelf { let _ = shelf.save(&live.design); } });
            if open_id() == subject { talk(window) } else { look(window) }
        },
        _ => return false,
    }
    true
}

pub fn pick(window: &MainWindow, menu_: &str, subject: &str, id: &str) -> bool {
    if !menu_.starts_with("design-") { return false }
    if let Some(call) = id.strip_prefix("run:") { canvas(call); return true }
    match (menu_, id) {
        ("design-reach", class) => canvas(&format!("how({})", json!({ "all": class }))),
        ("design-state", state) => canvas(&format!("how({})", json!({ "state": state }))),
        ("design-weight", weight) => canvas(&format!("style({})", json!({ "font-weight": weight }))),
        ("design-shadow", at) => canvas(&format!("shadow({})", at.parse::<u8>().unwrap_or_default())),
        ("design-font", font) => canvas(&format!("style({})", json!({ "font-family": font }))),
        ("design-goes", to) => canvas(&format!("goes({})", json!(to))),
        ("design-size", size) => if let (Some((w, h)), Some(id)) = (size.split_once('x'), screen_id()) { canvas(&format!("screen({}, {})", json!(id), json!({ "width": w.parse::<u32>().unwrap_or(390), "height": h.parse::<u32>().unwrap_or(844) }))) },
        ("design-also", width) => if let Some(id) = screen_id() { canvas(&format!("also({}, {})", json!(id), width.parse::<u32>().unwrap_or(768))) },
        ("design-zoom", to) => canvas(&format!("zoom({})", json!(to))),
        ("design-compare", screen) => compare_with(window, screen),
        ("design-screen", "choose") => if let Some(id) = screen_id() { canvas(&format!("choose({})", json!(id))) },
        ("design-screen", "name") => { let id = screen_id().unwrap_or_default(); menu(window, "design-name", &id, None) }
        ("design-screen", "more") => { let ui = window.global::<DesignUi>(); let name = ui.get_screen_name(); ui.set_tries(3); ui.set_draft(format!("Three other versions of {name}").into()); send(window) }
        ("design-screen", "save") => picture_of(window),
        ("design-project" | "design-root", "add") => { let to_build = menu_ == "design-root"; add_folder(window, to_build) }
        ("design-project", root) => { let root = root.trim_start_matches("in:"); choose_root(window, root) }
        ("design-root", root) => { let root = root.trim_start_matches("in:").to_string(); set_root(window, &root); if subject != "keep" { build(window) } }
        ("design-open", "all") => leave(window),
        ("design-open", "rename") => { let id = open_id(); menu(window, "design-title", &id, Some((60.0, 60.0))) }
        ("design-open", "root") => menu(window, "design-root", "keep", Some((60.0, 60.0))),
        ("design-open", "handed") => if let Some(folder) = now(|live| std::path::Path::new(&live.design.root).join(&live.design.handed)) { let _ = engine::system::open(folder); },
        ("design-open" | "design-card", "copy") => { let id = if menu_ == "design-open" { open_id() } else { subject.into() }; copy(window, &id) }
        ("design-open" | "design-card", "delete") => { let id = if menu_ == "design-open" { open_id() } else { subject.into() }; delete(window, id) }
        ("design-card", "rename") => { let app = window.global::<App>(); let at = (f64::from(app.get_over_x()), f64::from(app.get_over_y())); menu(window, "design-title", subject, Some((at.0 - 120.0, at.1))) }
        _ => {}
    }
    true
}

fn choose_root(window: &MainWindow, root: &str) {
    engine::device::store().set(ROOT, root.into());
    STATE.with_borrow_mut(|state| state.root = root.into());
    cards(window);
}

fn set_root(window: &MainWindow, root: &str) {
    now(|live| { live.design.root = root.into(); live.style = None; live.design.session = None; });
    changed();
    talk(window);
}

fn add_folder(window: &MainWindow, to_build: bool) {
    let weak = window.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(folder) = rfd::AsyncFileDialog::new().set_title("Choose the project's folder").pick_folder().await else { return };
        let (Some(window), root) = (weak.upgrade(), folder.path().to_string_lossy().into_owned()) else { return };
        if to_build { set_root(&window, &root); build(&window) } else { choose_root(&window, &root) }
    });
}

fn copy(window: &MainWindow, id: &str) {
    if !load(id) { return }
    let Some((mut twin, shelf)) = STATE.with_borrow(|state| Some((state.live.get(id)?.design.clone(), state.shelf.clone()?))) else { return };
    let fresh = Design::new(&format!("{} copy", twin.name), &twin.root);
    (twin.id, twin.name, twin.made, twin.changed, twin.session, twin.handed, twin.matches) = (fresh.id, fresh.name, fresh.made, fresh.changed, None, String::new(), Default::default());
    twin.known.clear();
    let (from, to) = (shelf.folder(id), shelf.folder(&twin.id));
    let done = shelf.save(&twin).and_then(|()| {
        for one in std::fs::read_dir(from.join("assets")).into_iter().flatten().flatten() { std::fs::create_dir_all(to.join("assets"))?; std::fs::copy(one.path(), to.join("assets").join(one.file_name()))?; }
        let _ = std::fs::copy(from.join("thumb.png"), to.join("thumb.png"));
        Ok(())
    });
    if let Err(error) = done { return notice(window, format!("It couldn't be copied: {error}")) }
    if open_id().is_empty() { look(window) } else { leave(window); open(window, &twin.id) }
}

fn delete(window: &MainWindow, id: String) {
    let name = STATE.with_borrow(|state| state.live.get(&id).map(|live| live.design.name.clone()).or_else(|| state.listed.iter().find(|one| one.id == id).map(|one| one.name.clone()))).unwrap_or_default();
    let weak = window.as_weak();
    confirm(window, Question { title: format!("Delete {name}?"), about: "The design, its talk and its pictures are deleted. What was built from it stays.".into(), action: "Delete".into(), danger: true, ..Question::default() }, move |_| {
        let Some(window) = weak.upgrade() else { return };
        let running = STATE.with_borrow_mut(|state| { if state.open == id { state.open.clear(); state.view = None; state.ready = false; } state.live.remove(&id).and_then(|live| live.job?.running) });
        stop(running);
        window.global::<DesignUi>().set_open(open_id().into());
        if open_id().is_empty() { web::canvas(&window, None) }
        if let Some(Err(error)) = shelf().map(|shelf| shelf.delete(&id)) { notice(&window, error.to_string()) }
        look(&window);
    });
}

/// Saves the selected screen as a picture, where you choose.
fn picture_of(window: &MainWindow) {
    let (id, name) = (open_id(), window.global::<DesignUi>().get_screen_name().to_string());
    let Some(design) = now(|live| live.design.clone()) else { return };
    let (Some(screen), window) = (design.screen(&name).cloned(), window.clone_strong()) else { return };
    let asked = rfd::AsyncFileDialog::new().set_title("Save").set_file_name(format!("{}.png", design::slug(&name))).save_file();
    let _ = slint::spawn_local(async move {
        let Some(file) = asked.await else { return };
        let Some(kind) = kind_of(&id, &design, &name, window.global::<DesignUi>().get_dark()) else { return };
        let done = match web::take(&window, kind, screen.width, screen.height, window.global::<DesignUi>().get_dark()).await { Ok(taken) => taken.picture.save(file.path()).map_err(|error| error.to_string()), Err(problem) => Err(problem) };
        notice(&window, match done { Ok(()) => format!("Saved {}.", file.file_name()), Err(problem) => problem });
    });
}

// ── Wiring ──────────────────────────────────────────────────────────────────

pub fn account(window: &MainWindow, data: Option<Arc<dyn Data>>) {
    STATE.with_borrow_mut(|state| state.agents = data.and_then(|data| state.hire.as_ref().map(|hire| hire(data))));
    model_shown(window);
}

/// The app's light or dark changed.
pub fn dark(on: bool) { canvas(&format!("theme({on})")) }

/// Next to what else this computer remembers; tests have a folder of their own.
pub fn folder() -> std::path::PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).unwrap_or_default();
    engine::device::FOLDER.get().map_or_else(|| std::path::Path::new(&home).join(".kontinue").join(if cfg!(debug_assertions) { "designs-dev" } else { "designs" }), |own| own.join("designs"))
}

pub fn wire(window: &MainWindow, runtime: tokio::runtime::Handle, hire: Hire, tell: impl Fn(Do) + 'static) {
    { let weak = window.as_weak(); window.global::<super::Work>().on_design(move || if let Some(window) = weak.upgrade() { show(&window) }); }
    let store = engine::device::store();
    let tell: Box<dyn Fn(Do)> = Box::new(tell);
    STATE.with_borrow_mut(|state| (state.window, state.hire, state.runtime, state.tell, state.shelf, state.root) = (window.as_weak(), Some(hire), Some(runtime), Some(tell), Some(Shelf::at(folder())), store.get(ROOT).unwrap_or_default()));
    let ui = window.global::<DesignUi>();
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            ui.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body; });
        }};
    }
    on!(on_look, |window| { model_shown(&window); look(&window) });
    on!(on_open_design, |window, id| { save(true); open(&window, &id) });
    on!(on_back, |window| leave(&window));
    on!(on_new_blank, |window| { let root = STATE.with_borrow(|state| state.root.clone()); begin(&window, &root, "New design", |_, _| {}) });
    on!(on_send, |window| send(&window));
    ui.on_stop(|| { let running = now(|live| live.job.as_ref().and_then(|job| job.running.clone())).flatten(); stop(running) });
    on!(on_attach, |window| choose_pictures(&window, add));
    on!(on_detach, |window, at| { STATE.with_borrow_mut(|state| if (at as usize) < state.pictures.len() { state.pictures.remove(at as usize); }); pictures(&window) });
    on!(on_set_tries, |window, count| window.global::<DesignUi>().set_tries(count));
    on!(on_run, |window, what| match what.as_str() {
        "undo" | "redo" | "choose" if what == "choose" => { if let Some(id) = screen_id() { canvas(&format!("choose({})", json!(id))) } }
        "undo" | "redo" => canvas(&format!("{what}()")),
        "dark:on" | "dark:off" => { canvas(&format!("dark({})", what == "dark:on")); window.global::<DesignUi>().set_dark(what == "dark:on"); now(|live| live.design.dark = what == "dark:on"); changed() }
        "free:on" | "free:off" => canvas(&format!("free({})", what == "free:on")),
        _ => if let Some((what, how)) = what.split_once(':') { canvas(&format!("{what}({})", json!(how))) }
    });
    ui.on_set(|what, value| set(&what, &value));
    ui.on_layer(|id, add| canvas(&format!("select({}, {add})", json!(id.as_str()))));
    ui.on_point(|id| canvas(&format!("point({})", json!(id.as_str()))));
    ui.on_fold(|id| canvas(&format!("fold({})", json!(id.as_str()))));
    ui.on_name_layer(|id, name| canvas(&format!("name({}, {})", json!(id.as_str()), json!(name.as_str()))));
    ui.on_mark(|what, id| canvas(&format!("mark({}, {})", json!(what.as_str()), json!(id.as_str()))));
    ui.on_token(|name, value, night| if let Some(value) = css(&value) { canvas(&format!("token({}, {}, {night})", json!(name.as_str()), json!(value))) });
    on!(on_colours, |window, what, x, y| colours(&window, &what, x, y));
    on!(on_pick_colour, |window, value, _done| pick_colour(&window, &value));
    on!(on_play, |window| if window.global::<DesignUi>().get_playing().is_empty() {
        let first = screen_id().or_else(|| now(|live| handoff::chosen(&live.design).first().map(|one| one.id.clone())).flatten());
        if let Some(first) = first { canvas(&format!("play({})", json!(first))) }
    } else { canvas("play(null)") });
    on!(on_build, |window| build(&window));
    on!(on_compare, |window, screen| compare_with(&window, &screen));
    on!(on_check, |window| check(&window));
    on!(on_fix, |window| fix(&window));
    on!(on_use_picture, |window| choose_picture(&window));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_is_named_after_what_you_asked() {
        assert_eq!(title("Design a checkout for a flower shop, with three steps."), "A checkout for a flower shop");
        assert_eq!(title("Design an orders page for a small shop"), "An orders page");
        assert_eq!(title("\n  settings page"), "Settings page");
        assert_eq!(title(""), "Design");
    }

    #[test]
    fn what_you_type_is_css_and_nothing_more() {
        assert_eq!(css("12").as_deref(), Some("12px"));
        assert_eq!(css(" 50% ").as_deref(), Some("50%"));
        assert_eq!(css("red; } body { display: none"), None);
        assert_eq!(color("#0f766e"), Color::from_rgb_u8(15, 118, 110));
        assert_eq!(color("#0f766e80").alpha(), 128);
        assert_eq!(color("").alpha(), 0);
    }

    #[test]
    fn the_canvas_gets_only_what_changed() {
        let screen = |name: &str, html: &str| Screen { id: name.into(), name: name.into(), width: 390.0, height: 844.0, html: html.into(), ..Screen::default() };
        let from = Design { css: "a{}".into(), screens: vec![screen("Home", "<p>1</p>"), screen("Old", "")], ..Design::default() };
        let to = Design { css: "a{}".into(), screens: vec![screen("Home", "<p>1</p>"), screen("Cart", "<p>2</p>")], ..Design::default() };
        let call = between(&from, &to, "Cart", false).unwrap();
        let said: Value = serde_json::from_str(call.trim_start_matches("draw(").trim_end_matches(')')).unwrap();
        assert_eq!((said["css"].is_null(), said["gone"][0].as_str(), said["screens"].as_array().unwrap().len(), said["screens"][0]["name"].as_str()), (true, Some("Old"), 1, Some("Cart")));
        assert!(between(&to, &to, "", false).is_none());
    }
}
