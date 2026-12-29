// Clerk's Frontend API the way its mobile SDKs use it: no cookies, a client
// token in the Authorization header that each answer may replace.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use base64::Engine;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use super::vault::Vault;

/// Ask for a new token this long before the old one ends.
const EARLY: u64 = 15;

/// The session is over, not just out of reach.
#[derive(Debug, thiserror::Error)]
#[error("Your session has ended. Sign in again.")]
pub struct SignedOut;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub email: String,
    pub name: String,
    pub image_url: String,
}

#[derive(Default)]
struct State {
    /// Clerk's client token: this is the sign-in.
    client: String,
    session: Option<String>,
    /// Short-lived tokens by template, with when they end.
    tokens: HashMap<&'static str, (String, u64)>,
}

pub struct Clerk {
    http: reqwest::Client,
    base: String,
    vault: Option<Vault>,
    state: Mutex<State>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// When a token ends. Its signature is the server's business.
fn ends(jwt: &str) -> Option<u64> {
    let body = jwt.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(body.trim_end_matches('=')).ok()?;
    serde_json::from_slice::<Value>(&bytes).ok()?["exp"].as_u64()
}

/// The session in use, and who it belongs to.
fn active(client: &Value) -> Option<(String, Profile)> {
    let last = client["last_active_session_id"].as_str();
    let live = || client["sessions"].as_array().into_iter().flatten().filter(|session| session["status"] == "active");
    let session = live().find(|session| session["id"].as_str() == last).or_else(|| live().next())?;
    let user = &session["user"];
    let text = |key: &str| user[key].as_str().unwrap_or_default().to_string();
    let emails = user["email_addresses"].as_array();
    let primary = emails.and_then(|all| all.iter().find(|email| email["id"] == user["primary_email_address_id"]).or(all.first()));
    let name = format!("{} {}", text("first_name"), text("last_name")).trim().to_string();
    let email = primary.and_then(|email| email["email_address"].as_str()).unwrap_or_default().to_string();
    let profile = Profile { id: text("id"), email, name, image_url: text("image_url") };
    Some((session["id"].as_str()?.to_string(), profile))
}

fn problem(status: StatusCode, body: &Value) -> anyhow::Error {
    let first = &body["errors"][0];
    let said = first["long_message"].as_str().or(first["message"].as_str());
    anyhow!("{}", said.map_or_else(|| format!("Sign-in failed ({status}). Try again."), str::to_string))
}

impl Clerk {
    pub fn new(http: reqwest::Client, base: &str) -> Self {
        Self { http, base: base.to_string(), vault: Some(Vault::new(base)), state: Default::default() }
    }

    /// Signed in already, and never near the keychain.
    #[cfg(test)]
    pub async fn for_tests(http: reqwest::Client, base: &str) -> Self {
        let state = State { client: "saved".into(), ..State::default() };
        Self { http, base: base.to_string(), vault: None, state: Mutex::new(state) }
    }

    async fn call(&self, state: &mut State, method: Method, path: &str, form: &[(&str, &str)]) -> Result<(StatusCode, Value)> {
        let mut request = self
            .http
            .request(method.clone(), format!("{}/v1{path}", self.base))
            .query(&[("_is_native", "1")])
            .header("authorization", &state.client)
            .timeout(Duration::from_secs(20));
        if method == Method::POST {
            request = request.form(form);
        }
        let answer = request.send().await.context("Kontinue's sign-in can't be reached. Check your connection.")?;
        let status = answer.status();
        let renewed = answer.headers().get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default().to_string();
        let body = answer.json().await.unwrap_or_default();
        if !renewed.is_empty() && renewed != state.client {
            state.client = renewed;
            self.save(&state.client).await;
        }
        Ok((status, body))
    }

    /// The keychain can show a prompt, so it never holds up the async threads.
    async fn save(&self, client: &str) {
        let Some(vault) = self.vault.clone() else { return };
        let client = client.to_string();
        let saved = tokio::task::spawn_blocking(move || vault.write(&client)).await;
        if let Ok(Err(error)) = saved {
            tracing::warn!(%error, "you will have to sign in again next time");
        }
    }

    /// Whether this computer has a sign-in, before asking Clerk about it.
    pub async fn load(&self) -> Result<bool> {
        let Some(vault) = self.vault.clone() else { return Ok(!self.state.lock().await.client.is_empty()) };
        let saved = tokio::task::spawn_blocking(move || vault.read()).await??;
        let mut state = self.state.lock().await;
        state.client = saved.unwrap_or_default();
        Ok(!state.client.is_empty())
    }

    /// Who is signed in; `SignedOut` when nobody is any more.
    pub async fn session(&self) -> Result<Profile> {
        let mut state = self.state.lock().await;
        self.find_session(&mut state).await
    }

    async fn find_session(&self, state: &mut State) -> Result<Profile> {
        if state.client.is_empty() {
            return Err(SignedOut.into());
        }
        let (status, body) = self.call(state, Method::GET, "/client", &[]).await?;
        if status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS {
            return Err(problem(status, &body));
        }
        let (session, profile) = active(&body["response"]).ok_or(SignedOut)?;
        state.session = Some(session);
        Ok(profile)
    }

    /// Trade the browser's single-use ticket for a session.
    pub async fn use_ticket(&self, ticket: &str) -> Result<Profile> {
        {
            let mut state = self.state.lock().await;
            *state = State::default();
            let (status, body) = self.call(&mut state, Method::POST, "/client/sign_ins", &[("strategy", "ticket"), ("ticket", ticket)]).await?;
            if !status.is_success() {
                return Err(problem(status, &body));
            }
            anyhow::ensure!(body["response"]["status"] == "complete", "Your account needs another step. Finish signing in on the web, then try again.");
        }
        self.session().await
    }

    /// A short-lived token: `""` for Kontinue's server, `"convex"` for the database.
    pub async fn token(&self, template: &'static str, fresh: bool) -> Result<String> {
        // Held while asking, so ten requests at once make one call.
        let mut state = self.state.lock().await;
        if let Some((token, _)) = state.tokens.get(template).filter(|(_, end)| !fresh && *end > now() + EARLY) {
            return Ok(token.clone());
        }
        // Opened offline: the session is only known once Clerk answers.
        if state.session.is_none() {
            self.find_session(&mut state).await?;
        }
        let session = state.session.clone().ok_or(SignedOut)?;
        let suffix = if template.is_empty() { String::new() } else { format!("/{template}") };
        let (status, body) = self.call(&mut state, Method::POST, &format!("/client/sessions/{session}/tokens{suffix}"), &[]).await?;
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND) {
            return Err(SignedOut.into());
        }
        let token = body["jwt"].as_str().ok_or_else(|| problem(status, &body))?.to_string();
        let end = ends(&token).unwrap_or_default();
        state.tokens.insert(template, (token.clone(), end));
        Ok(token)
    }

    /// Ends the session here even when Clerk can't be told.
    pub async fn sign_out(&self) {
        let mut state = self.state.lock().await;
        if let Some(session) = state.session.clone() {
            let ended = self.call(&mut state, Method::POST, &format!("/client/sessions/{session}/remove"), &[]).await;
            if let Err(error) = ended {
                tracing::warn!(%error, "Clerk wasn't told about the sign-out");
            }
        }
        *state = State::default();
        if let Some(vault) = self.vault.clone() {
            let _ = tokio::task::spawn_blocking(move || vault.clear()).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::Server;
    use serde_json::json;

    fn jwt(end: u64) -> String {
        let body = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json!({ "exp": end }).to_string());
        format!("h.{body}.s")
    }

    fn client() -> String {
        json!({ "response": { "last_active_session_id": "s2", "sessions": [
            { "id": "s1", "status": "ended", "user": {} },
            { "id": "s2", "status": "active", "user": { "id": "u", "first_name": "Amy", "last_name": null, "image_url": "",
              "primary_email_address_id": "e2", "email_addresses": [{ "id": "e1", "email_address": "old@x" }, { "id": "e2", "email_address": "amy@x" }] } },
        ] } })
        .to_string()
    }

    fn clerk(server: &Server) -> Clerk {
        Clerk { http: reqwest::Client::new(), base: server.url.clone(), vault: None, state: Default::default() }
    }

    #[tokio::test]
    async fn a_ticket_becomes_a_session_and_tokens_are_reused() {
        let done = json!({ "response": { "status": "complete" } }).to_string();
        let server = Server::start(vec![
            (200, "authorization: client-1", done),
            (200, "authorization: client-2", client()),
            (200, "", json!({ "jwt": jwt(now() + 60) }).to_string()),
            (200, "", json!({ "jwt": jwt(now() + 60) }).to_string()),
        ])
        .await;
        let clerk = clerk(&server);
        let profile = clerk.use_ticket("t&1").await.unwrap();
        assert_eq!((profile.name.as_str(), profile.email.as_str()), ("Amy", "amy@x"));
        clerk.token("convex", false).await.unwrap();
        clerk.token("convex", false).await.unwrap();
        clerk.token("convex", true).await.unwrap();
        let asked = server.requests();
        assert_eq!(asked.len(), 4);
        assert!(asked[0].starts_with("POST /v1/client/sign_ins?_is_native=1") && asked[0].contains("ticket=t%261"));
        assert!(asked[1].to_lowercase().contains("authorization: client-1"));
        assert!(asked[2].starts_with("POST /v1/client/sessions/s2/tokens/convex") && asked[2].to_lowercase().contains("authorization: client-2"));
    }

    #[tokio::test]
    async fn an_outage_is_not_a_sign_out() {
        let none = json!({ "response": null }).to_string();
        let server = Server::start(vec![(503, "", "{}".into()), (200, "", none)]).await;
        let clerk = clerk(&server);
        assert!(clerk.session().await.unwrap_err().is::<SignedOut>());
        clerk.state.lock().await.client = "saved".into();
        assert!(!clerk.session().await.unwrap_err().is::<SignedOut>());
        assert!(clerk.session().await.unwrap_err().is::<SignedOut>());
    }

    #[tokio::test]
    async fn a_used_ticket_says_why() {
        let server = Server::start(vec![(422, "", json!({ "errors": [{ "long_message": "This ticket was already used." }] }).to_string())]).await;
        assert_eq!(clerk(&server).use_ticket("t").await.unwrap_err().to_string(), "This ticket was already used.");
    }
}
