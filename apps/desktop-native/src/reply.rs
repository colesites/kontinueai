// One question and its reply, from sending to saved. It runs on its own, so
// you can read another chat while this one is being written.

use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::watch;

use crate::api::{Api, Ask, Found};
use crate::attachments::{self, Attachment};
use crate::backend::Data;
use crate::core::Event;
use crate::models::Model;
use crate::streaming::Piece;

const TITLE: usize = 50;
const PROMPT: &str = "You are Kontinue AI, an assistant in the Kontinue desktop app. Answer directly and accurately, in the language of the question. Use Markdown where it helps, and name the language of code blocks. When web results are given, rely on them and say which you used; never invent a source.";

pub struct Reply {
    pub run: u64,
    pub chat: Option<String>,
    /// The new message; None when an old one is answered again.
    pub text: Option<String>,
    pub attached: Vec<Attachment>,
    /// Take the chat back to here first: a message, and whether it goes too.
    pub rewind: Option<(String, bool)>,
    /// What was said before, ending with the question when `text` is None.
    pub history: Vec<(String, String)>,
    pub model: Model,
    pub web: bool,
    pub reasoning: bool,
    /// What the model should know about you.
    pub personal: String,
    pub data: Arc<dyn Data>,
    pub api: Api,
    pub tell: UnboundedSender<Event>,
    pub stop: watch::Receiver<bool>,
}

fn system(found: Option<&Found>, reasoning: bool, personal: &str) -> String {
    let mut prompt = PROMPT.to_string();
    if !reasoning {
        prompt.push_str(" Answer without showing your reasoning.");
    }
    if !personal.is_empty() {
        prompt.push_str("\n\n");
        prompt.push_str(personal);
    }
    if let Some(found) = found {
        prompt.push_str("\n\n");
        prompt.push_str(&found.context);
    }
    prompt
}

/// A chat is named after its first words.
pub fn title(text: &str) -> String {
    let start: String = text.chars().take(TITLE).collect();
    start.trim().to_string()
}

impl Reply {
    fn say(&self, event: Event) {
        let _ = self.tell.send(event);
    }

    /// Runs to the end, and always says that it ended.
    pub async fn run(mut self) {
        let mut chat = self.chat.clone();
        let unsent = self.prepare(&mut chat).await.err();
        if let Some(error) = unsent {
            // A chat made for a message that never arrived would stay empty.
            if let Some(made) = chat.filter(|_| self.chat.is_none()) {
                let _ = self.data.delete(&made).await;
            }
            return self.say(Event::Unsent(self.run, error));
        }
        let chat = chat.unwrap_or_default();
        self.answer(&chat).await;
        self.say(Event::Ended(self.run));
    }

    async fn prepare(&self, chat: &mut Option<String>) -> Result<()> {
        if let Some((message, inclusive)) = &self.rewind {
            self.data.rewind(message, *inclusive).await?;
        }
        if chat.is_none() {
            *chat = Some(self.data.new_chat(&title(self.text.as_deref().unwrap_or("New chat"))).await?);
        }
        let id = chat.as_deref().unwrap_or_default();
        if let Some(text) = &self.text {
            self.data.add_message(id, "user", &attachments::note(text, &self.attached), &self.model.id, None).await?;
        }
        self.say(Event::Began(self.run, id.to_string()));
        Ok(())
    }

    async fn search(&mut self, chat: &str, question: &str) -> Option<Found> {
        let status = if self.web { "Searching the web" } else { "" };
        self.say(Event::Status(self.run, status));
        let mut stop = self.stop.clone();
        let result = tokio::select! {
            result = self.api.search(question, self.web, chat) => result,
            _ = stop.wait_for(|stopped| *stopped) => return None,
        };
        self.say(Event::Status(self.run, ""));
        result.unwrap_or_else(|error| {
            // A search nobody asked for can fail quietly; the answer still comes.
            tracing::warn!(%error, "search failed");
            if self.web {
                self.say(Event::Notice(format!("Answered without the web. {error}")));
            }
            None
        })
    }

    async fn answer(&mut self, chat: &str) {
        let question = self.text.clone().or_else(|| self.history.last().map(|(_, text)| text.clone())).unwrap_or_default();
        let found = self.search(chat, &question).await;
        let mut messages = vec![json!({ "role": "system", "content": system(found.as_ref(), self.reasoning, &self.personal) })];
        let said = |role: &str, content: &str| -> Value { json!({ "role": role, "content": content }) };
        messages.extend(self.history.iter().map(|(role, content)| said(role, content)));
        messages.extend(self.text.iter().map(|text| json!({ "role": "user", "content": attachments::content(text, &self.attached) })));

        let ask = Ask { model: self.model.id.clone(), messages, reasoning: self.reasoning };
        let mut text = String::new();
        let mut stop = self.stop.clone();
        let (run, tell) = (self.run, self.tell.clone());
        let on_piece = |piece: &Piece| {
            let event = match piece {
                Piece::Text(more) => Event::Written(run, more.clone()),
                Piece::Reasoning(more) => Event::Thought(run, more.clone()),
                _ => return,
            };
            let _ = tell.send(event);
        };
        let result = tokio::select! {
            biased;
            _ = stop.wait_for(|stopped| *stopped) => None,
            result = self.api.chat(&ask, &mut text, on_piece) => Some(result),
        };
        let partial = text.trim().to_string();
        let content = match result {
            None => partial,
            Some(Ok(reply)) if reply.cut_off => format!("{}\n\n> The reply was cut off before it finished. Ask me to continue.", reply.text.trim()),
            Some(Ok(reply)) => reply.text,
            Some(Err(error)) => {
                let note = format!("> Couldn't finish the reply from {}: {error}", self.model.name);
                if partial.is_empty() { note } else { format!("{partial}\n\n{note}") }
            }
        };
        if content.is_empty() {
            return;
        }
        let sources = found.as_ref().map(|found| (found.kind.as_str(), found.sources.as_slice()));
        if let Err(error) = self.data.add_message(chat, "assistant", &content, &self.model.id, sources).await {
            self.say(Event::Unsaved(self.run, error));
        }
    }
}
