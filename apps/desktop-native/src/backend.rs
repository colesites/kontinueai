// Your account's data in Convex, live: a change on the web shows here as it
// happens, and the other way round.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use convex::{AuthenticationToken, ConvexClient, FunctionResult, Value};
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tokio::task::JoinHandle;

use crate::api::Source;
use crate::auth::{Clerk, Profile};
use crate::personal::Personal;
use crate::tasks::Task;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    #[serde(rename = "_id")]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub pinned_at: Option<f64>,
    #[serde(default)]
    pub last_message_at: Option<f64>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub updated_at: f64,
    #[serde(default)]
    pub created_at: Option<f64>,
    /// Where it was brought in from; null for one of your own.
    #[serde(default)]
    pub import_source: Json,
}

impl Chat {
    /// Nothing was ever said in it.
    pub fn unused(&self) -> bool { self.import_source.is_null() && self.created_at.is_some() && self.created_at == self.last_message_at }

    pub fn pinned(&self) -> bool {
        self.pinned_at.is_some_and(|at| at > 0.0)
    }

    pub fn active_at(&self) -> f64 {
        self.last_message_at.unwrap_or(self.updated_at)
    }
}

/// A group of chats.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(rename = "_id")]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// A deep research report that isn't in the chat yet.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Research {
    #[serde(rename = "_id")]
    pub id: String,
    pub query: String,
    pub status: String,
    #[serde(default)]
    pub searches: f64,
}

impl Research {
    pub fn running(&self) -> bool {
        matches!(self.status.as_str(), "queued" | "running")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Allowance {
    pub used: f64,
    pub limit: f64,
}

/// This month's use, counted by the server.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub configured: bool,
    pub searches: Allowance,
    pub credits: Allowance,
    pub capabilities: Vec<Capability>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Capability {
    pub id: String,
    pub disabled: bool,
    pub included: bool,
    pub remaining: f64,
}

impl Usage {
    /// Deep research: what its menu line says, and why it can't be used. None when it is off for everyone.
    pub fn research(&self) -> Option<(String, &'static str)> {
        let reports = self.capabilities.iter().find(|one| one.id == "agent" && !one.disabled).filter(|_| self.configured)?;
        Some(match reports.included {
            false => ("Upgrade".into(), "Deep research isn't in your plan. Upgrade to use it."),
            true if reports.remaining > 0.0 => (format!("{} left", reports.remaining), ""),
            true => ("0 left".into(), "You've used this month's deep research reports."),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct About {
    #[serde(default)]
    pub sources: Option<Vec<Source>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    #[serde(rename = "_id")]
    pub id: String,
    pub role: String,
    pub content: String,
    #[serde(rename = "_creationTime", default)]
    pub at: f64,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub metadata: Option<About>,
}

impl Message {
    pub fn sources(&self) -> &[Source] {
        self.metadata.as_ref().and_then(|about| about.sources.as_deref()).unwrap_or_default()
    }
}

pub type Args = BTreeMap<String, Value>;

pub fn args<const N: usize>(fields: [(&str, Value); N]) -> Args {
    fields.into_iter().map(|(key, value)| (key.to_string(), value)).collect()
}

pub fn to_convex(value: serde_json::Value) -> Value {
    use serde_json::Value as Json;
    match value {
        Json::Null => Value::Null,
        Json::Bool(yes) => yes.into(),
        // Convex numbers are floats; whole numbers have a type of their own.
        Json::Number(n) => n.as_f64().unwrap_or_default().into(),
        Json::String(text) => text.into(),
        Json::Array(items) => Value::Array(items.into_iter().map(to_convex).collect()),
        Json::Object(fields) => Value::Object(fields.into_iter().map(|(key, value)| (key, to_convex(value))).collect()),
    }
}

/// What it answered, or the message it was refused with.
fn answer(result: FunctionResult) -> Result<serde_json::Value> {
    match result {
        FunctionResult::Value(value) => Ok(value.export()),
        FunctionResult::ErrorMessage(said) => Err(anyhow!("{}", plain(&said))),
        FunctionResult::ConvexError(error) => {
            let data = error.data.export();
            Err(anyhow!("{}", data["message"].as_str().or(data.as_str()).unwrap_or("Kontinue couldn't do that.")))
        }
    }
}

/// "[Request ID: …] Server Error\nUncaught Error: Not authenticated\n at …" → "Not authenticated"
fn plain(said: &str) -> String {
    let line = said.lines().find_map(|line| line.split_once("Error: ").map(|(_, text)| text));
    line.unwrap_or("Kontinue couldn't do that. Try again.").trim().to_string()
}

type Json = serde_json::Value;
pub type Heard = Box<dyn Fn(Result<Json>) + Send>;

/// What the app asks of the database. Tests use a pretend one.
pub trait Data: Send + Sync {
    /// Calls `heard` with every version of a query's answer, until aborted.
    fn follow(&self, query: &'static str, args: Args, heard: Heard) -> JoinHandle<()>;
    fn change(&self, mutation: &'static str, args: Args) -> BoxFuture<'static, Result<Json>>;
    /// Work that reaches other services; it can take minutes.
    fn act(&self, action: &'static str, args: Args) -> BoxFuture<'static, Result<Json>>;
}

pub struct Backend {
    client: ConvexClient,
}

impl Backend {
    pub async fn connect(url: &str, clerk: Arc<Clerk>) -> Result<Arc<dyn Data>> {
        let mut client = ConvexClient::new(url).await?;
        client
            .set_auth_callback(Some(Box::new(move |fresh| {
                let clerk = clerk.clone();
                Box::pin(async move { Ok(AuthenticationToken::User(clerk.token("convex", fresh).await?)) })
            })))
            .await;
        Ok(Arc::new(Self { client }))
    }
}

impl Data for Backend {
    fn follow(&self, query: &'static str, args: Args, heard: Heard) -> JoinHandle<()> {
        let mut client = self.client.clone();
        // Settings asks from the window's thread, which has no runtime of its own.
        tauri::async_runtime::spawn(async move {
            let mut versions = match client.subscribe(query, args).await {
                Ok(versions) => versions,
                Err(error) => return heard(Err(error)),
            };
            while let Some(version) = versions.next().await {
                heard(answer(version));
            }
        })
    }

    fn change(&self, mutation: &'static str, args: Args) -> BoxFuture<'static, Result<Json>> {
        let mut client = self.client.clone();
        Box::pin(async move { answer(client.mutation(mutation, args).await?) })
    }

    fn act(&self, action: &'static str, args: Args) -> BoxFuture<'static, Result<Json>> {
        let mut client = self.client.clone();
        Box::pin(async move { answer(client.action(action, args).await?) })
    }
}

pub fn text(value: &str) -> Value {
    value.to_string().into()
}

impl dyn Data {
    pub async fn sync_user(&self, profile: &Profile) -> Result<()> {
        let mut fields = args([("email", text(&profile.email))]);
        for (key, value) in [("name", &profile.name), ("imageUrl", &profile.image_url)] {
            if !value.is_empty() {
                fields.insert(key.into(), text(value));
            }
        }
        self.change("users:getOrCreateUser", fields).await.map(drop)
    }

    pub async fn new_chat(&self, title: &str) -> Result<String> {
        self.create_chat(title, Vec::new(), None).await
    }

    /// `from` is where an imported chat was shared, and by whom.
    pub async fn create_chat(&self, title: &str, messages: Vec<(String, String)>, from: Option<(&str, &str)>) -> Result<String> {
        let messages = messages.iter().map(|(role, content)| Value::Object(args([("role", text(role)), ("content", text(content))]))).collect();
        let (provider, method) = from.map_or(("manual", "manual"), |(provider, _)| (provider, "automatic"));
        let mut fields = args([("title", text(title)), ("provider", text(provider)), ("importMethod", text(method)), ("messages", Value::Array(messages))]);
        if let Some((_, url)) = from {
            fields.insert("sourceUrl".into(), text(url));
        }
        let id = self.change("chats:createChat", fields).await?;
        id.as_str().map(str::to_string).ok_or_else(|| anyhow!("The chat couldn't be created."))
    }

    pub async fn add_message(&self, chat: &str, role: &str, content: &str, model: &str, found: Option<(&str, &[Source])>) -> Result<()> {
        let mut fields = args([("chatId", text(chat)), ("role", text(role)), ("content", text(content)), ("model", text(model))]);
        if let Some((kind, sources)) = found.filter(|(_, sources)| !sources.is_empty()) {
            fields.insert("sources".into(), to_convex(serde_json::to_value(sources)?));
            fields.insert("research".into(), text(kind));
        }
        self.change("messages:addMessage", fields).await.map(drop)
    }

    /// Takes back everything after a message, and the message too when `inclusive`.
    pub async fn rewind(&self, message: &str, inclusive: bool) -> Result<()> {
        self.change("messages:deleteMessagesAfter", args([("messageId", text(message)), ("inclusive", inclusive.into())])).await.map(drop)
    }

    pub async fn rename(&self, chat: &str, title: &str) -> Result<()> {
        self.change("chats:updateChatTitle", args([("chatId", text(chat)), ("title", text(title))])).await.map(drop)
    }

    pub async fn pin(&self, chat: &str, pinned: bool) -> Result<()> {
        self.change("chats:toggleChatPin", args([("chatId", text(chat)), ("pinned", pinned.into())])).await.map(drop)
    }

    pub async fn archive(&self, chat: &str, archived: bool) -> Result<()> {
        self.change("chats:setChatArchived", args([("chatId", text(chat)), ("archived", archived.into())])).await.map(drop)
    }

    pub async fn cancel_research(&self, run: &str) -> Result<()> {
        self.change("webResearchRuns:cancel", args([("runId", text(run))])).await.map(drop)
    }

    /// Reads a shared chat into `chat`. The chat itself says how it went.
    pub async fn import(&self, chat: &str, url: &str) {
        let error = match self.act("firecrawl:importIntoChat", args([("chatId", text(chat)), ("url", text(url))])).await {
            Ok(_) => return,
            Err(error) => error.to_string(),
        };
        tracing::warn!(error, "an import failed");
        let _ = self.change("chats:appendImportFailureMessageToChat", args([("chatId", text(chat)), ("errorMessage", text(&error))])).await;
    }

    pub async fn file_chat(&self, chat: &str, project: Option<&str>) -> Result<()> {
        self.change("projects:assignChatToProject", args([("chatId", text(chat)), ("projectId", project.map_or(Value::Null, text))])).await.map(drop)
    }

    /// Makes a project, or changes the one with this id.
    pub async fn save_project(&self, id: &str, name: &str, description: &str) -> Result<()> {
        let mut fields = args([("name", text(name)), ("description", text(description))]);
        if id.is_empty() {
            return self.change("projects:createProject", fields).await.map(drop);
        }
        fields.insert("projectId".into(), text(id));
        self.change("projects:updateProject", fields).await.map(drop)
    }

    /// Its chats stay, outside any project.
    pub async fn delete_project(&self, id: &str) -> Result<()> {
        self.change("projects:deleteProject", args([("projectId", text(id))])).await.map(drop)
    }

    pub async fn add_task(&self, task: &Task) -> Result<()> {
        let Value::Object(fields) = to_convex(serde_json::to_value(task)?) else { return Ok(()) };
        self.change("tasks:createTask", fields).await.map(drop)
    }

    /// `changes` holds the fields to change; null empties one.
    pub async fn change_task(&self, id: &str, changes: Json) -> Result<()> {
        let Value::Object(mut fields) = to_convex(changes) else { return Ok(()) };
        fields.insert("taskId".into(), text(id));
        self.change("tasks:updateTask", fields).await.map(drop)
    }

    pub async fn toggle_task(&self, id: &str) -> Result<()> {
        self.change("tasks:toggleTaskComplete", args([("taskId", text(id))])).await.map(drop)
    }

    pub async fn delete_task(&self, id: &str) -> Result<()> {
        self.change("tasks:deleteTask", args([("taskId", text(id))])).await.map(drop)
    }

    pub async fn save_personal(&self, personal: &Personal) -> Result<()> {
        self.change("users:setPersonalization", args([("personalization", to_convex(serde_json::to_value(personal)?))])).await.map(drop)
    }

    pub async fn add_memory(&self, content: &str) -> Result<()> {
        let fields = args([("type", text("preference")), ("content", text(content)), ("savedBy", text("user"))]);
        let answer = self.act("memoryWorkers:createManualMemory", fields).await?;
        anyhow::ensure!(answer["skippedForQuota"].as_bool() != Some(true), "Memory is full. Forget some memories in Settings, Personalization.");
        Ok(())
    }

    /// What an agent learnt; `project` is the folder it is about.
    pub async fn remember(&self, content: &str, project: Option<&str>) -> Result<()> {
        let content = crate::personal::tidy(content);
        anyhow::ensure!(!content.is_empty(), "Nothing to save.");
        let mut fields = args([("type", text(if project.is_some() { "project" } else { "preference" })), ("content", text(&content)), ("savedBy", text("kode"))]);
        fields.extend(project.map(|root| ("scope".to_string(), text(root))));
        let answer = self.act("memoryWorkers:createManualMemory", fields).await?;
        anyhow::ensure!(answer["skippedForQuota"].as_bool() != Some(true), "Memory is full. Forget some memories in Settings, Personalization.");
        Ok(())
    }

    /// Emptying a memory forgets it.
    pub async fn change_memory(&self, id: &str, content: &str) -> Result<()> {
        if content.is_empty() {
            return self.change("memories:deleteMemory", args([("memoryId", text(id))])).await.map(drop);
        }
        self.act("memoryWorkers:updateManualMemory", args([("memoryId", text(id)), ("content", text(content))])).await.map(drop)
    }

    /// All of them, or those about one project.
    pub async fn forget_memories(&self, project: Option<&str>) -> Result<()> {
        // The server deletes a few hundred at a time.
        while self.change("memories:forgetMemories", project.map(|project| ("scope".to_string(), text(project))).into_iter().collect()).await?["more"].as_bool() == Some(true) {}
        Ok(())
    }

    pub async fn delete(&self, chat: &str) -> Result<()> {
        self.change("chats:deleteChat", args([("chatId", text(chat))])).await.map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deep_research_says_how_many_reports_are_left() {
        let usage = |agent: serde_json::Value| serde_json::from_value::<Usage>(json!({ "configured": true, "searches": { "used": 1.0, "limit": 2.0 }, "capabilities": [{ "id": "lite", "included": true, "remaining": 9.0 }, agent] })).unwrap().research();
        assert_eq!(usage(json!({ "id": "agent", "included": true, "remaining": 3.0 })), Some(("3 left".into(), "")));
        assert_eq!(usage(json!({ "id": "agent", "included": true, "remaining": 0.0 })).unwrap().0, "0 left");
        assert_eq!(usage(json!({ "id": "agent", "included": false, "remaining": 0.0 })).unwrap().0, "Upgrade");
        assert_eq!(usage(json!({ "id": "agent", "included": true, "disabled": true, "remaining": 3.0 })), None);
        assert_eq!(Usage::default().research(), None);
    }

    #[test]
    fn errors_are_said_plainly() {
        assert_eq!(plain("[Request ID: 1] Server Error\nUncaught Error: Not authenticated\n    at handler"), "Not authenticated");
        assert_eq!(plain("[Request ID: 1] Server Error"), "Kontinue couldn't do that. Try again.");
    }

    #[test]
    fn sources_go_out_with_only_what_the_database_takes() {
        let found: Source = serde_json::from_value(json!({ "title": "T", "url": "u", "score": 0.5 })).unwrap();
        assert_eq!(to_convex(serde_json::to_value(found).unwrap()).export(), json!({ "title": "T", "url": "u" }));
    }

    #[test]
    fn chats_from_the_database_read() {
        let chat: Chat = serde_json::from_value(json!({ "_id": "c", "_creationTime": 1.0, "title": "T", "archived": false, "updatedAt": 5.0, "createdAt": 1.0, "source": {} })).unwrap();
        assert!(!chat.pinned() && chat.active_at() == 5.0);
    }

    /// Needs the network: `cargo test -- --ignored`. Signed out, so it reads nothing.
    #[tokio::test]
    #[ignore = "talks to the real database"]
    async fn the_real_database_answers() {
        let url = crate::config::Config::load().unwrap().convex_url;
        let clerk = Arc::new(Clerk::new(reqwest::Client::new(), "https://clerk.invalid"));
        let data = Backend::connect(&url, clerk).await.unwrap();
        let (tell, mut heard) = tokio::sync::mpsc::unbounded_channel();
        let _follow = data.follow("users:getCurrentUser", args([]), Box::new(move |answer| drop(tell.send(answer))));
        let first = tokio::time::timeout(std::time::Duration::from_secs(30), heard.recv()).await.expect("no answer in time").unwrap();
        assert!(first.unwrap().is_null());
        assert_eq!(data.pin("not-a-chat", true).await.unwrap_err().to_string().is_empty(), false);
    }
}
