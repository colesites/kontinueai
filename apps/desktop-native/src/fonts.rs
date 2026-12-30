// The system's own font, spaced the way a browser spaces it at small sizes.
//
// Apple's font carries its spacing in tables only Apple's text layout reads, so
// drawn by anyone else small text comes out cramped. This makes a copy in
// memory with the right widths. A second copy has the line height of a message.
// Nothing is written or shipped: the font is read from the computer it runs on.
//
// Figtree, the other font you can choose, comes with the app (assets/fonts).

use std::sync::Arc;

use anyhow::{Context, Result};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag, instance::Size};
use slint::fontique_012::{fontique, shared_collection};

pub const TEXT: &str = "Kontinue Text";
pub const PROSE: &str = "Kontinue Prose";
/// Large letters stand closer together.
pub const TITLE: &str = "Kontinue Title";

/// Fields of several lines.
pub const LOOSE: &str = "Kontinue Loose";
const LOOSE_LINE: f32 = 1.5;
const FIGTREE_LOOSE: &str = "Kontinue Figtree Loose";
const FIGTREE: &str = "Kontinue Figtree";
const FIGTREE_PROSE: &str = "Kontinue Figtree Prose";

/// The size most of the interface is written in.
const TEXT_SIZE: f32 = 13.0;
/// Messages are 14px on lines 24.5px apart.
const PROSE_SIZE: f32 = 14.0;
const TITLE_SIZE: f32 = 24.0;
const PROSE_LINE: f32 = 1.75;

fn table(font: &[u8], tag: &[u8; 4]) -> Option<(usize, usize)> {
    let word = |at: usize| Some(u32::from_be_bytes(font.get(at..at + 4)?.try_into().ok()?) as usize);
    let count = u16::from_be_bytes(font.get(4..6)?.try_into().ok()?) as usize;
    (0..count).map(|n| 12 + n * 16).find(|&at| font.get(at..at + 4) == Some(tag)).and_then(|at| Some((word(at + 8)?, word(at + 12)?)))
}

fn put(font: &mut [u8], at: usize, value: i16) {
    if let Some(place) = font.get_mut(at..at + 2) {
        place.copy_from_slice(&value.to_be_bytes());
    }
}

/// How much Apple's `trak` table adds after every letter at this size, in font units.
fn tracking(font: &[u8], size: f32) -> Option<f32> {
    let (start, _) = table(font, b"trak")?;
    let short = |at: usize| Some(i16::from_be_bytes(font.get(start + at..start + at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(i32::from_be_bytes(font.get(start + at..start + at + 4)?.try_into().ok()?));
    let sideways = short(6)? as usize;
    let (tracks, sizes) = (short(sideways)?, short(sideways + 2)? as usize);
    let sizes_at = long(sideways + 4)? as usize;
    // The track named 0 is the ordinary one.
    let entry = (0..tracks as usize).map(|n| sideways + 8 + n * 8).find(|&at| long(at) == Some(0))?;
    let values_at = short(entry + 6)? as usize;
    let point = |n: usize| Some((long(sizes_at + n * 4)? as f32 / 65536.0, f32::from(short(values_at + n * 2)?)));
    let mut before = point(0)?;
    for n in 0..sizes {
        let here = point(n)?;
        if here.0 >= size {
            let along = if here.0 > before.0 { (size - before.0) / (here.0 - before.0) } else { 0.0 };
            return Some(before.1 + (here.1 - before.1) * along);
        }
        before = here;
    }
    Some(before.1)
}

/// Gives every letter the width it has at text sizes.
fn space_out(font: &mut [u8], size: f32) -> Result<()> {
    let extra = tracking(font, size).unwrap_or(0.0);
    let original = font.to_vec();
    let from = FontRef::new(&original)?;
    let small = from.axes().location([(Tag::new(b"opsz"), size)]);
    let widths = from.glyph_metrics(Size::unscaled(), &small);
    let (start, _) = table(font, b"hmtx").context("no widths")?;
    for glyph in 0..from.hhea()?.number_of_h_metrics() {
        // Marks that sit on another letter take no room and keep taking none.
        if let Some(width) = widths.advance_width(GlyphId::from(glyph)).filter(|width| *width > 0.0) {
            put(font, start + usize::from(glyph) * 4, (width + extra).round() as i16);
        }
    }
    Ok(())
}

/// Sets the lines `height` times the size apart, with the letters in the middle.
fn set_lines(font: &mut [u8], height: f32) -> Result<()> {
    let from = FontRef::new(font)?;
    let units = f32::from(from.head()?.units_per_em());
    let (up, down) = (f32::from(from.hhea()?.ascender().to_i16()), f32::from(-from.hhea()?.descender().to_i16()));
    let room = (height * units - up - down) / 2.0;
    let (up, down) = ((up + room).round() as i16, -(down + room).round() as i16);
    let (hhea, _) = table(font, b"hhea").context("no line heights")?;
    let os2 = table(font, b"OS/2");
    for (at, value) in [(4, up), (6, down), (8, 0)] {
        put(font, hhea + at, value);
    }
    if let Some((os2, _)) = os2 {
        for (at, value) in [(68, up), (70, down), (72, 0), (74, up), (76, -down)] {
            put(font, os2 + at, value);
        }
    }
    Ok(())
}

fn register(name: &str, font: Vec<u8>) {
    let named = fontique::FontInfoOverride { family_name: Some(name), ..Default::default() };
    shared_collection().register_fonts(fontique::Blob::new(Arc::new(font)), Some(named));
}

/// The names to write the interface, the messages and titles in; empty for the system's.
fn load() -> [&'static str; 4] {
    match prepare() {
        Ok(()) => [TEXT, PROSE, TITLE, LOOSE],
        Err(error) => {
            tracing::warn!(%error, "using the system font as it is");
            [""; 4]
        }
    }
}

/// Writes everything in Figtree, or in the system's font again.
pub fn choose(theme: &kontinue_ui::Theme, figtree: bool) {
    static OURS: std::sync::OnceLock<[&str; 4]> = std::sync::OnceLock::new();
    static THEIRS: std::sync::OnceLock<[&str; 4]> = std::sync::OnceLock::new();
    static SIGNED: std::sync::Once = std::sync::Once::new();
    SIGNED.call_once(|| add_signs(&mut shared_collection()));
    let names = if figtree {
        THEIRS.get_or_init(|| {
            let font = include_bytes!("../assets/fonts/Figtree.ttf").to_vec();
            let (mut prose, mut loose) = (font.clone(), font.clone());
            let spaced = set_lines(&mut prose, PROSE_LINE).and_then(|()| set_lines(&mut loose, LOOSE_LINE));
            register(FIGTREE, font);
            if let Err(error) = spaced {
                tracing::warn!(%error, "messages keep Figtree's own line height");
                return [FIGTREE; 4];
            }
            register(FIGTREE_PROSE, prose);
            register(FIGTREE_LOOSE, loose);
            [FIGTREE, FIGTREE_PROSE, FIGTREE, FIGTREE_LOOSE]
        })
    } else {
        OURS.get_or_init(load)
    };
    theme.set_sans(names[0].into());
    theme.set_reading(names[1].into());
    theme.set_title(names[2].into());
    theme.set_loose(names[3].into());
}

/// Where signs come from that the text font hasn't: ⇒, ∀, ⟨ and the rest. The
/// system names one other font for each script, and letters have most of them not.
const SIGNS: [&str; 9] = ["Arial", "Geneva", "Apple Symbols", "STIX Two Math", "Arial Unicode MS", "Segoe UI Symbol", "Cambria Math", "DejaVu Sans", "Noto Sans Math"];

fn add_signs(fonts: &mut fontique::Collection) {
    let ours: Vec<fontique::FamilyId> = SIGNS.iter().filter_map(|name| fonts.family_id(name)).collect();
    // Signs belong to the script of the words around them, or to none.
    for script in [b"Latn", b"Zyyy", b"Grek", b"Cyrl"] {
        let key = fontique::FallbackKey::new(fontique::Script::from_bytes(*script), None);
        let mut all: Vec<fontique::FamilyId> = fonts.fallback_families(key).collect();
        all.extend(ours.iter().filter(|one| !all.contains(one)).copied().collect::<Vec<_>>());
        fonts.set_fallbacks(key, all.into_iter());
    }
}

fn prepare() -> Result<()> {
    // Code inside a sentence is in the computer's code font: here that is Courier.
    let mut fonts = shared_collection();
    if let Some(menlo) = fonts.family_id("Menlo").filter(|_| cfg!(target_os = "macos")) {
        fonts.set_generic_families(fontique::GenericFamily::Monospace, [menlo].into_iter());
    }
    let mut text = system_font().context("the system font wasn't found")?;
    let (mut prose, mut title) = (text.clone(), text.clone());
    if cfg!(target_os = "macos") {
        space_out(&mut text, TEXT_SIZE)?;
        space_out(&mut prose, PROSE_SIZE)?;
        space_out(&mut title, TITLE_SIZE)?;
    }
    let mut loose = text.clone();
    set_lines(&mut loose, LOOSE_LINE)?;
    register(LOOSE, loose);
    set_lines(&mut prose, PROSE_LINE)?;
    register(TEXT, text);
    register(PROSE, prose);
    register(TITLE, title);
    Ok(())
}

fn system_font() -> Option<Vec<u8>> {
    if cfg!(target_os = "macos") {
        return std::fs::read("/System/Library/Fonts/SFNS.ttf").ok();
    }
    let mut fonts = shared_collection();
    let family = fonts.generic_families(fontique::GenericFamily::SystemUi).next()?;
    let font = fonts.family(family)?.default_font()?.clone();
    // A file with several fonts in it has its tables elsewhere.
    (font.index() == 0).then(|| font.load(None)).flatten().map(|font| font.as_ref().to_vec()).filter(|font| !font.starts_with(b"ttcf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn text_is_as_wide_as_in_a_browser() {
        let mut font = system_font().expect("macOS has its font");
        space_out(&mut font, TEXT_SIZE).expect("it can be spaced");
        let font = FontRef::new(&font).expect("it is still a font");
        let widths = font.glyph_metrics(Size::new(13.0), skrifa::instance::LocationRef::default());
        let letters = font.charmap();
        // Measured in the current app at 13px.
        for (text, wide) in [("Read the checkout flow", 141.8), ("Split the work into worktrees", 172.9), ("Run the full checkout suite", 160.9)] {
            let ours: f32 = text.chars().filter_map(|letter| widths.advance_width(letters.map(letter)?)).sum();
            assert!((ours - wide).abs() < 2.0, "{text}: {ours} instead of {wide}");
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn every_sign_of_a_formula_has_a_font() {
        let mut fonts = fontique::Collection::new(fontique::CollectionOptions::default());
        add_signs(&mut fonts);
        let key = fontique::FallbackKey::new(fontique::Script::from_bytes(*b"Latn"), None);
        let families: Vec<_> = fonts.fallback_families(key).collect();
        let known: Vec<Vec<u8>> = system_font().into_iter().chain(families.into_iter().filter_map(|one| Some(fonts.family(one)?.default_font()?.load(None)?.as_ref().to_vec()))).collect();
        let source = include_str!("maths.rs");
        let missing: String = source[..source.find("mod tests").unwrap()].chars().filter(|c| !c.is_ascii()).filter(|c| !known.iter().any(|font| FontRef::from_index(font, 0).is_ok_and(|font| font.charmap().map(*c).is_some()))).collect();
        assert_eq!(missing, "");
    }

    #[test]
    fn lines_of_a_message_are_further_apart() {
        // Away from the Mac the system's font is asked of Slint, which wants a screen otherwise.
        i_slint_backend_testing::init_no_event_loop();
        let Some(mut font) = system_font() else { return };
        set_lines(&mut font, PROSE_LINE).expect("it has line heights");
        let font = FontRef::new(&font).expect("it is still a font");
        let lines = font.metrics(Size::new(14.0), skrifa::instance::LocationRef::default());
        assert!((lines.ascent - lines.descent + lines.leading - 24.5).abs() < 0.1);
    }
}
