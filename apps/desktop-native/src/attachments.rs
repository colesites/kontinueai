// Files sent with a message: pictures as pictures, text files as text. The
// chat keeps only their names, like on the web.

use std::io::Cursor;
use std::path::Path;

use anyhow::{Context, Result};
use base64::Engine;
use serde_json::{Value, json};

/// The server takes requests of a few megabytes; pictures grow by a third on the way.
const MOST_BYTES: usize = 3_000_000;
const MOST_CHARS: usize = 60_000;
/// Larger pictures are made smaller first; models look at no more than this.
const MOST_PIXELS: u32 = 2048;
const EASY_BYTES: usize = 1_500_000;
/// What is worth opening at all.
const MOST_FILE: u64 = 50_000_000;

#[derive(Debug, Clone, PartialEq)]
enum Content {
    /// A data: address.
    Picture(String),
    Text(String),
}

/// Small copies of attached pictures, for the message box.
static SMALL: std::sync::Mutex<Vec<(String, image::RgbaImage)>> = std::sync::Mutex::new(Vec::new());

/// Keeps a small copy and answers with the name to ask for it by.
fn small(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut sum = std::hash::DefaultHasher::new();
    bytes.hash(&mut sum);
    let key = format!("small:{:x}", sum.finish());
    let Ok(mut all) = SMALL.lock() else { return String::new() };
    if !all.iter().any(|one| one.0 == key) {
        let Ok(picture) = image::load_from_memory(bytes) else { return String::new() };
        if all.len() > 40 { all.remove(0); }
        all.push((key.clone(), picture.resize_to_fill(156, 156, image::imageops::FilterType::Triangle).into_rgba8()));
    }
    key
}

pub fn small_copy(key: &str) -> Option<image::RgbaImage> {
    SMALL.lock().ok()?.iter().find(|one| one.0 == key).map(|one| one.1.clone())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attachment {
    pub name: String,
    /// What `small_copy` knows it by; "" for one that isn't a picture.
    pub look: String,
    bytes: usize,
    content: Content,
}

fn picture_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// The picture small enough to send, and what kind it is now. One that is fine
/// already isn't touched.
fn shrink(bytes: Vec<u8>, kind: &'static str) -> Result<(Vec<u8>, &'static str)> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    // A moving picture would lose its movement.
    if kind == "image/gif" {
        return Ok((bytes, kind));
    }
    let (width, height) = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?.into_dimensions()?;
    if width.max(height) <= MOST_PIXELS && bytes.len() <= EASY_BYTES {
        return Ok((bytes, kind));
    }
    // Phones save photos on their side, with a note of which way is up.
    let mut decoder = ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?.into_decoder()?;
    let turned = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turned);
    if width.max(height) > MOST_PIXELS {
        picture = picture.resize(MOST_PIXELS, MOST_PIXELS, image::imageops::FilterType::Triangle);
    }
    encode(&picture)
}

/// PNG keeps screenshots sharp; a photo is far smaller as a JPEG.
fn encode(picture: &image::DynamicImage) -> Result<(Vec<u8>, &'static str)> {
    let mut png = Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png)?;
    if png.get_ref().len() <= EASY_BYTES {
        return Ok((png.into_inner(), "image/png"));
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85).encode_image(&picture.to_rgb8())?;
    Ok((jpeg, "image/jpeg"))
}

/// A picture copied from somewhere, as plain pixels.
pub fn pasted(width: usize, height: usize, pixels: Vec<u8>) -> Result<Attachment> {
    let picture = image::RgbaImage::from_raw(width as u32, height as u32, pixels).context("The copied picture couldn't be read.")?;
    let mut picture = image::DynamicImage::from(picture);
    if width.max(height) > MOST_PIXELS as usize {
        picture = picture.resize(MOST_PIXELS, MOST_PIXELS, image::imageops::FilterType::Triangle);
    }
    let (bytes, kind) = encode(&picture)?;
    let name = format!("Pasted picture.{}", if kind == "image/png" { "png" } else { "jpg" });
    Ok(Attachment { name, look: small(&bytes), bytes: bytes.len(), content: address(&bytes, kind) })
}

fn address(bytes: &[u8], kind: &str) -> Content {
    Content::Picture(format!("data:{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

pub fn read(path: &Path) -> Result<Attachment> {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let about = std::fs::metadata(path).with_context(|| format!("{name} couldn't be read."))?;
    anyhow::ensure!(about.is_file(), "{name} isn't a file.");
    anyhow::ensure!(about.len() <= MOST_FILE, "{name} is too large. Files can be up to 3 MB.");
    let bytes = std::fs::read(path).with_context(|| format!("{name} couldn't be read."))?;
    let kind = picture_type(&bytes);
    let (bytes, kind) = match kind {
        Some(kind) => {
            let (bytes, kind) = shrink(bytes, kind).with_context(|| format!("{name} isn't a picture that can be read."))?;
            (bytes, Some(kind))
        }
        None => (bytes, None),
    };
    let size = bytes.len();
    let look = if kind.is_some() && size <= MOST_BYTES { small(&bytes) } else { String::new() };
    anyhow::ensure!(size <= MOST_BYTES, "{name} is too large. Files can be up to 3 MB.");
    let content = if let Some(kind) = kind {
        address(&bytes, kind)
    } else {
        let text = String::from_utf8(bytes).ok().filter(|text| !text.contains('\0'));
        let text = text.with_context(|| format!("{name} can't be sent. Attach pictures (PNG, JPEG, GIF, WebP) or text files."))?;
        match text.char_indices().nth(MOST_CHARS) {
            Some((end, _)) => Content::Text(format!("{}\n…(truncated)", &text[..end])),
            None => Content::Text(text),
        }
    };
    Ok(Attachment { name, look, bytes: size, content })
}

impl Attachment {
    /// Words from inside the app, as a file.
    pub fn words(name: String, text: String) -> Self {
        let text = match text.char_indices().nth(MOST_CHARS) {
            Some((end, _)) => format!("{}\n…(truncated)", &text[..end]),
            None => text,
        };
        Self { name, look: String::new(), bytes: text.len(), content: Content::Text(text) }
    }

    /// The same under another name; it keeps its ending.
    pub fn called(self, name: &str) -> Self {
        let end = self.name.rsplit_once('.').map(|(_, end)| format!(".{end}")).unwrap_or_default();
        Self { name: format!("{name}{end}"), ..self }
    }

    pub fn is_picture(&self) -> bool {
        matches!(self.content, Content::Picture(_))
    }

    pub fn text(&self) -> Option<&str> {
        if let Content::Text(text) = &self.content { Some(text) } else { None }
    }

    /// A data: address.
    pub fn picture(&self) -> Option<&str> {
        if let Content::Picture(url) = &self.content { Some(url) } else { None }
    }

    pub fn kind(&self) -> &str {
        self.picture().and_then(|url| url.strip_prefix("data:")?.split_once(';')).map_or("text/plain", |(kind, _)| kind)
    }

    pub fn base64(&self) -> String {
        match &self.content {
            Content::Picture(url) => url.split_once(',').map_or(String::new(), |(_, data)| data.into()),
            Content::Text(text) => base64::engine::general_purpose::STANDARD.encode(text),
        }
    }
}

/// Whether they still fit in one message together.
pub fn fit(all: &[Attachment]) -> bool {
    all.iter().map(|one| one.bytes).sum::<usize>() <= MOST_BYTES
}

/// What the model gets.
pub fn content(text: &str, attached: &[Attachment]) -> Value {
    let mut words = text.to_string();
    let mut pictures = Vec::new();
    for one in attached {
        match &one.content {
            Content::Text(text) => words.push_str(&format!("\n\n--- {} ---\n{text}", one.name)),
            Content::Picture(url) => pictures.push(json!({ "type": "image_url", "image_url": { "url": url } })),
        }
    }
    if pictures.is_empty() {
        return json!(words);
    }
    pictures.insert(0, json!({ "type": "text", "text": words }));
    Value::Array(pictures)
}

/// What the chat keeps.
pub fn note(text: &str, attached: &[Attachment]) -> String {
    if attached.is_empty() {
        return text.to_string();
    }
    let names: Vec<&str> = attached.iter().map(|one| one.name.as_str()).collect();
    format!("{text}\n\n[Attached: {}]", names.join(", ")).trim_start().to_string()
}

/// The smallest picture.
#[cfg(test)]
pub fn dot() -> Vec<u8> {
    encode(&image::DynamicImage::new_rgb8(1, 1)).unwrap().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_and_text_are_told_apart_by_what_is_inside() {
        let folder = std::env::temp_dir().join(format!("kontinue-attach-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            std::fs::write(folder.join(name), bytes).unwrap();
            read(&folder.join(name))
        };
        let picture = file("a.txt", &dot()).unwrap();
        assert!(file("broken.png", b"\x89PNG\r\n").unwrap_err().to_string().contains("isn't a picture"));
        let text = file("notes.md", "é".repeat(MOST_CHARS + 1).as_bytes()).unwrap();
        assert!(picture.is_picture() && !text.is_picture());
        assert!(file("a.pdf", b"%PDF\0\xff").unwrap_err().to_string().contains("can't be sent"));
        assert!(file("big", &vec![b'a'; MOST_BYTES + 1]).unwrap_err().to_string().contains("too large"));
        assert!(read(&folder).is_err());
        let sent = content("Look", &[picture.clone(), text.clone()]);
        assert!(sent[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,iVBORw0K"));
        assert!(sent[0]["text"].as_str().unwrap().starts_with("Look\n\n--- notes.md ---\né") && sent[0]["text"].as_str().unwrap().ends_with("(truncated)"));
        assert_eq!(content("Hi", &[]), "Hi");
        assert_eq!(note("Look", &[picture, text]), "Look\n\n[Attached: a.txt, notes.md]");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn large_pictures_are_made_smaller() {
        let mut png = Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(4096, 1024).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let (bytes, kind) = shrink(png.into_inner(), "image/png").unwrap();
        let picture = image::load_from_memory(&bytes).unwrap();
        assert_eq!((picture.width(), picture.height(), kind), (2048, 512, "image/png"));
        assert_eq!(shrink(bytes.clone(), kind).unwrap().0, bytes, "one that fits isn't touched");
    }

    #[test]
    fn a_copied_picture_becomes_a_file() {
        let made = pasted(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        assert!(made.is_picture());
        assert_eq!(made.name, "Pasted picture.png");
        assert!(pasted(2, 2, vec![0; 4]).is_err());
    }
}
