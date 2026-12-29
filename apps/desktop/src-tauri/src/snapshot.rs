// Snapshots: a screenshot plus the frontmost app's accessibility tree, so an
// agent can start a new thread with "what's on screen" as text and image.
//
// Each system's own tools do the reading:
//   macOS    screencapture, and System Events via JXA. It asks for Screen
//            Recording and Accessibility access the first time.
//   Windows  PowerShell with .NET's screen copy and UI Automation.
//   Linux    whichever screenshot tool the desktop has, else the desktop
//            portal, and AT-SPI through python3-gi.
// When a part is missing the snapshot returns what it could get, plus a note.

use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const MAX_TREE: usize = 40_000;

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// PNG as base64 (no data: prefix), when screen capture worked.
    image: Option<String>,
    app: Option<String>,
    window: Option<String>,
    /// Indented outline of the accessibility tree.
    tree: String,
    notes: Vec<String>,
    taken_at: i64,
}

#[cfg(target_os = "macos")]
const AX_SCRIPT: &str = r#"
const se = Application('System Events');
const proc = se.processes.whose({ frontmost: true })[0];
let count = 0;
function walk(el, depth) {
  if (count > 400 || depth > 6) return null;
  count++;
  const node = {};
  try { node.role = el.role(); } catch (e) {}
  try { node.name = el.name(); } catch (e) {}
  try { const v = el.value(); if (v !== null && typeof v !== 'object') node.value = String(v).slice(0, 200); } catch (e) {}
  try { node.description = el.description(); } catch (e) {}
  const kids = [];
  try { for (const child of el.uiElements()) { const k = walk(child, depth + 1); if (k) kids.push(k); } } catch (e) {}
  if (kids.length) node.children = kids;
  return node;
}
const out = { app: proc.name(), windows: [] };
try { for (const w of proc.windows().slice(0, 2)) out.windows.push(walk(w, 0)); } catch (e) { out.error = String(e); }
JSON.stringify(out);
"#;

/// Roles that say nothing without a label (macOS, Windows, then Linux names).
fn is_container(role: &str) -> bool {
    matches!(
        role,
        "" | "AXGroup" | "AXUnknown" | "AXSplitGroup" | "AXScrollArea" | "Pane" | "Group" | "Custom" | "panel" | "filler" | "section" | "unknown" | "scroll pane" | "viewport" | "redundant object"
    )
}

/// Accessibility JSON → indented text, skipping empty containers.
pub(crate) fn format_tree(node: &Value, depth: usize, out: &mut String) {
    let role = node.get("role").and_then(Value::as_str).unwrap_or("");
    let label: Vec<String> = ["name", "value", "description"]
        .iter()
        .filter_map(|key| node.get(*key).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "missing value")
        .map(|s| format!("\"{}\"", s.replace('\n', " ")))
        .collect();
    let children = node.get("children").and_then(Value::as_array);
    let next_depth = if label.is_empty() && is_container(role) {
        depth // flatten anonymous containers
    } else {
        out.push_str(&"  ".repeat(depth));
        out.push_str(role.trim_start_matches("AX"));
        if !label.is_empty() {
            out.push(' ');
            out.push_str(&label.join(" "));
        }
        out.push('\n');
        depth + 1
    };
    for child in children.into_iter().flatten() {
        format_tree(child, next_depth, out);
    }
}

fn capture(delay_ms: u64) -> Snapshot {
    use base64::Engine;
    std::thread::sleep(Duration::from_millis(delay_ms.min(10_000)));
    let mut snapshot = Snapshot {
        taken_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0),
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!("kode-snapshot-{}.png", snapshot.taken_at));
    match read_screen(&path) {
        Some(screen) => add_tree(&screen, &mut snapshot),
        None => snapshot.notes.push(NO_TREE.into()),
    }
    match std::fs::read(&path) {
        Ok(bytes) if !bytes.is_empty() => snapshot.image = Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
        _ => snapshot.notes.push(NO_IMAGE.into()),
    }
    let _ = std::fs::remove_file(&path);
    snapshot
}

/// `{ app, windows: [node], error? }` from any of the readers.
fn add_tree(screen: &Value, snapshot: &mut Snapshot) {
    let text = |value: Option<&Value>| value.and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    snapshot.app = text(screen.get("app"));
    let windows: Vec<&Value> = screen.get("windows").and_then(Value::as_array).into_iter().flatten().collect();
    snapshot.window = text(windows.first().and_then(|window| window.get("name")));
    for window in windows {
        format_tree(window, 0, &mut snapshot.tree);
    }
    if let Some(error) = text(screen.get("error")) {
        snapshot.notes.push(format!("Accessibility: {error}"));
    }
    if snapshot.tree.len() > MAX_TREE {
        let end = (0..=MAX_TREE).rev().find(|at| snapshot.tree.is_char_boundary(*at)).unwrap_or(0);
        snapshot.tree.truncate(end);
        snapshot.tree.push_str("\n…");
    }
}

/// What a helper printed, or None when it failed or took too long.
fn output_within(mut command: std::process::Command, limit: Duration) -> Option<String> {
    use std::process::Stdio;
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    // Read while it runs: a full pipe would stop it.
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() { reader.join().ok() } else { None },
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(30)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(target_os = "macos")]
const NO_TREE: &str = "Accessibility access is off. Allow Kontinue in System Settings → Privacy & Security → Accessibility.";
#[cfg(target_os = "macos")]
const NO_IMAGE: &str = "Screen capture failed. Allow Kontinue in System Settings → Privacy & Security → Screen Recording.";

/// Saves the screenshot at `path` and returns the window in front.
#[cfg(target_os = "macos")]
fn read_screen(path: &Path) -> Option<Value> {
    let mut script = crate::system::command("osascript");
    script.args(["-l", "JavaScript", "-e", AX_SCRIPT]);
    let screen = output_within(script, Duration::from_secs(60));
    let _ = crate::system::command("screencapture").args(["-x", "-t", "png"]).arg(path).status();
    serde_json::from_str(screen?.trim()).ok()
}

#[cfg(windows)]
const NO_TREE: &str = "Windows didn't share what is in the window. Apps running as administrator can't be read.";
#[cfg(windows)]
const NO_IMAGE: &str = "Screen capture failed. A locked screen or an administrator prompt can't be captured.";

#[cfg(windows)]
fn read_screen(path: &Path) -> Option<Value> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut script = crate::system::command(Path::new(&root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    script
        .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", include_str!("snapshot/windows.ps1")])
        .env("KONTINUE_SNAPSHOT", path);
    let printed = output_within(script, Duration::from_secs(20))?;
    serde_json::from_str(printed.trim().trim_start_matches('\u{feff}')).ok()
}

#[cfg(target_os = "linux")]
const NO_TREE: &str = "The window's contents couldn't be read. Install python3-gi and gir1.2-atspi-2.0, and turn on accessibility in your desktop's settings.";
#[cfg(target_os = "linux")]
const NO_IMAGE: &str = "Screen capture failed. Allow it when your desktop asks, or install grim, gnome-screenshot, spectacle, scrot or maim.";

#[cfg(target_os = "linux")]
fn read_screen(path: &Path) -> Option<Value> {
    // Our own libraries (AppImage) must not reach the system's programs.
    let tool = |program: &std::ffi::OsStr| {
        let mut command = crate::system::command(program);
        command.env_remove("LD_LIBRARY_PATH").env_remove("PYTHONHOME").env_remove("PYTHONPATH");
        command
    };
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty());
    let shot = screenshot_tools(wayland).iter().any(|(name, args)| {
        let Some(program) = crate::cli_agents::find_binary(name) else { return false };
        let mut command = tool(program.as_os_str());
        command.args(*args).arg(path);
        output_within(command, Duration::from_secs(10)).is_some() && std::fs::metadata(path).is_ok_and(|file| file.len() > 0)
    });
    let mut script = tool("python3".as_ref());
    script.args(["-c", include_str!("snapshot/linux.py")]);
    if !shot {
        script.arg(path);
    }
    serde_json::from_str(output_within(script, Duration::from_secs(40))?.trim()).ok()
}

/// Tools that save the whole screen at the path that follows, best first. The
/// X11 ones only see a black screen under Wayland.
#[cfg(any(target_os = "linux", test))]
fn screenshot_tools(wayland: bool) -> &'static [(&'static str, &'static [&'static str])] {
    if wayland {
        &[("grim", &[]), ("gnome-screenshot", &["-f"]), ("spectacle", &["-b", "-n", "-f", "-o"])]
    } else {
        &[("gnome-screenshot", &["-f"]), ("spectacle", &["-b", "-n", "-f", "-o"]), ("maim", &[]), ("scrot", &[]), ("import", &["-window", "root"])]
    }
}

#[tauri::command]
pub async fn kode_capture_snapshot(delay_ms: Option<u64>) -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(move || capture(delay_ms.unwrap_or(0)))
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_what_windows_and_linux_print() {
        let mut snapshot = Snapshot::default();
        let screen = json!({ "app": "Notepad", "windows": [{ "role": "Window", "name": "notes.txt", "children": [
            { "role": "Pane", "name": "", "children": [{ "role": "Document", "name": "Text editor", "value": "hello" }] },
            { "role": "filler", "name": "", "children": [{ "role": "push button", "name": "Save" }] }
        ]}], "error": "" });
        add_tree(&screen, &mut snapshot);
        assert_eq!((snapshot.app.as_deref(), snapshot.window.as_deref()), (Some("Notepad"), Some("notes.txt")));
        assert_eq!(snapshot.tree, "Window \"notes.txt\"\n  Document \"Text editor\" \"hello\"\n  push button \"Save\"\n");
        assert!(snapshot.notes.is_empty());
    }

    #[test]
    fn cuts_a_long_tree_between_letters() {
        let mut snapshot = Snapshot::default();
        add_tree(&json!({ "windows": [{ "role": "x", "name": "é".repeat(MAX_TREE) }] }), &mut snapshot);
        assert!(snapshot.tree.len() <= MAX_TREE + 4 && snapshot.tree.ends_with('…'));
    }

    #[test]
    fn x11_tools_are_not_used_under_wayland() {
        assert!(screenshot_tools(true).iter().all(|(name, _)| !["maim", "scrot", "import"].contains(name)));
        assert!(screenshot_tools(false).iter().any(|(name, _)| *name == "scrot"));
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_helper_is_given_up_on() {
        let mut slow = crate::system::command("sleep");
        slow.arg("20");
        let started = std::time::Instant::now();
        assert!(output_within(slow, Duration::from_millis(200)).is_none());
        assert!(started.elapsed() < Duration::from_secs(5));
        let mut quick = crate::system::command("echo");
        quick.arg("hi");
        assert_eq!(output_within(quick, Duration::from_secs(5)).as_deref(), Some("hi\n"));
    }

    #[test]
    fn formats_accessibility_tree() {
        let tree = json!({ "role": "AXWindow", "name": "Inbox", "children": [
            { "role": "AXGroup", "children": [
                { "role": "AXButton", "name": "Send" },
                { "role": "AXTextField", "value": "hello\nworld" }
            ]}
        ]});
        let mut out = String::new();
        format_tree(&tree, 0, &mut out);
        assert_eq!(out, "Window \"Inbox\"\n  Button \"Send\"\n  TextField \"hello world\"\n");
    }
}
