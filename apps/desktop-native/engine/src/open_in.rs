// "Open in": hands the project folder to an editor or terminal that is
// installed on this computer.

use std::path::{Path, PathBuf};

/// Id, app name on macOS, command elsewhere.
const APPS: &[(&str, &str, &str)] = &[
    ("cursor", "Cursor", "cursor"),
    ("vscode", "Visual Studio Code", "code"),
    ("vscode-insiders", "Visual Studio Code - Insiders", "code-insiders"),
    ("windsurf", "Windsurf", "windsurf"),
    ("zed", "Zed", "zed"),
    ("sublime", "Sublime Text", "subl"),
    ("webstorm", "WebStorm", "webstorm"),
    ("intellij", "IntelliJ IDEA", "idea"),
    ("pycharm", "PyCharm", "pycharm"),
    ("goland", "GoLand", "goland"),
    ("rustrover", "RustRover", "rustrover"),
    ("android-studio", "Android Studio", "studio"),
    ("xcode", "Xcode", ""),
    ("ghostty", "Ghostty", "ghostty"),
    ("iterm", "iTerm", ""),
    ("warp", "Warp", "warp-terminal"),
    ("terminal", "Terminal", ""),
];

#[cfg(target_os = "macos")]
fn locate(app: &str, _command: &str) -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    ["/Applications", &format!("{home}/Applications"), "/System/Applications/Utilities"]
        .iter()
        .map(|dir| Path::new(dir).join(format!("{app}.app")))
        .find(|path| path.is_dir())
}

#[cfg(not(target_os = "macos"))]
fn locate(_app: &str, command: &str) -> Option<PathBuf> {
    if command.is_empty() {
        return None;
    }
    crate::cli_agents::find_binary(command)
}

/// The ids of the apps above that are installed.
#[tauri::command(async)]
pub fn open_in_apps() -> Vec<&'static str> {
    APPS.iter().filter(|(_, app, command)| locate(app, command).is_some()).map(|(id, ..)| *id).collect()
}

#[tauri::command(async)]
pub fn open_in_app(app: String, path: String) -> Result<(), String> {
    let (_, name, command) = APPS.iter().find(|(id, ..)| *id == app).ok_or("Unknown app.")?;
    if !Path::new(&path).is_dir() {
        return Err("That folder no longer exists.".into());
    }
    let found = locate(name, command).ok_or_else(|| format!("{name} isn't installed."))?;
    #[cfg(target_os = "macos")]
    let mut run = {
        let mut run = crate::system::command("/usr/bin/open");
        run.arg("-a").arg(found).arg(&path);
        run
    };
    #[cfg(not(target_os = "macos"))]
    let mut run = {
        let mut run = crate::system::command(found);
        run.arg(&path);
        run
    };
    let mut child = run.spawn().map_err(|error| format!("Could not open {name}: {error}"))?;
    // Reaped once it exits; an editor's own process may live on.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_what_it_does_not_know() {
        assert!(open_in_app("rm".into(), "/".into()).is_err());
        assert!(open_in_app("terminal".into(), "/no/such/folder".into()).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn finds_the_built_in_terminal() {
        assert!(open_in_apps().contains(&"terminal"));
    }
}
