//! How close a built page is to its design: element by element from the numbers
//! both pages give (measure.js), and picture against picture.

use image::{Rgba, RgbaImage, imageops};
use serde::{Deserialize, Serialize};

/// One thing a person sees on a page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seen {
    pub tag: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub font: String,
    #[serde(skip_serializing_if = "none")]
    pub size: f64,
    #[serde(skip_serializing_if = "none")]
    pub weight: f64,
    #[serde(skip_serializing_if = "none")]
    pub line: f64,
    #[serde(skip_serializing_if = "none")]
    pub spacing: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub fill: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub border: String,
    #[serde(skip_serializing_if = "none")]
    pub radius: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub shadow: String,
}

fn none(n: &f64) -> bool { *n == 0.0 }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Out of 100.
    pub score: f64,
    pub layout: f64,
    pub picture: f64,
    /// What differs, the worst first.
    pub notes: Vec<String>,
}

/// From here on it is the same to the eye.
pub const SAME: f64 = 97.0;
const MOST_NOTES: usize = 24;

fn rgb(hex: &str) -> Option<[f64; 4]> {
    let hex = hex.trim().strip_prefix('#')?;
    let at = |n: usize| hex.get(n * 2..n * 2 + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).map(f64::from);
    Some([at(0)?, at(1)?, at(2)?, at(3).unwrap_or(255.0) / 255.0])
}

/// How different two colours look: 2 is just noticeable.
pub fn apart(a: &str, b: &str) -> f64 {
    if a == b { return 0.0 }
    let (Some(a), Some(b)) = (rgb(a), rgb(b)) else { return if a.is_empty() && b.is_empty() { 0.0 } else { 100.0 } };
    let lab = |c: [f64; 4]| {
        // On white, so that a see-through one counts as what it looks like.
        let line = |n: usize| { let v = (c[n] * c[3] + 255.0 * (1.0 - c[3])) / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        let (r, g, b) = (line(0), line(1), line(2));
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_9 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        [0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s, 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s, 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s]
    };
    let (a, b) = (lab(a), lab(b));
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt() * 100.0
}

fn plain(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase() }

fn name(one: &Seen) -> String {
    let text: String = one.text.chars().take(40).collect();
    if !text.is_empty() { return format!("\"{text}\"") }
    let kind = match one.tag.as_str() { "svg" => "icon", "img" => "picture", "input" | "textarea" | "select" => "field", "button" => "button", _ => "box" };
    format!("the {:.0} by {:.0} {kind} at {:.0}, {:.0}", one.w, one.h, one.x, one.y)
}

/// Which built element stands for which drawn one.
fn pairs(drawn: &[Seen], built: &[Seen]) -> Vec<Option<usize>> {
    let mut used = vec![false; built.len()];
    let far = |a: &Seen, b: &Seen| (a.x - b.x).abs() + (a.y - b.y).abs();
    let mut out = vec![None; drawn.len()];
    let mut take = |out: &mut Vec<Option<usize>>, n: usize, fits: &dyn Fn(&Seen) -> Option<f64>| {
        let best = built.iter().enumerate().filter(|(at, _)| !used[*at]).filter_map(|(at, one)| fits(one).map(|cost| (at, cost))).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((at, _)) = best { used[at] = true; out[n] = Some(at); }
    };
    // The same words first, then what stands in the same place with about the same size.
    for (n, one) in drawn.iter().enumerate().filter(|(_, one)| !one.text.is_empty()) {
        let words = plain(&one.text);
        take(&mut out, n, &|other| (plain(&other.text) == words).then(|| far(one, other)));
    }
    for n in 0..drawn.len() {
        if out[n].is_some() { continue }
        let one = &drawn[n];
        let room = (one.w.max(one.h) * 0.35).clamp(24.0, 160.0);
        take(&mut out, n, &|other| {
            if one.text.is_empty() != other.text.is_empty() || (one.tag == "svg") != (other.tag == "svg") { return None }
            let cost = far(one, other) + (one.w - other.w).abs() + (one.h - other.h).abs();
            (cost < room * 2.0 && (one.w - other.w).abs() < room && (one.h - other.h).abs() < room).then_some(cost)
        });
    }
    out
}

/// Element by element: how much is right, and what isn't.
pub fn elements(drawn: &[Seen], built: &[Seen]) -> (f64, Vec<(f64, String)>) {
    if drawn.is_empty() { return (100.0, Vec::new()) }
    let found = pairs(drawn, built);
    let (mut notes, mut good, mut whole) = (Vec::new(), 0.0, 0.0);
    // One thing too tall moves all below it. It is said once, where it begins.
    let mut order: Vec<usize> = (0..drawn.len()).collect();
    order.sort_by(|a, b| drawn[*a].y.total_cmp(&drawn[*b].y));
    let mut shift = 0.0;
    for n in order {
        let one = &drawn[n];
        let share = if one.text.is_empty() { 0.6 } else { 1.0 };
        whole += share;
        let Some(other) = found[n].map(|at| &built[at]) else { notes.push((share, format!("{} is missing.", name(one)))); continue };
        let (mut lost, mut says) = (0.0_f64, Vec::new());
        let mut wrong = |cost: f64, said: String| { lost += cost; says.push(said); };
        if !one.text.is_empty() && plain(&one.text) != plain(&other.text) { wrong(0.4, format!("it says \"{}\"", other.text.chars().take(60).collect::<String>())); }
        let (dx, dy) = (other.x - one.x, other.y - one.y);
        if dx.abs() > 1.5 { wrong((dx.abs() / 40.0).min(0.5), format!("{:.0}px too far {}", dx.abs(), if dx > 0.0 { "right" } else { "left" })); }
        if dy.abs() <= 1.5 { shift = 0.0 } else if (dy - shift).abs() > 1.5 {
            let way = |by: f64| if by > 0.0 { "lower" } else { "higher" };
            let own = if shift == 0.0 { String::new() } else { format!(", {:.0}px {} than what is above it", (dy - shift).abs(), way(dy - shift)) };
            wrong(((dy - shift).abs() / 40.0).min(0.5), format!("{:.0}px too {}{own}", dy.abs(), if dy > 0.0 { "low" } else { "high" }));
            shift = dy;
        }
        // Words are as wide as their font makes them; their size says enough.
        let close = if one.text.is_empty() { 1.5 } else { 3.0 };
        let sizes = (other.w - one.w, other.h - one.h);
        let boxed = one.text.is_empty() || !one.fill.is_empty() || !one.border.is_empty();
        if sizes.0.abs() > close && (boxed || sizes.0.abs() > one.w * 0.06) { wrong((sizes.0.abs() / 60.0).min(0.35), format!("{:.0}px wide, should be {:.0}", other.w, one.w)); }
        if sizes.1.abs() > close { wrong((sizes.1.abs() / 60.0).min(0.35), format!("{:.0}px high, should be {:.0}", other.h, one.h)); }
        if one.size > 0.0 && (other.size - one.size).abs() > 0.4 { wrong(((other.size - one.size).abs() / 6.0).min(0.4), format!("text is {}px, should be {}px", other.size, one.size)); }
        if one.weight > 0.0 && other.weight > 0.0 && (other.weight - one.weight).abs() >= 50.0 { wrong(0.15, format!("weight {}, should be {}", other.weight, one.weight)); }
        if one.line > 0.0 && other.line > 0.0 && (other.line - one.line).abs() > 1.0 { wrong(0.08, format!("line height {}px, should be {}px", other.line, one.line)); }
        if (other.spacing - one.spacing).abs() > 0.15 && !one.text.is_empty() { wrong(0.05, format!("letter spacing {}px, should be {}px", other.spacing, one.spacing)); }
        if !one.font.is_empty() && !other.font.is_empty() && !same_font(&one.font, &other.font) { wrong(0.1, format!("font {}, should be {}", other.font, one.font)); }
        for (what, mine, theirs) in [("colour", &one.color, &other.color), ("background", &one.fill, &other.fill)] {
            let far = apart(mine, theirs);
            if far > 2.0 { wrong((far / 40.0).clamp(0.05, 0.4), format!("{what} {}, should be {}", or(theirs, "none"), or(mine, "none"))); }
        }
        let border = |text: &str| { let (width, color) = text.split_once(' ').unwrap_or((text, "")); (width.trim_end_matches("px").parse::<f64>().unwrap_or(0.0), color.to_string()) };
        let (mine, theirs) = (border(&one.border), border(&other.border));
        if (mine.0 - theirs.0).abs() > 0.4 || (mine.0 > 0.0 && apart(&mine.1, &theirs.1) > 3.0) { wrong(0.12, format!("border {}, should be {}", or(&other.border, "none"), or(&one.border, "none"))); }
        // More than half its height is as round as it gets.
        let round = |one: &Seen| one.radius.min(one.h.min(one.w) / 2.0);
        if (round(one) - round(other)).abs() > 1.0 { wrong(((round(one) - round(other)).abs() / 40.0).clamp(0.05, 0.2), format!("corners {}px, should be {}px", other.radius, one.radius)); }
        if one.shadow.is_empty() != other.shadow.is_empty() { wrong(0.08, if one.shadow.is_empty() { "has a shadow, should have none".into() } else { format!("no shadow, should be {}", one.shadow) }); }
        good += share * (1.0 - lost.min(1.0));
        if !says.is_empty() { notes.push((share * lost.min(1.0), format!("{}: {}.", name(one), says.join("; ")))); }
    }
    let extra: Vec<String> = built.iter().enumerate().filter(|(at, one)| !one.text.is_empty() && !found.contains(&Some(*at))).map(|(_, one)| name(one)).collect();
    if !extra.is_empty() {
        whole += extra.len() as f64 * 0.5;
        notes.push((0.5, format!("Not in the design: {}{}.", extra.iter().take(6).cloned().collect::<Vec<_>>().join(", "), if extra.len() > 6 { format!(" and {} more", extra.len() - 6) } else { String::new() })));
    }
    notes.sort_by(|a, b| b.0.total_cmp(&a.0));
    (good / whole * 100.0, notes)
}

fn or<'a>(text: &'a str, other: &'a str) -> &'a str { if text.is_empty() { other } else { text } }

fn same_font(a: &str, b: &str) -> bool {
    // Next.js and others give a font a name of their own around the real one.
    let bare = |name: &str| { let name = name.trim_matches('_').to_lowercase().replace([' ', '_', '-'], ""); if ["systemui", "applesystem", ".sfnstext", ".applesystemuifont", "blinkmacsystemfont", "uisansserif", "sfpro", "sanserif", "sansserif"].iter().any(|one| name == *one) { "system".to_string() } else { name } };
    let (a, b) = (bare(a), bare(b));
    a == b || (a.len() > 3 && b.contains(&a)) || (b.len() > 3 && a.contains(&b))
}

/// Side of the squares two pictures are compared by, in points.
const CELL: u32 = 8;

/// Picture against picture. Gives how much is right, and the built one with
/// what differs marked.
pub fn pictures(drawn: &RgbaImage, built: &RgbaImage, width: u32) -> (f64, RgbaImage) {
    let sized = |one: &RgbaImage| if one.width() == width { one.clone() } else { imageops::resize(one, width, (u64::from(one.height()) * u64::from(width) / u64::from(one.width().max(1))).max(1) as u32, imageops::FilterType::Triangle) };
    let (a, b) = (sized(drawn), sized(built));
    let height = a.height().max(b.height());
    let at = |one: &RgbaImage, x: u32, y: u32| if x < one.width() && y < one.height() { let p = one.get_pixel(x, y); [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])] } else { [-255.0; 3] };
    // What most of the page is, is no part of the design's content.
    let ground = {
        let mut counts = std::collections::HashMap::<[u8; 3], u32>::new();
        for p in a.pixels().step_by(7) { *counts.entry([p[0], p[1], p[2]]).or_default() += 1; }
        counts.into_iter().max_by_key(|one| one.1).map_or([255.0; 3], |(p, _)| p.map(f64::from))
    };
    let mut marked = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 255]));
    imageops::overlay(&mut marked, &b, 0, 0);
    let (mut wrong, mut cells) = (0.0, 0.0);
    for top in (0..height).step_by(CELL as usize) {
        for left in (0..width).step_by(CELL as usize) {
            let (mut sums, mut content, mut count) = ([[0.0; 3]; 2], 0.0_f64, 0.0);
            let mut rough = 0.0;
            for y in top..(top + CELL).min(height) {
                for x in left..(left + CELL).min(width) {
                    let (p, q) = (at(&a, x, y), at(&b, x, y));
                    for n in 0..3 { sums[0][n] += p[n]; sums[1][n] += q[n]; }
                    content = content.max((0..3).map(|n| (p[n] - ground[n]).abs().max((q[n] - ground[n]).abs())).fold(0.0, f64::max));
                    rough += (0..3).map(|n| (p[n] - q[n]).abs()).sum::<f64>() / 3.0;
                    count += 1.0;
                }
            }
            if content < 6.0 { continue }
            // The same colour overall counts most: letters that sit half a pixel off are still the same letters.
            let mean = (0..3).map(|n| (sums[0][n] - sums[1][n]).abs() / count).sum::<f64>() / 3.0;
            let off = ((mean * 0.8 + rough / count * 0.2) / 48.0).min(1.0);
            cells += 1.0;
            let off = if off < 0.06 { 0.0 } else { off };
            wrong += off;
            if off > 0.12 {
                for y in top..(top + CELL).min(height) { for x in left..(left + CELL).min(width) { let p = marked.get_pixel_mut(x, y); *p = Rgba([((u32::from(p[0]) + 2 * 229) / 3) as u8, ((u32::from(p[1]) + 2 * 72) / 3) as u8, ((u32::from(p[2]) + 2 * 77) / 3) as u8, 255]); } }
            }
        }
    }
    (if cells == 0.0 { 100.0 } else { (1.0 - wrong / cells) * 100.0 }, marked)
}

pub fn report(drawn: &[Seen], built: &[Seen], picture: f64) -> Report {
    let (layout, notes) = elements(drawn, built);
    let left = notes.len().saturating_sub(MOST_NOTES);
    let mut notes: Vec<String> = notes.into_iter().take(MOST_NOTES).map(|one| one.1).collect();
    if left > 0 { notes.push(format!("And {left} smaller things.")); }
    Report { score: ((layout * 0.6 + picture * 0.4) * 10.0).round() / 10.0, layout: layout.round(), picture: picture.round(), notes }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(tag: &str, at: [f64; 4], text: &str) -> Seen { Seen { tag: tag.into(), x: at[0], y: at[1], w: at[2], h: at[3], text: text.into(), size: if text.is_empty() { 0.0 } else { 16.0 }, weight: if text.is_empty() { 0.0 } else { 400.0 }, color: "#171717".into(), ..Seen::default() } }
    fn page() -> Vec<Seen> { vec![seen("h1", [24.0, 24.0, 200.0, 40.0], "Good morning"), Seen { fill: "#fafafa".into(), radius: 12.0, ..seen("div", [24.0, 80.0, 342.0, 120.0], "") }, seen("p", [40.0, 96.0, 80.0, 24.0], "Sales"), Seen { fill: "#0f766e".into(), ..seen("button", [24.0, 220.0, 342.0, 44.0], "Open report") }] }

    #[test]
    fn the_same_page_is_a_whole_match() {
        let report = report(&page(), &page(), 100.0);
        assert_eq!((report.score, report.notes.len()), (100.0, 0));
    }

    #[test]
    fn what_differs_is_said_in_numbers_and_once() {
        let mut built = page();
        built[0].size = 14.0;
        built[1].h = 140.0;
        for one in &mut built[2..] { one.y += 20.0; }
        built[3].fill = "#2563eb".into();
        let (score, notes) = elements(&page(), &built);
        let all = notes.iter().map(|one| one.1.as_str()).collect::<Vec<_>>().join("\n");
        assert!(score < 90.0, "{score}");
        assert!(all.contains("\"Good morning\": text is 14px, should be 16px"), "{all}");
        assert!(all.contains("140px high, should be 120") && all.contains("background #2563eb, should be #0f766e"), "{all}");
        assert_eq!(all.matches("20px too low").count(), 1, "{all}");
    }

    #[test]
    fn missing_and_added_things_are_named() {
        let mut built = page();
        built.remove(2);
        built.push(seen("p", [24.0, 400.0, 90.0, 20.0], "Extra"));
        let (score, notes) = elements(&page(), &built);
        assert!(score < 80.0);
        assert!(notes.iter().any(|one| one.1 == "\"Sales\" is missing.") && notes.iter().any(|one| one.1.contains("Not in the design: \"Extra\"")));
    }

    #[test]
    fn colours_and_fonts_that_look_the_same_are_the_same() {
        assert!(apart("#0f766e", "#0f766f") < 1.0 && apart("#0f766e", "#2563eb") > 15.0 && apart("", "#ffffff") > 50.0);
        assert!(same_font("Geist", "__Geist_1a2b3c") && same_font("system-ui", "-apple-system") && !same_font("Inter", "Georgia"));
    }

    #[test]
    fn pictures_are_judged_by_what_is_on_them() {
        let blank = RgbaImage::from_pixel(400, 400, Rgba([255, 255, 255, 255]));
        let with = |color: [u8; 4], x: i64| { let mut one = blank.clone(); imageops::overlay(&mut one, &RgbaImage::from_pixel(80, 40, Rgba(color)), x, 40); one };
        assert_eq!(pictures(&with([15, 118, 110, 255], 40), &with([15, 118, 110, 255], 40), 400).0, 100.0);
        assert!(pictures(&with([15, 118, 110, 255], 40), &blank, 400).0 < 10.0, "an empty page isn't mostly right");
        assert!(pictures(&with([15, 118, 110, 255], 40), &with([15, 118, 110, 255], 240), 400).0 < 10.0);
        let sharp = imageops::resize(&with([15, 118, 110, 255], 40), 800, 800, imageops::FilterType::Nearest);
        assert!(pictures(&with([15, 118, 110, 255], 40), &sharp, 400).0 > 97.0, "a sharper screen is no difference");
    }
}
