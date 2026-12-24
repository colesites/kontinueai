// `editor_file_stat`: a cheap stamp so open files notice changes made on disk
// by the coding agent, a CLI agent or another app. Types and project sources
// come through ./editor_fs.rs.

use serde::Serialize;

use crate::safe_join;

#[derive(Debug, Serialize)]
pub struct FileStamp {
    mtime_ms: f64,
    size: u64,
}

/// A picture, PDF, sound or video of the project, to show in its tab.
#[tauri::command(async)]
pub fn kode_read_media(root: String, path: String) -> Result<tauri::ipc::Response, String> {
    const MAX: u64 = 200 * 1024 * 1024;
    let target = safe_join(&root, &path)?;
    let size = std::fs::metadata(&target).map_err(|error| format!("Could not read {path}: {error}"))?.len();
    if size > MAX {
        return Err(format!("This file is {} MB, too large to show here.", size / 1024 / 1024));
    }
    std::fs::read(&target).map(tauri::ipc::Response::new).map_err(|error| format!("Could not read {path}: {error}"))
}

/// Modification time and size, or `None` when the file is gone.
#[tauri::command(async)]
pub fn editor_file_stat(root: String, path: String) -> Result<Option<FileStamp>, String> {
    let target = safe_join(&root, &path)?;
    let meta = match std::fs::metadata(&target) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not read {path}: {error}")),
    };
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0);
    Ok(Some(FileStamp { mtime_ms, size: meta.len() }))
}
