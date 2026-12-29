// What differs between macOS, Windows and Linux when starting programs and
// naming folders, in one place. Everything else uses these instead of asking
// the system directly, so a feature written on a Mac also works elsewhere.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Windows calls the home folder USERPROFILE. The app and the agents' own
/// folders (~/.claude, ~/.codex) are found through HOME, so give it one.
/// Runs first, before any other thread reads the environment.
pub fn prepare() {
    #[cfg(windows)]
    if std::env::var_os("HOME").map_or(true, |home| home.is_empty()) {
        if let Some(home) = std::env::var_os("USERPROFILE") {
            std::env::set_var("HOME", home);
        }
    }
    #[cfg(unix)]
    more_files();
}

/// A Mac lets an app opened from the Finder have 256 files at once. Watching
/// one project takes more, and then nothing opens any more: no agent, no icon.
#[cfg(unix)]
fn more_files() {
    const WANTED: libc::rlim_t = 10_240;
    let mut now = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: both calls only read or fill the struct they are given.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut now) != 0 || now.rlim_cur >= WANTED {
            return;
        }
        now.rlim_cur = WANTED.min(now.rlim_max);
        if libc::setrlimit(libc::RLIMIT_NOFILE, &now) != 0 {
            eprintln!("this system keeps the app at few open files");
        }
    }
}

/// Where a program is, on the PATH your own terminal has.
pub fn program(name: &str) -> Option<std::path::PathBuf> {
    crate::cli_agents::find_binary(name)
}

/// `Command::new`, except that on Windows it doesn't flash a console window
/// every time the app runs git or an agent in the background.
pub fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// The same, for programs waited on without blocking a thread.
pub fn async_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    command(program).into()
}

/// A whole command line, run the way a person would type it.
pub fn shell_line(line: &str) -> tokio::process::Command {
    #[cfg(windows)]
    {
        // cmd reads its own quoting, so the line must reach it untouched.
        let mut shell = async_command(std::env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into()));
        shell.raw_arg(format!("/D /S /C \"{line}\""));
        shell
    }
    #[cfg(not(windows))]
    {
        let mut shell = async_command("/bin/sh");
        shell.arg("-lc").arg(line);
        shell
    }
}

/// A plugin's hook. They are written for bash, which on Windows comes with Git.
pub fn hook_line(line: &str) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let bash = crate::cli_agents::find_binary("git")
            .and_then(|git| git.parent()?.parent().map(|dir| dir.join("bin").join("bash.exe")))
            .filter(|bash| bash.is_file());
        match bash {
            Some(bash) => {
                let mut shell = async_command(bash);
                shell.arg("-c").arg(line);
                shell
            }
            None => shell_line(line),
        }
    }
    #[cfg(not(windows))]
    {
        let mut shell = async_command(crate::cli_agents::program_path(&user_shell()));
        shell.arg("-c").arg(line);
        shell
    }
}

/// Ends a program and everything it started, without waiting for it.
pub fn end_tree(pid: u32) {
    if pid > 0 {
        std::thread::spawn(move || end_trees(&[pid]));
    }
}

/// Asks these programs, and all they started, to end; what is still there a
/// moment later is ended for them. An agent that only got the polite request
/// could go on for minutes, still using its plan.
pub fn end_trees(roots: &[u32]) {
    #[cfg(windows)]
    for pid in roots {
        let _ = command("taskkill").args(["/T", "/F", "/PID", &pid.to_string()]).status();
    }
    #[cfg(unix)]
    {
        let mut all = family(roots, &running());
        let signal = |how: &str, pids: &[u32]| {
            if !pids.is_empty() {
                let pids = pids.iter().map(u32::to_string);
                let _ = command("kill").arg(how).args(pids).stderr(std::process::Stdio::null()).status();
            }
        };
        signal("-TERM", &all);
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let now = running();
            // Also what they started since, and what lost its parent just now.
            all.extend(family(&all, &now));
            all.sort_unstable();
            all.dedup();
            all.retain(|pid| now.iter().any(|one| one.pid == *pid));
            if all.is_empty() {
                return;
            }
        }
        signal("-KILL", &all);
    }
}

#[cfg(unix)]
struct Running {
    pid: u32,
    parent: u32,
    group: u32,
}

/// What runs now. Programs that ended and only wait to be counted are left out.
#[cfg(unix)]
fn running() -> Vec<Running> {
    let listed = command("ps").args(["-axo", "pid=,ppid=,pgid=,stat="]).output().map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
    listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let mut number = || words.next()?.parse::<u32>().ok();
            let (pid, parent, group) = (number()?, number()?, number()?);
            (!words.next()?.starts_with('Z')).then_some(Running { pid, parent, group })
        })
        .collect()
}

#[cfg(all(unix, test))]
pub fn runs(pid: u32) -> bool {
    running().iter().any(|one| one.pid == pid)
}

/// These programs, those in a group they lead, and all of their children.
#[cfg(unix)]
fn family(roots: &[u32], now: &[Running]) -> Vec<u32> {
    let mut found: Vec<u32> = now.iter().filter(|one| roots.contains(&one.pid) || roots.contains(&one.group)).map(|one| one.pid).collect();
    let mut at = 0;
    while at < found.len() {
        let parent = found[at];
        at += 1;
        for one in now {
            if one.parent == parent && !found.contains(&one.pid) {
                found.push(one.pid);
            }
        }
    }
    found.retain(|pid| *pid > 1 && *pid != std::process::id());
    found
}

/// The shell this person uses. Not every Linux has zsh, so look before naming one.
/// (Windows has no such setting and never gets here.)
pub fn user_shell() -> String {
    std::env::var("SHELL").ok().filter(|shell| !shell.trim().is_empty()).unwrap_or_else(|| {
        let usual = ["/bin/zsh", "/bin/bash", "/bin/sh"];
        usual.iter().find(|shell| Path::new(shell).is_file()).unwrap_or(&"/bin/sh").to_string()
    })
}

/// What a new terminal tab starts: the shell and its arguments.
pub fn terminal_shell() -> (String, Vec<&'static str>) {
    #[cfg(windows)]
    {
        let powershell = ["pwsh", "powershell"].iter().find_map(|name| crate::cli_agents::find_binary(name));
        match powershell {
            Some(path) => (path.to_string_lossy().into_owned(), vec!["-NoLogo"]),
            None => (std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()), Vec::new()),
        }
    }
    #[cfg(not(windows))]
    {
        (user_shell(), vec!["-l"])
    }
}

/// `canonicalize`, in the form other programs accept.
pub fn real_path(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(path).map(plain)
}

fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows) { PathBuf::from(without_prefix(&path.to_string_lossy())) } else { path }
}

/// Windows writes resolved paths as `\\?\C:\app`, which cmd, git and most
/// programs refuse as a folder to work in.
fn without_prefix(path: &str) -> String {
    match path.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => path.strip_prefix(r"\\?\").unwrap_or(path).to_string(),
    }
}

/// Everything in a folder, in bytes. Links are not followed.
#[cfg(any(windows, test))]
pub fn folder_size(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    std::fs::read_dir(path).into_iter().flatten().flatten().map(|entry| folder_size(&entry.path())).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn an_app_from_the_finder_may_open_enough_files() {
        let limit = || {
            let mut now = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            assert_eq!(unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut now) }, 0);
            now
        };
        let before = limit();
        prepare();
        assert!(limit().rlim_cur >= before.rlim_cur.max(before.rlim_max.min(10_240)));
    }

    #[test]
    fn resolved_windows_paths_read_like_normal_ones() {
        assert_eq!(without_prefix(r"\\?\C:\Users\me\app"), r"C:\Users\me\app");
        assert_eq!(without_prefix(r"\\?\UNC\nas\work\app"), r"\\nas\work\app");
        assert_eq!(without_prefix("/Users/me/app"), "/Users/me/app");
    }

    #[tokio::test]
    async fn a_command_line_keeps_its_quotes() {
        let out = shell_line(r#"echo "a  b" && echo done"#).output().await.unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("a  b") && text.contains("done"), "{text}");
    }

    #[test]
    fn the_terminal_shell_exists() {
        let (shell, _) = terminal_shell();
        assert!(Path::new(&shell).is_file() || cfg!(windows), "{shell}");
    }

    #[test]
    fn adds_up_a_folder() {
        let dir = std::env::temp_dir().join(format!("kode-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("in/b"), [0u8; 32]).unwrap();
        assert_eq!(folder_size(&dir), 42);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
