// Pictures kept in a project, read when they are first shown.

use std::cell::RefCell;
use std::collections::HashMap;

use base64::Engine as _;
use kontinue_ui::{Logos, Pictures};
use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use super::MainWindow;

/// No picture is shown bigger than this, so none is kept bigger.
const MOST: u32 = 2_400;
/// How many are kept.
const KEPT: usize = 60;

#[derive(Clone)]
enum State { Reading, Ready(Image), Missing }

thread_local!(static MARKS: RefCell<HashMap<String, Image>> = RefCell::default());
thread_local!(static KNOWN: RefCell<HashMap<(String, String), State>> = RefCell::default());

/// Larger files are left alone.
const HEAVY: u64 = 25 * 1024 * 1024;

/// A file of the project, wherever the words say it is: never one outside.
fn inside(root: &str, path: &str) -> Option<Vec<u8>> {
    let root = std::fs::canonicalize(root).ok()?;
    let file = std::fs::canonicalize(root.join(path)).ok()?;
    let fits = file.starts_with(&root) && std::fs::metadata(&file).is_ok_and(|about| about.is_file() && about.len() <= HEAVY);
    if fits { std::fs::read(file).ok() } else { None }
}

fn read(root: &str, path: &str) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = match engine::api::read_attachment(root.into(), path.into()) {
        Ok(data) => base64::engine::general_purpose::STANDARD.decode(data).ok()?,
        Err(_) => inside(root, path)?,
    };
    let mut picture = image::load_from_memory(&bytes).ok()?;
    if picture.width().max(picture.height()) > MOST { picture = picture.thumbnail(MOST, MOST); }
    let picture = picture.into_rgba8();
    Some(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

pub fn wire(window: &MainWindow) {
    wire_makers(window);
    let weak = window.as_weak();
    let state = move |root: &str, path: &str| {
        let key = (root.to_string(), path.to_string());
        if let Some(state) = KNOWN.with_borrow(|known| known.get(&key).cloned()) { return state }
        if let Some(small) = root.is_empty().then(|| crate::attachments::small_copy(path)).flatten() {
            let state = State::Ready(Image::from_rgba8(SharedPixelBuffer::clone_from_slice(small.as_raw(), small.width(), small.height())));
            KNOWN.with_borrow_mut(|known| known.insert(key, state.clone()));
            return state;
        }
        if root.is_empty() { return State::Missing }
        KNOWN.with_borrow_mut(|known| {
            if known.len() >= KEPT { known.retain(|_, state| matches!(state, State::Reading)); }
            known.insert(key.clone(), State::Reading);
        });
        let weak = weak.clone();
        std::thread::spawn(move || {
            let found = read(&key.0, &key.1);
            let _ = weak.upgrade_in_event_loop(move |window| {
                KNOWN.with_borrow_mut(|known| known.insert(key, found.map_or(State::Missing, |picture| State::Ready(Image::from_rgba8(picture)))));
                let pictures = window.global::<Pictures>();
                pictures.set_known(pictures.get_known() + 1);
            });
        });
        State::Reading
    };
    let pictures = window.global::<Pictures>();
    let look = state.clone();
    pictures.on_of(move |root, path, _| if let State::Ready(image) = look(&root, &path) { image } else { Image::default() });
    pictures.on_state(move |root, path, _| match state(&root, &path) { State::Reading => 0, State::Ready(_) => 1, State::Missing => 2 });

    let weak = window.as_weak();
    window.global::<Logos>().on_far(move |name, _| {
        if let Some(mark) = MARKS.with_borrow(|marks| marks.get(name.as_str()).cloned()) { return mark }
        MARKS.with_borrow_mut(|marks| marks.insert(name.to_string(), Image::default()));
        let (weak, name) = (weak.clone(), name.to_string());
        tauri::async_runtime::spawn(async move {
            let Some(bytes) = engine::logos::agent_logo(tauri::AppHandle::default(), name.clone()).await else {
                // Asked again the next time something with it comes up, but not at once.
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                let _ = weak.upgrade_in_event_loop(move |_| MARKS.with_borrow_mut(|marks| drop(marks.remove(&name))));
                return;
            };
            let _ = weak.upgrade_in_event_loop(move |window| {
                let Ok(mark) = Image::load_from_svg_data(&bytes) else { return };
                MARKS.with_borrow_mut(|marks| marks.insert(name, mark));
                let logos = window.global::<Logos>();
                logos.set_known(logos.get_known() + 1);
            });
        });
        Image::default()
    });
}

/// The side a maker's picture is kept at.
const FACE: u32 = 96;

/// The picture of a GitHub account, ready to show on black and on white. None
/// for the pattern GitHub makes up when somebody has no picture.
fn maker(bytes: &[u8]) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let picture = image::load_from_memory(bytes).ok()?;
    let mut picture = if picture.width().max(picture.height()) > FACE { picture.thumbnail(FACE, FACE) } else { picture }.into_rgba8();
    let grey = |pixel: &image::Rgba<u8>| pixel.0[3] == 255 && pixel.0[..3].iter().all(|part| part.abs_diff(240) <= 3);
    let (wide, tall) = (picture.width().max(1), picture.height().max(1));
    let edges = [(0, 0), (wide - 1, 0), (0, tall - 1), (wide - 1, tall - 1), (wide / 2, 0), (0, tall / 2)];
    if edges.iter().all(|(x, y)| grey(picture.get_pixel(*x, *y))) {
        let inks: Vec<[u8; 3]> = picture.pixels().filter(|pixel| !grey(pixel) && pixel.0[..3].iter().map(|part| u32::from(*part)).sum::<u32>() < 640).map(|pixel| [pixel.0[0], pixel.0[1], pixel.0[2]]).collect();
        let first = inks.get(inks.len() / 2).copied().unwrap_or_default();
        let same = inks.iter().filter(|ink| ink.iter().zip(first).all(|(a, b)| a.abs_diff(b) <= 8)).count();
        let plain = picture.pixels().filter(|pixel| grey(pixel)).count();
        let all = (wide * tall) as usize;
        if same * 100 > all * 8 && (same + plain) * 100 > all * 78 { return None }
    }
    // One you can see through that is nearly black or white gets a ground.
    let solid: Vec<&image::Rgba<u8>> = picture.pixels().filter(|pixel| pixel.0[3] >= 40).collect();
    if (picture.pixels().len() - solid.len()) * 100 > picture.pixels().len() * 12 && !solid.is_empty() {
        let light = solid.iter().map(|pixel| 0.2126 * f32::from(pixel.0[0]) + 0.7152 * f32::from(pixel.0[1]) + 0.0722 * f32::from(pixel.0[2])).sum::<f32>() / 255.0 / solid.len() as f32;
        let ground: Option<f32> = if light < 0.22 { Some(255.0) } else if light > 0.85 { Some(23.0) } else { None };
        if let Some(ground) = ground {
            for pixel in picture.pixels_mut() {
                let share = f32::from(pixel.0[3]) / 255.0;
                for part in &mut pixel.0[..3] { *part = (f32::from(*part) * share + ground * (1.0 - share)).round() as u8; }
                pixel.0[3] = 255;
            }
        }
    }
    Some(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

/// How many accounts are asked for at once: a marketplace shows hundreds.
static TURN: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);

fn wire_makers(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<Logos>().on_maker(move |owner, _| {
        if owner.is_empty() { return Image::default() }
        let key = format!("maker:{}", owner.to_lowercase());
        if let Some(mark) = MARKS.with_borrow(|marks| marks.get(&key).cloned()) { return mark }
        MARKS.with_borrow_mut(|marks| marks.insert(key.clone(), Image::default()));
        let (weak, owner) = (weak.clone(), owner.to_string());
        tauri::async_runtime::spawn(async move {
            let Ok(_turn) = TURN.acquire().await else { return };
            let came = engine::logos::publisher_picture(tauri::AppHandle::default(), owner).await;
            let picture = match &came { Ok(Some(bytes)) => maker(bytes), _ => None };
            let _ = weak.upgrade_in_event_loop(move |window| {
                // Offline: asked again the next time a card with it comes up.
                if came.is_err() { return MARKS.with_borrow_mut(|marks| drop(marks.remove(&key))) }
                let Some(picture) = picture else { return };
                MARKS.with_borrow_mut(|marks| marks.insert(key, Image::from_rgba8(picture)));
                let logos = window.global::<Logos>();
                logos.set_known(logos.get_known() + 1);
            });
        });
        Image::default()
    });
}

/// The bytes of a file on the web. None when it can't be had or is too big.
pub async fn bytes(url: &str, most: usize) -> Option<Vec<u8>> {
    use futures_util::StreamExt;
    if !url.starts_with("https://") { return None }
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).build().ok()?;
    let answer = client.get(url).send().await.ok()?.error_for_status().ok()?;
    if answer.content_length().is_some_and(|size| size > most as u64) { return None }
    let (mut all, mut parts) = (Vec::new(), answer.bytes_stream());
    while let Some(part) = parts.next().await {
        all.extend_from_slice(&part.ok()?);
        if all.len() > most { return None }
    }
    Some(all)
}

/// A picture from the web, no wider or higher than `side`.
pub async fn sized(url: String, side: u32, most: usize) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let found = bytes(&url, most).await?;
    let read = move || {
        let picture = image::load_from_memory(&found).ok()?;
        let picture = if picture.width().max(picture.height()) > side { picture.thumbnail(side, side) } else { picture }.into_rgba8();
        Some(SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
    };
    tokio::task::spawn_blocking(read).await.ok()?
}

/// Someone's face: a few hundred kilobytes, anything much bigger isn't one.
/// Asked for a few times: the app may start before the connection is there.
pub async fn fetch(url: String) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    for wait in [5, 30, 120] {
        if let Some(face) = sized(url.clone(), 128, 5_000_000).await { return Some(face) }
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
    }
    sized(url, 128, 5_000_000).await
}

pub fn keep(url: &str, picture: SharedPixelBuffer<Rgba8Pixel>) { KNOWN.with_borrow_mut(|known| known.insert((String::new(), url.into()), State::Ready(Image::from_rgba8(picture)))); }

pub fn face(url: &str) -> Image {
    KNOWN.with_borrow(|known| if let Some(State::Ready(picture)) = known.get(&(String::new(), url.to_string())) { picture.clone() } else { Image::default() })
}

/// Which icon a file gets, by its ending (`FileIcons` in theme.slint).
pub fn file_icon(path: &str) -> i32 {
    const KINDS: [&str; 9] = [
        "ts tsx js jsx mjs cjs mts cts rs py go rb java kt swift c h cc cpp hpp cs php vue svelte astro html css scss sass less sql graphql gql lua dart ex exs zig",
        "json jsonc json5 yaml yml toml xml plist", "md mdx markdown txt rst log csv tsv pdf doc docx", "png jpg jpeg gif webp avif bmp ico svg icns heic tiff",
        "ttf otf woff woff2", "mp4 webm mov m4v", "mp3 wav ogg m4a flac aac", "sh zsh bash fish ps1 bat cmd", "lock lockb pem key crt",
    ];
    let end = path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map(|(_, end)| end.to_lowercase()).unwrap_or_default();
    KINDS.iter().position(|kind| kind.split(' ').any(|one| one == end)).map_or(0, |at| at as i32 + 1)
}
