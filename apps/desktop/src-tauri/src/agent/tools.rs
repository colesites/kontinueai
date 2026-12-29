// The tools themselves: files, commands, background tasks and the web.

use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{json, Value};

use super::rules::{text, Args};
use super::text::{cut, head, html_to_text};
use super::Host;
use crate::bg_tasks;

/// Every built-in tool as the model sees it (OpenAI function shape).
static DEFINITIONS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let functions: Vec<Value> = serde_json::from_str(include_str!("tools.json")).expect("valid tools.json");
    functions.into_iter().map(|function| json!({ "type": "function", "function": function })).collect()
});

pub fn name_of(definition: &Value) -> &str {
    definition["function"]["name"].as_str().unwrap_or("")
}

/// The built-in tools for a mode. In Plan mode the model never even sees a
/// tool that changes something.
pub fn for_mode(mode: &str) -> Vec<Value> {
    let hidden = |name: &str| !super::rules::allowed_in(name, mode) || (mode == "plan" && name.contains("background"));
    DEFINITIONS.iter().filter(|tool| !hidden(name_of(tool))).cloned().collect()
}

fn required<'a>(args: &'a Args, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| format!("Missing or invalid \"{key}\" argument"))
}

fn optional(args: &Args, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Run a file, command or background tool in the project.
pub async fn run(host: &impl Host, name: &str, args: &Args, root: &str, chat: Option<&str>, mode: &str) -> Result<String, String> {
    // Full access may read anywhere on the computer, as its commands can.
    let anywhere = Some(mode == "full_access");
    let changed = |kind: &str| host.file_changed(root, text(args, "path"), kind);
    let chat = chat.map(str::to_string);
    match name {
        "read_file" => crate::kode_read_file(root.into(), required(args, "path")?.into(), anywhere),
        "list_dir" => {
            let entries = crate::kode_list_dir(root.into(), text(args, "path").into(), anywhere)?;
            let lines: Vec<String> =
                entries.iter().map(|entry| format!("{}{}", if entry.is_dir { "[dir] " } else { "      " }, entry.path)).collect();
            Ok(if lines.is_empty() { "(empty directory)".into() } else { lines.join("\n") })
        }
        "write_file" => {
            let path = required(args, "path")?;
            crate::kode_write_file(root.into(), path.into(), required(args, "content")?.into())?;
            changed("write");
            Ok(format!("Wrote {path}"))
        }
        "edit_file" => {
            let path = required(args, "path")?;
            let (old, new) = (required(args, "old_string")?, required(args, "new_string")?);
            let all = args.get("replace_all").and_then(Value::as_bool);
            crate::kode_edit_file(root.into(), path.into(), old.into(), new.into(), all)?;
            changed("write");
            Ok(format!("Edited {path}"))
        }
        "delete_file" => {
            let path = required(args, "path")?;
            crate::kode_delete_file(root.into(), path.into())?;
            changed("delete");
            Ok(format!("Deleted {path}"))
        }
        "run_command" => {
            let command = required(args, "command")?.to_string();
            let result = crate::kode_run_command(root.into(), command, optional(args, "cwd"), Some(crate::worktrees::env_vars(root))).await?;
            let code = result.exit_code.map_or("unknown".to_string(), |code| code.to_string());
            let mut out = format!("exit code: {code} ({})", if result.success { "success" } else { "failure" });
            for (label, stream) in [("stdout", &result.stdout), ("stderr", &result.stderr)] {
                if !stream.trim().is_empty() {
                    out.push_str(&format!("\n\n{label}:\n{}", stream.trim()));
                }
            }
            // Install logs are huge; the model needs the start.
            Ok(cut(out, 6_000))
        }
        "start_background_command" => {
            let command = required(args, "command")?.to_string();
            let env = Some(crate::worktrees::env_vars(root));
            let task = bg_tasks::kode_bg_start(root.into(), command, optional(args, "name"), chat.clone(), env).await?;
            // A moment for the first output, and the port it serves on.
            tokio::time::sleep(Duration::from_secs(3)).await;
            let latest = bg_tasks::kode_bg_list(chat).into_iter().find(|other| other.id() == task.id());
            let output = bg_tasks::kode_bg_output(task.id().into(), Some(3_000))?;
            let output = if output.trim().is_empty() { "(nothing yet)" } else { output.trim() };
            Ok(format!("Started in the background: {}\n\nFirst output:\n{output}", latest.unwrap_or(task).describe()))
        }
        "read_background_output" => {
            let output = bg_tasks::kode_bg_output(required(args, "id")?.into(), Some(8_000))?;
            Ok(if output.trim().is_empty() { "(no output yet)".into() } else { output.trim().into() })
        }
        "list_background_tasks" => {
            let lines: Vec<String> = bg_tasks::kode_bg_list(chat).iter().map(bg_tasks::TaskInfo::describe).collect();
            Ok(if lines.is_empty() { "No background tasks in this chat.".into() } else { lines.join("\n") })
        }
        "stop_background_command" => {
            let id = required(args, "id")?;
            bg_tasks::kode_bg_stop(id.into())?;
            Ok(format!("Stopped {id}."))
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

// ─── Web ────────────────────────────────────────────────────────────────────

const MAX_WEB_CHARS: usize = 8_000;
/// Pages with less text than this are usually drawn by JavaScript.
const MIN_PAGE_CHARS: usize = 200;

pub fn is_web(name: &str) -> bool {
    matches!(name, "web_search" | "deep_search" | "fetch_url")
}

pub async fn web(host: &impl Host, name: &str, args: &Args) -> Result<String, String> {
    if name == "fetch_url" {
        let url = text(args, "url").trim();
        if !url.to_lowercase().starts_with("http://") && !url.to_lowercase().starts_with("https://") {
            return Err("fetch_url needs a full http(s) URL.".into());
        }
        let page = cut(fetch_page(host, url).await?, MAX_WEB_CHARS);
        return Ok(if page.is_empty() { "(empty page)".into() } else { page });
    }
    let query = text(args, "query").trim();
    if query.is_empty() {
        return Err("Missing search query.".into());
    }
    let found = if name == "web_search" {
        let answer = post(host, "/api/kode/search", json!({ "query": query })).await?;
        let results = answer["results"].as_str().unwrap_or("");
        let sources = answer["sources"].as_array().map(Vec::as_slice).unwrap_or_default().iter().enumerate();
        let sources: Vec<String> = sources
            .map(|(i, s)| format!("[{}] {} — {}", i + 1, s["title"].as_str().unwrap_or(""), s["url"].as_str().unwrap_or("")))
            .collect();
        if results.is_empty() { String::new() } else { format!("{results}\n\nSources:\n{}", sources.join("\n")) }
    } else {
        let body = json!({ "query": head(query, 2_000), "mode": "deep", "operationId": operation_id() });
        post(host, "/api/research/search", body).await?["results"].as_str().unwrap_or("").to_string()
    };
    let max = if name == "web_search" { MAX_WEB_CHARS } else { MAX_WEB_CHARS * 2 };
    Ok(if found.is_empty() { "No results found.".into() } else { head(&found, max).to_string() })
}

async fn post(host: &impl Host, path: &str, body: Value) -> Result<Value, String> {
    let token = host.token(false).await.ok_or("Sign in to search the web.")?;
    crate::kontinue_api_post(path.into(), token, body).await
}

/// Read a page from this computer, or let our server do it when that fails.
async fn fetch_page(host: &impl Host, url: &str) -> Result<String, String> {
    let local = crate::kode_fetch_text(url.into()).await.map(|raw| html_to_text(&raw));
    if local.as_ref().is_ok_and(|page| page.len() >= MIN_PAGE_CHARS) || !is_public_url(url) {
        return local;
    }
    // No allowance left or no luck: what we have, or the first error, stands.
    let body = json!({ "urls": [url], "operationId": operation_id() });
    let answer = post(host, "/api/research/pages", body).await.unwrap_or_default();
    let page = answer["pages"][0]["text"].as_str().unwrap_or("");
    if page.len() > local.as_ref().map_or(0, String::len) { Ok(page.to_string()) } else { local }
}

/// One id per action, so a repeated request is never counted twice.
fn operation_id() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// Whether our server may read a page: never your own machine or network.
fn is_public_url(value: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(value) else { return false };
    let plain = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none();
    let Some(host) = url.host_str().map(str::to_lowercase) else { return false };
    let private = ["local", "localhost", "internal", "intranet", "lan", "home", "corp", "test", "example", "arpa"];
    let numeric = host.chars().all(|c| c.is_ascii_digit() || c == '.');
    plain && !numeric && !host.contains(':') && host.rsplit_once('.').is_some_and(|(_, last)| !private.contains(&last))
}

/// The text of an MCP result, and whether the server called it an error.
pub fn mcp_result(result: &Value) -> (String, bool) {
    let blocks = result["content"].as_array().map(Vec::as_slice).unwrap_or_default();
    let parts: Vec<String> = blocks
        .iter()
        .filter(|block| block.is_object())
        .map(|block| match (block["type"].as_str(), block["text"].as_str()) {
            (Some("text"), Some(text)) => text.to_string(),
            _ => block.to_string(),
        })
        .collect();
    let content = parts.join("\n");
    (if content.is_empty() { "(empty result)".into() } else { content }, result["isError"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_mode_only_offers_tools_that_look() {
        let names = |mode| for_mode(mode).iter().map(|tool| name_of(tool).to_string()).collect::<Vec<_>>();
        let plan = names("plan");
        assert!(plan.contains(&"read_file".into()) && plan.contains(&"web_search".into()) && plan.contains(&"ask_options".into()));
        assert!(!plan.iter().any(|name| name.contains("write") || name.contains("command") || name.contains("background")));
        assert_eq!(names("auto").len(), 17);
    }

    #[test]
    fn our_server_is_never_sent_to_private_addresses() {
        for url in ["https://example.com/a", "http://docs.rs"] {
            assert!(is_public_url(url), "{url}");
        }
        for url in ["http://localhost:3000", "http://127.0.0.1", "http://[::1]/", "https://a:b@x.com", "http://nas.local", "http://192.168.1.4", "http://0x7f.1/", "https://wiki.corp/page", "not a url", "file:///etc/passwd", "https://x.com:8443"] {
            assert!(!is_public_url(url), "{url}");
        }
    }

    #[test]
    fn mcp_results_become_text() {
        let result = json!({ "content": [{ "type": "text", "text": "a" }, { "type": "image" }], "isError": true });
        assert_eq!(mcp_result(&result), ("a\n{\"type\":\"image\"}".into(), true));
        assert_eq!(mcp_result(&json!({})), ("(empty result)".into(), false));
    }
}
