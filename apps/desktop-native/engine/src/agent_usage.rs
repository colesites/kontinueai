// Plan usage of the coding agents Kode runs (Settings → Usage → Your own plans).
//
// Asked live from each CLI, without using any of the plan:
// - Claude Code: `claude -p /usage` is a local command (no model turn). It
//   refreshes the cache in <config>/.claude.json (`cachedUsageUtilization`),
//   which is then read for the structured numbers.
// - Codex: `codex app-server` answers `account/read` and
//   `account/rateLimits/read`.
// When a CLI can't be reached, the last numbers it saved are shown instead
// (Claude's cache, or the `rate_limits` snapshot in Codex session logs).
// - Cursor (only when turned on in the app): cursor.com is asked with the
//   sign-in the Cursor app saved on this Mac. That is what its own dashboard
//   uses; it isn't a documented API, so any change there just hides the number.
//   The sign-in is read when asked for, sent only to cursor.com, never stored.
// Gemini keeps no usage locally; its dashboard has it.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageAccount {
    /// Provider instance id and label, as in Settings → Providers.
    pub id: String,
    pub label: String,
    /// "claude", "codex", "cursor" or "opencode".
    pub kind: String,
    /// The account's own config folder (CLAUDE_CONFIG_DIR / CODEX_HOME), if any.
    pub home_dir: String,
    /// Binary path override from Settings → Providers ("" = find on PATH).
    #[serde(default)]
    pub binary_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageLimit {
    /// "5-hour session", "Weekly · all models", "Weekly · Fable", …
    pub label: String,
    pub percent: f64,
    /// Unix ms.
    pub resets_at: Option<i64>,
}

/// What an agent used lately, for agents that keep count but have no limit.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Spent {
    /// 0 is today, 7 the last 7 days.
    pub days: u32,
    pub messages: u64,
    pub tokens: u64,
    pub cost: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage {
    pub id: String,
    pub label: String,
    pub kind: String,
    /// "pro", "plus", "free", … when the CLI says.
    pub plan: Option<String>,
    /// Signed-in account, so two accounts of the same CLI can be told apart.
    pub email: Option<String>,
    /// True when the numbers came straight from the CLI just now.
    pub live: bool,
    pub limits: Vec<UsageLimit>,
    pub spent: Vec<Spent>,
    /// When the CLI last recorded these numbers (Unix ms).
    pub as_of: Option<i64>,
    /// Why there is nothing to show, when there isn't.
    pub note: Option<String>,
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn expand(path: &str) -> PathBuf {
    let home = home();
    if path == "~" {
        PathBuf::from(home)
    } else if let Some(rest) = path.strip_prefix("~/") {
        Path::new(&home).join(rest)
    } else {
        PathBuf::from(path)
    }
}

/// "2026-11-11T16:40:00.0135+00:00" or "…Z" → Unix ms.
fn parse_rfc3339(text: &str) -> Option<i64> {
    let (date, rest) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let (clock, offset_secs) = if let Some(c) = rest.strip_suffix('Z') {
        (c, 0)
    } else {
        let at = rest.rfind(['+', '-'])?;
        let (c, off) = rest.split_at(at);
        let sign = if off.starts_with('-') { -1 } else { 1 };
        let mut parts = off[1..].split(':').map(|p| p.parse::<i64>().ok());
        let (oh, om) = (parts.next()??, parts.next().flatten().unwrap_or(0));
        (c, sign * (oh * 3600 + om * 60))
    };
    let mut t = clock.split(':');
    let (h, min) = (t.next()?.parse::<i64>().ok()?, t.next()?.parse::<i64>().ok()?);
    let sec_f: f64 = t.next().unwrap_or("0").parse().ok()?;
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let yy = if m <= 2 { y - 1 } else { y };
    let era = if yy >= 0 { yy } else { yy - 399 } / 400;
    let yoe = yy - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + min * 60 - offset_secs;
    Some(secs * 1000 + (sec_f * 1000.0).round() as i64)
}

fn iso_ms(value: &Value) -> Option<i64> {
    parse_rfc3339(value.as_str()?)
}

fn claude_usage(account: &UsageAccount) -> AgentUsage {
    let mut out = AgentUsage {
        id: account.id.clone(),
        label: account.label.clone(),
        kind: "claude".into(),
        plan: None,
        email: None,
        live: false,
        limits: Vec::new(), spent: Vec::new(),
        as_of: None,
        note: None,
    };
    // Claude Code keeps .claude.json inside CLAUDE_CONFIG_DIR when it is set.
    let config_dir = claude_config_dir(account);
    let file = match &config_dir {
        Some(dir) => dir.join(".claude.json"),
        None => Path::new(&home()).join(".claude.json"),
    };
    let Some(json) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else {
        out.note = Some("Claude Code hasn't been set up on this computer yet.".into());
        return out;
    };
    out.email = json.pointer("/oauthAccount/emailAddress").and_then(Value::as_str).map(str::to_string);
    let Some(cache) = json.get("cachedUsageUtilization") else {
        out.note = Some("No plan usage yet. Claude Code saves it after you use it with a Claude plan.".into());
        return out;
    };
    out.as_of = cache.get("fetchedAtMs").and_then(Value::as_i64);
    if let Some(utilization) = cache.get("utilization") {
        read_claude_limits(&mut out, utilization);
    }
    if out.limits.is_empty() {
        out.note = Some("No plan limits recorded.".into());
    }
    out
}

/// The body of `GET /api/oauth/usage` (Claude Code caches the same object in
/// `cachedUsageUtilization.utilization`).
fn read_claude_limits(out: &mut AgentUsage, utilization: &Value) {
    out.limits.clear();
    let limits = utilization.get("limits").and_then(Value::as_array).cloned().unwrap_or_default();
    for limit in &limits {
        let Some(percent) = limit.get("percent").and_then(Value::as_f64) else { continue };
        let kind = limit.get("kind").and_then(Value::as_str).unwrap_or("");
        let scope = limit.pointer("/scope/model/display_name").and_then(Value::as_str);
        let label = match (kind, scope) {
            ("session", _) => "5-hour session".to_string(),
            ("weekly_all", _) => "Weekly · all models".to_string(),
            (_, Some(model)) => format!("Weekly · {model}"),
            (other, None) => other.replace('_', " "),
        };
        out.limits.push(UsageLimit { label, percent, resets_at: limit.get("resets_at").and_then(iso_ms) });
    }
    // Older answers have only five_hour / seven_day (+ per-model weeks).
    if out.limits.is_empty() {
        for (key, label) in [
            ("five_hour", "5-hour session"),
            ("seven_day", "Weekly · all models"),
            ("seven_day_opus", "Weekly · Opus"),
            ("seven_day_sonnet", "Weekly · Sonnet"),
        ] {
            if let Some(entry) = utilization.get(key).filter(|e| e.is_object()) {
                if let Some(percent) = entry.get("utilization").and_then(Value::as_f64) {
                    out.limits.push(UsageLimit { label: label.into(), percent, resets_at: entry.get("resets_at").and_then(iso_ms) });
                }
            }
        }
    }
}

/// Claude Code's config folder for this account, if not the default ~/.claude.
fn claude_config_dir(account: &UsageAccount) -> Option<PathBuf> {
    if !account.home_dir.trim().is_empty() {
        Some(expand(account.home_dir.trim()))
    } else {
        crate::cli_agents::login_var("CLAUDE_CONFIG_DIR").map(|d| expand(&d))
    }
}

/// The OAuth access token Claude Code signed in with: `.credentials.json` in
/// the config folder (Linux, Windows, some setups), else the macOS Keychain
/// item Claude Code writes ("Claude Code-credentials", plus "-<sha256 of the
/// config folder, 8 hex>" when CLAUDE_CONFIG_DIR is set). macOS asks once
/// before Kontinue can read that item. None when signed out or expired.
fn claude_access_token(config_dir: Option<&Path>) -> Option<String> {
    let default_dir = Path::new(&home()).join(".claude");
    let dir = config_dir.unwrap_or(&default_dir);
    let from_json = |text: &str| -> Option<String> {
        let json: Value = serde_json::from_str(text).ok()?;
        let oauth = json.get("claudeAiOauth")?;
        if let Some(expires) = oauth.get("expiresAt").and_then(Value::as_i64) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
            if expires <= now {
                return None;
            }
        }
        oauth.get("accessToken").and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string)
    };
    if let Ok(text) = std::fs::read_to_string(dir.join(".credentials.json")) {
        if let Some(token) = from_json(&text) {
            return Some(token);
        }
    }
    #[cfg(target_os = "macos")]
    {
        use sha2::{Digest, Sha256};
        let service = match config_dir {
            Some(dir) => {
                let hash = Sha256::digest(dir.to_string_lossy().as_bytes());
                let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
                format!("Claude Code-credentials-{}", &hex[..8])
            }
            None => "Claude Code-credentials".to_string(),
        };
        let user = std::env::var("USER").unwrap_or_else(|_| "claude-code-user".into());
        if let Ok(text) = keyring::Entry::new(&service, &user).and_then(|e| e.get_password()) {
            return from_json(&text);
        }
    }
    None
}

/// Plan usage straight from Anthropic, the same request Claude Code's own
/// /usage screen makes. Uses none of the plan.
async fn claude_usage_api(token: &str) -> Option<Value> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(12)).build().ok()?;
    let response = client
        .get("https://api.anthropic.com/api/oauth/usage")
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .header("content-type", "application/json")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json::<Value>().await.ok()
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn window_label(minutes: i64) -> String {
    match minutes {
        300 => "5-hour window".into(),
        10_080 => "Weekly".into(),
        43_200 => "Monthly".into(),
        m if m % 1440 == 0 => format!("{}-day window", m / 1440),
        m if m % 60 == 0 => format!("{}-hour window", m / 60),
        m => format!("{m}-minute window"),
    }
}

/// Newest session logs first (sessions/YYYY/MM/DD/*.jsonl), at most `max`.
fn newest_sessions(root: &Path, max: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let sorted_dirs = |dir: &Path| -> Vec<PathBuf> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        entries.reverse();
        entries
    };
    for year in sorted_dirs(root).into_iter().filter(|p| p.is_dir()) {
        for month in sorted_dirs(&year).into_iter().filter(|p| p.is_dir()) {
            for day in sorted_dirs(&month).into_iter().filter(|p| p.is_dir()) {
                let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&day)
                    .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect::<Vec<_>>())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
                    .collect();
                files.sort_by(|a, b| b.0.cmp(&a.0));
                for (_, file) in files {
                    out.push(file);
                    if out.len() >= max {
                        return out;
                    }
                }
            }
        }
    }
    out
}

fn codex_usage(account: &UsageAccount) -> AgentUsage {
    let mut out = AgentUsage {
        id: account.id.clone(),
        label: account.label.clone(),
        kind: "codex".into(),
        plan: None,
        email: None,
        live: false,
        limits: Vec::new(), spent: Vec::new(),
        as_of: None,
        note: None,
    };
    let root = if !account.home_dir.trim().is_empty() {
        expand(account.home_dir.trim())
    } else {
        crate::cli_agents::login_var("CODEX_HOME").map(|d| expand(&d)).unwrap_or_else(|| Path::new(&home()).join(".codex"))
    };
    // The newest snapshot is in the newest session that has one.
    for file in newest_sessions(&root.join("sessions"), 20) {
        let Ok(handle) = std::fs::File::open(&file) else { continue };
        let mut latest: Option<Value> = None;
        for line in BufReader::new(handle).lines().map_while(Result::ok) {
            if line.contains("\"rate_limits\":{") {
                latest = serde_json::from_str::<Value>(&line).ok();
            }
        }
        let Some(event) = latest else { continue };
        let Some(limits) = event.pointer("/payload/rate_limits") else { continue };
        out.as_of = event.get("timestamp").and_then(iso_ms);
        out.plan = limits.get("plan_type").and_then(Value::as_str).map(str::to_string);
        for key in ["primary", "secondary"] {
            let Some(window) = limits.get(key).filter(|w| w.is_object()) else { continue };
            let Some(percent) = window.get("used_percent").and_then(Value::as_f64) else { continue };
            let minutes = window.get("window_minutes").and_then(Value::as_i64).unwrap_or(0);
            out.limits.push(UsageLimit {
                label: window_label(minutes),
                percent,
                resets_at: window.get("resets_at").and_then(Value::as_i64).map(|s| s * 1000),
            });
        }
        break;
    }
    if out.limits.is_empty() {
        out.note = Some("No plan usage yet. Codex records it when you use it signed in with ChatGPT.".into());
    }
    out
}

fn account_command(account: &UsageAccount, default_binary: &str, home_var: &str) -> tokio::process::Command {
    let binary = if account.binary_path.trim().is_empty() { default_binary } else { account.binary_path.trim() };
    let mut cmd = crate::system::async_command(crate::cli_agents::program_path(&expand(binary).to_string_lossy()));
    cmd.env("PATH", crate::cli_agents::login_path());
    for name in ["CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
        if let Some(value) = crate::cli_agents::login_var(name) {
            cmd.env(name, value);
        }
    }
    if !account.home_dir.trim().is_empty() {
        cmd.env(home_var, expand(account.home_dir.trim()));
    }
    cmd.current_dir(std::env::temp_dir())
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    cmd
}

/// Older Claude Code: `claude -p /usage` was a local command (no model turn)
/// that refreshed the cache. Since 2.1.3xx it prints session cost instead and
/// leaves the cache alone, so the API answer above comes first.
async fn refresh_claude(account: &UsageAccount) {
    let mut cmd = account_command(account, "claude", "CLAUDE_CONFIG_DIR");
    cmd.args(["-p", "/usage", "--output-format", "json", "--no-session-persistence"]);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output()).await;
}

async fn claude_live(account: &UsageAccount) -> AgentUsage {
    let config_dir = claude_config_dir(account);
    let token = {
        let dir = config_dir.clone();
        tokio::task::spawn_blocking(move || claude_access_token(dir.as_deref())).await.ok().flatten()
    };
    if let Some(token) = token {
        if let Some(body) = claude_usage_api(&token).await {
            // Email (and the setup check) still come from .claude.json.
            let mut usage = claude_usage(account);
            read_claude_limits(&mut usage, &body);
            if !usage.limits.is_empty() {
                usage.note = None;
                usage.live = true;
                usage.as_of = Some(now_ms());
                return usage;
            }
        }
    }
    let before = claude_usage(account).as_of;
    refresh_claude(account).await;
    let mut usage = claude_usage(account);
    // Live only if the cache really was rewritten just now; otherwise these
    // are the last saved numbers and the card says how old they are.
    let fresh = usage.as_of.is_some_and(|at| now_ms() - at < 5 * 60_000) && usage.as_of != before;
    usage.live = fresh && !usage.limits.is_empty();
    usage
}

/// Ask `codex app-server` for the account and its rate limits.
async fn codex_live(account: &UsageAccount) -> Option<(Option<String>, Value)> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut cmd = account_command(account, "codex", "CODEX_HOME");
    cmd.arg("app-server").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"kontinue-kode","title":"Kontinue Kode","version":"1"},"capabilities":null}}"#,
        r#"{"jsonrpc":"2.0","method":"initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"account/read","params":{"refreshToken":false}}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"account/rateLimits/read"}"#,
    ];
    for request in requests {
        stdin.write_all(format!("{request}\n").as_bytes()).await.ok()?;
    }
    stdin.flush().await.ok()?;
    let mut lines = BufReader::new(stdout).lines();
    let mut email = None;
    let read = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
            match message.get("id").and_then(Value::as_i64) {
                Some(2) => email = message.pointer("/result/account/email").and_then(Value::as_str).map(str::to_string),
                Some(3) => return message.get("result").cloned(),
                _ => {}
            }
        }
        None
    };
    let result = tokio::time::timeout(std::time::Duration::from_secs(20), read).await.ok().flatten();
    let _ = child.start_kill();
    Some((email, result?))
}

async fn codex_usage_live(account: &UsageAccount) -> AgentUsage {
    let Some((email, result)) = codex_live(account).await else {
        return codex_usage(account);
    };
    let mut out = AgentUsage {
        id: account.id.clone(),
        label: account.label.clone(),
        kind: "codex".into(),
        plan: None,
        email,
        live: true,
        limits: Vec::new(), spent: Vec::new(),
        as_of: Some(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)),
        note: None,
    };
    let limits = result.get("rateLimits").cloned().unwrap_or(Value::Null);
    out.plan = limits.get("planType").and_then(Value::as_str).map(str::to_string);
    for key in ["primary", "secondary"] {
        let Some(window) = limits.get(key).filter(|w| w.is_object()) else { continue };
        let Some(percent) = window.get("usedPercent").and_then(Value::as_f64) else { continue };
        let minutes = window.get("windowDurationMins").and_then(Value::as_i64).unwrap_or(0);
        out.limits.push(UsageLimit {
            label: window_label(minutes),
            percent,
            resets_at: window.get("resetsAt").and_then(Value::as_i64).map(|s| s * 1000),
        });
    }
    if out.limits.is_empty() {
        out.note = Some(if out.email.is_none() {
            "Codex isn't signed in with ChatGPT, so there are no plan limits.".into()
        } else {
            "Codex didn't report any plan limits.".into()
        });
    }
    out
}

/// `cursorAuth/accessToken` in the Cursor app's own settings database.
fn cursor_access_token() -> Option<String> {
    let db = crate::kode_import::more::cursor_user_dir(Path::new(&home())).join("globalStorage/state.vscdb");
    if !db.is_file() {
        return None;
    }
    let rows = crate::kode_import::more::sqlite_rows(&db, "SELECT CAST(value AS TEXT) AS value FROM ItemTable WHERE key = 'cursorAuth/accessToken'");
    let token = rows.first()?.get("value")?.as_str()?.trim().trim_matches('"').to_string();
    (!token.is_empty()).then_some(token)
}

/// The dashboard's session cookie: "<user id>::<token>". The user id is in the
/// token itself ("sub": "auth0|user_…").
fn cursor_cookie(token: &str) -> Option<String> {
    use base64::Engine;
    let payload = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: Value = serde_json::from_slice(&bytes).ok()?;
    let user = claims.get("sub")?.as_str()?.rsplit('|').next()?.to_string();
    let plain = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if !plain(&user) || !plain(token) {
        return None;
    }
    Some(format!("WorkosCursorSessionToken={user}%3A%3A{token}"))
}

fn read_cursor_summary(out: &mut AgentUsage, body: &Value) {
    out.plan = body.get("membershipType").and_then(Value::as_str).map(str::to_string);
    let resets_at = body.get("billingCycleEnd").and_then(iso_ms);
    let individual = body.get("individualUsage").unwrap_or(&Value::Null);
    let percent = |usage: &Value, field: &str| {
        usage.get(field).and_then(Value::as_f64).or_else(|| {
            let used = usage.get("used").and_then(Value::as_f64)?;
            let limit = usage.get("limit").and_then(Value::as_f64).filter(|limit| *limit > 0.0)?;
            Some(used / limit * 100.0)
        })
    };
    if let Some(plan) = individual.get("plan").filter(|p| p.is_object()) {
        if let Some(percent) = percent(plan, "totalPercentUsed") {
            out.limits.push(UsageLimit { label: "Included this month".into(), percent, resets_at });
        }
    }
    if let Some(extra) = individual.get("onDemand").filter(|o| o.get("enabled").and_then(Value::as_bool) == Some(true)) {
        if let Some(percent) = percent(extra, "percentUsed") {
            out.limits.push(UsageLimit { label: "On-demand".into(), percent, resets_at });
        }
    }
}

async fn cursor_live(account: &UsageAccount) -> AgentUsage {
    let mut out = AgentUsage {
        id: account.id.clone(),
        label: account.label.clone(),
        kind: "cursor".into(),
        plan: None,
        email: None,
        live: false,
        limits: Vec::new(), spent: Vec::new(),
        as_of: None,
        note: None,
    };
    let cookie = tokio::task::spawn_blocking(|| cursor_access_token().as_deref().and_then(cursor_cookie)).await.ok().flatten();
    let Some(cookie) = cookie else {
        out.note = Some("Sign in to the Cursor app on this computer to see its usage here.".into());
        return out;
    };
    let ask = async {
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(12)).build().ok()?;
        let response = client
            .get("https://cursor.com/api/usage-summary")
            .header("cookie", cookie)
            .header("accept", "application/json")
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        response.json::<Value>().await.ok()
    };
    if let Some(body) = ask.await {
        read_cursor_summary(&mut out, &body);
    }
    if out.limits.is_empty() {
        out.note = Some("Cursor didn't report any usage. Open the Cursor app once to refresh its sign-in.".into());
    } else {
        out.live = true;
        out.as_of = Some(now_ms());
    }
    out
}

fn read_opencode_stats(days: u32, body: &Value) -> Option<Spent> {
    let tokens = body.get("tokens")?;
    let count = |value: Option<&Value>| value.and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as u64;
    Some(Spent {
        days,
        messages: count(body.get("prompts")),
        // Text it only read again from the cache would drown out the rest.
        tokens: ["input", "output", "reasoning"].iter().map(|key| count(tokens.get(key))).sum(),
        cost: body.get("cost").and_then(Value::as_f64).unwrap_or(0.0).max(0.0),
    })
}

/// OpenCode works with whichever providers you set up in it, so there is no
/// plan to be a percentage of. Its own statistics cover all its sessions here.
async fn opencode_live(account: &UsageAccount) -> AgentUsage {
    let ask = |days: u32| async move {
        let mut cmd = account_command(account, "opencode", "XDG_DATA_HOME");
        cmd.args(["stats", "--json", "--days", &days.to_string()]);
        let out = tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await.ok()?.ok()?;
        read_opencode_stats(days, &serde_json::from_slice(&out.stdout).ok()?)
    };
    let (today, week, month) = futures_util::future::join3(ask(0), ask(7), ask(30)).await;
    AgentUsage {
        id: account.id.clone(),
        label: account.label.clone(),
        kind: account.kind.clone(),
        plan: None,
        email: None,
        live: true,
        limits: Vec::new(),
        spent: [today, week, month].into_iter().flatten().collect(),
        as_of: Some(now_ms()),
        note: None,
    }
}

#[tauri::command]
pub async fn settings_agent_usage(accounts: Vec<UsageAccount>) -> Vec<AgentUsage> {
    // Every account at once; each CLI answers in a second or two.
    let jobs = accounts.iter().map(|account| async move {
        match account.kind.as_str() {
            "claude" => Some(claude_live(account).await),
            "codex" => Some(codex_usage_live(account).await),
            "cursor" => Some(cursor_live(account).await),
            "opencode" => Some(opencode_live(account).await),
            _ => None,
        }
    });
    futures_util::future::join_all(jobs).await.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_timestamps() {
        assert_eq!(super::parse_rfc3339("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(super::parse_rfc3339("2026-11-07T07:53:18.315Z"), Some(1_794_037_998_315));
        assert_eq!(super::parse_rfc3339("2026-11-11T16:40:00+00:00"), super::parse_rfc3339("2026-11-11T17:40:00+01:00"));
    }

    #[test]
    fn builds_cursor_cookie_from_token() {
        use base64::Engine;
        let part = |text: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(text);
        let token = format!("{}.{}.sig", part("{}"), part(r#"{"sub":"auth0|user_01ABC"}"#));
        assert_eq!(super::cursor_cookie(&token), Some(format!("WorkosCursorSessionToken=user_01ABC%3A%3A{token}")));
        // Nothing that could add another header or cookie gets through.
        assert_eq!(super::cursor_cookie(&format!("{token};x=1")), None);
        assert_eq!(super::cursor_cookie("not a token"), None);
    }

    #[test]
    fn reads_cursor_usage_summary() {
        let read = |body: serde_json::Value| {
            let mut out = super::AgentUsage {
                id: "cursor".into(), label: "Cursor".into(), kind: "cursor".into(), plan: None, email: None,
                live: false, limits: Vec::new(), spent: Vec::new(), as_of: None, note: None,
            };
            super::read_cursor_summary(&mut out, &body);
            out
        };
        let usage = read(serde_json::json!({
            "billingCycleEnd": "1970-01-02T00:00:00Z",
            "membershipType": "pro",
            "individualUsage": { "plan": { "used": 140, "limit": 2000 }, "onDemand": { "enabled": false, "used": 0, "limit": null } }
        }));
        assert_eq!(usage.plan.as_deref(), Some("pro"));
        assert_eq!(usage.limits.len(), 1);
        assert!((usage.limits[0].percent - 7.0).abs() < 1e-9);
        assert_eq!(usage.limits[0].resets_at, Some(86_400_000));
        let direct = read(serde_json::json!({ "individualUsage": { "plan": { "totalPercentUsed": 41.5, "used": 1, "limit": 0 } } }));
        assert_eq!(direct.limits[0].percent, 41.5);
        assert!(read(serde_json::json!({ "error": "not_authenticated" })).limits.is_empty());
    }

    #[test]
    fn reads_opencode_stats() {
        let body = serde_json::json!({ "prompts": 12, "sessions": 3, "cost": 0.5, "tokens": { "input": 1000, "output": 200, "reasoning": 30, "cache": { "read": 900000, "write": 0 } } });
        assert_eq!(super::read_opencode_stats(7, &body), Some(super::Spent { days: 7, messages: 12, tokens: 1230, cost: 0.5 }));
        // An older OpenCode prints a table instead.
        assert_eq!(super::read_opencode_stats(7, &serde_json::json!({ "error": "x" })), None);
    }

    /// Leaves Claude out: reading its sign-in makes macOS ask the person at the
    /// computer. Reads this Mac's real data: `cargo test --lib agent_usage -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn reads_local_agent_usage() {
        let accounts = ["opencode"]
            .iter()
            .map(|kind| super::UsageAccount {
                id: kind.to_string(),
                label: kind.to_string(),
                kind: kind.to_string(),
                home_dir: String::new(),
                binary_path: String::new(),
            })
            .collect();
        for usage in super::settings_agent_usage(accounts).await {
            println!("{}", serde_json::to_string(&usage).unwrap());
        }
    }
}
