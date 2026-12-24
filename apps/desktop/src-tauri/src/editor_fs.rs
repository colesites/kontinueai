// Read-only disk access for the editor's TypeScript worker.
//
// TypeScript resolves modules synchronously (does this folder exist? what is
// in this package.json?), but a web worker can only call Rust asynchronously.
// So the worker reads through this URL scheme with synchronous requests, and
// module resolution runs exactly as `tsc` does it: linked stores (Bun, pnpm),
// hoisted monorepo packages and `exports` maps included.
//
// The scheme is registered for every webview in the app, and browser tabs show
// remote pages, so a request must come from the main view *and* carry the
// token handed out over IPC (which remote pages can't call). Only file types
// TypeScript reads are served.

use base64::Engine;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tauri::http::{Request, Response, StatusCode};

pub const SCHEME: &str = "kontinuefs";

const MAX_FILE_BYTES: u64 = 24 * 1024 * 1024;
const MAX_BULK_BYTES: usize = 48 * 1024 * 1024;
const MAX_TREE_DIRS: usize = 12_000;
/// Folders that never hold project sources but can hold a great many files.
const SKIPPED_DIRS: &[&str] = &["node_modules", ".git", "target", ".turbo", ".next", ".vercel", ".cache", "DerivedData", "Pods"];

fn token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| {
        let bytes: [u8; 32] = rand::random();
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
    })
}

/// The key the TypeScript worker sends with every read.
#[tauri::command]
pub fn editor_fs_token(webview: tauri::Webview) -> Result<String, String> {
    if webview.label() != "main" {
        return Err("Not available here.".into());
    }
    Ok(token().to_string())
}

fn respond(status: StatusCode, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("access-control-allow-origin", "*")
        .header("cache-control", "no-store")
        .header("content-type", "text/plain; charset=utf-8")
        .body(body)
        .unwrap_or_default()
}

/// File types TypeScript itself opens. Nothing else is readable here, so
/// `.env` files, keys and the like stay out of reach.
fn readable(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_lowercase();
    [".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".json"].iter().any(|ext| name.ends_with(ext))
}

fn read_text(path: &Path) -> Option<String> {
    if !readable(path) {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
    Some(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

/// Names of the files, the folders, and which of those are links.
type Listing = (Vec<String>, Vec<String>, Vec<String>);

/// What is in `dir`, links followed. None when it isn't a folder.
fn list(dir: &Path) -> Option<Listing> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut links = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Ok(kind) = entry.file_type() else { continue };
        let is_dir = if kind.is_symlink() {
            links.push(name.clone());
            match std::fs::metadata(entry.path()) {
                Ok(meta) => meta.is_dir(),
                Err(_) => continue,
            }
        } else {
            kind.is_dir()
        };
        if is_dir { dirs.push(name) } else { files.push(name) }
    }
    files.sort();
    dirs.sort();
    Some((files, dirs, links))
}

/// Every folder of a project in one go, so finding its sources isn't one
/// request per folder. Dependency and build folders are listed, not entered.
fn tree(root: &Path) -> BTreeMap<String, Listing> {
    let mut out = BTreeMap::new();
    let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
    while let Some(dir) = queue.pop_front() {
        if out.len() >= MAX_TREE_DIRS {
            break;
        }
        let Some((files, dirs, links)) = list(&dir) else { continue };
        for name in &dirs {
            if !links.contains(name) && !SKIPPED_DIRS.contains(&name.as_str()) {
                queue.push_back(dir.join(name));
            }
        }
        out.insert(dir.to_string_lossy().replace('\\', "/"), (files, dirs, links));
    }
    out
}

fn absolute(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let clean = !path.components().any(|c| matches!(c, std::path::Component::ParentDir));
    (path.is_absolute() && clean).then(|| path.to_path_buf())
}

pub fn handle(label: &str, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let query: std::collections::HashMap<String, String> = tauri::Url::parse(&request.uri().to_string())
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default();
    if label != "main" || query.get("t").map(String::as_str) != Some(token()) {
        return respond(StatusCode::FORBIDDEN, Vec::new());
    }
    let path = query.get("p").and_then(|p| absolute(p));
    let not_found = || respond(StatusCode::NOT_FOUND, Vec::new());
    let ok_json = |value: serde_json::Value| respond(StatusCode::OK, value.to_string().into_bytes());
    match (request.uri().path(), path) {
        ("/ping", _) => respond(StatusCode::OK, b"ok".to_vec()),
        ("/read", Some(path)) => match read_text(&path) {
            Some(text) => respond(StatusCode::OK, text.into_bytes()),
            None => not_found(),
        },
        ("/list", Some(path)) => match list(&path) {
            Some(listing) => ok_json(json!(listing)),
            None => not_found(),
        },
        ("/tree", Some(path)) => ok_json(json!(tree(&path))),
        ("/real", Some(path)) => match crate::system::real_path(&path) {
            Ok(real) => respond(StatusCode::OK, real.to_string_lossy().replace('\\', "/").trim_start_matches("//?/").as_bytes().to_vec()),
            Err(_) => not_found(),
        },
        // A JSON list of paths in, their contents (or null) out.
        ("/bulk", _) => {
            let paths: Vec<String> = serde_json::from_slice(request.body()).unwrap_or_default();
            let mut total = 0usize;
            let texts: Vec<Option<String>> = paths
                .iter()
                .map(|p| {
                    if total > MAX_BULK_BYTES {
                        return None;
                    }
                    let text = read_text(&absolute(p)?)?;
                    total += text.len();
                    Some(text)
                })
                .collect();
            ok_json(json!(texts))
        }
        _ => not_found(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(label: &str, uri: String) -> Response<Vec<u8>> {
        handle(label, &Request::builder().uri(uri).body(Vec::new()).unwrap())
    }

    #[test]
    fn needs_the_main_view_and_the_token() {
        let good = format!("kontinuefs://localhost/ping?t={}", token());
        assert_eq!(get("main", good.clone()).status(), StatusCode::OK);
        assert_eq!(get("browser-1", good).status(), StatusCode::FORBIDDEN);
        assert_eq!(get("main", "kontinuefs://localhost/ping?t=nope".into()).status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn reads_sources_but_not_secrets() {
        let dir = std::env::temp_dir().join(format!("kontinue-fs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("[slug]")).unwrap();
        std::fs::write(dir.join("[slug]/a b.ts"), "export {}").unwrap();
        std::fs::write(dir.join(".env"), "KEY=1").unwrap();
        let url = |ep: &str, path: PathBuf| {
            let mut url = tauri::Url::parse(&format!("kontinuefs://localhost/{ep}")).unwrap();
            url.query_pairs_mut().append_pair("t", token()).append_pair("p", &path.to_string_lossy());
            url.to_string()
        };
        assert_eq!(get("main", url("read", dir.join("[slug]/a b.ts"))).body(), b"export {}");
        assert_eq!(get("main", url("read", dir.join(".env"))).status(), StatusCode::NOT_FOUND);
        assert_eq!(get("main", url("read", dir.join("[slug]/../.env"))).status(), StatusCode::NOT_FOUND);
        assert!(tree(&dir).len() == 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
