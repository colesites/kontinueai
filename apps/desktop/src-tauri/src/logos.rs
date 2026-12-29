//! Real logos: a project's own icon, found in its folder, and the picture of
//! the GitHub account a plugin or skill comes from. Nothing is made up here:
//! when there is no real one the caller gets `None`.

use base64::Engine;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Where projects keep their icon, best places first.
const FOLDERS: [&str; 15] = [
    "", "public", "static", "app", "src/app", "src-tauri/icons", "assets", "src/assets", "assets/images", "resources", "build", "icons", "images", "docs", ".github",
];
/// File names, best first. Icons are square; a "logo" is often a wide wordmark.
const NAMES: [&str; 14] = [
    "icon", "app-icon", "appicon", "logomark", "logo", "favicon", "apple-touch-icon", "apple-icon", "icon-512x512", "icon-512", "icon-192x192", "icon-192", "128x128@2x", "128x128",
];
const TYPES: [&str; 6] = ["svg", "png", "webp", "ico", "jpg", "jpeg"];
const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Apps of a monorepo that carry the product's icon, in this order.
const MAIN_APPS: [&str; 8] = ["web", "www", "site", "desktop", "app", "mobile", "marketing", "docs"];
const PUBLISHER_FRESH: Duration = Duration::from_secs(14 * 24 * 60 * 60);

fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG") {
        return Some("image/png");
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.starts_with(&[0, 0, 1, 0]) {
        return Some("image/x-icon");
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]).to_lowercase();
    head.contains("<svg").then_some("image/svg+xml")
}

fn data_url(bytes: &[u8]) -> Option<String> {
    Some(format!("data:{};base64,{}", mime(bytes)?, base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Width over height, where the file says so.
fn shape(bytes: &[u8]) -> Option<f64> {
    if bytes.starts_with(b"\x89PNG") && bytes.len() > 24 {
        let side = |at: usize| u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as f64;
        return (side(20) > 0.0).then(|| side(16) / side(20));
    }
    if mime(bytes) == Some("image/svg+xml") {
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_string();
        let at = text.find("viewBox=")? + 9;
        let numbers: Vec<f64> = text.get(at..)?.split(['"', '\'']).next()?.split([' ', ',']).filter_map(|n| n.parse().ok()).collect();
        return (numbers.len() == 4 && numbers[3] > 0.0).then(|| numbers[2] / numbers[3]);
    }
    None
}

/// The icon a starter template ships with says nothing about the project.
fn is_template_icon(bytes: &[u8]) -> bool {
    // create-next-app's favicon.ico (the Vercel triangle).
    if bytes.len() == 25_931 && bytes.starts_with(&[0, 0, 1, 0]) {
        return true;
    }
    if mime(bytes) != Some("image/svg+xml") {
        return false;
    }
    let text = String::from_utf8_lossy(bytes);
    // Vite's bolt, the React atom, Astro's and SvelteKit's starter favicons.
    ["iconify--logos", "#BD34FE", "#646CFF", "#863bff", "#61DAFB", "M50.4 78.5a75.1", "svelte-logo"].iter().any(|mark| text.contains(mark))
}

fn usable(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    mime(&bytes)?;
    let square = shape(&bytes).is_none_or(|ratio| (0.7..=1.4).contains(&ratio));
    (square && !is_template_icon(&bytes)).then_some(bytes)
}

/// The best icon directly in one of the usual places under `root`.
fn icon_in(root: &Path) -> Option<Vec<u8>> {
    let mut found: Vec<(usize, PathBuf)> = Vec::new();
    for (place, folder) in FOLDERS.iter().enumerate() {
        let Ok(entries) = std::fs::read_dir(root.join(folder)) else { continue };
        for entry in entries.flatten().take(2000) {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let Some((stem, kind)) = name.rsplit_once('.') else { continue };
            let (Some(name), Some(kind)) = (NAMES.iter().position(|n| *n == stem), TYPES.iter().position(|t| *t == kind)) else { continue };
            found.push((name * 1000 + place * 10 + kind, entry.path()));
        }
    }
    found.sort();
    found.iter().find_map(|(_, path)| usable(path))
}

/// Xcode's AppIcon set, or Android's launcher icon.
fn native_icon(dir: &Path, depth: usize) -> Option<Vec<u8>> {
    let android = dir.join("app/src/main/res/mipmap-xxxhdpi");
    for name in ["ic_launcher.png", "ic_launcher.webp"] {
        if let Some(bytes) = usable(&android.join(name)) {
            return Some(bytes);
        }
    }
    let mut folders: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .take(200)
        .collect();
    folders.sort();
    for folder in folders {
        let name = folder.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name == "AppIcon.appiconset" {
            let mut images: Vec<(u64, PathBuf)> = std::fs::read_dir(&folder)
                .ok()?
                .flatten()
                .filter(|entry| entry.path().extension().is_some_and(|kind| kind == "png"))
                .filter_map(|entry| Some((entry.metadata().ok()?.len(), entry.path())))
                .collect();
            images.sort_by(|a, b| b.cmp(a));
            if let Some(bytes) = images.iter().find_map(|(_, path)| usable(path)) {
                return Some(bytes);
            }
            continue;
        }
        let skip = name.starts_with('.') || ["node_modules", "target", "Pods", "build", "dist", "vendor", "DerivedData", "packages"].contains(&name.as_str());
        if !skip && depth > 0 {
            if let Some(bytes) = native_icon(&folder, depth - 1) {
                return Some(bytes);
            }
        }
    }
    None
}

fn find_icon(root: &Path) -> Option<Vec<u8>> {
    if let Some(bytes) = icon_in(root) {
        return Some(bytes);
    }
    for app in MAIN_APPS {
        for group in ["apps", "packages", ""] {
            let dir = root.join(group).join(app);
            // At the top level these are only apps when they have a package of their own.
            if dir.is_dir() && (!group.is_empty() || dir.join("package.json").is_file()) {
                if let Some(bytes) = icon_in(&dir) {
                    return Some(bytes);
                }
            }
        }
    }
    native_icon(root, 3)
}

/// The project's own icon as a data URL, or null when it has none.
#[tauri::command]
pub async fn kode_project_icon(path: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(path);
        (root.is_absolute() && root.is_dir()).then(|| find_icon(&root)).flatten().and_then(|bytes| data_url(&bytes))
    })
    .await
    .ok()
    .flatten()
}

fn is_account(owner: &str) -> bool {
    !owner.is_empty() && owner.len() <= 39 && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// The picture of a GitHub account, kept for two weeks. Errors mean "try again
/// later" (offline); null means the account has none.
#[tauri::command]
pub async fn kode_publisher_logo(app: tauri::AppHandle, owner: String) -> Result<Option<String>, String> {
    use tauri::Manager;
    if !is_account(&owner) {
        return Ok(None);
    }
    let folder = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("logos");
    let picture = kept(&folder.join(owner.to_lowercase()), format!("https://github.com/{owner}.png?size=96")).await?;
    Ok(picture.and_then(|bytes| data_url(&bytes)))
}

/// The same picture as it is in its file.
#[cfg(feature = "native")]
pub async fn publisher_picture(app: tauri::AppHandle, owner: String) -> Result<Option<Vec<u8>>, String> {
    use tauri::Manager;
    if !is_account(&owner) {
        return Ok(None);
    }
    let folder = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("logos");
    kept(&folder.join(owner.to_lowercase()), format!("https://github.com/{owner}.png?size=96")).await
}

/// The mark of a lab or an agent that the app doesn't bring itself: from
/// models.dev by its name, or from the ACP Registry by its address.
#[cfg(feature = "native")]
pub async fn agent_logo(app: tauri::AppHandle, name: String) -> Option<Vec<u8>> {
    use tauri::Manager;
    let from = agent_logo_url(&name)?;
    let folder = app.path().app_cache_dir().ok()?.join("logos");
    let file: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    kept(&folder.join(format!("mark-{file}.svg")), from).await.ok().flatten().filter(|bytes| mime(bytes) == Some("image/svg+xml"))
}

#[cfg(feature = "native")]
fn agent_logo_url(name: &str) -> Option<String> {
    if name.starts_with("https://cdn.agentclientprotocol.com/") && name.len() < 200 {
        return Some(name.into());
    }
    let plain = !name.is_empty() && name.len() < 40 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    plain.then(|| format!("https://models.dev/logos/{name}.svg"))
}

/// A picture from the web, kept in a file for two weeks.
async fn kept(file: &Path, url: String) -> Result<Option<Vec<u8>>, String> {
    let saved = std::fs::read(file).ok();
    let fresh = std::fs::metadata(file)
        .and_then(|meta| meta.modified())
        .is_ok_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() < PUBLISHER_FRESH);
    if saved.is_some() && fresh {
        return Ok(saved);
    }
    match download_logo(url).await {
        Ok(Some(bytes)) => {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, &bytes);
            Ok(Some(bytes))
        }
        Ok(None) => Ok(None),
        // Offline: an old picture is better than none.
        Err(error) => saved.map(Some).ok_or(error),
    }
}

async fn download_logo(url: String) -> Result<Option<Vec<u8>>, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let response = client.get(url).header("User-Agent", "Kontinue").send().await.map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(format!("The logo's server answered {}", response.status()));
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    Ok((bytes.len() as u64 <= MAX_BYTES && mime(&bytes).is_some()).then(|| bytes.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kontinue-logos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, path: &str, bytes: &[u8]) {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }

    fn png(width: u32, height: u32, mark: u8) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes.push(mark);
        bytes
    }

    #[cfg(feature = "native")]
    #[test]
    fn an_agents_mark_comes_only_from_the_two_places_known() {
        assert_eq!(agent_logo_url("opencode").as_deref(), Some("https://models.dev/logos/opencode.svg"));
        assert!(agent_logo_url("https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg").is_some());
        for wrong in ["", "../a", "a b", "https://example.com/a.svg", "http://cdn.agentclientprotocol.com/a.svg"] {
            assert_eq!(agent_logo_url(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn finds_the_projects_own_icon() {
        let root = project("web");
        assert_eq!(find_icon(&root), None);
        write(&root, "docs/logo.png", &png(64, 64, 1));
        write(&root, "public/favicon.ico", &[0, 0, 1, 0, 9]);
        assert_eq!(find_icon(&root), Some(png(64, 64, 1)));
        write(&root, "public/icon.svg", b"<svg viewBox=\"0 0 24 24\"></svg>");
        assert_eq!(find_icon(&root), Some(b"<svg viewBox=\"0 0 24 24\"></svg>".to_vec()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn passes_over_wordmarks_and_template_icons() {
        let root = project("skip");
        write(&root, "public/logo.png", &png(400, 80, 1));
        write(&root, "public/logo.svg", b"<svg viewBox=\"0 0 300 60\"></svg>");
        let mut next = vec![0, 0, 1, 0];
        next.resize(25_931, 7);
        write(&root, "app/favicon.ico", &next);
        write(&root, "public/favicon.svg", b"<svg viewBox=\"0 0 32 32\"><stop stop-color=\"#BD34FE\"/></svg>");
        write(&root, "public/icon.png", b"not a picture");
        assert_eq!(find_icon(&root), None);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn looks_in_the_main_app_of_a_monorepo_and_in_native_projects() {
        let root = project("mono");
        write(&root, "apps/zzz/public/icon.png", &png(9, 9, 9));
        write(&root, "apps/web/public/favicon.png", &png(32, 32, 2));
        assert_eq!(find_icon(&root), Some(png(32, 32, 2)));
        std::fs::remove_dir_all(&root).unwrap();

        let root = project("ios");
        write(&root, "Harbor/Assets.xcassets/AppIcon.appiconset/icon-1024.png", &png(1024, 1024, 3));
        write(&root, "node_modules/x/AppIcon.appiconset/a.png", &png(1, 1, 1));
        assert_eq!(find_icon(&root), Some(png(1024, 1024, 3)));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_asks_github_for_real_account_names() {
        assert!(is_account("canva-sdks"));
        for bad in ["", "a/b", "../x", "a?b", "a.png", "ü"] {
            assert!(!is_account(bad), "{bad}");
        }
    }

    /// Asks GitHub: cargo test publisher_logo -- --ignored
    #[tokio::test]
    #[ignore]
    async fn publisher_logo() {
        let logo = download_logo("stripe".into()).await.unwrap().unwrap();
        assert!(mime(&logo).unwrap().starts_with("image/"));
        assert_eq!(download_logo("explorium-ai".into()).await, Ok(None));
    }

    /// KONTINUE_ICON_PROJECTS=/a:/b cargo test real_projects -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_projects() {
        for path in std::env::var("KONTINUE_ICON_PROJECTS").unwrap_or_default().split(':') {
            let icon = find_icon(Path::new(path));
            println!("{path}: {:?}", icon.map(|bytes| (mime(&bytes), bytes.len())));
        }
    }
}
