// Bringing in a chat someone shared from ChatGPT, Claude, Gemini and others.
// The server reads the page and fills the chat; its title says how far it is.

use anyhow::{Result, ensure};
use url::Url;

pub const STARTING: &str = "Importing conversation...";

pub fn check(raw: &str) -> Result<Url> {
    let text = raw.trim();
    ensure!(!text.is_empty(), "Paste a shared chat link.");
    // "chatgpt.com/share/…" copied without its beginning.
    let whole = if text.contains("://") { text.to_string() } else { format!("https://{text}") };
    let url = Url::parse(&whole).ok().filter(|url| url.host_str().is_some_and(|host| host.contains('.')));
    let Some(url) = url else { anyhow::bail!("That isn't a link.") };
    ensure!(matches!(url.scheme(), "https" | "http"), "Use an http(s) link.");
    Ok(url)
}

/// The same names the web app gives (packages/utils/src/url-safety.ts).
pub fn provider(url: &Url) -> &'static str {
    let host = url.host_str().unwrap_or_default().to_lowercase();
    let is = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    match () {
        _ if is("chat.openai.com") || is("chatgpt.com") => "chatgpt",
        _ if is("claude.ai") || is("anthropic.com") => "claude",
        _ if is("gemini.google") || is("gemini.google.com") || is("aistudio.google.com") => "gemini",
        _ if host == "g.co" && url.path().starts_with("/gemini") => "gemini",
        _ if is("t3chat.com") => "t3chat",
        _ if is("perplexity.ai") => "perplexity",
        _ if is("mistral.ai") => "mistral",
        _ => "unknown",
    }
}

/// "Importing 42% · Fetching shared page" → 42 and "Fetching shared page".
pub fn progress(title: &str) -> Option<(i32, String)> {
    if title == STARTING {
        return Some((2, "Starting".into()));
    }
    let (percent, stage) = title.strip_prefix("Importing ")?.split_once("% · ")?;
    Some((percent.parse().ok().filter(|percent| (0..=100).contains(percent))?, stage.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_checked_and_named() {
        let named = |link: &str| provider(&check(link).unwrap());
        assert_eq!(named(" https://chatgpt.com/share/1 "), "chatgpt");
        assert_eq!(named("claude.ai/share/1"), "claude");
        assert_eq!(named("https://g.co/gemini/share/1"), "gemini");
        assert_eq!(named("https://notchatgpt.com/share/1"), "unknown");
        for bad in ["", "hello there", "file:///etc/passwd", "ftp://a.com/x"] {
            assert!(check(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn progress_is_read_from_the_title() {
        assert_eq!(progress("Importing 42% · Fetching shared page"), Some((42, "Fetching shared page".into())));
        assert_eq!(progress(STARTING).unwrap().0, 2);
        assert_eq!(progress("Importing goods into Portugal"), None);
    }
}
