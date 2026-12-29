// Which Kontinue this build belongs to (set by build.rs).

use anyhow::{Context, Result};
use base64::Engine;

#[derive(Debug, Clone)]
pub struct Config {
    pub convex_url: String,
    pub web_url: String,
    /// Clerk's Frontend API for this app.
    pub clerk_url: String,
}

impl Config {
    pub fn load() -> Result<Self> {
        Ok(Self {
            convex_url: present(env!("KONTINUE_CONVEX_URL"), "Convex address")?,
            web_url: present(env!("KONTINUE_WEB_APP_URL"), "web address")?,
            clerk_url: clerk_url(env!("KONTINUE_CLERK_PUBLISHABLE_KEY"))?,
        })
    }
}

fn present(value: &str, what: &str) -> Result<String> {
    anyhow::ensure!(!value.is_empty(), "This build has no {what}.");
    Ok(value.to_string())
}

/// A publishable key is its instance's host name, encoded.
fn clerk_url(key: &str) -> Result<String> {
    let encoded = key.strip_prefix("pk_live_").or_else(|| key.strip_prefix("pk_test_")).context("This build has no Clerk key.")?;
    let engine = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new().with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );
    let host = String::from_utf8(engine.decode(encoded).context("The Clerk key is damaged.")?)?;
    let host = host.trim_end_matches('$');
    anyhow::ensure!(!host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')), "The Clerk key is damaged.");
    Ok(format!("https://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_publishable_key_names_its_clerk() {
        // "clerk.example.com$"
        let key = "pk_live_Y2xlcmsuZXhhbXBsZS5jb20k";
        assert_eq!(clerk_url(key).unwrap(), "https://clerk.example.com");
        assert!(clerk_url(&key.replacen('p', "s", 1)).is_err(), "a secret key is refused");
        assert!(clerk_url("pk_live_ZXZpbC5jb20vYT8k").is_err());
    }
}
