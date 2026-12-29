// "Use your Claude Code / Codex subscription" for Kode.
//
// Runs the user's own, already signed-in `claude` and `codex` CLIs as
// subprocesses in the project folder and streams their JSON events to the
// frontend. Nothing here calls a model API or the Kontinue server, and nothing
// reads, copies or forwards the CLIs' credentials: we only invoke the official
// binaries and let them handle their own sign-in.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::ipc::Channel;

use crate::device::settings::Provider;
use crate::providers::launch_config;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};

// Agents that speak the Agent Client Protocol (Gemini CLI, OpenCode, …).
#[path = "cli_acp.rs"]
mod acp;
#[path = "acp_registry.rs"]
mod registry;
pub use acp::stop_waiting as stop_waiting_agents;

// ---------------------------------------------------------------------------
// Locating the CLIs
// ---------------------------------------------------------------------------

/// Apps launched from Finder/Dock get a minimal PATH, so ask the user's login
/// shell for the PATH they see in a terminal. Cached for the app's lifetime.
/// Settings that move where the agents keep their data. Apps opened from the
/// Dock don't see the shell profile, so these are read from the login shell
/// (like PATH) and passed on to every CLI this app starts.
const LOGIN_VARS: &[&str] = &[
    "CLAUDE_CONFIG_DIR",
    "CODEX_HOME",
    "GEMINI_HOME",
    "GEMINI_CLI_HOME",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
];

fn login_vars() -> &'static HashMap<String, String> {
    static VARS: OnceLock<HashMap<String, String>> = OnceLock::new();
    VARS.get_or_init(|| {
        let mut vars = HashMap::new();
        for name in LOGIN_VARS {
            if let Ok(value) = std::env::var(name) {
                if !value.trim().is_empty() {
                    vars.insert((*name).to_string(), value);
                }
            }
        }
        if cfg!(windows) {
            return vars;
        }
        let shell = crate::system::user_shell();
        let script = LOGIN_VARS
            .iter()
            .map(|name| format!("printf '__KODE_VAR__{name}=%s\\n' \"${name}\""))
            .collect::<Vec<_>>()
            .join("; ");
        let out = crate::system::command(&shell)
            .args(["-lc", &script])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        if let Ok(out) = out {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                let Some(rest) = line.split("__KODE_VAR__").nth(1) else { continue };
                if let Some((name, value)) = rest.split_once('=') {
                    if !value.trim().is_empty() {
                        vars.entry(name.to_string()).or_insert_with(|| value.trim().to_string());
                    }
                }
            }
        }
        vars
    })
}

/// A data-folder setting from the app's environment or the login shell.
pub(crate) fn login_var(name: &str) -> Option<String> {
    login_vars().get(name).cloned()
}

pub(crate) fn login_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let current = std::env::var("PATH").unwrap_or_default();
        if cfg!(windows) {
            return current;
        }
        let shell = crate::system::user_shell();
        let from_shell = crate::system::command(&shell)
            .args(["-lc", "printf '__KODE_PATH__%s__KODE_PATH__' \"$PATH\""])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .and_then(|out| {
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                text.split("__KODE_PATH__").nth(1).map(str::to_string)
            })
            .unwrap_or_default();

        // Login PATH first, then the app's PATH, then common install folders.
        let home = std::env::var("HOME").unwrap_or_default();
        let extra = [
            format!("{home}/.claude/local"),
            format!("{home}/.local/bin"),
            format!("{home}/.bun/bin"),
            format!("{home}/.npm-global/bin"),
            format!("{home}/.volta/bin"),
            "/opt/homebrew/bin".to_string(),
            "/usr/local/bin".to_string(),
        ];
        let mut seen = std::collections::HashSet::new();
        from_shell
            .split(':')
            .chain(current.split(':'))
            .map(str::to_string)
            .chain(extra)
            .filter(|dir| !dir.is_empty() && seen.insert(dir.clone()))
            .collect::<Vec<_>>()
            .join(":")
    })
}

/// Full path for a program run with the login PATH. Rust only launches with
/// the fast posix_spawn when the program needs no PATH lookup under a changed
/// PATH; otherwise it uses fork(), which on macOS locks the app's memory
/// allocator while copying the whole app, freezing the window for a second.
pub(crate) fn program_path(name: &str) -> PathBuf {
    if name.contains('/') {
        return PathBuf::from(name);
    }
    find_binary(name).unwrap_or_else(|| PathBuf::from(name))
}

pub(crate) fn find_binary(name: &str) -> Option<PathBuf> {
    let sep = if cfg!(windows) { ';' } else { ':' };
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    login_path()
        .split(sep)
        .flat_map(|dir| names.iter().map(move |n| Path::new(dir).join(n)))
        .find(|path| path.is_file())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CliProvider {
    Claude,
    Codex,
    Cursor,
    /// Any agent started with an ACP command (stdio JSON-RPC).
    Acp,
}

impl CliProvider {
    fn binary(self) -> &'static str {
        match self {
            CliProvider::Claude => "claude",
            CliProvider::Codex => "codex",
            CliProvider::Cursor => "cursor-agent",
            CliProvider::Acp => "agent",
        }
    }

    /// Env var that points the CLI at a different config/home folder.
    fn home_env(self) -> Option<&'static str> {
        match self {
            CliProvider::Claude => Some("CLAUDE_CONFIG_DIR"),
            CliProvider::Codex => Some("CODEX_HOME"),
            CliProvider::Cursor | CliProvider::Acp => None,
        }
    }

    fn package(self) -> (&'static str, &'static str) {
        // (Homebrew name, npm package)
        match self {
            CliProvider::Claude => ("claude-code", "@anthropic-ai/claude-code@latest"),
            CliProvider::Codex => ("codex", "@openai/codex@latest"),
            CliProvider::Cursor => ("cursor-cli", ""),
            CliProvider::Acp => ("", ""),
        }
    }
}

/// Per-provider settings from Settings → Providers. Empty values mean "use
/// the CLI's defaults".
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CliConfig {
    /// Provider instance id; namespaces its keychain secrets.
    pub instance: String,
    /// Command name or full path to the binary.
    pub binary_path: String,
    /// Config folder (`CLAUDE_CONFIG_DIR` / `CODEX_HOME`).
    pub home_dir: String,
    /// Extra arguments added to every turn.
    pub launch_args: Vec<String>,
    /// ACP: the command that starts the agent, already split into words.
    pub command: Vec<String>,
    /// ACP: known agent ("gemini", "opencode") or "custom".
    pub preset: String,
    /// ACP: sign-in method id passed to `authenticate`.
    pub auth_method: String,
    /// Plain environment variables for this instance.
    pub env: HashMap<String, String>,
    /// Names of secret variables kept in the keychain for this instance.
    pub secret_env: Vec<String>,
}

// ---------------------------------------------------------------------------
// Secret variables (keychain). Values are written from Settings and only read
// here, when starting the CLI; they are never sent back to the web view.
// ---------------------------------------------------------------------------

const ENV_KEYRING_SERVICE: &str = "com.kontinue.kode-ide.cli-env";

fn env_entry(instance: &str, name: &str) -> Result<keyring::Entry, String> {
    let valid = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid(instance) || !valid(name) {
        return Err("Invalid variable name.".to_string());
    }
    keyring::Entry::new(ENV_KEYRING_SERVICE, &format!("{instance}/{name}"))
        .map_err(|error| format!("Could not access the secure key store: {error}"))
}

fn read_secret(instance: &str, name: &str) -> Option<String> {
    env_entry(instance, name).ok()?.get_password().ok()
}

#[tauri::command(async)]
pub fn kode_cli_secret_set(instance: String, name: String, value: String) -> Result<(), String> {
    stop_waiting_agents();
    env_entry(&instance, &name)?
        .set_password(&value)
        .map_err(|error| format!("Could not save the secret: {error}"))
}

#[tauri::command(async)]
pub fn kode_cli_secret_remove(instance: String, name: String) -> Result<(), String> {
    stop_waiting_agents();
    match env_entry(&instance, &name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(format!("Could not remove the secret: {error}")),
    }
}

/// Which of these secrets are saved (never their values).
#[tauri::command(async)]
pub fn kode_cli_secret_status(instance: String, names: Vec<String>) -> Vec<bool> {
    names.iter().map(|name| read_secret(&instance, name).is_some()).collect()
}

fn expand_home(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if path == "~" {
        home
    } else if let Some(rest) = path.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else {
        path.to_string()
    }
}

fn resolve_binary(provider: CliProvider, config: &CliConfig) -> Option<PathBuf> {
    let custom = config.binary_path.trim();
    let acp_binary = config.command.first().map(String::as_str).unwrap_or("");
    let custom = if custom.is_empty() && provider == CliProvider::Acp { acp_binary } else { custom };
    if custom.is_empty() {
        if provider == CliProvider::Acp {
            return None;
        }
        return find_binary(provider.binary());
    }
    let expanded = expand_home(custom);
    if expanded.contains('/') || expanded.contains('\\') {
        let path = PathBuf::from(expanded);
        // Antigravity's fallback command names the macOS/Linux `.par`; its
        // Windows download is `agy_acp_server.exe` in the same folder.
        #[cfg(windows)]
        if !path.is_file() && path.extension().is_some_and(|e| e == "par") {
            let exe = path.with_extension("exe");
            if exe.is_file() {
                return Some(exe);
            }
        }
        return path.is_file().then_some(path);
    }
    find_binary(&expanded)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliStatus {
    /// Provider instance id this status is for.
    pub instance: String,
    provider: CliProvider,
    pub installed: bool,
    version: Option<String>,
    path: Option<String>,
    /// From the CLI's own status command; `None` when it could not tell.
    pub logged_in: Option<bool>,
    /// "homebrew" | "npm" | "native" | "unknown"
    install_method: Option<String>,
    /// Homebrew's slower "stable" Claude Code, which `brew upgrade` can't move
    /// past even when a newer version is out.
    stable_channel: bool,
    /// What Update runs, shown in the UI.
    update_command: Option<String>,
    /// Why the CLI could not be used, when it could not.
    error: Option<String>,
}

#[cfg(test)]
impl CliStatus {
    pub fn found(id: &str) -> Self {
        Self {
            instance: id.into(),
            provider: CliProvider::Acp,
            installed: true,
            version: None,
            path: None,
            logged_in: None,
            install_method: None,
            stable_channel: false,
            update_command: None,
            error: None,
        }
    }
}

pub(crate) fn base_command(binary: &Path) -> Command {
    let mut cmd = crate::system::async_command(binary);
    cmd.env("PATH", login_path());
    // Moved data folders (CLAUDE_CONFIG_DIR, CODEX_HOME, …) from the shell profile.
    // An instance's own config folder still wins (set after this).
    for (name, value) in login_vars() {
        cmd.env(name, value);
    }
    // Make the CLIs use the user's subscription login, not an API key that
    // happens to be in this app's environment.
    cmd.env_remove("ANTHROPIC_API_KEY");
    cmd.env_remove("OPENAI_API_KEY");
    cmd
}

fn cli_command(provider: CliProvider, binary: &Path, config: &CliConfig) -> Command {
    let mut cmd = base_command(binary);
    let home = config.home_dir.trim();
    if let (Some(var), false) = (provider.home_env(), home.is_empty()) {
        cmd.env(var, expand_home(home));
    }
    // OpenCode keeps its sign-ins and sessions under $XDG_DATA_HOME/opencode,
    // Antigravity under $GEMINI_HOME/antigravity-acp, and Gemini CLI under
    // $GEMINI_CLI_HOME/.gemini, so a separate folder is a separate account.
    if provider == CliProvider::Acp && !home.is_empty() {
        let var = match config.preset.as_str() {
            "opencode" => Some("XDG_DATA_HOME"),
            "antigravity" => Some("GEMINI_HOME"),
            "gemini" => Some("GEMINI_CLI_HOME"),
            _ => None,
        };
        if let Some(var) = var {
            cmd.env(var, expand_home(home));
        }
    }
    for (name, value) in &config.env {
        if !name.trim().is_empty() {
            cmd.env(name.trim(), value);
        }
    }
    for name in &config.secret_env {
        if let Some(value) = read_secret(&config.instance, name) {
            cmd.env(name, value);
        }
    }
    cmd
}

fn install_method(path: &Path) -> &'static str {
    let real = crate::system::real_path(path).unwrap_or_else(|_| path.to_path_buf());
    let text = real.to_string_lossy();
    if text.contains("/Caskroom/") || text.contains("/Cellar/") || text.contains("/homebrew/") {
        "homebrew"
    } else if text.contains("node_modules") {
        "npm"
    } else if text.contains("/.local/share/claude") || text.contains("/.claude/") {
        "native"
    } else {
        "unknown"
    }
}

/// Homebrew has two casks: `claude-code` follows the stable channel, about a
/// week behind, and `claude-code@latest` gets every release.
fn on_stable_cask(path: &Path) -> bool {
    crate::system::real_path(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .contains("/Caskroom/claude-code/")
}

/// The official way to update the CLI, based on how it was installed.
fn update_command(provider: CliProvider, binary: &Path, config: &CliConfig) -> Option<(PathBuf, Vec<String>)> {
    // Cursor Agent and OpenCode update themselves.
    if provider == CliProvider::Cursor {
        return Some((binary.to_path_buf(), vec!["update".to_string()]));
    }
    if provider == CliProvider::Acp {
        return match config.preset.as_str() {
            "opencode" => Some((binary.to_path_buf(), vec!["upgrade".to_string()])),
            "gemini" if install_method(binary) == "homebrew" => Some((
                find_binary("brew").unwrap_or_else(|| PathBuf::from("brew")),
                vec!["upgrade".into(), "gemini-cli".into()],
            )),
            "gemini" => Some((
                find_binary("npm").unwrap_or_else(|| PathBuf::from("npm")),
                vec!["install".into(), "-g".into(), "@google/gemini-cli@latest".into()],
            )),
            _ => None,
        };
    }
    Some(update_command_for(provider, binary))
}

fn update_command_for(provider: CliProvider, binary: &Path) -> (PathBuf, Vec<String>) {
    let (brew_name, npm_package) = provider.package();
    let real = crate::system::real_path(binary).unwrap_or_else(|_| binary.to_path_buf());
    match install_method(binary) {
        "homebrew" => {
            let brew = find_binary("brew").unwrap_or_else(|| PathBuf::from("brew"));
            let mut args = vec!["upgrade".to_string()];
            if real.to_string_lossy().contains("/Caskroom/") {
                args.push("--cask".to_string());
            }
            args.push(brew_name.to_string());
            (brew, args)
        }
        "native" if provider == CliProvider::Claude => {
            (binary.to_path_buf(), vec!["update".to_string()])
        }
        "unknown" if provider == CliProvider::Claude => {
            (binary.to_path_buf(), vec!["update".to_string()])
        }
        _ => {
            let npm = find_binary("npm").unwrap_or_else(|| PathBuf::from("npm"));
            (npm, vec!["install".into(), "-g".into(), npm_package.into()])
        }
    }
}

/// First "1.2.3"-looking word of a `--version` / `npm view` answer.
fn version_word(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .map(|part| part.trim_end_matches(|c: char| !c.is_ascii_alphanumeric()).to_string())
}

/// When the update would be `npm install -g <pkg>@latest` and the installed
/// version already is npm's latest, the "you're up to date" message.
async fn npm_up_to_date(
    provider: CliProvider,
    binary: &Path,
    config: &CliConfig,
    program: &Path,
    args: &[String],
) -> Option<String> {
    let is_npm = program.file_stem().is_some_and(|n| n == "npm") && args.first().is_some_and(|a| a == "install");
    let spec = args.last().filter(|_| is_npm)?;
    // "@scope/name@latest" → "@scope/name"
    let package = match spec.rfind('@') {
        Some(at) if at > 0 => &spec[..at],
        _ => spec.as_str(),
    };
    let timeout = std::time::Duration::from_secs(20);
    let latest = tokio::time::timeout(
        timeout,
        base_command(program).args(["view", package, "version"]).stdin(Stdio::null()).output(),
    )
    .await
    .ok()?
    .ok()
    .filter(|out| out.status.success())
    .and_then(|out| version_word(&String::from_utf8_lossy(&out.stdout)))?;
    let installed = tokio::time::timeout(
        timeout,
        cli_command(provider, binary, config).arg("--version").stdin(Stdio::null()).output(),
    )
    .await
    .ok()?
    .ok()
    .filter(|out| out.status.success())
    .and_then(|out| version_word(&String::from_utf8_lossy(&out.stdout)))?;
    (installed == latest).then(|| format!("{installed} is the latest version. You're up to date."))
}

fn describe(program: &Path, args: &[String]) -> String {
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    std::iter::once(name)
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Install, version and sign-in state of one agent.
pub async fn detect(instance: String, provider: CliProvider, config: &CliConfig) -> CliStatus {
    let mut status = CliStatus {
        instance,
        provider,
        installed: false,
        version: None,
        path: None,
        logged_in: None,
        install_method: None,
        stable_channel: false,
        update_command: None,
        error: None,
    };
    let Some(path) = resolve_binary(provider, config) else {
        status.error = Some(if provider == CliProvider::Acp && config.command.is_empty() {
            "Set the command that starts this agent.".to_string()
        } else if provider == CliProvider::Acp && config.command[0].starts_with("~/.kontinue/acp-agents/") {
            "Not installed yet. Install downloads it from the ACP Registry.".to_string()
        } else if provider == CliProvider::Acp {
            format!("`{}` was not found on your PATH.", config.command[0])
        } else if config.binary_path.trim().is_empty() {
            format!("`{}` was not found on your PATH.", provider.binary())
        } else {
            format!("Nothing to run at `{}`.", config.binary_path.trim())
        });
        return status;
    };
    status.path = Some(path.to_string_lossy().to_string());
    // Managed registry downloads: the recorded version, no need to start them.
    let managed_version = if provider == CliProvider::Acp { registry::managed_version(&path) } else { None };
    let output = if managed_version.is_some() {
        Ok(Ok(std::process::Output {
            status: std::process::ExitStatus::default(),
            stdout: managed_version.clone().unwrap_or_default().into_bytes(),
            stderr: Vec::new(),
        }))
    } else {
        tokio::time::timeout(
        std::time::Duration::from_secs(10),
        cli_command(provider, &path, config)
            .arg("--version")
            .stdin(Stdio::null())
            .output(),
        )
        .await
    };
    status.version = match output {
        Ok(Ok(out)) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            // "2.1.77 (Claude Code)" / "codex-cli 0.50.0"
            text.split_whitespace()
                .find(|part| part.chars().next().is_some_and(|c| c.is_ascii_digit()))
                .map(str::to_string)
                .or(Some(text))
        }
        Ok(Ok(out)) => {
            status.error = Some(String::from_utf8_lossy(&out.stderr).trim().to_string());
            None
        }
        Ok(Err(error)) => {
            status.error = Some(format!("Could not start `{}`: {error}", path.display()));
            None
        }
        Err(_) => None,
    };
    if provider == CliProvider::Acp || status.error.is_none() {
        // Custom agents may not support --version, and a busy computer may not
        // answer in time; the binary existing is enough.
        status.error = None;
    } else if status.version.is_none() {
        return status;
    }
    status.installed = true;
    status.logged_in = login_status(provider, &path, config).await;
    status.install_method = Some(install_method(&path).to_string());
    status.stable_channel = provider == CliProvider::Claude && on_stable_cask(&path);
    status.update_command = if registry::managed_id(&path).is_some() {
        Some("Download the latest from the ACP Registry".to_string())
    } else {
        update_command(provider, &path, config).map(|(program, args)| describe(&program, &args))
    };
    status
}

/// Ask the CLI itself whether it is signed in (`claude auth status`,
/// `codex login status`). Never reads credential files.
async fn login_status(provider: CliProvider, path: &Path, config: &CliConfig) -> Option<bool> {
    let args: &[&str] = match provider {
        CliProvider::Claude => &["auth", "status", "--json"],
        CliProvider::Codex => &["login", "status"],
        CliProvider::Cursor => &["status"],
        // ACP agents report sign-in only when a session is opened.
        CliProvider::Acp => return None,
    };
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        cli_command(provider, path, config)
            .args(args)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    match provider {
        CliProvider::Claude => serde_json::from_slice::<Value>(&out.stdout)
            .ok()?
            .get("loggedIn")
            .and_then(Value::as_bool),
        CliProvider::Codex => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .to_lowercase();
            Some(out.status.success() && !text.contains("not logged in"))
        }
        CliProvider::Acp => None,
        CliProvider::Cursor => {
            // "✓ Logged in as …" / "Not logged in" (with terminal escapes).
            let text = strip_ansi(&String::from_utf8_lossy(&out.stdout)).to_lowercase();
            if text.contains("not logged in") || text.contains("not authenticated") {
                Some(false)
            } else if text.contains("logged in") {
                Some(true)
            } else {
                None
            }
        }
    }
}

fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // Skip parameters until the final letter.
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliModel {
    id: String,
    name: String,
    /// Reasoning levels the agent offers for it, when it says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    efforts: Vec<String>,
    /// It was asked: no levels then means it has none.
    #[serde(default)]
    asked: bool,
}

/// Models the signed-in account can use, for CLIs that can list them (Cursor,
/// Codex, ACP). Claude Code can't, so the app uses its own catalog.
pub async fn list_models(provider: CliProvider, config: &CliConfig) -> Result<Vec<CliModel>, String> {
    if provider == CliProvider::Acp {
        return acp::probe_models(config).await;
    }
    if provider == CliProvider::Claude {
        return Ok(Vec::new());
    }
    let binary = resolve_binary(provider, config)
        .ok_or_else(|| format!("`{}` is not installed.", provider.binary()))?;
    if provider == CliProvider::Codex {
        return codex_models(&binary, config).await;
    }
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        cli_command(provider, &binary, config)
            .arg("models")
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| "Timed out listing models.".to_string())?
    .map_err(|error| error.to_string())?;
    Ok(parse_cursor_models(&strip_ansi(&String::from_utf8_lossy(&out.stdout))))
}

/// Ask a short-lived `codex app-server` what this ChatGPT account may run.
/// It differs per plan, and running anything else fails.
async fn codex_models(binary: &Path, config: &CliConfig) -> Result<Vec<CliModel>, String> {
    let mut child = cli_command(CliProvider::Codex, binary, config)
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Could not start Codex: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("Codex has no input.")?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("Codex has no output.")?).lines();
    let answer = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        for request in [
            json!({ "id": 1, "method": "initialize", "params": {
                "clientInfo": { "name": "kontinue", "title": "Kontinue", "version": env!("CARGO_PKG_VERSION") } } }),
            json!({ "method": "initialized" }),
            json!({ "id": 2, "method": "model/list", "params": { "limit": 100 } }),
        ] {
            stdin.write_all(format!("{request}\n").as_bytes()).await.map_err(|error| error.to_string())?;
        }
        while let Some(line) = lines.next_line().await.map_err(|error| error.to_string())? {
            let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
            if value.get("id").and_then(Value::as_i64) != Some(2) {
                continue;
            }
            return match value.get("error") {
                Some(error) => Err(error.get("message").and_then(Value::as_str).unwrap_or("Codex couldn't list its models.").to_string()),
                None => Ok(parse_codex_models(value.get("result").unwrap_or(&Value::Null))),
            };
        }
        Err("Codex closed before listing its models.".to_string())
    })
    .await;
    let _ = child.kill().await;
    answer.map_err(|_| "Codex took too long to list its models.".to_string())?
}

fn parse_codex_models(result: &Value) -> Vec<CliModel> {
    result
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|model| !model.get("hidden").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|model| {
            let id = model.get("model").or_else(|| model.get("id"))?.as_str()?.to_string();
            // "GPT-6.1-Sol" reads as "GPT-6.1 Sol" everywhere else in the app.
            let name = model.get("displayName").and_then(Value::as_str).unwrap_or(&id);
            let name = match name.strip_prefix("GPT-") {
                Some(rest) => format!("GPT-{}", rest.replace('-', " ")),
                None => name.to_string(),
            };
            let efforts = model
                .get("supportedReasoningEfforts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|level| level.get("reasoningEffort")?.as_str().map(str::to_string))
                .collect();
            Some(CliModel { id, name, efforts, asked: true })
        })
        .collect()
}

/// Lines like "sonnet-4.5 - Claude 4.5 Sonnet  (current)".
fn parse_cursor_models(text: &str) -> Vec<CliModel> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (id, name) = line.split_once(" - ")?;
            let id = id.trim();
            if id.is_empty() || id.contains(' ') {
                return None;
            }
            let name = name
                .trim()
                .trim_end_matches("(current)")
                .trim_end_matches("(default)")
                .trim();
            Some(CliModel { id: id.to_string(), name: name.to_string(), efforts: Vec::new(), asked: false })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Maintenance: update, sign in, sign out (all via the official CLIs)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliTaskResult {
    success: bool,
    stopped: bool,
    /// Last part of the combined output.
    output: String,
}

/// Run a command, streaming each output line, until it exits, is stopped
/// (`kode_cli_stop` with the same run id) or times out.
async fn run_streaming(
    state: &CliRunState,
    run_id: u32,
    mut cmd: Command,
    on_line: Channel<String>,
    timeout_secs: u64,
) -> Result<CliTaskResult, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn().map_err(|error| format!("Could not start: {error}"))?;
    let pid = child.id().unwrap_or(0);
    state.runs.lock().map_err(|_| "Run state unavailable")?.insert(run_id, pid);
    if state.stopped.lock().map(|set| set.contains(&run_id)).unwrap_or(false) {
        kill_tree(pid);
    }

    let collected = std::sync::Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    let stdout = child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>);
    let stderr = child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>);
    for stream in [stdout, stderr].into_iter().flatten() {
        let channel = on_line.clone();
        let collected = collected.clone();
        readers.push(tokio::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(mut all) = collected.lock() {
                    all.push_str(&line);
                    all.push('\n');
                }
                let _ = channel.send(line);
            }
        }));
    }

    let waited = tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), child.wait()).await;
    let success = match waited {
        Ok(Ok(status)) => status.success(),
        _ => {
            kill_tree(pid);
            let _ = child.start_kill();
            false
        }
    };
    for reader in readers {
        let _ = reader.await;
    }
    if let Ok(mut runs) = state.runs.lock() {
        runs.remove(&run_id);
    }
    let stopped = state
        .stopped
        .lock()
        .map(|mut set| set.remove(&run_id))
        .unwrap_or(false);
    let output = collected.lock().map(|s| s.clone()).unwrap_or_default();
    let start = output.len().saturating_sub(4000);
    let tail = output[output.floor_char_boundary_compat(start)..].trim().to_string();
    Ok(CliTaskResult { success: success && !stopped, stopped, output: tail })
}

/// Update the CLI the way it was installed (Homebrew, npm or `claude update`).
#[tauri::command]
pub async fn kode_cli_update(
    state: tauri::State<'_, CliRunState>,
    run_id: u32,
    instance: Provider,
    on_line: Channel<String>,
) -> Result<CliTaskResult, String> {
    let (provider, config) = (instance.kind, launch_config(&instance));
    let binary = resolve_binary(provider, &config)
        .ok_or_else(|| format!("`{}` is not installed.", provider.binary()))?;
    if let Some(agent_id) = registry::managed_id(&binary) {
        return registry::install(&state, run_id, &agent_id, true, on_line).await;
    }
    let (program, args) = update_command(provider, &binary, &config)
        .ok_or_else(|| "Update this agent with its own installer.".to_string())?;
    // `npm install -g` reinstalls even when nothing changed, so ask npm first.
    if let Some(message) = npm_up_to_date(provider, &binary, &config, &program, &args).await {
        let _ = on_line.send(message.clone());
        return Ok(CliTaskResult { success: true, stopped: false, output: message });
    }
    let _ = on_line.send(format!("$ {}", describe(&program, &args)));
    let mut cmd = base_command(&program);
    cmd.args(&args);
    run_streaming(&state, run_id, cmd, on_line, 900).await
}

/// Sign in or out with the CLI's own command. Sign-in opens the browser; the
/// CLI stores its own credentials, which this app never reads.
#[tauri::command]
pub async fn kode_cli_auth(
    state: tauri::State<'_, CliRunState>,
    run_id: u32,
    instance: Provider,
    action: String,
    on_line: Channel<String>,
) -> Result<CliTaskResult, String> {
    let (provider, config) = (instance.kind, launch_config(&instance));
    let binary = resolve_binary(provider, &config)
        .ok_or_else(|| format!("`{}` is not installed.", provider.binary()))?;
    if provider == CliProvider::Acp {
        stop_waiting_agents();
        return match action.as_str() {
            "login" => acp::authenticate(&state, run_id, &binary, &config, on_line).await,
            _ => Err("Sign out from the agent itself.".to_string()),
        };
    }
    let args: &[&str] = match (provider, action.as_str()) {
        (CliProvider::Claude, "login") => &["auth", "login", "--claudeai"],
        (CliProvider::Claude, "logout") => &["auth", "logout"],
        (CliProvider::Codex, "login") => &["login"],
        (CliProvider::Codex, "logout") => &["logout"],
        (CliProvider::Cursor, "login") => &["login"],
        (CliProvider::Cursor, "logout") => &["logout"],
        (CliProvider::Acp, _) => unreachable!(),
        _ => return Err(format!("Unknown action `{action}`.")),
    };
    let mut cmd = cli_command(provider, &binary, &config);
    cmd.args(args);
    run_streaming(&state, run_id, cmd, on_line, 600).await
}

// ---------------------------------------------------------------------------
// Running a turn
// ---------------------------------------------------------------------------

/// Normalized events sent to the frontend (same shape for both CLIs).
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CliEvent {
    #[serde(rename_all = "camelCase")]
    Session { session_id: String, model: Option<String> },
    Text { delta: String },
    Reasoning { delta: String },
    /// These two are for `providers::run_turn`, which makes steps of them.
    #[serde(skip)]
    ToolStart { id: String, name: String, input: Value },
    #[serde(skip)]
    ToolEnd { id: String, output: String, is_error: bool },
    Step { step: crate::agent::Step },
    Todos { items: Vec<CliTodo> },
    /// The conversation got too long and was summed up.
    Compacted,
    Notice { message: String },
    /// Context the agent reported: tokens in its window now, and the window size.
    Usage { used: Option<u64>, window: Option<u64> },
    /// Tokens an ACP agent says this message took.
    Spent { tokens: u64 },
    /// A message sent mid-turn (`kode_cli_steer`) that the agent just picked up.
    Steered { id: String },
    /// Reasoning levels an ACP agent offers for the session's model (its
    /// "thought_level" config option), as Kode effort names ("low" … "max").
    Efforts { levels: Vec<String> },
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CliTodo {
    title: String,
    /// "pending" | "in_progress" | "completed"
    status: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliRunRequest {
    pub provider: CliProvider,
    pub root: String,
    pub prompt: String,
    /// Pictures that go with it, as `data:` addresses. Cursor's command line
    /// takes none; it opens the files the prompt names.
    #[serde(default)]
    pub images: Vec<String>,
    /// Resume this CLI session (follow-up turns in the same chat).
    pub session_id: Option<String>,
    /// Model alias or name (e.g. "opus"); `None` uses the CLI's default.
    pub model: Option<String>,
    /// Kode agent mode, mapped to each CLI's own permission/sandbox setting.
    pub mode: String,
    /// Settings → Providers overrides for this CLI.
    #[serde(default)]
    pub config: CliConfig,
    /// Enabled plugin folders (Claude Code loads them with --plugin-dir).
    #[serde(default)]
    pub plugin_dirs: Vec<String>,
    /// MCP servers to give the agent (yours, plus plugin ones for CLIs that
    /// can't load plugins).
    #[serde(default)]
    pub mcp_servers: Vec<McpSpec>,
    /// With `session_id`: start a new session branched from that one instead
    /// of continuing it (Claude Code `--fork-session`, `codex exec fork`).
    #[serde(default)]
    pub fork: bool,
    /// Reasoning effort ("low" … "max") for CLIs that take one (Claude Code,
    /// Codex). `None` keeps the CLI's own default.
    #[serde(default)]
    pub effort: Option<String>,
    /// How many tokens it may keep in mind before it sums up what came first.
    /// `None` is all the model has.
    #[serde(default)]
    pub context: Option<u64>,
    /// Command prefixes the user chose "Always allow" for in this project
    /// (Claude Code gets them as `Bash(<prefix>:*)`).
    #[serde(default)]
    pub allow_commands: Vec<String>,
    /// Added to Claude Code's own instructions. Always the same words, so what
    /// it has already read stays cached.
    #[serde(default)]
    pub system: String,
}

/// `Bash(<prefix>:*)` rules for Claude Code's --allowedTools. Prefixes with
/// characters that could break out of the rule are skipped.
fn claude_command_rules(prefixes: &[String]) -> Vec<String> {
    prefixes
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty() && p.len() <= 80)
        .filter(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || " ._:/@=+-".contains(c)))
        .map(|p| format!("Bash({p}:*)"))
        .collect()
}

/// Codex's names for effort levels (it has no "max").
fn codex_effort(effort: &str) -> Option<&'static str> {
    match effort {
        "minimal" => Some("minimal"),
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" | "max" => Some("xhigh"),
        _ => None,
    }
}

fn claude_effort(effort: &str) -> Option<&'static str> {
    match effort {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        "xhigh" => Some("xhigh"),
        "max" => Some("max"),
        _ => None,
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct McpSpec {
    pub name: String,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    pub url: Option<String>,
}

/// An MCP server with the sign-in token for remote ones (if signed in).
struct ResolvedMcp {
    spec: McpSpec,
    token: Option<String>,
}

async fn resolve_mcp(servers: &[McpSpec]) -> Vec<ResolvedMcp> {
    let mut out = Vec::new();
    for spec in servers {
        let token = match spec.url.as_deref() {
            Some(url) => crate::mcp_auth::access_token(url).await,
            None => None,
        };
        out.push(ResolvedMcp { spec: spec.clone(), token });
    }
    out
}

/// Only folders inside ~/.kontinue/plugins are passed on.
fn valid_plugin_dirs(dirs: &[String]) -> Vec<String> {
    let Ok(base) = crate::plugins::plugins_dir() else { return Vec::new() };
    dirs.iter()
        .filter(|d| {
            let path = Path::new(d);
            path.is_dir() && path.starts_with(&base) && !path.starts_with(base.join(".staging"))
        })
        .cloned()
        .collect()
}

fn mcp_key(name: &str) -> String {
    let key: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    if key.is_empty() { "server".into() } else { key }
}

/// Claude Code `--mcp-config` JSON.
fn claude_mcp_config(servers: &[ResolvedMcp]) -> Value {
    let mut map = serde_json::Map::new();
    for server in servers {
        let spec = &server.spec;
        let entry = if let Some(url) = spec.url.as_deref() {
            let mut entry = json!({ "type": "http", "url": url });
            if let Some(token) = &server.token {
                entry["headers"] = json!({ "Authorization": format!("Bearer {token}") });
            }
            entry
        } else if let Some(command) = spec.command.as_deref() {
            json!({ "command": command, "args": spec.args, "env": spec.env })
        } else {
            continue;
        };
        map.insert(mcp_key(&spec.name), entry);
    }
    json!({ "mcpServers": map })
}

/// Codex `-c mcp_servers.<name>.…` overrides, plus env vars holding tokens.
/// Kontinue's own MCP server (sub-agents, threads) by name.
pub const KONTINUE_MCP: &str = "kontinue";
/// How long one wait_for_subagents call may block for Claude Code and Codex.
/// Others keep the server's 45 seconds, since their tool timeouts are unknown.
const SUBAGENT_WAIT_SECS: u64 = 900;
/// The tool timeout given to those two: the wait plus room to answer.
const MCP_TOOL_TIMEOUT_SECS: u64 = SUBAGENT_WAIT_SECS + 60;

fn codex_mcp_overrides(servers: &[ResolvedMcp]) -> (Vec<String>, Vec<(String, String)>) {
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_else(|_| "\"\"".into());
    let mut args = Vec::new();
    let mut env = Vec::new();
    for (index, server) in servers.iter().enumerate() {
        let spec = &server.spec;
        let key = format!("mcp_servers.{}", mcp_key(&spec.name));
        if spec.name == KONTINUE_MCP {
            // Codex gives up on a tool after 60 seconds by default.
            args.push("-c".into());
            args.push(format!("{key}.tool_timeout_sec={MCP_TOOL_TIMEOUT_SECS}"));
        }
        if let Some(url) = spec.url.as_deref() {
            args.push("-c".into());
            args.push(format!("{key}.url={}", quote(url)));
            if let Some(token) = &server.token {
                let var = format!("KONTINUE_MCP_TOKEN_{index}");
                args.push("-c".into());
                args.push(format!("{key}.bearer_token_env_var={}", quote(&var)));
                env.push((var, token.clone()));
            }
        } else if let Some(command) = spec.command.as_deref() {
            args.push("-c".into());
            args.push(format!("{key}.command={}", quote(command)));
            if !spec.args.is_empty() {
                let list: Vec<String> = spec.args.iter().map(|a| quote(a)).collect();
                args.push("-c".into());
                args.push(format!("{key}.args=[{}]", list.join(",")));
            }
            if !spec.env.is_empty() {
                let pairs: Vec<String> = spec
                    .env
                    .iter()
                    .map(|(k, v)| format!("{}={}", quote(k), quote(v)))
                    .collect();
                args.push("-c".into());
                args.push(format!("{key}.env={{{}}}", pairs.join(",")));
            }
        }
    }
    (args, env)
}

/// ACP `session/new` mcpServers (stdio servers; every ACP agent supports those).
pub fn acp_mcp_servers(request: &CliRunRequest) -> Value {
    Value::Array(
        request
            .mcp_servers
            .iter()
            .filter_map(|spec| {
                let command = spec.command.as_deref()?;
                Some(json!({
                    "name": spec.name,
                    "command": command,
                    "args": spec.args,
                    "env": spec.env.iter().map(|(k, v)| json!({ "name": k, "value": v })).collect::<Vec<_>>(),
                }))
            })
            .collect(),
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CliRunResult {
    pub session_id: Option<String>,
    pub text: String,
    pub stopped: bool,
    pub error: Option<String>,
    /// Epoch ms when a usage limit that stopped this turn resets (Claude Code
    /// reports it in `rate_limit_event`). The frontend also reads error text.
    pub limit_resets_at: Option<i64>,
}

#[derive(Default)]
pub struct CliRunState {
    runs: Mutex<HashMap<u32, u32>>, // run id -> child pid
    next_id: AtomicU32,
    stopped: Mutex<std::collections::HashSet<u32>>,
    /// Tells the turns that one of them was stopped.
    told: tokio::sync::Notify,
    /// Turns that end their agent themselves: it is asked to stop first, and
    /// then stays ready for the next message.
    asks: Mutex<std::collections::HashSet<u32>>,
    /// Open inputs of turns that take messages while they run (Claude Code).
    steer: Mutex<HashMap<u32, SteerInput>>,
}

/// A running turn's input. Dropping it closes the agent's stdin, which is how
/// Claude Code knows no more messages are coming.
struct SteerInput {
    lines: tokio::sync::mpsc::UnboundedSender<String>,
    /// Messages sent but not picked up yet.
    waiting: std::collections::HashSet<String>,
}

/// A picture's kind and its base64, from a `data:` address.
fn picture(url: &str) -> Option<(&str, &str)> {
    url.strip_prefix("data:")?.split_once(";base64,").filter(|(kind, _)| kind.starts_with("image/"))
}

/// Codex takes pictures as files. They go when the turn is over.
struct PictureFiles(Vec<PathBuf>);

impl PictureFiles {
    fn write(images: &[String], run_id: u32) -> Self {
        use base64::Engine as _;
        let save = |(at, url): (usize, &String)| {
            let (kind, data) = picture(url)?;
            let end = kind.trim_start_matches("image/").replace("jpeg", "jpg");
            let path = std::env::temp_dir().join(format!("kontinue-{}-{run_id}-{at}.{end}", std::process::id()));
            std::fs::write(&path, base64::engine::general_purpose::STANDARD.decode(data).ok()?).ok()?;
            Some(path)
        };
        Self(images.iter().enumerate().filter_map(save).collect())
    }
}

impl Drop for PictureFiles {
    fn drop(&mut self) {
        for path in &self.0 { let _ = std::fs::remove_file(path); }
    }
}

/// One user message as Claude Code's `--input-format stream-json` line.
fn claude_input(text: &str, images: &[String], id: Option<&str>) -> String {
    let images = images.iter().filter_map(|url| picture(url)).map(|(kind, data)| json!({ "type": "image", "source": { "type": "base64", "media_type": kind, "data": data } }));
    let content: Vec<Value> = images.chain([json!({ "type": "text", "text": text })]).collect();
    let mut line = json!({ "type": "user", "message": { "role": "user", "content": content } });
    if let Some(id) = id {
        line["uuid"] = json!(id);
    }
    format!("{line}\n")
}

/// Hand a message to a turn that is still running; it is read at the agent's
/// next step, without stopping the work. False when this turn can't take one
/// (another agent, or it just finished).
#[tauri::command]
pub fn kode_cli_steer(state: tauri::State<'_, CliRunState>, run_id: u32, id: String, text: String) -> bool {
    steer(&state, run_id, id, &text, &[])
}

/// The same with pictures.
pub fn steer(state: &CliRunState, run_id: u32, id: String, text: &str, images: &[String]) -> bool {
    let Ok(mut steer) = state.steer.lock() else { return false };
    let Some(input) = steer.get_mut(&run_id) else { return false };
    if input.lines.send(claude_input(text, images, Some(&id))).is_err() {
        return false;
    }
    input.waiting.insert(id);
    true
}

/// The id of a mid-turn message the agent has just started on.
fn picked_up(event: &Value) -> Option<&str> {
    match event.get("type").and_then(Value::as_str)? {
        "command_lifecycle" if event.get("state").and_then(Value::as_str) == Some("started") => event.get("command_uuid")?.as_str(),
        // Versions without lifecycle events echo the message instead.
        "user" if event.get("isReplay").and_then(Value::as_bool) == Some(true) => event.get("uuid")?.as_str(),
        _ => None,
    }
}

/// What this Claude Code can do that older ones can't.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct ClaudeCan {
    /// `--permission-mode auto`: its classifier that runs routine actions and
    /// refuses risky ones (2.1+).
    auto_mode: bool,
    /// `--thinking-display`. Models since Claude 5.5 write what they are doing
    /// between two steps as thinking, and leave it out unless asked, so without
    /// this a long turn says nothing for minutes. It costs no extra tokens.
    show_thinking: bool,
}

/// Checked once per binary, without a model call.
async fn claude_can(binary: &Path, config: &CliConfig) -> ClaudeCan {
    static KNOWN: OnceLock<Mutex<HashMap<PathBuf, ClaudeCan>>> = OnceLock::new();
    let known = KNOWN.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(answer) = known.lock().ok().and_then(|k| k.get(binary).copied()) {
        return answer;
    }
    let mut help = cli_command(CliProvider::Claude, binary, config);
    help.arg("--help").stdin(Stdio::null());
    // The option isn't in the help. A wrong value is refused right away, with
    // the ones it takes.
    let mut display = cli_command(CliProvider::Claude, binary, config);
    display.args(["-p", "--thinking-display", "?", "?"]).stdin(Stdio::null());
    let wait = std::time::Duration::from_secs(10);
    let (help, display) = tokio::join!(tokio::time::timeout(wait, help.output()), tokio::time::timeout(wait, display.output()));
    let help = help.ok().and_then(Result::ok).map(|out| String::from_utf8_lossy(&out.stdout).to_string()).unwrap_or_default();
    let refused = display.ok().and_then(Result::ok).map(|out| String::from_utf8_lossy(&out.stderr).to_string()).unwrap_or_default();
    let answer = ClaudeCan { auto_mode: help_lists_auto_mode(&help), show_thinking: takes_summaries(&refused) };
    if let Ok(mut known) = known.lock() {
        known.insert(binary.to_path_buf(), answer);
    }
    answer
}

fn takes_summaries(refused: &str) -> bool { refused.contains("--thinking-display") && refused.contains("summarized") }

fn help_lists_auto_mode(help: &str) -> bool {
    help.split("--permission-mode")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .map(|choices| choices.contains("\"auto\""))
        .unwrap_or(false)
}

fn claude_args(req: &CliRunRequest, mcp: &[ResolvedMcp], plugin_dirs: &[String], can: ClaudeCan) -> Vec<String> {
    let permission = match req.mode.as_str() {
        "plan" => "plan",
        // Kode's Auto runs routine commands and holds back risky ones, which is
        // what Claude Code's own auto mode does. Older versions only have
        // acceptEdits, where every command that needs approval is refused.
        "auto" if can.auto_mode => "auto",
        "auto_edits" | "design" | "auto" => "acceptEdits",
        "full_access" => "bypassPermissions",
        // Supervised: Claude Code's own default rules (no edits or commands
        // without approval, which print mode cannot ask for).
        _ => "default",
    };
    let mut args = vec![
        "-p".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--verbose".to_string(),
        "--include-partial-messages".to_string(),
        // Messages as JSON lines, so more can be sent while the turn runs.
        "--input-format".to_string(),
        "stream-json".to_string(),
        "--replay-user-messages".to_string(),
        "--permission-mode".to_string(),
        permission.to_string(),
    ];
    if can.show_thinking && !req.config.launch_args.iter().any(|arg| arg.starts_with("--thinking-display")) {
        args.extend(["--thinking-display".to_string(), "summarized".to_string()]);
    }
    if let Some(model) = req.model.as_deref().filter(|m| !m.is_empty()) {
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(effort) = req.effort.as_deref().and_then(claude_effort) {
        args.push("--effort".to_string());
        args.push(effort.to_string());
    }
    if let Some(id) = req.session_id.as_deref().filter(|id| !id.is_empty()) {
        args.push("--resume".to_string());
        args.push(id.to_string());
        if req.fork {
            args.push("--fork-session".to_string());
        }
    }
    if !req.system.is_empty() {
        args.push("--append-system-prompt".to_string());
        args.push(req.system.clone());
    }
    // Enabled Kontinue plugins (commands, skills, agents, hooks, their MCP).
    for dir in plugin_dirs {
        args.push("--plugin-dir".to_string());
        args.push(dir.clone());
    }
    // MCP servers you added in Settings → Customize.
    if !mcp.is_empty() {
        args.push(format!("--mcp-config={}", claude_mcp_config(mcp)));
    }
    // Print mode can't ask about MCP tools, so it would refuse Kontinue's own.
    // Allow them as Kode's own agent would: starting sub-agents only where
    // edits run without asking; reading threads and models in any mode.
    let mut allowed = claude_command_rules(&req.allow_commands);
    if mcp.iter().any(|server| server.spec.name == KONTINUE_MCP) {
        allowed.insert(0, kontinue_allowed_tools(&req.mode));
    }
    if !allowed.is_empty() {
        args.push("--allowedTools".to_string());
        args.push(allowed.join(","));
    }
    args.extend(req.config.launch_args.iter().cloned());
    args
}

/// Kontinue MCP tools Claude Code may call without asking, by Kode mode.
fn kontinue_allowed_tools(mode: &str) -> String {
    if matches!(mode, "auto_edits" | "design" | "auto" | "full_access") {
        return "mcp__kontinue".to_string();
    }
    ["update_todos", "list_projects", "list_threads", "search_threads", "list_models", "wait_for_subagents", "checkpoint_kontinue_session", "remember"]
        .iter()
        .map(|tool| format!("mcp__kontinue__{tool}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// Package-manager caches in your home folder that builds write to
/// (only the ones that exist).
fn codex_cache_roots() -> Vec<String> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    [".cargo", ".rustup", ".npm", ".bun", ".pnpm-store", ".yarn", ".cache", ".gradle", ".m2", "go", "Library/Caches", "Library/pnpm"]
        .iter()
        .map(|dir| home.join(dir))
        .filter(|dir| dir.is_dir())
        .map(|dir| dir.to_string_lossy().to_string())
        .collect()
}

fn codex_args(req: &CliRunRequest, mcp_overrides: &[String], images: &[PathBuf]) -> Vec<String> {
    let mut args = vec![
        "exec".to_string(),
        "--json".to_string(),
        "--skip-git-repo-check".to_string(),
        "-C".to_string(),
        req.root.clone(),
    ];
    if let Some(model) = req.model.as_deref().filter(|m| !m.is_empty()) {
        args.push("-m".to_string());
        args.push(model.to_string());
    }
    if let Some(effort) = req.effort.as_deref().and_then(codex_effort) {
        args.push("-c".to_string());
        args.push(format!("model_reasoning_effort=\"{effort}\""));
    }
    if let Some(size) = req.context {
        args.push("-c".to_string());
        args.push(format!("model_auto_compact_token_limit={}", size / 10 * 9));
    }
    match req.mode.as_str() {
        "full_access" => args.push("--dangerously-bypass-approvals-and-sandbox".to_string()),
        "auto_edits" | "design" | "auto" => {
            args.push("--sandbox".to_string());
            args.push("workspace-write".to_string());
            // Kode's Auto runs routine commands. In Codex's sandbox those need
            // the network (git push, gh, package installs) and their caches
            // outside the project, which are both off by default.
            if req.mode == "auto" {
                args.push("-c".to_string());
                args.push("sandbox_workspace_write.network_access=true".to_string());
                let roots = codex_cache_roots();
                if !roots.is_empty() {
                    let list: Vec<String> = roots.iter().map(|r| serde_json::to_string(r).unwrap_or_default()).collect();
                    args.push("-c".to_string());
                    args.push(format!("sandbox_workspace_write.writable_roots=[{}]", list.join(",")));
                }
            }
        }
        _ => {
            args.push("--sandbox".to_string());
            args.push("read-only".to_string());
        }
    }
    // Exec options must come before the `resume` subcommand.
    args.extend(mcp_overrides.iter().cloned());
    args.extend(req.config.launch_args.iter().cloned());
    if let Some(id) = req.session_id.as_deref().filter(|id| !id.is_empty()) {
        args.push(if req.fork { "fork" } else { "resume" }.to_string());
        args.push(id.to_string());
    }
    args.extend(images.iter().map(|path| format!("--image={}", path.display())));
    // Read the prompt from stdin so it is never parsed as a flag.
    args.push("-".to_string());
    args
}

fn cursor_args(req: &CliRunRequest) -> Vec<String> {
    let mut args = vec![
        "-p".to_string(),
        "--output-format".to_string(),
        "stream-json".to_string(),
        "--workspace".to_string(),
        req.root.clone(),
        // Print mode can't answer Cursor's "Do you trust this directory?"
        // prompt, so without this every first run in a project ended with
        // that question as the reply. You already chose this folder as a
        // Kode project; what Cursor may do in it is still decided by the
        // permission mode below (--force only in Auto / Full access).
        "--trust".to_string(),
    ];
    match req.mode.as_str() {
        "plan" => args.extend(["--mode".to_string(), "plan".to_string()]),
        // Allow commands without asking (print mode cannot ask).
        "full_access" | "auto" => args.push("--force".to_string()),
        "auto_edits" | "design" => {}
        // Supervised: read-only questions and answers.
        _ => args.extend(["--mode".to_string(), "ask".to_string()]),
    }
    if let Some(model) = req.model.as_deref().filter(|m| !m.is_empty()) {
        args.push("--model".to_string());
        args.push(model.to_string());
    }
    if let Some(id) = req.session_id.as_deref().filter(|id| !id.is_empty()) {
        args.push("--resume".to_string());
        args.push(id.to_string());
    }
    args.extend(req.config.launch_args.iter().cloned());
    // `--` so a prompt starting with "-" is never read as a flag.
    args.push("--".to_string());
    args.push(req.prompt.clone());
    args
}

fn kill_tree(pid: u32) {
    crate::system::end_tree(pid);
}

/// The ACP Registry index, plus this computer's platform key.
#[tauri::command]
pub async fn kode_acp_registry() -> Result<Value, String> {
    let mut index = registry::fetch_index().await?;
    if let Some(map) = index.as_object_mut() {
        map.insert("platform".to_string(), json!(registry::platform()));
    }
    Ok(index)
}

/// Download a registry agent to ~/.kontinue/acp-agents/<id>.
#[tauri::command]
pub async fn kode_acp_install(
    state: tauri::State<'_, CliRunState>,
    run_id: u32,
    agent_id: String,
    on_line: Channel<String>,
) -> Result<CliTaskResult, String> {
    registry::install(&state, run_id, &agent_id, false, on_line).await
}

/// Stop a running turn (the Stop button).
#[tauri::command]
pub fn kode_cli_stop(state: tauri::State<'_, CliRunState>, run_id: u32) -> Result<(), String> {
    state.stop(run_id)
}

/// Reserve a run id up front so the frontend can stop a turn while it starts.
#[tauri::command]
pub fn kode_cli_new_run(state: tauri::State<'_, CliRunState>) -> u32 {
    state.new_run()
}

impl CliRunState {
    pub fn new_run(&self) -> u32 {
        self.next_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn stop(&self, run_id: u32) -> Result<(), String> {
        // Mark first so a turn that is still starting stops as soon as it spawns.
        if let Ok(mut stopped) = self.stopped.lock() {
            stopped.insert(run_id);
        }
        self.told.notify_waiters();
        if self.asks.lock().is_ok_and(|asks| asks.contains(&run_id)) {
            return Ok(());
        }
        let pid = self.runs.lock().map_err(|_| "Run state unavailable")?.remove(&run_id);
        if let Some(pid) = pid {
            kill_tree(pid);
        }
        Ok(())
    }

    fn is_stopped(&self, run_id: u32) -> bool {
        self.stopped.lock().is_ok_and(|stopped| stopped.contains(&run_id))
    }

    /// Waits until this turn is stopped.
    async fn until_stopped(&self, run_id: u32) {
        loop {
            let told = self.told.notified();
            tokio::pin!(told);
            told.as_mut().enable();
            if self.is_stopped(run_id) {
                return;
            }
            told.await;
        }
    }

    /// Ends every agent that is still working, and waits for it: the app closes.
    /// They are programs of their own and would go on without it.
    pub fn stop_all(&self) {
        let pids: Vec<u32> = self.runs.lock().map(|mut runs| runs.drain().map(|(_, pid)| pid).collect()).unwrap_or_default();
        if !pids.is_empty() {
            crate::system::end_trees(&pids);
        }
    }
}

/// How long what an agent said before it ended may take to arrive.
const LAST_WORDS: std::time::Duration = std::time::Duration::from_millis(1500);
/// How long an agent that finished may take to start on a message sent to it.
const TAKES_UP: std::time::Duration = std::time::Duration::from_secs(20);

/// Gets what happens in a turn, as it happens.
pub type OnEvent = std::sync::Arc<dyn Fn(CliEvent) + Send + Sync>;

/// Run one turn with the user's installed CLI. Resolves when the CLI exits.
pub async fn run(
    state: &CliRunState,
    run_id: u32,
    request: CliRunRequest,
    on_event: OnEvent,
) -> Result<CliRunResult, String> {
    let root = Path::new(&request.root);
    if !root.is_dir() {
        return Err("Open a project folder to use your subscription.".to_string());
    }
    let binary = resolve_binary(request.provider, &request.config).ok_or_else(|| {
        format!("`{}` is not installed or not on your PATH.", request.provider.binary())
    })?;
    if request.provider == CliProvider::Acp {
        return acp::run(state, run_id, &binary, &request, on_event).await;
    }

    let mut mcp = resolve_mcp(&request.mcp_servers).await;
    let long_waits = matches!(request.provider, CliProvider::Claude | CliProvider::Codex);
    if long_waits {
        for server in mcp.iter_mut().filter(|s| s.spec.name == KONTINUE_MCP) {
            server.spec.env.insert("KODE_MAX_WAIT_SECS".into(), SUBAGENT_WAIT_SECS.to_string());
        }
    }
    let plugin_dirs = valid_plugin_dirs(&request.plugin_dirs);
    let (codex_overrides, extra_env) = codex_mcp_overrides(&mcp);
    let can = match request.provider {
        CliProvider::Claude => claude_can(&binary, &request.config).await,
        _ => ClaudeCan::default(),
    };
    let images = PictureFiles::write(if request.provider == CliProvider::Codex { &request.images } else { &[] }, run_id);
    let args = match request.provider {
        CliProvider::Claude => claude_args(&request, &mcp, &plugin_dirs, can),
        CliProvider::Codex => codex_args(&request, &codex_overrides, &images.0),
        CliProvider::Cursor => cursor_args(&request),
        CliProvider::Acp => unreachable!(),
    };
    let mut cmd = cli_command(request.provider, &binary, &request.config);
    if request.provider == CliProvider::Codex {
        cmd.envs(extra_env);
    }
    // Claude Code's MCP tool timeout, so a long sub-agent wait isn't cut off
    // (unless you set your own in this provider's environment).
    if request.provider == CliProvider::Claude && !request.config.env.contains_key("MCP_TOOL_TIMEOUT") {
        cmd.env("MCP_TOOL_TIMEOUT", (MCP_TOOL_TIMEOUT_SECS * 1000).to_string());
    }
    // Where Claude Code sums up what came first, when you chose less than it has.
    if let (CliProvider::Claude, Some(size)) = (request.provider, request.context) {
        cmd.env("CLAUDE_CODE_AUTO_COMPACT_WINDOW", size.to_string());
    }
    cmd.args(&args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);

    let mut child: Child = cmd
        .spawn()
        .map_err(|error| format!("Could not start {}: {error}", request.provider.binary()))?;
    let pid = child.id().unwrap_or(0);
    state.runs.lock().map_err(|_| "Run state unavailable")?.insert(run_id, pid);
    if state.stopped.lock().map(|set| set.contains(&run_id)).unwrap_or(false) {
        kill_tree(pid);
    }

    let stdin = child.stdin.take().filter(|_| request.provider != CliProvider::Cursor);
    if let Some(mut stdin) = stdin {
        let steerable = request.provider == CliProvider::Claude;
        let prompt = if steerable { claude_input(&request.prompt, &request.images, None) } else { request.prompt.clone() };
        let (lines, mut more) = tokio::sync::mpsc::unbounded_channel::<String>();
        if steerable {
            if let Ok(mut steer) = state.steer.lock() {
                steer.insert(run_id, SteerInput { lines, waiting: Default::default() });
            }
        } else {
            drop(lines);
        }
        tokio::spawn(async move {
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.flush().await;
            while let Some(line) = more.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
                let _ = stdin.flush().await;
            }
            let _ = stdin.shutdown().await;
        });
    }

    // Keep the tail of stderr for error messages (e.g. "please log in").
    let stderr_task = child.stderr.take().map(|mut stderr| {
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            let text = String::from_utf8_lossy(&buf).to_string();
            let start = text.len().saturating_sub(4000);
            text[text.floor_char_boundary_compat(start)..].trim().to_string()
        })
    });

    let mut parser = Parser::new(request.provider, request.session_id.clone());
    if let Some(stdout) = child.stdout.take() {
        let mut lines = BufReader::new(stdout).lines();
        // The turn is over when the agent is, or when you stop it. Not when its
        // output closes: something it started can hold that open for hours.
        let over = async {
            tokio::select! {
                _ = child.wait() => tokio::time::sleep(LAST_WORDS).await,
                _ = state.until_stopped(run_id) => tokio::time::sleep(LAST_WORDS / 3).await,
            }
        };
        tokio::pin!(over);
        // When to stop waiting for an agent to take up a message.
        let mut ignored: Option<tokio::time::Instant> = None;
        loop {
            let line = tokio::select! {
                _ = &mut over => break,
                _ = tokio::time::sleep_until(ignored.unwrap_or_else(tokio::time::Instant::now)), if ignored.is_some() => {
                    ignored = None;
                    if let Ok(mut steer) = state.steer.lock() {
                        steer.remove(&run_id);
                    }
                    continue;
                }
                line = lines.next_line() => line,
            };
            let Ok(Some(line)) = line else { break };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(id) = picked_up(&event) {
                let ours = state
                    .steer
                    .lock()
                    .ok()
                    .and_then(|mut steer| steer.get_mut(&run_id).map(|input| input.waiting.remove(id)))
                    .unwrap_or(false);
                if ours {
                    // What follows answers the new message.
                    parser.tool_since_text = false;
                    on_event(CliEvent::Steered { id: id.to_string() });
                }
            }
            for out in parser.handle(&event) {
                on_event(out);
            }
            // The turn is over. Close the input so the agent exits, unless a
            // message arrived at the last moment: it answers that one next. One
            // that doesn't take it up would otherwise wait for ever.
            ignored = None;
            if event.get("type").and_then(Value::as_str) == Some("result") {
                if let Ok(mut steer) = state.steer.lock() {
                    let done = parser.error.is_some() || steer.get(&run_id).is_none_or(|input| input.waiting.is_empty());
                    if done {
                        steer.remove(&run_id);
                    } else {
                        ignored = Some(tokio::time::Instant::now() + TAKES_UP);
                    }
                }
            }
        }
    }
    if let Ok(mut steer) = state.steer.lock() {
        steer.remove(&run_id);
    }

    // Its output is closed, so it is on its way out. One that isn't is ended.
    let status = match tokio::time::timeout(LAST_WORDS * 2, child.wait()).await {
        Ok(status) => status.ok(),
        Err(_) => {
            kill_tree(pid);
            tokio::time::timeout(LAST_WORDS * 2, child.wait()).await.ok().and_then(Result::ok)
        }
    };
    let stderr = match stderr_task {
        Some(task) => tokio::time::timeout(LAST_WORDS, task).await.ok().and_then(Result::ok).unwrap_or_default(),
        None => String::new(),
    };
    if let Ok(mut runs) = state.runs.lock() {
        runs.remove(&run_id);
    }
    let stopped = state
        .stopped
        .lock()
        .map(|mut set| set.remove(&run_id))
        .unwrap_or(false);

    let failed = !stopped && !status.map(|s| s.success()).unwrap_or(false);
    let error = parser.error.clone().or_else(|| {
        failed.then(|| {
            if stderr.is_empty() {
                format!("{} exited unexpectedly.", request.provider.binary())
            } else {
                stderr.clone()
            }
        })
    });

    Ok(CliRunResult {
        session_id: parser.session_id,
        text: parser.text,
        stopped,
        error: if stopped { None } else { error },
        limit_resets_at: parser.limit_resets_at,
    })
}

/// A Claude Code sub-agent's step id, marked with the Task call that started
/// it ("<task id>:<step id>") so the app can group a sub-agent's steps under
/// it (ToolStep.tsx). Main-agent steps keep their id.
fn subagent_step_id(event: &Value, id: String) -> String {
    match event.get("parent_tool_use_id").and_then(Value::as_str) {
        Some(parent) if !parent.is_empty() => format!("{parent}:{id}"),
        _ => id,
    }
}

// Rust's `str::floor_char_boundary` is unstable; small local version.
trait FloorCharBoundary {
    fn floor_char_boundary_compat(&self, index: usize) -> usize;
}
impl FloorCharBoundary for String {
    fn floor_char_boundary_compat(&self, mut index: usize) -> usize {
        while index > 0 && !self.is_char_boundary(index) {
            index -= 1;
        }
        index
    }
}

// ---------------------------------------------------------------------------
// Event parsing
// ---------------------------------------------------------------------------

const MAX_TOOL_OUTPUT: usize = 6000;

fn clip(text: &str) -> String {
    if text.len() <= MAX_TOOL_OUTPUT {
        return text.to_string();
    }
    let mut end = MAX_TOOL_OUTPUT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n…", &text[..end])
}

struct Parser {
    provider: CliProvider,
    session_id: Option<String>,
    /// Full assistant text of the turn (what gets persisted).
    text: String,
    error: Option<String>,
    /// Claude: model calls (message ids) whose text / thinking already arrived
    /// as token deltas, so their full blocks are duplicates. Per message, not
    /// per turn: a call Claude Code sends without deltas (e.g. a retry without
    /// streaming) still has its text kept. A turn-wide flag dropped all text
    /// after the first streamed call while the tool steps kept coming.
    streamed_text: std::collections::HashSet<String>,
    streamed_thinking: std::collections::HashSet<String>,
    /// Claude: the model call the current deltas belong to (from message_start).
    streaming_message: String,
    /// A tool ran since the last text, so start the next text on a new paragraph.
    tool_since_text: bool,
    /// Epoch ms when a rejected usage limit resets.
    limit_resets_at: Option<i64>,
    /// Claude: tokens in context after the latest model call of this turn.
    context_used: Option<u64>,
}

impl Parser {
    fn new(provider: CliProvider, session_id: Option<String>) -> Self {
        Self {
            provider,
            session_id,
            text: String::new(),
            error: None,
            streamed_text: Default::default(),
            streamed_thinking: Default::default(),
            streaming_message: String::new(),
            tool_since_text: false,
            limit_resets_at: None,
            context_used: None,
        }
    }

    fn handle(&mut self, event: &Value) -> Vec<CliEvent> {
        match self.provider {
            CliProvider::Claude => self.claude(event),
            CliProvider::Codex => self.codex(event),
            CliProvider::Cursor => self.cursor(event),
            CliProvider::Acp => acp::map_update(self, event),
        }
    }

    fn push_text(&mut self, delta: &str, out: &mut Vec<CliEvent>) {
        if delta.is_empty() {
            return;
        }
        let mut delta = delta.to_string();
        if self.tool_since_text && !self.text.is_empty() && !self.text.ends_with("\n\n") {
            delta = format!("\n\n{delta}");
        }
        self.tool_since_text = false;
        self.text.push_str(&delta);
        out.push(CliEvent::Text { delta });
    }

    /// Claude: the context size of the latest main-agent model call, forwarded
    /// as soon as it is known so the meter moves during a turn (as in Claude
    /// Code itself) instead of only when the turn's `result` arrives.
    fn report_context(&mut self, usage: &Value, out: &mut Vec<CliEvent>) {
        let n = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
        let total = n("input_tokens")
            + n("cache_read_input_tokens")
            + n("cache_creation_input_tokens")
            + n("output_tokens");
        if total == 0 || self.context_used == Some(total) {
            return;
        }
        self.context_used = Some(total);
        out.push(CliEvent::Usage { used: Some(total), window: None });
    }

    fn set_session(&mut self, id: Option<&str>, model: Option<&str>, out: &mut Vec<CliEvent>) {
        if let Some(id) = id.filter(|id| !id.is_empty()) {
            if self.session_id.as_deref() != Some(id) {
                self.session_id = Some(id.to_string());
                out.push(CliEvent::Session {
                    session_id: id.to_string(),
                    model: model.map(str::to_string),
                });
            }
        }
    }

    // Claude Code `--output-format stream-json --verbose --include-partial-messages`.
    fn claude(&mut self, event: &Value) -> Vec<CliEvent> {
        let mut out = Vec::new();
        let str_at = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        match event.get("type").and_then(Value::as_str) {
            Some("system") => {
                if event.get("subtype").and_then(Value::as_str) == Some("init") {
                    let id = str_at(event, "session_id");
                    let model = str_at(event, "model");
                    self.set_session(id.as_deref(), model.as_deref(), &mut out);
                }
                if event.get("subtype").and_then(Value::as_str) == Some("compact_boundary") {
                    out.push(CliEvent::Compacted);
                }
            }
            Some("stream_event") => {
                let Some(inner) = event.get("event") else { return out };
                if inner.get("type").and_then(Value::as_str) == Some("message_start") {
                    self.streaming_message = inner
                        .pointer("/message/id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    // The prompt size of this call is known before it streams.
                    // Sub-agent calls carry their own context, not this chat's.
                    let from_subagent = event.get("parent_tool_use_id").is_some_and(|id| !id.is_null());
                    if let Some(usage) = inner.pointer("/message/usage").filter(|_| !from_subagent) {
                        let usage = usage.clone();
                        self.report_context(&usage, &mut out);
                    }
                }
                if inner.get("type").and_then(Value::as_str) == Some("content_block_delta") {
                    let delta = inner.get("delta").cloned().unwrap_or(Value::Null);
                    match delta.get("type").and_then(Value::as_str) {
                        Some("text_delta") => {
                            self.streamed_text.insert(self.streaming_message.clone());
                            let text = str_at(&delta, "text").unwrap_or_default();
                            self.push_text(&text, &mut out);
                        }
                        Some("thinking_delta") => {
                            self.streamed_thinking.insert(self.streaming_message.clone());
                            if let Some(text) = str_at(&delta, "thinking") {
                                out.push(CliEvent::Reasoning { delta: text });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("assistant") => {
                // Each model call's usage: what was in context for that call.
                // Sub-agents (Task tool) stream their own calls here too, marked
                // with the tool call that started them. Their context is not
                // this chat's, so counting it made the meter jump up mid-reply
                // and drop back when the main agent carried on.
                let from_subagent = event.get("parent_tool_use_id").is_some_and(|id| !id.is_null());
                // Was this call's text / thinking already streamed as deltas?
                // Deltas without a message_start are filed under "" and match
                // the next full message once. A sub-agent's text is its own
                // working, not part of this reply.
                let message_id = event.pointer("/message/id").and_then(Value::as_str).unwrap_or_default().to_string();
                if self.streamed_text.remove("") {
                    self.streamed_text.insert(message_id.clone());
                }
                if self.streamed_thinking.remove("") {
                    self.streamed_thinking.insert(message_id.clone());
                }
                if from_subagent {
                    self.streamed_text.insert(message_id.clone());
                    self.streamed_thinking.insert(message_id.clone());
                }
                if let Some(usage) = event.pointer("/message/usage").filter(|_| !from_subagent) {
                    let usage = usage.clone();
                    self.report_context(&usage, &mut out);
                }
                let blocks = event
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") if !self.streamed_text.contains(&message_id) => {
                            let text = str_at(&block, "text").unwrap_or_default();
                            self.push_text(&text, &mut out);
                        }
                        Some("thinking") if !self.streamed_thinking.contains(&message_id) => {
                            if let Some(text) = str_at(&block, "thinking") {
                                out.push(CliEvent::Reasoning { delta: format!("{text}\n") });
                            }
                        }
                        Some("tool_use") => {
                            let name = str_at(&block, "name").unwrap_or_else(|| "tool".into());
                            let input = block.get("input").cloned().unwrap_or(Value::Null);
                            if name == "TodoWrite" {
                                if let Some(items) = claude_todos(&input) {
                                    out.push(CliEvent::Todos { items });
                                }
                            }
                            self.tool_since_text = true;
                            out.push(CliEvent::ToolStart {
                                id: subagent_step_id(event, str_at(&block, "id").unwrap_or_default()),
                                name,
                                input,
                            });
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                let blocks = event
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                for block in blocks {
                    if block.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let output = match block.get("content") {
                        Some(Value::String(text)) => text.clone(),
                        Some(Value::Array(parts)) => parts
                            .iter()
                            .filter_map(|p| p.get("text").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    out.push(CliEvent::ToolEnd {
                        id: subagent_step_id(event, str_at(&block, "tool_use_id").unwrap_or_default()),
                        output: clip(&output),
                        is_error: block.get("is_error").and_then(Value::as_bool).unwrap_or(false),
                    });
                }
            }
            Some("rate_limit_event") => {
                // {"rate_limit_info":{"status":"rejected","resetsAt":<epoch s>,…}}
                let info = event.get("rate_limit_info").unwrap_or(&Value::Null);
                if info.get("status").and_then(Value::as_str) == Some("rejected") {
                    self.limit_resets_at = info
                        .get("resetsAt")
                        .and_then(Value::as_f64)
                        .filter(|s| *s > 0.0)
                        .map(|s| (s * 1000.0) as i64);
                }
            }
            Some("result") => {
                let id = str_at(event, "session_id");
                self.set_session(id.as_deref(), None, &mut out);
                // modelUsage: { "<model>": { contextWindow, ... } }, the main
                // model having the biggest window.
                let window = event
                    .get("modelUsage")
                    .and_then(Value::as_object)
                    .and_then(|models| {
                        models.values().filter_map(|m| m.get("contextWindow").and_then(Value::as_u64)).max()
                    });
                if window.is_some() || self.context_used.is_some() {
                    out.push(CliEvent::Usage { used: self.context_used, window });
                }
                let is_error = event.get("is_error").and_then(Value::as_bool).unwrap_or(false)
                    || event
                        .get("subtype")
                        .and_then(Value::as_str)
                        .is_some_and(|s| s.starts_with("error"));
                if is_error {
                    self.error = Some(
                        str_at(event, "result")
                            .filter(|r| !r.is_empty())
                            .unwrap_or_else(|| "Claude Code stopped with an error.".into()),
                    );
                } else if self.text.is_empty() {
                    if let Some(result) = str_at(event, "result") {
                        self.push_text(&result, &mut out);
                    }
                }
                let denied = event
                    .get("permission_denials")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|d| d.get("tool_name").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if !denied.is_empty() {
                    let mut names: Vec<&str> = denied;
                    names.dedup();
                    out.push(CliEvent::Notice {
                        message: format!(
                            "Claude Code was not allowed to use {} in this mode. Switch Kode to a mode with more access to let it.",
                            names.join(", ")
                        ),
                    });
                }
            }
            _ => {}
        }
        out
    }

    // Cursor Agent `-p --output-format stream-json`: Claude-like system /
    // assistant / result events plus its own tool_call and thinking events.
    fn cursor(&mut self, event: &Value) -> Vec<CliEvent> {
        match event.get("type").and_then(Value::as_str) {
            Some("tool_call") => {
                let id = event
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let Some((key, call)) = event
                    .get("tool_call")
                    .and_then(Value::as_object)
                    .and_then(|calls| calls.iter().next())
                else {
                    return Vec::new();
                };
                let (name, input) = cursor_tool(key, call);
                match event.get("subtype").and_then(Value::as_str) {
                    Some("started") => {
                        self.tool_since_text = true;
                        vec![CliEvent::ToolStart { id, name, input }]
                    }
                    Some("completed") => {
                        let result = call.get("result").cloned().unwrap_or(Value::Null);
                        let ok = result.get("success");
                        let is_error = ok.is_none() && !result.is_null();
                        let body = ok.or_else(|| result.get("error")).unwrap_or(&result);
                        let output = ["stdout", "content", "message", "error"]
                            .iter()
                            .find_map(|k| body.get(*k).and_then(Value::as_str))
                            .map(str::to_string)
                            .unwrap_or_else(|| if body.is_null() { String::new() } else { body.to_string() });
                        vec![CliEvent::ToolEnd { id, output: clip(&output), is_error }]
                    }
                    _ => Vec::new(),
                }
            }
            Some("thinking") => event
                .get("text")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
                .map(|t| vec![CliEvent::Reasoning { delta: t.to_string() }])
                .unwrap_or_default(),
            _ => self.claude(event),
        }
    }

    // Codex `codex exec --json` (thread/turn/item events).
    fn codex(&mut self, event: &Value) -> Vec<CliEvent> {
        let mut out = Vec::new();
        let str_at = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
        match event.get("type").and_then(Value::as_str) {
            Some("thread.started") => {
                let id = str_at(event, "thread_id");
                self.set_session(id.as_deref(), None, &mut out);
            }
            Some("item.started") | Some("item.updated") | Some("item.completed") => {
                let completed = event.get("type").and_then(Value::as_str) == Some("item.completed");
                let started = event.get("type").and_then(Value::as_str) == Some("item.started");
                let Some(item) = event.get("item") else { return out };
                let id = str_at(item, "id").unwrap_or_default();
                let kind = item
                    .get("type")
                    .or_else(|| item.get("item_type"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                match kind {
                    "agent_message" | "assistant_message" if completed => {
                        let text = str_at(item, "text").unwrap_or_default();
                        self.push_text(&text, &mut out);
                    }
                    "reasoning" if completed => {
                        if let Some(text) = str_at(item, "text") {
                            out.push(CliEvent::Reasoning { delta: format!("{text}\n\n") });
                        }
                    }
                    "command_execution" | "file_change" | "mcp_tool_call" | "web_search" => {
                        // Quick items may skip `item.started`; the frontend
                        // upserts by id, so a second start is harmless.
                        if started || completed {
                            self.tool_since_text = true;
                            out.push(CliEvent::ToolStart {
                                id: id.clone(),
                                name: kind.to_string(),
                                input: item.clone(),
                            });
                        }
                        if completed {
                            let failed = item.get("status").and_then(Value::as_str) == Some("failed")
                                || item
                                    .get("exit_code")
                                    .and_then(Value::as_i64)
                                    .is_some_and(|code| code != 0);
                            let output = str_at(item, "aggregated_output").unwrap_or_default();
                            out.push(CliEvent::ToolEnd {
                                id,
                                output: clip(&output),
                                is_error: failed,
                            });
                        }
                    }
                    "todo_list" => {
                        let items = item
                            .get("items")
                            .and_then(Value::as_array)
                            .map(|list| {
                                list.iter()
                                    .map(|todo| CliTodo {
                                        title: str_at(todo, "text").unwrap_or_default(),
                                        status: if todo
                                            .get("completed")
                                            .and_then(Value::as_bool)
                                            .unwrap_or(false)
                                        {
                                            "completed".into()
                                        } else {
                                            "pending".into()
                                        },
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        out.push(CliEvent::Todos { items });
                    }
                    "error" => {
                        if let Some(message) = str_at(item, "message") {
                            out.push(CliEvent::Notice { message });
                        }
                    }
                    _ => {}
                }
            }
            Some("turn.failed") => {
                self.error = event
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| Some("Codex stopped with an error.".into()));
            }
            Some("error") => {
                if let Some(message) = str_at(event, "message") {
                    self.error = Some(message);
                }
            }
            _ => {}
        }
        out
    }
}

/// Map Cursor's tool call keys ("shellToolCall", "readToolCall", …) to the
/// Claude Code tool names the UI already describes.
fn cursor_tool(key: &str, call: &Value) -> (String, Value) {
    if key == "function" {
        let name = call.get("name").and_then(Value::as_str).unwrap_or("tool").to_string();
        let args = call
            .get("arguments")
            .and_then(Value::as_str)
            .and_then(|a| serde_json::from_str(a).ok())
            .unwrap_or(Value::Null);
        return (name, args);
    }
    let args = call.get("args").cloned().unwrap_or(Value::Null);
    let base = key.trim_end_matches("ToolCall");
    let name = match base {
        "shell" => "Bash",
        "read" => "Read",
        "edit" => "Edit",
        "write" => "Write",
        "delete" => "Delete",
        "grep" => "Grep",
        "glob" => "Glob",
        "ls" => "LS",
        "updateTodos" | "todo" => "TodoWrite",
        other => other,
    };
    (name.to_string(), args)
}

fn claude_todos(input: &Value) -> Option<Vec<CliTodo>> {
    let todos = input.get("todos")?.as_array()?;
    Some(
        todos
            .iter()
            .map(|todo| CliTodo {
                title: todo
                    .get("content")
                    .or_else(|| todo.get("activeForm"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                status: todo
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("pending")
                    .to_string(),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn mid_turn_messages() {
        let line: Value = serde_json::from_str(claude_input("hi\nthere", &[], Some("u1")).trim()).unwrap();
        assert_eq!(line["uuid"], "u1");
        assert_eq!(line["message"]["content"][0]["text"], "hi\nthere");
        let lifecycle = |state: &str| json!({ "type": "command_lifecycle", "command_uuid": "u1", "state": state });
        assert_eq!(picked_up(&lifecycle("started")), Some("u1"));
        assert_eq!(picked_up(&lifecycle("queued")), None);
        assert_eq!(picked_up(&json!({ "type": "user", "isReplay": true, "uuid": "u1" })), Some("u1"));
        assert_eq!(picked_up(&json!({ "type": "user", "uuid": "u1" })), None);
    }

    #[test]
    fn codex_auto_gets_network_but_auto_edits_does_not() {
        let req = |mode: &str| -> CliRunRequest {
            serde_json::from_value(serde_json::json!({
                "provider": "codex", "root": "/tmp", "prompt": "hi", "sessionId": null, "model": null, "mode": mode
            }))
            .unwrap()
        };
        let network = "sandbox_workspace_write.network_access=true".to_string();
        assert!(codex_args(&req("auto"), &[], &[]).contains(&network));
        assert!(!codex_args(&req("auto_edits"), &[], &[]).contains(&network));
        assert!(codex_args(&req("full_access"), &[], &[]).contains(&"--dangerously-bypass-approvals-and-sandbox".to_string()));
    }

    #[test]
    fn codex_waits_longer_on_kontinue_tools() {
        let server = |name: &str| ResolvedMcp {
            spec: McpSpec { name: name.into(), command: Some("kode-mcp".into()), args: vec![], env: HashMap::new(), url: None },
            token: None,
        };
        let (args, _) = codex_mcp_overrides(&[server("kontinue"), server("other")]);
        assert!(args.contains(&format!("mcp_servers.kontinue.tool_timeout_sec={MCP_TOOL_TIMEOUT_SECS}")));
        assert!(!args.iter().any(|a| a.starts_with("mcp_servers.other.tool_timeout_sec")));
    }

    #[test]
    fn detects_claude_auto_permission_mode() {
        let new_help = "  --permission-mode <mode>              Permission mode to use for the session\n                                        (choices: \"acceptEdits\", \"auto\",\n                                        \"bypassPermissions\", \"manual\",\n                                        \"dontAsk\", \"plan\")\n  --plugin-dir <path>";
        let old_help = "  --permission-mode <mode>  Permission mode (choices: \"acceptEdits\", \"bypassPermissions\", \"default\", \"plan\")\n  --model <model> e.g. \"auto\"";
        assert!(help_lists_auto_mode(new_help));
        assert!(!help_lists_auto_mode(old_help));
        let req: CliRunRequest = serde_json::from_value(serde_json::json!({
            "provider": "claude", "root": "/tmp", "prompt": "hi", "sessionId": null, "model": null, "mode": "auto"
        }))
        .unwrap();
        assert!(claude_args(&req, &[], &[], ClaudeCan { auto_mode: true, ..ClaudeCan::default() }).windows(2).any(|w| w == ["--permission-mode", "auto"]));
        assert!(claude_args(&req, &[], &[], ClaudeCan::default()).windows(2).any(|w| w == ["--permission-mode", "acceptEdits"]));
        // What it is doing shows only where it can be asked for.
        assert!(takes_summaries("error: option '--thinking-display <display>' argument '?' is invalid. Allowed choices are summarized, omitted."));
        assert!(!takes_summaries("error: unknown option '--thinking-display'"));
        let shows = ClaudeCan { show_thinking: true, ..ClaudeCan::default() };
        assert!(claude_args(&req, &[], &[], shows).windows(2).any(|w| w == ["--thinking-display", "summarized"]));
        assert!(!claude_args(&req, &[], &[], ClaudeCan::default()).contains(&"--thinking-display".to_string()));
    }

    #[test]
    fn resumes_or_forks_a_session() {
        let request = |provider: &str, fork: bool| -> CliRunRequest {
            serde_json::from_value(serde_json::json!({
                "provider": provider, "root": "/tmp", "prompt": "hi",
                "sessionId": "abc", "model": null, "mode": "ask", "fork": fork
            }))
            .unwrap()
        };
        let claude = claude_args(&request("claude", true), &[], &[], ClaudeCan::default());
        let at = claude.iter().position(|a| a == "--resume").unwrap();
        assert_eq!(claude[at + 1], "abc");
        assert!(claude.contains(&"--fork-session".to_string()));
        assert!(!claude_args(&request("claude", false), &[], &[], ClaudeCan::default()).contains(&"--fork-session".to_string()));
        let codex = codex_args(&request("codex", true), &[], &[]);
        let at = codex.iter().position(|a| a == "fork").unwrap();
        assert_eq!(codex[at + 1], "abc");
        assert!(codex_args(&request("codex", false), &[], &[]).contains(&"resume".to_string()));
        // Pictures come after the session's id, and the prompt stays last.
        let shown = codex_args(&request("codex", false), &[], &["/tmp/a b.png".into()]);
        assert_eq!(shown[shown.len() - 4..], ["resume", "abc", "--image=/tmp/a b.png", "-"]);
    }

    #[test]
    fn pictures_reach_the_agent_as_pictures() {
        let images = ["data:image/png;base64,aGk=".to_string(), "data:text/plain;base64,aGk=".to_string()];
        let line: Value = serde_json::from_str(&claude_input("Look", &images, None)).unwrap();
        assert_eq!(line["message"]["content"], json!([{ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "aGk=" } }, { "type": "text", "text": "Look" }]));
        let files = PictureFiles::write(&images, 77);
        let path = files.0[0].clone();
        assert_eq!((files.0.len(), std::fs::read(&path).unwrap()), (1, b"hi".to_vec()));
        drop(files);
        assert!(!path.exists());
    }

    #[test]
    fn always_allow_rules_reach_claude_code() {
        let req: CliRunRequest = serde_json::from_value(serde_json::json!({
            "provider": "claude", "root": "/tmp/project", "prompt": "hi", "sessionId": null, "model": "m",
            "mode": "supervised", "allowCommands": ["bun test", "npm run build", "evil) Bash(*"]
        }))
        .unwrap();
        let args = claude_args(&req, &[], &[], ClaudeCan::default());
        let at = args.iter().position(|a| a == "--allowedTools").unwrap();
        assert_eq!(args[at + 1], "Bash(bun test:*),Bash(npm run build:*)");
    }

    #[test]
    fn effort_reaches_claude_code_and_codex() {
        let request = |provider: &str, effort: Option<&str>| -> CliRunRequest {
            serde_json::from_value(serde_json::json!({
                "provider": provider, "root": "/tmp/project", "prompt": "hi",
                "sessionId": null, "model": "m", "mode": "supervised", "effort": effort
            }))
            .unwrap()
        };
        let claude = claude_args(&request("claude", Some("xhigh")), &[], &[], ClaudeCan::default());
        let at = claude.iter().position(|a| a == "--effort").unwrap();
        assert_eq!(claude[at + 1], "xhigh");
        assert!(!claude_args(&request("claude", None), &[], &[], ClaudeCan::default()).contains(&"--effort".to_string()));
        // Codex has no "max": it gets its highest level.
        let codex = codex_args(&request("codex", Some("max")), &[], &[]);
        assert!(codex.contains(&"model_reasoning_effort=\"xhigh\"".to_string()));
        assert!(!codex_args(&request("codex", None), &[], &[]).contains(&"-c".to_string()));
        // Unknown values are dropped, not passed through.
        assert!(!claude_args(&request("claude", Some("--evil")), &[], &[], ClaudeCan::default()).contains(&"--effort".to_string()));
    }

    #[test]
    fn claude_reports_context_window_and_usage() {
        let mut parser = Parser::new(CliProvider::Claude, None);
        parser.handle(&json!({"type":"assistant","message":{"content":[],"usage":{"input_tokens":10,"cache_read_input_tokens":9000,"cache_creation_input_tokens":500,"output_tokens":490}}}));
        let out = parser.handle(&json!({"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":"s1","modelUsage":{"claude-opus-5-5":{"contextWindow":1000000},"claude-haiku-4-5":{"contextWindow":200000}}}));
        assert!(out.iter().any(|e| matches!(e, CliEvent::Usage { used: Some(10000), window: Some(1000000) })));
    }

    #[test]
    fn keeps_text_of_calls_that_were_not_streamed() {
        let mut parser = Parser::new(CliProvider::Claude, None);
        // Call 1 streams its text, then repeats it as a full message.
        parser.handle(&json!({"type":"stream_event","event":{"type":"message_start","message":{"id":"m1"}}}));
        parser.handle(&json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"First."}}}));
        parser.handle(&json!({"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"First."},{"type":"tool_use","id":"t1","name":"Bash","input":{}}]}}));
        // Call 2 arrives only as a full message (no deltas): its text is kept.
        parser.handle(&json!({"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"Second."}]}}));
        // A sub-agent's text is not part of the reply.
        parser.handle(&json!({"type":"assistant","parent_tool_use_id":"t1","message":{"id":"s1","content":[{"type":"text","text":"Sub-agent notes."}]}}));
        assert_eq!(parser.text, "First.\n\nSecond.");
    }

    #[test]
    fn subagent_steps_are_marked_with_their_task() {
        let mut parser = Parser::new(CliProvider::Claude, None);
        let out = parser.handle(&json!({"type":"assistant","parent_tool_use_id":"toolu_task","message":{"id":"s1","content":[{"type":"tool_use","id":"toolu_read","name":"Read","input":{}}]}}));
        assert!(out.iter().any(|e| matches!(e, CliEvent::ToolStart { id, .. } if id == "toolu_task:toolu_read")));
        let out = parser.handle(&json!({"type":"user","parent_tool_use_id":"toolu_task","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_read","content":"ok"}]}}));
        assert!(out.iter().any(|e| matches!(e, CliEvent::ToolEnd { id, .. } if id == "toolu_task:toolu_read")));
    }

    #[test]
    fn claude_context_is_reported_live_during_the_turn() {
        let mut parser = Parser::new(CliProvider::Claude, None);
        // Before the call streams, message_start already carries its prompt size.
        let start = parser.handle(&json!({"type":"stream_event","parent_tool_use_id":null,"event":{"type":"message_start","message":{"id":"m1","usage":{"input_tokens":5,"cache_read_input_tokens":600000,"cache_creation_input_tokens":1000,"output_tokens":1}}}}));
        assert!(start.iter().any(|e| matches!(e, CliEvent::Usage { used: Some(601006), window: None })));
        // A sub-agent's call never moves this chat's meter.
        let sub = parser.handle(&json!({"type":"stream_event","parent_tool_use_id":"toolu_9","event":{"type":"message_start","message":{"id":"m2","usage":{"input_tokens":90000}}}}));
        assert!(!sub.iter().any(|e| matches!(e, CliEvent::Usage { .. })));
        // The finished message updates it again with the reply included.
        let done = parser.handle(&json!({"type":"assistant","parent_tool_use_id":null,"message":{"id":"m1","content":[],"usage":{"input_tokens":5,"cache_read_input_tokens":600000,"cache_creation_input_tokens":1000,"output_tokens":2000}}}));
        assert!(done.iter().any(|e| matches!(e, CliEvent::Usage { used: Some(603005), window: None })));
    }

    #[test]
    fn subagent_usage_is_not_this_chats_context() {
        let mut parser = Parser::new(CliProvider::Claude, None);
        parser.handle(&json!({"type":"assistant","parent_tool_use_id":null,"message":{"content":[],"usage":{"input_tokens":12000,"output_tokens":300}}}));
        parser.handle(&json!({"type":"assistant","parent_tool_use_id":"toolu_1","message":{"content":[],"usage":{"input_tokens":90000,"output_tokens":800}}}));
        let out = parser.handle(&json!({"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":"s1"}));
        assert!(out.iter().any(|e| matches!(e, CliEvent::Usage { used: Some(12300), .. })));
    }

    #[test]
    fn acp_usage_update_is_forwarded() {
        let mut parser = Parser::new(CliProvider::Acp, None);
        let out = acp::map_update(&mut parser, &json!({"update":{"sessionUpdate":"usage_update","used":5300,"size":256000}}));
        assert!(out.iter().any(|e| matches!(e, CliEvent::Usage { used: Some(5300), window: Some(256000) })));
    }

    #[test]
    fn cursor_trusts_the_project_but_keeps_the_permission_mode() {
        let request = |mode: &str| -> CliRunRequest {
            serde_json::from_value(serde_json::json!({
                "provider": "cursor", "root": "/tmp/project", "prompt": "hi",
                "sessionId": null, "model": null, "mode": mode
            }))
            .unwrap()
        };
        let supervised = cursor_args(&request("supervised"));
        assert!(supervised.contains(&"--trust".to_string()));
        // Trusting the folder is not permission to run everything.
        assert!(!supervised.contains(&"--force".to_string()));
        assert!(cursor_args(&request("auto")).contains(&"--force".to_string()));
        // The prompt stays last, after `--`.
        assert_eq!(supervised[supervised.len() - 2], "--");
    }
    use std::sync::Arc;
    use super::*;

    #[test]
    fn reads_the_models_a_codex_account_has() {
        let models = parse_codex_models(&json!({ "data": [
            { "id": "gpt-6-luna", "model": "gpt-6-luna", "displayName": "GPT-6-Luna", "hidden": false,
              "supportedReasoningEfforts": [{ "reasoningEffort": "low" }, { "reasoningEffort": "max" }] },
            { "id": "internal", "model": "internal", "displayName": "Internal", "hidden": true },
            { "id": "o9" },
        ] }));
        let seen: Vec<_> = models.iter().map(|m| (m.id.as_str(), m.name.as_str(), m.efforts.len())).collect();
        assert_eq!(seen, [("gpt-6-luna", "GPT-6 Luna", 2), ("o9", "o9", 0)]);
        assert!(parse_codex_models(&Value::Null).is_empty());
    }

    #[test]
    fn only_the_plain_homebrew_cask_is_the_stable_channel() {
        assert!(on_stable_cask(Path::new("/usr/local/Caskroom/claude-code/2.1.352/claude")));
        assert!(!on_stable_cask(Path::new("/usr/local/Caskroom/claude-code@latest/2.1.358/claude")));
        assert!(!on_stable_cask(Path::new("/Users/me/.local/bin/claude")));
    }
    use serde_json::json;

    // Machine-dependent: run with `cargo test -- --ignored detects_installed`.
    #[test]
    #[ignore]
    fn detects_installed_clis() {
        let kinds = [("claude", CliProvider::Claude), ("codex", CliProvider::Codex), ("cursor", CliProvider::Cursor)];
        let config = CliConfig::default();
        let statuses = tauri::async_runtime::block_on(futures_util::future::join_all(
            kinds.map(|(id, kind)| detect(id.into(), kind, &config)),
        ));
        for status in &statuses {
            println!("{}", serde_json::to_string(status).unwrap());
        }
    }

    #[test]
    fn claude_stream_dedupes_text_and_tracks_session() {
        let mut p = Parser::new(CliProvider::Claude, None);
        let mut all = Vec::new();
        for e in [
            json!({"type":"system","subtype":"init","session_id":"s1","model":"m"}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hel"}}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"lo"}}}),
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"Hello"},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"a\nb"}]}}),
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Done"}}}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"Done","session_id":"s1"}),
        ] {
            all.extend(p.handle(&e));
        }
        assert_eq!(p.session_id.as_deref(), Some("s1"));
        assert_eq!(p.text, "Hello\n\nDone");
        assert!(p.error.is_none());
        assert!(all.iter().any(|e| matches!(e, CliEvent::ToolEnd { id, .. } if id == "t1")));
    }

    #[test]
    fn cursor_events_and_model_list() {
        let mut p = Parser::new(CliProvider::Cursor, None);
        let mut all = Vec::new();
        for e in [
            json!({"type":"system","subtype":"init","session_id":"c1","model":"auto"}),
            json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Looking"}]},"session_id":"c1"}),
            json!({"type":"tool_call","subtype":"started","call_id":"t1","tool_call":{"shellToolCall":{"args":{"command":"ls"}}}}),
            json!({"type":"tool_call","subtype":"completed","call_id":"t1","tool_call":{"shellToolCall":{"args":{"command":"ls"},"result":{"success":{"stdout":"a.txt"}}}}}),
            json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Done"}]},"session_id":"c1"}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"LookingDone","session_id":"c1"}),
        ] {
            all.extend(p.handle(&e));
        }
        assert_eq!(p.session_id.as_deref(), Some("c1"));
        assert_eq!(p.text, "Looking\n\nDone");
        assert!(all.iter().any(|e| matches!(e, CliEvent::ToolStart { name, .. } if name == "Bash")));
        assert!(all.iter().any(|e| matches!(e, CliEvent::ToolEnd { output, is_error: false, .. } if output == "a.txt")));

        let models = parse_cursor_models("Loading models…\nauto - Auto  (current)\nsonnet-4.5 - Claude 4.5 Sonnet\n");
        assert_eq!(models.len(), 2);
        assert_eq!(models[1].id, "sonnet-4.5");
        assert_eq!(models[0].name, "Auto");
        assert_eq!(strip_ansi("\u{1b}[2K\u{1b}[GNot logged in"), "Not logged in");
    }

    #[test]
    fn codex_events_map_to_text_tools_and_errors() {
        let mut p = Parser::new(CliProvider::Codex, None);
        for e in [
            json!({"type":"thread.started","thread_id":"th1"}),
            json!({"type":"item.started","item":{"id":"i1","type":"command_execution","command":"ls","status":"in_progress"}}),
            json!({"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"ls","aggregated_output":"x","exit_code":0,"status":"completed"}}),
            json!({"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"All good"}}),
        ] {
            p.handle(&e);
        }
        assert_eq!(p.session_id.as_deref(), Some("th1"));
        assert_eq!(p.text, "All good");
        p.handle(&json!({"type":"turn.failed","error":{"message":"boom"}}));
        assert_eq!(p.error.as_deref(), Some("boom"));
    }

    #[test]
    fn claude_rejected_rate_limit_keeps_reset_time() {
        let mut p = Parser::new(CliProvider::Claude, None);
        p.handle(&json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1794000000}}));
        assert_eq!(p.limit_resets_at, None);
        p.handle(&json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1794000000,"rateLimitType":"five_hour"}}));
        assert_eq!(p.limit_resets_at, Some(1_794_000_000_000));
    }

    #[test]
    fn mcp_configs_for_claude_and_codex() {
        let servers = vec![
            ResolvedMcp {
                spec: McpSpec {
                    name: "my files".into(),
                    command: Some("npx".into()),
                    args: vec!["-y".into(), "server".into()],
                    env: HashMap::from([("KEY".to_string(), "v\"1".to_string())]),
                    url: None,
                },
                token: None,
            },
            ResolvedMcp {
                spec: McpSpec { name: "vercel".into(), command: None, args: vec![], env: HashMap::new(), url: Some("https://mcp.vercel.com".into()) },
                token: Some("tok".into()),
            },
        ];
        let claude = claude_mcp_config(&servers);
        assert_eq!(claude["mcpServers"]["my_files"]["command"], "npx");
        assert_eq!(claude["mcpServers"]["vercel"]["headers"]["Authorization"], "Bearer tok");

        let (args, env) = codex_mcp_overrides(&servers);
        assert!(args.contains(&"mcp_servers.my_files.command=\"npx\"".to_string()));
        assert!(args.contains(&"mcp_servers.my_files.args=[\"-y\",\"server\"]".to_string()));
        assert!(args.contains(&"mcp_servers.my_files.env={\"KEY\"=\"v\\\"1\"}".to_string()));
        assert!(args.contains(&"mcp_servers.vercel.url=\"https://mcp.vercel.com\"".to_string()));
        assert_eq!(env, vec![("KONTINUE_MCP_TOKEN_1".to_string(), "tok".to_string())]);
    }

    /// Plays Claude Code: says something, then does what its scene says.
    #[cfg(unix)]
    async fn play(name: &str, scene: &str, stop: bool) -> (CliRunResult, std::time::Duration, std::path::PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("kontinue-stop-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let agent = dir.join("claude");
        let text = r#"{"type":"assistant","message":{"id":"m","content":[{"type":"text","text":"Working"}]}}"#;
        std::fs::write(&agent, format!("#!/bin/bash\ncase \"$*\" in *--version*) echo '2.1.0 (Claude Code)'; exit;; *stream-json*) ;; *) exit;; esac\ncd '{}'\necho $$ > pid\n{scene}\n", dir.display()).replace("SAY", &format!("echo '{text}'"))).unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o755)).unwrap();
        let request: CliRunRequest = serde_json::from_value(json!({
            "provider": "claude", "root": dir, "prompt": "Hello", "mode": "auto", "config": { "binaryPath": agent },
        }))
        .unwrap();
        let state = Arc::new(CliRunState::default());
        let number = state.new_run();
        let hear: OnEvent = {
            let state = state.clone();
            Arc::new(move |event| {
                if stop && matches!(event, CliEvent::Text { .. }) {
                    state.stop(number).unwrap();
                }
            })
        };
        let started = std::time::Instant::now();
        let ended = tokio::time::timeout(std::time::Duration::from_secs(25), run(&state, number, request, hear)).await.expect("the turn never ended").unwrap();
        (ended, started.elapsed(), dir)
    }

    #[cfg(unix)]
    fn pid(dir: &Path, name: &str) -> u32 {
        std::fs::read_to_string(dir.join(name)).unwrap().trim().parse().unwrap()
    }

    /// It ignores the polite request, and so does what it started in a group of
    /// its own, which also holds on to the output.
    #[cfg(unix)]
    #[tokio::test]
    async fn stop_ends_an_agent_that_does_not_listen() {
        let scene = "trap '' TERM\nset -m\n(trap '' TERM; while :; do sleep 0.2; done) &\necho $! > child\nSAY\nwhile :; do sleep 0.2; done";
        let (ended, took, dir) = play("deaf", scene, true).await;
        assert!(ended.stopped && ended.text == "Working" && ended.error.is_none());
        assert!(took.as_secs() < 8, "took {took:?}");
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        assert!(!crate::system::runs(pid(&dir, "pid")) && !crate::system::runs(pid(&dir, "child")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A dev server it left running doesn't keep the reply going.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_turn_is_over_when_its_agent_is() {
        let scene = "sleep 30 &\necho $! > child\nSAY\necho '{\"type\":\"result\",\"result\":\"Working\"}'";
        let (ended, took, dir) = play("server", scene, false).await;
        assert!(!ended.stopped && ended.text == "Working");
        assert!(took.as_secs() < 10, "took {took:?}");
        crate::system::end_trees(&[pid(&dir, "child")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn claude_gets_the_rules_as_its_own_instructions() {
        let request: CliRunRequest = serde_json::from_value(json!({ "provider": "claude", "root": "/p", "prompt": "Hi", "mode": "auto", "system": "Say it." })).unwrap();
        let args = claude_args(&request, &[], &[], ClaudeCan::default());
        let at = args.iter().position(|arg| arg == "--append-system-prompt").unwrap();
        assert_eq!(args[at + 1], "Say it.");
    }

}
