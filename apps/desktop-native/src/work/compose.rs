// What a message is made of beyond its text: commands and skills, other
// threads as context, and the commands the app runs itself.

use std::sync::Arc;

use engine::cli_agents::CliProvider;
use engine::device::settings;

use super::handoff::{self, Said};
use super::models::{self, agent_model};
use super::turns::Prompt;
use super::{Event, Page, Work, once};
use crate::attachments::Attachment;
use crate::backend::{args, text};
use crate::composer::slash::{self, Entry, Guide};
use crate::when;

/// Read again when the list opens after this long.
const FRESH: f64 = 5_000.0;

/// What `/` turns into in a folder, and how the list shows it.
pub(super) struct Known { at: f64, pub guides: Arc<Vec<Guide>>, entries: Arc<Vec<Entry>> }

impl Known {
    pub fn new(guides: Vec<Guide>) -> Self {
        let entries = Arc::new(slash::entries(&guides, &models::accounts(&settings::read())));
        Self { at: when::now(), guides: Arc::new(guides), entries }
    }
}

impl Work {
    /// What `/` offers in a thread; the built-in ones until the rest is read.
    pub(super) fn slash(&self, key: &str) -> Arc<Vec<Entry>> {
        let known = self.guides.get(&self.root(key).unwrap_or_default());
        known.map_or_else(|| Arc::new(slash::entries(&[], &models::accounts(&settings::read()))), |known| known.entries.clone())
    }

    pub(super) fn read_guides(&mut self, key: &str) {
        let Some(agents) = self.agents.clone() else { return };
        let root = self.root(key);
        let id = root.clone().unwrap_or_default();
        if self.guides.get(&id).is_some_and(|known| when::now() - known.at < FRESH) { return }
        let tell = self.tell.clone();
        tokio::spawn(async move {
            let _ = tell.send(Event::Guides(id, agents.guides(root).await));
        });
    }

    /// Another thread's story, as a file with the message.
    pub(super) fn add_context(&mut self, key: String, chat: String) {
        let Some(data) = self.data.clone().filter(|_| chat != key) else { return };
        let (tell, title) = (self.tell.clone(), self.title(&chat));
        let names: Vec<(String, String)> = self.choices.iter().map(|choice| (choice.id.clone(), choice.name.clone())).collect();
        tokio::spawn(async move {
            let read = async {
                let page = Page { messages: serde_json::from_value(once(&data, "kode:getMessages", args([("chatId", text(&chat))])).await?)?, has_more: false };
                let name = |id: &str| names.iter().find(|(known, _)| known == id).map_or_else(|| models::bare_name(id).to_string(), |(_, name)| name.clone());
                let said: Vec<Said> = page.messages.iter().filter(|one| one.role != "system" && !one.content.trim().is_empty())
                    .map(|one| Said { yours: one.yours(), text: one.content.clone(), model: if one.model().is_empty() { String::new() } else { name(one.model()) } }).collect();
                let todos = page.messages.iter().rfind(|one| !one.todos().is_empty()).map(|one| one.todos().to_vec()).unwrap_or_default();
                anyhow::ensure!(!said.is_empty(), "There is nothing in that chat yet.");
                Ok(Attachment::words(format!("Context from \"{title}\".md"), handoff::background(&title, &said, todos)))
            };
            let _ = tell.send(Event::Attached(key, vec![read.await]));
        });
    }

    /// `/switch` and `/triage` are for the app, not for a model. Gives the
    /// prompt back when it is neither.
    pub(super) fn for_the_app(&mut self, key: &str, prompt: Prompt) -> Option<Prompt> {
        let Some((name, rest)) = slash::leading(prompt.text.trim()) else { return Some(prompt) };
        if name == "switch" || name.starts_with("switch-") {
            let words = name.strip_prefix("switch-").unwrap_or(rest).to_string();
            self.switch(key, &words);
            return None;
        }
        if name != "triage" { return Some(prompt) }
        let problem = rest.to_string();
        let Some(model) = self.triage_model(key) else {
            self.notice("Triage runs on Claude Code or Codex. Turn one on in Settings, Agents and sign in, then try /triage again.");
            return None;
        };
        let (Some(agents), tell, root, key) = (self.agents.clone(), self.tell.clone(), self.root(key), key.to_string()) else { return None };
        tokio::spawn(async move {
            let report = agents.triage(root).await;
            let prompt = Box::new(Prompt { text: slash::triage(&problem, &report), ..prompt });
            let _ = tell.send(Event::Triage { key, prompt, model });
        });
        None
    }

    /// The thread's own model when it is Claude Code's or Codex's, else the
    /// first of Claude Code, else of Codex. One that is signed in but off is
    /// turned on for it.
    fn triage_model(&mut self, key: &str) -> Option<String> {
        let pick = |work: &Self| {
            let providers = settings::read().providers();
            let runs = |id: &str, kind: CliProvider| agent_model(id).is_some_and(|(agent, _)| providers.iter().any(|one| one.id == agent && one.kind == kind));
            let now = work.model_id(key);
            if (runs(&now, CliProvider::Claude) || runs(&now, CliProvider::Codex)) && work.choices.iter().any(|one| one.id == now) { return Some(now) }
            [CliProvider::Claude, CliProvider::Codex].into_iter().find_map(|kind| work.choices.iter().find(|one| runs(&one.id, kind)).map(|one| one.id.clone()))
        };
        if let Some(found) = pick(self) { return Some(found) }
        let (id, label) = models::ready_but_off(&settings::read(), &self.providers)?;
        models::turn_on(&id);
        self.settings();
        let found = pick(self)?;
        self.notice(format!("Turned on {label} in Settings, Agents to run triage."));
        Some(found)
    }

    /// `/switch [account]`: this thread's next messages run on another of your
    /// accounts with the same agent.
    fn switch(&mut self, key: &str, words: &str) {
        let settings = settings::read();
        let groups = models::account_groups(&settings);
        let model = self.model_id(key);
        let now = agent_model(&model).map(|(agent, name)| (agent.to_string(), name.to_string()));
        let mine = now.as_ref().and_then(|(agent, _)| groups.iter().find(|group| group.accounts.iter().any(|one| one.0 == *agent)));
        let named = || groups.iter().find(|group| !words.trim().is_empty() && slash::account(&group.accounts, "", words).is_some());
        let Some(group) = mine.or_else(named) else {
            return self.notice(if groups.is_empty() {
                "There is only one account per provider. Add another in Settings, Agents, then use /switch.".to_string()
            } else {
                format!("Pick a model from {} first, or name the account: /switch-<account>.", groups.iter().map(|group| group.agent.as_str()).collect::<Vec<_>>().join(" or "))
            });
        };
        let from = now.as_ref().map(|(agent, _)| agent.clone()).unwrap_or_default();
        let Some((id, label)) = slash::account(&group.accounts, &from, words).cloned() else {
            let all: Vec<&str> = group.accounts.iter().map(|(_, label)| label.as_str()).collect();
            return self.notice(format!("No account matches \"{words}\". Accounts: {}.", all.join(", ")));
        };
        models::activate(&settings, &id);
        self.settings();
        if let Some((_, name)) = &now {
            let model = format!("cli:{id}:{name}");
            self.shelf.set_prefs(key, |prefs| prefs.model_id = Some(model));
        }
        self.notice(format!("Switched to {label}. The next message runs on that account{}.", if now.is_some() { "" } else { " once you pick one of its models" }));
    }
}
