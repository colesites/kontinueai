// The Canvas screen: images and videos made with your account's credits, and
// the ones others published. The server makes them (/api/canvas/*), checks the
// plan and charges; this keeps nothing of its own.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use kontinue_ui::{CanvasCard, CanvasStart, CanvasUi};
use serde_json::{Value, json};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
use tokio::task::JoinHandle;

use super::menus::{List, chosen, heading, plain};
use super::settings::later;
use super::{App, MainWindow, MenuLineItem, Over, Page, Question, confirm, kept, open_link, pictures};
use crate::backend::{Args, Data, to_convex};
use crate::film::{self, Film};
use crate::models::{self, CanvasModel};
use crate::when;

const PAGE: usize = 24;
/// Small pictures: enough for the widest card on a sharp screen.
const THUMB: u32 = 720;
const THUMBS: usize = 240;
/// Between two pictures, and how high a row would like to be.
const GAP: f32 = 8.0;
const ROW: f32 = 236.0;
/// The most pictures to start from; the server says how many your plan allows.
const STARTS: usize = 6;
/// A playing video asks for its next picture this often.
const BEAT: Duration = Duration::from_millis(33);
const MOST: usize = 60_000_000;
/// The biggest video that is saved.
const VIDEO: usize = 1_000_000_000;
/// The server's own limit for a picture to start from, on the smallest plan.
const START: usize = 25_000_000;

/// Something sent to the web app as you.
pub enum Call { Post(&'static str, Value), Upload { name: String, kind: &'static str, bytes: Vec<u8> } }
pub type Caller = Arc<dyn Fn(Call) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;

#[derive(Clone)]
enum Thumb { Coming, Ready(Image), Missing }

/// A picture to start from: a file of yours, or one that is on the web already.
#[derive(Clone)]
enum Start { File { name: String, bytes: Vec<u8>, kind: &'static str }, Web(String) }

/// The video that plays: in its tile while you point at it, or in the viewer.
struct Playing { id: String, film: Film, big: bool, runs: bool, _beat: slint::Timer }

#[derive(Default)]
struct State {
    data: Option<Arc<dyn Data>>,
    call: Option<Caller>,
    web: String,
    lists: [Vec<Value>; 2],
    /// How many of each are asked for, and whether there are more.
    asked: [usize; 2],
    more: [bool; 2],
    came: [bool; 2],
    follow: [Option<JoinHandle<()>>; 2],
    facts: Vec<JoinHandle<()>>,
    credits: Option<f64>,
    likes: HashSet<String>,
    busy: HashSet<String>,
    thumbs: HashMap<String, Thumb>,
    /// How often missing pictures were asked for again, and whether that is about to happen.
    tries: u32,
    waiting: bool,
    ratio: String,
    seconds: u32,
    mode: usize,
    /// What you chose for images and for videos.
    model: [String; 2],
    starts: Vec<(Start, Image)>,
    /// How wide the gallery is.
    room: f32,
    playing: Option<Playing>,
    muted: bool,
    /// The shape of the one being made.
    making: f32,
    job: Option<JoinHandle<()>>,
    open: String,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

fn text<'a>(value: &'a Value, key: &str) -> &'a str { value[key].as_str().unwrap_or_default() }
fn args(fields: Value) -> Args { fields.as_object().cloned().unwrap_or_default().into_iter().map(|(key, value)| (key, to_convex(value))).collect() }
fn say(window: &MainWindow, what: impl Into<slint::SharedString>) { window.global::<App>().set_notice(what.into()); }

fn length(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) { (0, rest) => format!("{rest}s"), (whole, 0) => format!("{whole}m"), (whole, rest) => format!("{whole}m {rest}s") }
}

// ── What is shown ───────────────────────────────────────────────────────────

fn card(state: &State, one: &Value, mine: bool) -> CanvasCard {
    let (id, video) = (text(one, "_id"), one["mediaType"] == "video");
    let model = models::canvas().iter().find(|model| model.id == text(one, "modelId")).map_or_else(|| text(one, "modelId").rsplit('/').next().unwrap_or_default().to_string(), |model| model.name.clone());
    let long = one["duration"].as_f64().filter(|_| video).map(|seconds| length(seconds as u32));
    let known = state.thumbs.get(text(one, "mediaUrl"));
    let thumb = match known { Some(Thumb::Ready(picture)) => Some(picture.clone()), _ => None };
    CanvasCard {
        id: id.into(), prompt: text(one, "prompt").into(), line: text(one, "prompt").split_whitespace().take(40).collect::<Vec<_>>().join(" ").into(), video, has_thumb: thumb.is_some(), thumb: thumb.unwrap_or_default(), missing: matches!(known, Some(Thumb::Missing)),
        length: long.clone().unwrap_or_default().into(), model: model.as_str().into(), ratio: text(one, "aspectRatio").into(),
        about: [Some(model), Some(text(one, "aspectRatio").to_string()), long].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ").into(),
        who: if mine { "You" } else { one["ownerName"].as_str().filter(|name| !name.is_empty()).unwrap_or("Someone") }.into(),
        face: pictures::face(text(one, "ownerImageUrl")),
        created: when::ago(one["createdAt"].as_f64().unwrap_or_else(when::now), when::now()).into(),
        published: one["isPublished"] == true, busy: state.busy.contains(id), likes: one["likeCount"].as_f64().unwrap_or(0.0) as i32, liked: state.likes.contains(id), mine,
        ..CanvasCard::default()
    }
}

/// "16:9" as its width over its height.
fn shape(ratio: &str) -> f32 {
    let sides = ratio.split_once(':').and_then(|(wide, tall)| Some((wide.trim().parse::<f32>().ok()?, tall.trim().parse::<f32>().ok()?)));
    sides.filter(|(wide, tall)| *wide > 0.0 && *tall > 0.0).map_or(1.0, |(wide, tall)| (wide / tall).clamp(0.4, 3.0))
}

/// Rows that fill the width, with every picture in its own shape: where each
/// one goes, and how high it all is.
fn rows(shapes: &[f32], width: f32) -> (Vec<[f32; 4]>, f32) {
    let (mut places, mut top, mut from) = (Vec::with_capacity(shapes.len()), 0.0, 0);
    // Narrow windows get lower rows, so that there is more than one in each.
    let wish = ROW.min(width / 2.2).max(120.0);
    while from < shapes.len() {
        let (mut to, mut sum) = (from, 0.0);
        while to < shapes.len() && sum * wish + (to - from).saturating_sub(1) as f32 * GAP < width { sum += shapes[to]; to += 1; }
        let free = width - (to - from - 1) as f32 * GAP;
        // The last row isn't blown up to fill the width.
        let tall = (free / sum).min(wish * 1.25);
        let mut left = 0.0;
        for shape in &shapes[from..to] { places.push([left, top, shape * tall, tall]); left += shape * tall + GAP; }
        (top, from) = (top + tall + GAP, to);
    }
    (places, (top - GAP).max(0.0))
}

fn draw(window: &MainWindow) {
    let canvas = window.global::<CanvasUi>();
    let at = canvas.get_tab().clamp(0, 1) as usize;
    let (kind, words) = (canvas.get_kind(), canvas.get_words().trim().to_lowercase());
    let (wanted, faces) = STATE.with_borrow(|state| {
        let mut cards: Vec<CanvasCard> = state.lists[at].iter()
            .filter(|one| match kind { 1 => one["mediaType"] != "video", 2 => one["mediaType"] == "video", _ => true })
            .filter(|one| words.is_empty() || text(one, "prompt").to_lowercase().contains(&words) || text(one, "ownerName").to_lowercase().contains(&words))
            .map(|one| card(state, one, at == 1)).collect();
        if let Some(open) = state.lists.iter().enumerate().find_map(|(at, list)| list.iter().find(|one| text(one, "_id") == state.open).map(|one| card(state, one, at == 1))) { canvas.set_expanded(open) }
        // The one being made takes the first place.
        if at == 1 && canvas.get_generating() { cards.insert(0, CanvasCard { id: "making".into(), making: true, ..CanvasCard::default() }) }
        let shapes: Vec<f32> = cards.iter().map(|one| if one.making { state.making } else { shape(&one.ratio) }).collect();
        let (places, tall) = rows(&shapes, state.room.max(200.0));
        for (card, [x, y, wide, tall]) in cards.iter_mut().zip(places) { (card.x, card.y, card.wide, card.tall) = (x, y, wide, tall) }
        canvas.set_tall(tall);
        canvas.set_shown(kept(canvas.get_shown(), cards));
        canvas.set_loading(!state.came[at]);
        canvas.set_empty(state.came[at] && state.lists[at].is_empty());
        canvas.set_more(state.more[at]);
        canvas.set_credits(state.credits.map_or_else(String::new, |left| if left == 1.0 { "1 credit".into() } else { format!("{left} credits") }).into());
        let faces: HashSet<String> = state.lists[at].iter().filter_map(|one| one["ownerImageUrl"].as_str()).filter(|url| url.starts_with("https://") && !state.thumbs.contains_key(*url)).map(str::to_string).collect();
        (state.lists[at].iter().filter(|one| film::can() || one["mediaType"] != "video").map(|one| (text(one, "mediaUrl").to_string(), one["mediaType"] == "video")).filter(|(url, _)| !state.thumbs.contains_key(url)).collect::<Vec<_>>(), faces)
    });
    wanted.into_iter().for_each(|(url, video)| thumb(window, url, video));
    for url in faces {
        STATE.with_borrow_mut(|state| state.thumbs.insert(url.clone(), Thumb::Coming));
        later(window, pictures::fetch(url.clone()), move |window, came| if let Some(face) = came { pictures::keep(&url, face); draw(window) });
    }
}

/// Where the small copy of a picture is kept: the next visit shows it at once.
fn small_file(url: &str) -> Option<std::path::PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use tauri::Manager;
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    Some(tauri::AppHandle::default().path().app_cache_dir().ok()?.join("canvas").join(format!("{:016x}.jpg", hash.finish())))
}

/// A small copy: the kept one, or one made of the picture or of the video's start.
async fn small(url: String, video: bool) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let file = small_file(&url);
    let (kept, from) = (file.clone(), url.clone());
    let read = move || Some(image::load_from_memory(&std::fs::read(kept?).ok()?).ok()?.into_rgba8());
    let found = tokio::task::spawn_blocking(read).await.ok().flatten();
    let picture = match found {
        Some(found) => found,
        None => {
            // A few at a time, so that a page of them doesn't fill memory with whole pictures.
            static LANES: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
            let _lane = LANES.acquire().await;
            let bytes = if video { None } else { Some(pictures::bytes(&url, MOST).await?) };
            tokio::task::spawn_blocking(move || {
                let picture = match bytes { Some(bytes) => image::load_from_memory(&bytes).ok()?.thumbnail(THUMB, THUMB).into_rgba8(), None => film::still(&from, THUMB)? };
                // See-through ones would turn black.
                if let Some(file) = file.filter(|_| picture.pixels().all(|pixel| pixel.0[3] == 255)) {
                    if let Some(folder) = file.parent() { let _ = std::fs::create_dir_all(folder); }
                    let mut out = Vec::new();
                    let made = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(&image::DynamicImage::ImageRgba8(picture.clone()).into_rgb8());
                    if made.is_ok() { let _ = std::fs::write(file, out); }
                }
                Some(picture)
            }).await.ok()??
        }
    };
    Some(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

fn thumb(window: &MainWindow, url: String, video: bool) {
    // The same one can be in both lists.
    if STATE.with_borrow(|state| state.thumbs.contains_key(&url)) { return }
    STATE.with_borrow_mut(|state| {
        if state.thumbs.len() >= THUMBS {
            let shown: HashSet<String> = state.lists.iter().flatten().flat_map(|one| [text(one, "mediaUrl").to_string(), text(one, "ownerImageUrl").to_string()]).collect();
            state.thumbs.retain(|url, _| shown.contains(url));
        }
        state.thumbs.insert(url.clone(), Thumb::Coming);
    });
    later(window, small(url.clone(), video), move |window, came| {
        let missing = came.is_none();
        STATE.with_borrow_mut(|state| state.thumbs.insert(url, came.map_or(Thumb::Missing, |picture| Thumb::Ready(Image::from_rgba8(picture)))));
        draw(window);
        if missing { ask_again(window) }
    });
}

/// How long until the missing ones are asked for again, after so many times.
fn patience(tries: u32) -> std::time::Duration { std::time::Duration::from_secs(match tries { 0 => 4, 1 => 8, 2 => 15, 3 => 30, _ => 60 }) }

/// No connection for a moment must not leave the gallery without pictures until the
/// next start: what couldn't be fetched is asked for again while the page is open.
fn ask_again(window: &MainWindow) {
    let Some(wait) = STATE.with_borrow_mut(|state| (!std::mem::replace(&mut state.waiting, true)).then(|| { state.tries += 1; patience(state.tries - 1) })) else { return };
    let weak = window.as_weak();
    slint::Timer::single_shot(wait, move || {
        STATE.with_borrow_mut(|state| state.waiting = false);
        let Some(window) = weak.upgrade().filter(|window| window.global::<App>().get_page() == Page::Canvas) else { return };
        forget_missing();
        draw(&window);
    });
}

fn forget_missing() { STATE.with_borrow_mut(|state| state.thumbs.retain(|_, thumb| !matches!(thumb, Thumb::Missing))) }

/// Follows one of the two lists, up to as many as you asked for.
fn follow(window: &MainWindow, at: usize) {
    let (weak, order) = (window.as_weak(), window.global::<CanvasUi>().get_order());
    STATE.with_borrow_mut(|state| {
        let Some(data) = state.data.clone() else { return };
        let many = state.asked[at].max(PAGE);
        state.asked[at] = many;
        let page = json!({ "numItems": many, "cursor": null });
        let (query, fields) = if at == 0 { ("canvas:listPublished", json!({ "sortBy": if order == 1 { "recent" } else { "likes" }, "paginationOpts": page })) } else { ("canvas:listMyCreations", json!({ "paginationOpts": page })) };
        let hear = move |came: anyhow::Result<Value>| {
            let _ = weak.upgrade_in_event_loop(move |window| {
                STATE.with_borrow_mut(|state| {
                    state.came[at] = true;
                    if let Ok(came) = came { (state.lists[at], state.more[at]) = (came["page"].as_array().cloned().unwrap_or_default(), came["isDone"] == false) }
                });
                draw(&window);
            });
        };
        if let Some(old) = state.follow[at].replace(data.follow(query, args(fields), Box::new(hear))) { old.abort() }
    });
}

fn begin(window: &MainWindow) {
    STATE.with_borrow_mut(|state| state.tries = 0);
    forget_missing();
    let (lists, facts) = STATE.with_borrow(|state| (state.follow.each_ref().map(Option::is_none), state.facts.is_empty() && state.data.is_some()));
    for at in 0..2 { if lists[at] { follow(window, at) } }
    if facts {
        STATE.with_borrow_mut(|state| {
            let Some(data) = state.data.clone() else { return };
            let mut hear = |query: &'static str, keep: fn(&mut State, Value)| {
                let weak = window.as_weak();
                state.facts.push(data.follow(query, Args::new(), Box::new(move |came| {
                    let Ok(came) = came else { return };
                    let _ = weak.upgrade_in_event_loop(move |window| { STATE.with_borrow_mut(|state| keep(state, came)); draw(&window) });
                })));
            };
            hear("canvas:getCredits", |state, came| state.credits = came["available"].as_f64());
            hear("canvas:getMyLikes", |state, came| state.likes = came.as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_string)).collect());
        });
    }
    chosen_now(window);
    draw(window);
}

/// Signed in, or out again.
pub fn account(window: &MainWindow, data: Option<Arc<dyn Data>>) {
    STATE.with_borrow_mut(|state| {
        state.follow.iter_mut().filter_map(Option::take).chain(state.facts.drain(..)).chain(state.job.take()).for_each(|one| one.abort());
        state.data = data;
        (state.lists, state.asked, state.more, state.came, state.credits) = Default::default();
        state.likes.clear();
    });
    window.global::<CanvasUi>().set_generating(false);
    if window.global::<App>().get_page() == Page::Canvas { begin(window) }
}

// ── The box ─────────────────────────────────────────────────────────────────

fn mode(window: &MainWindow) -> usize { window.global::<CanvasUi>().get_mode().clamp(0, 1) as usize }
const KINDS: [&str; 2] = ["image", "video"];

fn of_kind(mode: usize) -> Vec<CanvasModel> { models::canvas().into_iter().filter(|model| model.kind == KINDS[mode]).collect() }

fn model(state: &State, mode: usize) -> CanvasModel {
    let all = of_kind(mode);
    all.iter().find(|model| model.id == state.model[mode]).or(all.first()).cloned().unwrap_or_default()
}

/// Shows the model, shape and length, moved to ones the model can make.
fn chosen_now(window: &MainWindow) {
    let (canvas, mode) = (window.global::<CanvasUi>(), mode(window));
    STATE.with_borrow_mut(|state| {
        state.mode = mode;
        let model = model(state, mode);
        if !model.ratios.contains(&state.ratio) { state.ratio = ["3:2", "16:9"].iter().find(|one| model.ratios.iter().any(|ratio| ratio == *one)).map(|one| one.to_string()).or(model.ratios.first().cloned()).unwrap_or_else(|| "1:1".into()) }
        if mode == 1 && !model.durations.contains(&state.seconds) { state.seconds = if model.durations.contains(&5) { 5 } else { model.durations.first().copied().unwrap_or(5) } }
        canvas.set_ratio(state.ratio.as_str().into());
        canvas.set_length(length(state.seconds).into());
        canvas.set_model(model.name.into());
        canvas.set_starts(super::model(state.starts.iter().map(|(_, picture)| CanvasStart { picture: picture.clone(), ready: picture.size().width > 0 }).collect::<Vec<_>>()));
        canvas.set_can_start(state.starts.len() < STARTS);
    });
}

fn attach(window: &MainWindow) {
    let weak = window.as_weak();
    let ask = rfd::AsyncFileDialog::new().set_title("Choose pictures to start from").add_filter("Pictures", &["png", "jpg", "jpeg", "webp"]).pick_files();
    let _ = slint::spawn_local(async move {
        for picked in ask.await.unwrap_or_default() {
            let (name, bytes) = (picked.file_name(), picked.read().await);
            let Some(window) = weak.upgrade() else { return };
            let kind = match image::guess_format(&bytes) { Ok(image::ImageFormat::Png) => "image/png", Ok(image::ImageFormat::Jpeg) => "image/jpeg", Ok(image::ImageFormat::WebP) => "image/webp", _ => { say(&window, "Choose a PNG, JPEG or WebP picture."); continue } };
            if bytes.len() > START { say(&window, "That picture is bigger than 25 MB."); continue }
            let shown = image::load_from_memory(&bytes).map(|picture| picture.thumbnail(160, 160).into_rgba8()).map(|picture| Image::from_rgba8(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))).unwrap_or_default();
            begin_with(&window, Start::File { name, bytes, kind }, shown);
        }
    });
}

/// Puts a picture in the box, to start from.
fn begin_with(window: &MainWindow, start: Start, shown: Image) {
    STATE.with_borrow_mut(|state| if state.starts.len() < STARTS { state.starts.push((start, shown)) });
    chosen_now(window);
}

/// Sends the pictures to start from, asks for the new one, and keeps it in your account.
async fn make(call: Caller, data: Arc<dyn Data>, starts: Vec<Start>, mut fields: Value, video: bool) -> Result<Option<String>, String> {
    let mut sent = Vec::new();
    for start in starts {
        sent.push(match start {
            Start::Web(url) => url,
            Start::File { name, bytes, kind } => call(Call::Upload { name, kind, bytes }).await?["url"].as_str().ok_or("The picture couldn't be sent. Try again.")?.to_string(),
        });
    }
    // `image` is what a server from before several were allowed reads.
    if let Some(first) = sent.first() { fields["image"] = json!(first); fields["images"] = json!(sent) }
    let made = call(Call::Post(if video { "/api/canvas/generate-video" } else { "/api/canvas/generate-image" }, fields.clone())).await?;
    // A long video is made in the background and lands in your list by itself.
    if made["async"] == true { return Ok(made["jobId"].as_str().map(str::to_string)) }
    let (Some(url), Some(pathname)) = (made["mediaUrl"].as_str(), made["pathname"].as_str()) else { return Err("It finished, but no file came back. Please try again.".into()) };
    let mut creation = json!({ "mediaType": if video { "video" } else { "image" }, "mediaUrl": url, "pathname": pathname, "prompt": fields["prompt"], "modelId": fields["model"], "aspectRatio": fields["aspectRatio"] });
    if video { (creation["duration"], creation["quality"]) = (made["duration"].as_f64().map_or(fields["duration"].clone(), Value::from), fields["quality"].clone()) }
    if let Some(first) = sent.first() { creation["referenceImageUrl"] = json!(first) }
    data.change("canvas:createCreation", args(creation)).await.map(|_| None).map_err(|error| error.to_string())
}

fn send(window: &MainWindow) {
    let (canvas, mode) = (window.global::<CanvasUi>(), mode(window));
    let prompt = canvas.get_prompt().trim().to_string();
    if canvas.get_generating() || prompt.is_empty() { return }
    if prompt.chars().count() < 3 { return say(window, "Describe it in a few more words.") }
    let Some((call, data, starts, fields)) = STATE.with_borrow(|state| {
        let (call, data, model) = (state.call.clone()?, state.data.clone()?, model(state, mode));
        let mut fields = json!({ "prompt": prompt, "model": model.id, "aspectRatio": state.ratio, "resolution": "1280x720" });
        if mode == 1 { (fields["duration"], fields["quality"]) = (json!(state.seconds), json!("standard")) }
        Some((call, data, state.starts.iter().map(|one| one.0.clone()).collect(), fields))
    }) else { return say(window, "Sign in to make images and videos.") };
    STATE.with_borrow_mut(|state| state.making = shape(&state.ratio));
    canvas.set_generating(true);
    (canvas.set_tab(1), canvas.set_kind(0), canvas.set_words("".into()));
    draw(window);
    later(window, make(call, data, starts, fields, mode == 1), move |window, came| {
        let canvas = window.global::<CanvasUi>();
        match came {
            Ok(None) => done(window, &prompt),
            Ok(Some(job)) => { done(window, &prompt); canvas.set_generating(true); watch(window, job) }
            // Your words stay in the box, to try again.
            Err(error) => { canvas.set_generating(false); say(window, error) }
        }
        draw(window);
    });
}

fn done(window: &MainWindow, prompt: &str) {
    let canvas = window.global::<CanvasUi>();
    canvas.set_generating(false);
    if canvas.get_prompt().trim() == prompt { canvas.set_prompt("".into()) }
    STATE.with_borrow_mut(|state| state.starts.clear());
    chosen_now(window);
}

/// Follows a video that is made in the background.
fn watch(window: &MainWindow, job: String) {
    let weak = window.as_weak();
    STATE.with_borrow_mut(|state| {
        let Some(data) = state.data.clone() else { return };
        state.job = Some(data.follow("videoJobs:getVideoJob", args(json!({ "jobId": job })), Box::new(move |came| {
            let Ok(came) = came else { return };
            let _ = weak.upgrade_in_event_loop(move |window| {
                let canvas = window.global::<CanvasUi>();
                match text(&came, "status") {
                    "completed" => say(&window, "Your video is ready."),
                    "failed" => say(&window, came["error"].as_str().unwrap_or("The video couldn't be made.")),
                    _ => return canvas.set_progress(format!("{}, {}%", came["stage"].as_str().unwrap_or("Starting"), came["progress"].as_f64().unwrap_or(0.0).round()).into()),
                }
                canvas.set_generating(false);
                canvas.set_progress("".into());
                if let Some(job) = STATE.with_borrow_mut(|state| state.job.take()) { job.abort() }
                draw(&window);
            });
        })));
    });
}

// ── One of them ─────────────────────────────────────────────────────────────

fn find(id: &str) -> Option<Value> { STATE.with_borrow(|state| state.lists.iter().flatten().find(|one| one["_id"] == id).cloned()) }

fn change(window: &MainWindow, mutation: &'static str, id: &str, then: impl FnOnce(&MainWindow, &Value) + Send + 'static) {
    let id = id.to_string();
    let Some(data) = STATE.with_borrow_mut(|state| state.busy.insert(id.clone()).then(|| state.data.clone()).flatten()) else { return };
    draw(window);
    later(window, data.change(mutation, args(json!({ "creationId": id }))), move |window, came| {
        STATE.with_borrow_mut(|state| state.busy.remove(&id));
        match came { Ok(came) => then(window, &came), Err(error) => say(window, error.to_string()) }
        draw(window);
    });
}

fn open(window: &MainWindow, id: &str) {
    let Some(one) = find(id) else { return };
    let canvas = window.global::<CanvasUi>();
    let mine = STATE.with_borrow_mut(|state| { state.open = id.into(); state.lists[1].iter().any(|own| own["_id"] == id) });
    canvas.set_expanded(STATE.with_borrow(|state| card(state, &one, mine)));
    canvas.set_shape(shape(text(&one, "aspectRatio")));
    canvas.set_has_picture(false);
    canvas.set_picture(Image::default());
    stop(window);
    if one["mediaType"] == "video" { return start(window, id, true) }
    let id = id.to_string();
    later(window, pictures::sized(text(&one, "mediaUrl").into(), 2400, MOST), move |window, came| {
        let Some(picture) = came.filter(|_| STATE.with_borrow(|state| state.open == id)) else { return };
        let canvas = window.global::<CanvasUi>();
        canvas.set_shape(picture.width() as f32 / picture.height().max(1) as f32);
        canvas.set_picture(Image::from_rgba8(picture));
        canvas.set_has_picture(true);
    });
}

/// The one before or after the one that is open.
fn step(window: &MainWindow, by: i32) {
    use slint::Model;
    let shown: Vec<_> = window.global::<CanvasUi>().get_shown().iter().filter(|one| !one.making).map(|one| one.id).collect();
    let at = STATE.with_borrow(|state| shown.iter().position(|id| id == state.open.as_str()));
    if let Some(id) = at.and_then(|at| shown.get(usize::try_from(at as i32 + by).ok()?)) { open(window, id) }
}

// ── Videos ──────────────────────────────────────────────────────────────────

/// Plays a video in its tile, without sound, or in the viewer.
fn start(window: &MainWindow, id: &str, big: bool) {
    let Some(one) = find(id).filter(|one| one["mediaType"] == "video") else { return };
    let muted = !big || STATE.with_borrow(|state| state.muted);
    let Some(film) = Film::open(text(&one, "mediaUrl"), if big { 1280 } else { THUMB }, muted) else { return };
    film.play(true);
    let (beat, weak) = (slint::Timer::default(), window.as_weak());
    beat.start(slint::TimerMode::Repeated, BEAT, move || if let Some(window) = weak.upgrade() { tick(&window) });
    STATE.with_borrow_mut(|state| state.playing = Some(Playing { id: id.into(), film, big, runs: true, _beat: beat }));
    let canvas = window.global::<CanvasUi>();
    canvas.set_frame(Image::default());
    canvas.set_playing(id.into());
    canvas.set_running(true);
    canvas.set_at(0.0);
    canvas.set_clock("".into());
}

fn stop(window: &MainWindow) {
    let was = STATE.with_borrow_mut(|state| state.playing.take());
    if was.is_none() { return }
    let canvas = window.global::<CanvasUi>();
    canvas.set_playing("".into());
    canvas.set_frame(Image::default());
}

fn clock(seconds: f64) -> String { let whole = seconds.max(0.0) as u64; format!("{}:{:02}", whole / 60, whole % 60) }

fn tick(window: &MainWindow) {
    // Left by another way than its own button.
    let app = window.global::<App>();
    let Some((frame, at, long, failed)) = STATE.with_borrow(|state| {
        let playing = state.playing.as_ref()?;
        let there = app.get_page() == Page::Canvas && playing.big == (app.get_over() == Over::Creation);
        let (at, long) = playing.film.seconds();
        there.then(|| (playing.film.frame(), at, long, playing.film.failed()))
    }) else { return stop(window) };
    let canvas = window.global::<CanvasUi>();
    if failed { stop(window); return say(window, "This video couldn't be played.") }
    if let Some(frame) = frame { canvas.set_frame(Image::from_rgba8(frame)) }
    if long > 0.0 {
        canvas.set_at((at / long) as f32);
        canvas.set_clock(format!("{} / {}", clock(at), clock(long.ceil())).into());
    }
}

fn playing(work: impl FnOnce(&mut Playing)) { STATE.with_borrow_mut(|state| if let Some(playing) = &mut state.playing { work(playing) }) }

/// Fills the box from one that is there: its words, or the picture itself.
fn again(window: &MainWindow, id: &str, how: &str) {
    let Some(one) = find(id) else { return };
    let canvas = window.global::<CanvasUi>();
    let (video, url) = (one["mediaType"] == "video", text(&one, "mediaUrl").to_string());
    if how == "words" {
        canvas.set_prompt(text(&one, "prompt").into());
        canvas.set_mode(i32::from(video));
        STATE.with_borrow_mut(|state| {
            let mode = usize::from(video);
            if of_kind(mode).iter().any(|model| model.id == text(&one, "modelId")) { state.model[mode] = text(&one, "modelId").into() }
            state.ratio = text(&one, "aspectRatio").into();
            if let Some(seconds) = one["duration"].as_f64() { state.seconds = seconds as u32 }
        });
    } else {
        canvas.set_mode(i32::from(how == "video"));
        STATE.with_borrow_mut(|state| { state.starts.clear(); state.ratio = text(&one, "aspectRatio").into() });
        let shown = STATE.with_borrow(|state| match state.thumbs.get(&url) { Some(Thumb::Ready(picture)) => picture.clone(), _ => Image::default() });
        begin_with(window, Start::Web(url), shown);
    }
    chosen_now(window);
    window.global::<App>().set_over(Over::None);
    canvas.set_writing(canvas.get_writing() + 1);
}

/// Into a new thread, for an agent to use.
fn hand_over(window: &MainWindow, id: &str) {
    use tauri::Manager;
    let Some(one) = find(id) else { return };
    let url = text(&one, "mediaUrl").to_string();
    let Some(folder) = tauri::AppHandle::default().path().app_cache_dir().ok().map(|folder| folder.join("canvas")) else { return };
    let file = folder.join(url.rsplit('/').next().filter(|name| !name.contains('?')).unwrap_or("picture.png"));
    let get = async move {
        let bytes = pictures::bytes(&url, MOST).await?;
        tokio::fs::create_dir_all(&folder).await.ok()?;
        tokio::fs::write(&file, bytes).await.ok()?;
        Some(file)
    };
    say(window, "Getting the picture");
    later(window, get, |window, file: Option<std::path::PathBuf>| {
        let Some(file) = file else { return say(window, "It couldn't be downloaded. Try again.") };
        super::github::begin(window, String::new());
        super::places::tell(crate::work::Do::Attach { pane: String::new(), files: vec![file] });
        window.global::<App>().set_over(Over::None);
    });
}

fn save(window: &MainWindow, id: &str) {
    let Some(one) = find(id) else { return };
    let (url, video) = (text(&one, "mediaUrl").to_string(), one["mediaType"] == "video");
    // The server answers with PNG, WebP or JPEG; the address says which.
    let ending = url::Url::parse(&url).ok().and_then(|url| url.path().rsplit('.').next().map(str::to_lowercase)).filter(|ending| ["png", "jpg", "jpeg", "webp", "mp4", "webm", "mov"].contains(&ending.as_str())).unwrap_or_else(|| if video { "mp4" } else { "png" }.into());
    let ask = rfd::AsyncFileDialog::new().set_title("Save").set_file_name(format!("canvas-{}.{ending}", &id[..id.len().min(8)])).save_file();
    let weak = window.as_weak();
    let _ = slint::spawn_local(async move {
        let (Some(to), Some(window)) = (ask.await, weak.upgrade()) else { return };
        let to = to.path().to_path_buf();
        let work = async move {
            let bytes = pictures::bytes(&url, if video { VIDEO } else { MOST }).await.ok_or("It couldn't be downloaded. Try again.")?;
            tokio::fs::write(&to, bytes).await.map_err(|error| format!("It couldn't be saved. {error}"))
        };
        later(&window, work, |window, came: Result<(), String>| say(window, match came { Ok(()) => "Saved".to_string(), Err(error) => error }));
    });
}

fn delete(window: &MainWindow, id: &str) {
    let (weak, id) = (window.as_weak(), id.to_string());
    confirm(window, Question { title: "Delete this?".into(), about: "It is removed from your account, and from Community if you published it. This can't be undone.".into(), action: "Delete".into(), danger: true, ..Question::default() }, move |_| {
        let Some(window) = weak.upgrade() else { return };
        change(&window, "canvas:deleteCreation", &id, |window, _| { let app = window.global::<App>(); if app.get_over() == Over::Creation { app.set_over(Over::None) } });
    });
}

pub fn list(name: &str) -> Option<List> {
    let (items, wide) = STATE.with_borrow(|state| {
        let model = model(state, state.mode);
        let line = |id: &str, label: &str, on: bool| chosen(MenuLineItem { id: id.into(), label: label.into(), ..plain() }, on);
        Some(match name {
            "canvas-ratio" => (model.ratios.iter().map(|ratio| line(ratio, ratio, *ratio == state.ratio)).collect(), 130.0),
            "canvas-length" => (model.durations.iter().map(|seconds| line(&seconds.to_string(), &length(*seconds), *seconds == state.seconds)).collect(), 130.0),
            "canvas-model" => {
                let mut items: Vec<MenuLineItem> = Vec::new();
                let mut maker = String::new();
                for one in of_kind(state.mode) {
                    if one.provider != maker { maker = one.provider.clone(); items.push(heading(&maker)) }
                    items.push(line(&one.id, &one.name, one.id == model.id));
                }
                (items, 280.0)
            }
            _ => return None,
        })
    })?;
    Some(List { items, wide, search: if name == "canvas-model" { "Search models".into() } else { String::new() }, ..List::default() })
}

pub fn pick(window: &MainWindow, menu: &str, id: &str) -> bool {
    let mode = mode(window);
    STATE.with_borrow_mut(|state| match menu {
        "canvas-ratio" => state.ratio = id.into(),
        "canvas-length" => state.seconds = id.parse().unwrap_or(5),
        "canvas-model" => state.model[mode] = id.into(),
        _ => {}
    });
    if !matches!(menu, "canvas-ratio" | "canvas-length" | "canvas-model") { return false }
    chosen_now(window);
    true
}

pub fn wire(window: &MainWindow, web: &str, call: Caller) {
    STATE.with_borrow_mut(|state| { (state.web, state.call, state.seconds) = (web.trim_end_matches('/').into(), Some(call), 5); state.ratio = "3:2".into() });
    let canvas = window.global::<CanvasUi>();
    canvas.set_loading(true);
    canvas.set_films(film::can());
    // A test copy stays quiet.
    let quiet = std::env::var_os("KONTINUE_DRIVE").is_some();
    STATE.with_borrow_mut(|state| state.muted = quiet);
    canvas.set_muted(quiet);
    macro_rules! on {
        ($callback:ident, |$window:ident $(, $given:ident)*| $body:expr) => {{
            let weak = window.as_weak();
            canvas.$callback(move |$($given),*| if let Some($window) = weak.upgrade() { $body });
        }};
    }
    on!(on_tabbed, |window, _at| begin(&window));
    on!(on_moded, |window, _mode| chosen_now(&window));
    on!(on_load_more, |window| {
        let at = window.global::<CanvasUi>().get_tab().clamp(0, 1) as usize;
        STATE.with_borrow_mut(|state| state.asked[at] += PAGE);
        follow(&window, at);
    });
    on!(on_send, |window| send(&window));
    on!(on_attach, |window| attach(&window));
    on!(on_detach, |window, at| { STATE.with_borrow_mut(|state| if (at as usize) < state.starts.len() { state.starts.remove(at as usize); }); chosen_now(&window) });
    on!(on_room, |window, width| {
        let new = STATE.with_borrow_mut(|state| std::mem::replace(&mut state.room, width) != width);
        // Not from inside the layout that is being worked out.
        if new { let weak = window.as_weak(); slint::Timer::single_shot(Duration::ZERO, move || if let Some(window) = weak.upgrade() { draw(&window) }) }
    });
    on!(on_sifted, |window| draw(&window));
    on!(on_ordered, |window| { STATE.with_borrow_mut(|state| (state.came[0], state.asked[0]) = (false, PAGE)); follow(&window, 0) });
    on!(on_step, |window, by| step(&window, by));
    on!(on_again, |window, id, how| again(&window, &id, &how));
    on!(on_hand_over, |window, id| hand_over(&window, &id));
    on!(on_point, |window, id| {
        let now = STATE.with_borrow(|state| state.playing.as_ref().map(|playing| (playing.id.clone(), playing.big)));
        if now.as_ref().is_some_and(|now| now.1 || now.0 == id.as_str()) { return }
        stop(&window);
        if !id.is_empty() { start(&window, &id, false) }
    });
    on!(on_shut, |window| { stop(&window); STATE.with_borrow_mut(|state| state.open.clear()); window.global::<App>().set_over(Over::None) });
    on!(on_play_pause, |window| playing(|now| { now.runs = !now.runs; now.film.play(now.runs); window.global::<CanvasUi>().set_running(now.runs) }));
    on!(on_seek, |_window, at| playing(|now| now.film.go(now.film.seconds().1 * f64::from(at))));
    on!(on_mute, |window| {
        let muted = STATE.with_borrow_mut(|state| { state.muted = !state.muted; state.muted });
        playing(|now| now.film.mute(muted));
        window.global::<CanvasUi>().set_muted(muted);
    });
    on!(on_words_copied, |window, id| if let Some(one) = find(&id) { window.global::<App>().invoke_copy(text(&one, "prompt").into()); say(&window, "Copied") });
    on!(on_like, |window, id| {
        // The heart changes at once; the account follows.
        STATE.with_borrow_mut(|state| if !state.likes.remove(id.as_str()) { state.likes.insert(id.to_string()); });
        change(&window, "canvas:toggleLike", &id, |_, _| {});
    });
    on!(on_publish, |window, id| change(&window, "canvas:publishCreation", &id, |window, came| say(window, if came["isPublished"] == true { "Published to Community." } else { "Only you can see it now." })));
    on!(on_share, |window, id| {
        window.global::<App>().invoke_copy(format!("{}/canvas?id={id}", STATE.with_borrow(|state| state.web.clone())).into());
        let public = find(&id).is_some_and(|one| one["isPublished"] == true);
        say(&window, if public { "Link copied" } else { "Link copied. Others can open it once you publish it." });
    });
    on!(on_open, |window, id| open(&window, &id));
    canvas.on_play(|id| if let Some(one) = find(&id) { open_link(text(&one, "mediaUrl")) });
    on!(on_save_file, |window, id| save(&window, &id));
    on!(on_delete, |window, id| delete(&window, &id));
}

/// The web app takes a picture to start from only as an address of its own.
pub async fn upload(web: &str, token: String, name: String, kind: &'static str, bytes: Vec<u8>) -> Result<Value, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(120)).build().map_err(|error| error.to_string())?;
    let sent = client.post(format!("{}/api/files/upload", web.trim_end_matches('/'))).query(&[("filename", name)]).bearer_auth(token).header("x-kontinue-surface", "desktop").header("content-type", kind).body(bytes);
    let answer = sent.send().await.map_err(|_| "Kontinue can't be reached. Check your connection.".to_string())?;
    let (good, came) = (answer.status().is_success(), answer.json::<Value>().await.unwrap_or_default());
    if good { Ok(came) } else { Err(came["error"].as_str().or(came["error"]["message"].as_str()).unwrap_or("The picture couldn't be sent. Try again.").into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_pictures_are_asked_for_again_and_the_others_stay() {
        STATE.with_borrow_mut(|state| {
            state.thumbs.insert("a".into(), Thumb::Missing);
            state.thumbs.insert("b".into(), Thumb::Coming);
            state.thumbs.insert("c".into(), Thumb::Ready(Image::default()));
        });
        forget_missing();
        STATE.with_borrow(|state| assert!(!state.thumbs.contains_key("a") && state.thumbs.contains_key("b") && state.thumbs.contains_key("c")));
        assert_eq!([0, 1, 2, 3, 90].map(|tries| patience(tries).as_secs()), [4, 8, 15, 30, 60]);
    }

    #[test]
    fn lengths() {
        assert_eq!([5, 60, 90, 180].map(length), ["5s", "1m", "1m 30s", "3m"]);
    }

    #[test]
    fn rows_fill_the_width_with_every_picture_in_its_own_shape() {
        let shapes = [1.5, 1.78, 0.56, 1.0, 1.5, 1.5, 1.0];
        let (places, tall) = rows(&shapes, 1000.0);
        assert_eq!(places.len(), shapes.len());
        for (shape, [_, _, wide, tall]) in shapes.iter().zip(&places) { assert!((wide / tall - shape).abs() < 0.01) }
        // All but the last row reach the right edge.
        let last = places[places.len() - 1][1];
        for at in 1..places.len() { if places[at][1] > places[at - 1][1] { let [x, _, wide, _] = places[at - 1]; assert!((x + wide - 1000.0).abs() < 1.0) } }
        assert!((tall - (last + places[places.len() - 1][3])).abs() < 0.01);
        assert_eq!(rows(&[], 500.0), (Vec::new(), 0.0));
        // One alone isn't blown up.
        assert!(rows(&[1.0], 1200.0).0[0][3] < 300.0);
    }

    #[test]
    fn shapes_and_clocks() {
        assert_eq!((shape("16:9"), shape("1:1"), shape("odd"), shape("1:0")), (16.0 / 9.0, 1.0, 1.0, 1.0));
        assert_eq!((clock(0.0), clock(65.4)), ("0:00".into(), "1:05".into()));
    }

    #[test]
    fn a_card_says_what_made_it() {
        let state = State { likes: HashSet::from(["a".to_string()]), ..State::default() };
        let one = json!({ "_id": "a", "mediaType": "video", "mediaUrl": "https://x/y.mp4", "prompt": "Waves", "modelId": "kontinue/k-video-1.0", "aspectRatio": "16:9", "duration": 10.0, "likeCount": 3.0, "createdAt": when::now(), "isPublished": true });
        let card = card(&state, &one, false);
        assert_eq!((card.about.as_str(), card.who.as_str(), card.likes, card.liked), ("K-Video 1.0, 16:9, 10s", "Someone", 3, true));
    }
}
