// Kontinue's web server: replies, search, models. It holds the provider keys
// and checks the plan; the app only sends your session token.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use futures_util::StreamExt;
use reqwest::{RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::auth::Clerk;
use crate::models::Catalogue;
use crate::streaming::{Piece, Reader};

/// A model that goes quiet this long isn't coming back.
const SILENCE: Duration = Duration::from_secs(120);

#[derive(Clone)]
pub struct Api {
    http: reqwest::Client,
    base: String,
    clerk: Arc<Clerk>,
}

/// Only what Kontinue's database keeps about a source.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// What a search found, for the model (`context`) and for you (`sources`).
#[derive(Debug, Clone, Deserialize)]
pub struct Found {
    pub kind: String,
    pub context: String,
    #[serde(default)]
    pub sources: Vec<Source>,
}

pub struct Ask {
    pub model: String,
    pub messages: Vec<Value>,
    pub reasoning: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    /// It stopped before the end.
    pub cut_off: bool,
}

/// One id per action, so a repeated request is never counted twice.
fn operation_id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

async fn problem(answer: Response) -> anyhow::Error {
    let status = answer.status();
    let body: Value = answer.json().await.unwrap_or_default();
    let said = [&body["error"]["message"], &body["message"], &body["error"]].into_iter().find_map(Value::as_str);
    match said {
        Some(said) => anyhow!("{said}"),
        None if status == StatusCode::NOT_FOUND => anyhow!("This version of Kontinue's server doesn't have that yet."),
        None => anyhow!("Kontinue's server answered with an error ({}). Try again.", status.as_u16()),
    }
}

impl Api {
    pub fn new(http: reqwest::Client, base: &str, clerk: Arc<Clerk>) -> Self {
        Self { http, base: base.to_string(), clerk }
    }

    /// Sends it signed in; once more with a new token if the first was refused.
    async fn send(&self, build: impl Fn(&reqwest::Client, &str) -> RequestBuilder) -> Result<Response> {
        let mut fresh = false;
        loop {
            let token = self.clerk.token("", fresh).await?;
            let request = build(&self.http, &self.base).bearer_auth(token).header("x-kontinue-surface", "desktop");
            let answer = request.send().await.context("Kontinue can't be reached. Check your connection.")?;
            if answer.status() == StatusCode::UNAUTHORIZED && !fresh {
                fresh = true;
                continue;
            }
            return if answer.status().is_success() { Ok(answer) } else { Err(problem(answer).await) };
        }
    }

    async fn post(&self, path: &str, body: &Value) -> Result<Value> {
        let answer = self.send(|http, base| http.post(format!("{base}{path}")).json(body).timeout(Duration::from_secs(70))).await?;
        answer.json().await.context("Kontinue's answer couldn't be read.")
    }

    pub async fn models(&self) -> Result<Catalogue> {
        let answer = self.send(|http, base| http.get(format!("{base}/api/desktop/models")).timeout(Duration::from_secs(20))).await?;
        answer.json().await.context("The model list couldn't be read.")
    }

    /// Has the server save your plan. Quiet: every reply does it as well.
    pub async fn sync_billing(&self) {
        if let Err(error) = self.post("/api/billing/sync", &json!({})).await {
            tracing::warn!(%error, "could not sync the plan");
        }
    }

    /// Without `forced` it only searches when the question needs something current.
    pub async fn search(&self, query: &str, forced: bool, chat: &str) -> Result<Option<Found>> {
        let query: String = query.chars().take(2_000).collect();
        let mode = if forced { "forced" } else { "auto" };
        let answer = self.post("/api/research/search", &json!({ "query": query, "mode": mode, "chatId": chat, "operationId": operation_id() })).await?;
        if answer["searched"] != true {
            return Ok(None);
        }
        Ok(Some(serde_json::from_value(answer).context("The search results couldn't be read.")?))
    }

    /// Starts a deep research report. The server puts it in the chat when it's done.
    pub async fn research(&self, question: &str, chat: &str) -> Result<()> {
        let query: String = question.chars().take(2_000).collect();
        self.post("/api/research/runs", &json!({ "query": query, "chatId": chat, "operationId": operation_id() })).await.map(drop)
    }

    /// Streams a reply. `text` holds what arrived, also when this ends in an error.
    pub async fn chat(&self, ask: &Ask, text: &mut String, mut on_piece: impl FnMut(&Piece)) -> Result<Reply> {
        let body = json!({
            "kontinue": { "modelId": ask.model },
            "model": ask.model,
            "messages": ask.messages,
            "stream": true,
            "reasoning": { "enabled": ask.reasoning },
        });
        let answer = self.send(|http, base| http.post(format!("{base}/api/desktop/chat")).json(&body)).await?;
        let mut stream = answer.bytes_stream();
        let mut reader = Reader::default();
        let (mut ended, mut cut_off) = (false, false);
        loop {
            let next = tokio::time::timeout(SILENCE, stream.next()).await.map_err(|_| anyhow!("The model stopped answering."))?;
            let bytes = match next {
                None => break,
                Some(Ok(bytes)) => bytes,
                Some(Err(_)) if !text.is_empty() => break,
                Some(Err(error)) => return Err(error).context("The connection was lost."),
            };
            for piece in reader.read(&bytes) {
                match &piece {
                    Piece::Text(more) => text.push_str(more),
                    Piece::Error(said) => return Err(anyhow!("{said}")),
                    Piece::End { cut_off: short } => {
                        ended = true;
                        cut_off |= short;
                    }
                    Piece::Reasoning(_) => {}
                }
                on_piece(&piece);
            }
        }
        anyhow::ensure!(!text.trim().is_empty(), "The model sent an empty reply. Try again, or pick another model.");
        Ok(Reply { text: text.clone(), cut_off: cut_off || !ended })
    }
}
