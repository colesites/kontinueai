// One turn, from what you typed to the reply that is saved: the thread it
// makes, what the agent is told, what it says back, and what is kept when it
// stops halfway.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use convex::Value as Field;
use engine::device::settings;
use serde_json::Value;

use super::notices::Kind;
use super::asked::Asked;
use super::handoff::{self, Said};
use super::helpers::Helpers;
use super::log::Log;
use super::models::agent_model;
use super::panes::{DRAFT, thread_tab};
use super::run::{End, Finished, Heard, Running, Turn};
use super::shelf::{Shelf, Unfinished};
use super::steps::{Piece, Step, Todo, condensed, elapsed, ledger};
use super::view::{self, Mood, TurnView};
use super::{Agents, Do, Event, Limit, Message, Page, Show, Thread, Work, limits, once};
use crate::attachments::{self, Attachment};
use crate::composer::slash;
use crate::backend::{Args, Data, args, text, to_convex};
use crate::{personal, when};

const MID_TURN: &str = "(The user sent this while you are working. Take it into account from here on and carry on with the current work unless it says otherwise.)\n\n";
const HAND_OVER: &str = "(The user sent this while you were still working on their previous request, which isn't finished. Follow it, then carry on with what is left of the earlier work unless it says otherwise.)\n\n";
pub const GO_ON: &str = "Continue from where you stopped.";
/// Limits lift a little after they say they do.
const GRACE: f64 = 60_000.0;
/// Files at a project's root that tell agents how to work in it.
const INSTRUCTIONS: [&str; 4] = ["KODE.md", "AGENTS.md", "CLAUDE.md", ".kode/instructions.md"];
const MOST_INSTRUCTIONS: usize = 20_000;

#[derive(Default)]
pub struct Prompt {
    pub text: String,
    pub files: Vec<Attachment>,
    pub notes: Vec<super::notes::Note>,
    /// The file you were in when you sent it.
    pub editor: String,
    /// The message this replaces; it and everything after it go first.
    pub instead_of: Option<String>,
    /// Said while the turn before it was still working, which ended for it.
    pub handed_over: bool,
}

impl Prompt {
    /// Several queued messages go out as one, in the order they were typed.
    fn merged(queued: Vec<Self>) -> Self {
        let handed_over = queued.iter().any(|prompt| prompt.handed_over);
        let said: Vec<&str> = queued.iter().map(|prompt| prompt.text.trim()).filter(|text| !text.is_empty()).collect();
        let text = said.join("\n\n");
        let editor = queued.iter().rev().map(|prompt| prompt.editor.clone()).find(|said| !said.is_empty()).unwrap_or_default();
        let (mut files, mut notes) = (Vec::new(), Vec::new());
        for prompt in queued { files.extend(prompt.files); notes.extend(prompt.notes); }
        Self { text, files, notes, editor, instead_of: None, handed_over }
    }

    fn shown(&self) -> String { format!("{}{}", attachments::note(self.text.trim(), &self.files), super::notes::saved(&self.notes)) }
}

/// One message of a turn: yours, or a stretch of the reply.
struct Part { yours: bool, text: String, log: Log, id: Option<String>, at: f64 }

impl Part {
    fn new(yours: bool, text: String) -> Self { Self { yours, text, log: Log::default(), id: None, at: when::now() } }

    /// The way it is saved.
    fn content(&self) -> String { if self.yours { self.text.clone() } else { self.log.written() } }
}

/// With nothing heard for this long, the thread says so.
const QUIET: f64 = 20_000.0;

pub struct Run {
    number: u64,
    model: String,
    started: f64,
    /// When the agent last let something be heard.
    heard: f64,
    /// How long it took, once it is over.
    took: Option<f64>,
    parts: Vec<Part>,
    pub todos: Vec<Todo>,
    notes: Vec<String>,
    pub running: Option<Arc<dyn Running>>,
    stopping: bool,
    /// Ends after the step it is on: a message waits that it can't read.
    yielding: bool,
    pub over: bool,
    /// Sent into the running turn and not read yet.
    pub joining: VecDeque<(String, Prompt)>,
    /// Messages to save, in order, one at a time.
    keep: tokio::sync::mpsc::UnboundedSender<(usize, Args)>,
}

impl Run {
    fn reply(&mut self) -> &mut Part {
        if self.parts.last().is_none_or(|part| part.yours) {
            self.parts.push(Part::new(false, String::new()));
        }
        self.parts.last_mut().expect("just made")
    }

    /// The line under a thread's title: "Edited route.ts".
    pub fn doing(&self) -> String {
        if self.over {
            return String::new();
        }
        let Some(reply) = self.parts.last().filter(|part| !part.yours) else { return "Starting".into() };
        match (reply.log.steps().rfind(|step| step.running()), reply.log.pieces().last()) {
            (Some(step), _) => short_paths(&step.says()),
            (None, Some(Piece::Words(_))) if !reply.log.silent() => "Writing the reply".into(),
            _ => "Thinking".into(),
        }
    }

    /// What isn't saved yet, and whose words they are.
    pub fn said(&self) -> Vec<(bool, String)> { self.parts.iter().filter(|part| part.id.is_none()).map(|part| (part.yours, part.content())).collect() }

    pub fn model(&self) -> &str { &self.model }

    /// The newest stretch of the reply: its words, and what was done for them.
    pub fn seen(&self) -> (String, Vec<&super::steps::Step>) {
        let Some(reply) = self.parts.last().filter(|part| !part.yours) else { return Default::default() };
        (reply.log.words(), reply.log.steps().filter(|step| step.name != "update_todos").collect())
    }

    /// How long it has worked, for the sidebar: "49s".
    pub fn time(&self) -> String {
        let took = when::now() - self.started;
        if self.over || took < 1000.0 { String::new() } else { elapsed(took) }
    }

    /// What isn't among the saved messages yet.
    pub fn view(&self, saved: &[Message], helpers: &Helpers) -> Vec<TurnView> {
        let known = |part: &Part| part.id.as_ref().is_some_and(|id| saved.iter().any(|message| message.id == *id));
        let last = self.parts.len().saturating_sub(1);
        let mut out: Vec<TurnView> = self.parts.iter().enumerate().filter(|(_, part)| !known(part)).map(|(at, part)| {
            let id = part.id.clone().unwrap_or_else(|| format!("live-{}-{at}", self.number));
            if part.yours {
                view::saved(&id, true, &part.text, &[], part.at, None, helpers)
            } else if at < last || self.over {
                view::saved(&id, false, &part.content(), &[], part.at, self.took.filter(|_| at == last), helpers)
            } else {
                view::live(&id, &part.log, Some(self.head()), helpers)
            }
        }).collect();
        if !self.over && self.parts.last().is_some_and(|part| part.yours) {
            out.push(view::live(&format!("live-{}", self.number), &Log::default(), Some(self.head()), helpers));
        }
        out
    }

    fn hand_over(&mut self) {
        if let Some(running) = self.running.as_ref().filter(|_| !self.stopping) {
            self.stopping = true;
            running.stop();
        }
    }

    fn head(&self) -> String {
        let (now, last) = (when::now(), self.parts.last());
        let took = now - self.started;
        if self.stopping { return "Stopping".into() }
        if took < 1000.0 { return "Working".into() }
        // A step that runs shows its own time.
        let quiet = now - self.heard;
        let running = last.is_some_and(|part| part.log.steps().any(|step| step.running() || step.waits()));
        let silence = if quiet < QUIET || running { String::new() } else { format!(", nothing new for {}", elapsed(quiet)) };
        format!("Working for {}{silence}", elapsed(took))
    }

    pub fn unfinished(&self, chat: &str) -> Option<Unfinished> {
        let reply = self.parts.last().filter(|part| !part.yours && part.id.is_none())?;
        let content = reply.content();
        (!content.trim().is_empty()).then(|| Unfinished { chat_id: chat.into(), user_text: None, reply: content.chars().take(200_000).collect(), todos: self.todos.clone(), model_id: Some(self.model.clone()), at: when::now() })
    }

    /// Hands part `at` over to be saved.
    fn save(&self, chat: &str, at: usize, content: &str, tokens: Option<f64>) {
        let _ = self.keep.send((at, self.fields(chat, self.parts[at].yours, content, tokens)));
    }

    /// What is only on screen, because saving it failed.
    fn unsaved(&self, chat: &str) -> Vec<Args> {
        self.parts.iter().filter(|part| part.id.is_none()).map(|part| self.fields(chat, part.yours, &part.content(), None)).collect()
    }

    fn fields(&self, chat: &str, yours: bool, content: &str, tokens: Option<f64>) -> Args {
        let mut fields = args([("chatId", text(chat)), ("role", text(if yours { "user" } else { "assistant" })), ("content", text(content)), ("model", text(&self.model))]);
        if !yours && !self.todos.is_empty() {
            fields.insert("todos".into(), to_convex(serde_json::to_value(&self.todos).unwrap_or_default()));
        }
        if let Some(tokens) = tokens {
            fields.insert("tokens".into(), tokens.into());
        }
        fields
    }
}

pub fn uuid() -> String {
    let n = rand::random::<u128>() & !(0xf << 76 | 0x3 << 62) | 0x4 << 76 | 0x2 << 62;
    let hex = format!("{n:032x}");
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

/// "Read src/app/page.tsx" → "Read page.tsx"
fn short_paths(said: &str) -> String {
    let words = said.replace('`', "");
    words.split(' ').map(|word| if word.contains("://") { word } else { word.rsplit('/').next().filter(|leaf| !leaf.is_empty()).unwrap_or(word) }).collect::<Vec<_>>().join(" ")
}

/// A thread's first name, cut from its first message.
pub fn quick_title(said: &str) -> String {
    const MOST: usize = 32;
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    if said.is_empty() {
        return "New chat".into();
    }
    let ends = [". ", "? ", "! ", " - ", " – ", " — "].iter().filter_map(|end| said.find(end).map(|at| if end.starts_with(' ') { at } else { at + 1 })).min();
    let sentence = &said[..ends.unwrap_or(said.len())];
    let cut: String = sentence.chars().take(MOST + 1).collect();
    let cut = match cut.rfind(' ') {
        _ if sentence.chars().count() <= MOST => sentence,
        Some(space) if space > 12 => &cut[..space],
        _ => cut.char_indices().nth(MOST).map_or(cut.as_str(), |(end, _)| &cut[..end]),
    };
    cut.trim_end_matches(['.', ',', ';', ':']).to_string()
}

/// The project's own rules for agents, as one block. A line that is only
/// "@OTHER.md" pulls that file in, once.
fn instructions(root: &str) -> String {
    fn read(root: &Path, name: &str) -> Option<String> {
        if name.starts_with('/') || name.split('/').any(|part| part == "..") {
            return None;
        }
        // A link that leads out of the project isn't the project's.
        let path = root.join(name).canonicalize().ok().filter(|path| path.starts_with(root))?;
        std::fs::read_to_string(path).ok().filter(|text| !text.trim().is_empty())
    }
    fn expand(root: &Path, said: &str, depth: usize, seen: &mut Vec<String>) -> String {
        let lines = said.lines().filter_map(|line| {
            let name = line.trim().strip_prefix('@').filter(|name| depth < 3 && name.ends_with(".md") && !name.contains(char::is_whitespace));
            let Some(name) = name else { return Some(line.to_string()) };
            if seen.iter().any(|one| one == name) {
                return None;
            }
            let Some(body) = read(root, name) else { return Some(line.to_string()) };
            seen.push(name.into());
            Some(expand(root, &body, depth + 1, seen))
        });
        lines.collect::<Vec<_>>().join("\n")
    }
    let Ok(root) = Path::new(root).canonicalize() else { return String::new() };
    let (mut seen, mut bodies, mut parts) = (Vec::new(), Vec::<String>::new(), Vec::new());
    for name in INSTRUCTIONS {
        if seen.iter().any(|one| one == name) {
            continue;
        }
        let Some(said) = read(&root, name) else { continue };
        seen.push(name.into());
        let body = expand(&root, &said, 0, &mut seen).trim().to_string();
        // CLAUDE.md is often a copy of AGENTS.md.
        if body.is_empty() || bodies.contains(&body) {
            continue;
        }
        let shown = match body.char_indices().nth(MOST_INSTRUCTIONS) {
            Some((end, _)) => format!("{}\n…(rest of {name} left out)", &body[..end]),
            None => body.clone(),
        };
        parts.push(format!("<file path=\"{name}\">\n{shown}\n</file>"));
        bodies.push(body);
    }
    if parts.is_empty() { String::new() } else { format!("PROJECT INSTRUCTIONS: the project's own rules for agents. Follow them; they override generic habits.\n{}", parts.join("\n\n")) }
}

/// Saves what is attached into the project, where any agent can open it.
/// Gives back the words for the model, the pictures, and what the thread keeps.
/// `guides` are what a command or skill at its start turns into.
fn compose(prompt: &Prompt, root: Option<&str>, guides: &[slash::Guide]) -> (String, Vec<String>, String) {
    let mut told = slash::expand(prompt.text.trim(), guides);
    let mut shown = prompt.shown();
    let (mut pictures, mut paths) = (Vec::new(), Vec::new());
    // view.rs puts a note's picture with it again, by this name.
    let noted = prompt.notes.iter().enumerate().filter_map(|(n, note)| Some(note.picture.clone()?.called(&format!("page-note-{}", n + 1))));
    for file in prompt.files.iter().cloned().chain(noted) {
        match file.text() {
            Some(body) => told.push_str(&format!("\n\n[Attached file: {}]\n```\n{body}\n```", file.name)),
            None => pictures.extend(file.picture().map(str::to_string)),
        }
        let kind = file.kind();
        let Some(path) = root.and_then(|root| engine::kode_save_attachment(root.into(), file.name.clone(), file.base64()).ok()) else { continue };
        if file.is_picture() {
            shown.push_str(&format!("\n\n```kode-image\n{}\n```", serde_json::json!({ "path": path, "mediaType": kind, "root": root })));
        }
        paths.push(format!("- {path} ({kind}, attached as \"{}\")", file.name));
    }
    if !paths.is_empty() {
        told.push_str(&format!("\n\n[Attached files are also saved in the project, so you can open or reuse them:\n{}]", paths.join("\n")));
    }
    told.push_str(&super::notes::told(&prompt.notes));
    told.push_str(&prompt.editor);
    (told, pictures, shown)
}

pub(super) async fn keep(data: &Arc<dyn Data>, fields: Args) -> Result<String> {
    let id = |answer: Value| answer.as_str().map(str::to_string).ok_or_else(|| anyhow!("The message couldn't be saved."));
    match data.change("kode:addMessage", fields.clone()).await {
        Ok(answer) => id(answer),
        // A blink of the network shouldn't lose a reply.
        Err(_) => {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            id(data.change("kode:addMessage", fields).await?)
        }
    }
}

/// All that a turn needs from the thread, taken when it starts.
struct Start {
    data: Arc<dyn Data>,
    agents: Arc<dyn Agents>,
    tell: tokio::sync::mpsc::UnboundedSender<Event>,
    number: u64,
    prompt: Prompt,
    turn: Turn,
    /// A new worktree to work in: its branch, and the one it starts from.
    apart: Option<(String, Option<String>)>,
    /// Parts of the turn before that couldn't be saved then.
    leftover: Vec<Args>,
    /// What the model is told before your words.
    first: String,
    /// Names of models, to say who wrote what.
    names: Vec<(String, String)>,
    project: bool,
}

impl Start {
    async fn go(mut self) -> Result<()> {
        let mut place = None;
        if let (Some((branch, base)), Some(root)) = (self.apart.take(), self.turn.root.clone()) {
            let (tell, number, name) = (self.tell.clone(), self.number, branch.clone());
            let step = move |state: &str, said: &str, result: Option<String>| {
                let step = Step { id: format!("worktree-{number}"), name: "worktree".into(), description: said.into(), state: state.into(), result, ..Step::default() };
                let _ = tell.send(Event::Heard(number, Heard::Step(step)));
            };
            let made = format!("Made a worktree on {name}");
            step("running", &made, None);
            match self.agents.worktree(root.clone(), branch, base).await {
                Ok(path) => {
                    // Git doesn't know a design that was just handed over.
                    crate::design::handoff::carry(root.as_ref(), path.as_ref(), &self.prompt.text);
                    step("done", &made, Some(path.clone()));
                    self.turn.root = Some(path.clone());
                    place = Some(path);
                }
                Err(error) => step("error", "Couldn't make a worktree, so this works in the project's folder", Some(error)),
            }
        }
        if self.turn.chat == DRAFT {
            let title = quick_title(&self.prompt.text);
            let made = self.data.change("kode:createChat", args([("title", text(&title))])).await?;
            self.turn.chat = made.as_str().ok_or_else(|| anyhow!("The thread couldn't be created."))?.into();
            let _ = self.tell.send(Event::Made { run: self.number, chat: self.turn.chat.clone(), place });
            let said = self.prompt.text.split_whitespace().collect::<Vec<_>>().join(" ");
            if !said.is_empty() && said != title {
                let (tell, chat, name) = (self.tell.clone(), self.turn.chat.clone(), self.agents.title(said));
                tokio::spawn(async move {
                    if let Some(better) = name.await.as_deref().and_then(clean_title) {
                        let _ = tell.send(Event::Titled { chat, was: title, title: better });
                    }
                });
            }
        }
        if let Some(message) = &self.prompt.instead_of {
            self.data.change("kode:deleteMessagesAfter", args([("messageId", text(message)), ("inclusive", true.into())])).await?;
        }
        let chat = self.turn.chat.clone();
        for fields in std::mem::take(&mut self.leftover) {
            if keep(&self.data, fields).await.is_ok() {
                self.first.clear();
            }
        }
        let page = Page { messages: serde_json::from_value(once(&self.data, "kode:getMessages", args([("chatId", text(&chat))])).await?)?, has_more: false };
        let earlier = page.messages;

        let root = self.turn.root.clone();
        let prompt = std::mem::take(&mut self.prompt);
        let guides = if prompt.text.trim().starts_with('/') { self.agents.guides(root.clone()).await } else { Vec::new() };
        let (told, pictures, shown) = tokio::task::spawn_blocking(move || compose(&prompt, root.as_deref(), &guides)).await?;
        (self.turn.text, self.turn.pictures) = (format!("{}{told}", self.first), pictures);
        let id = keep(&self.data, args([("chatId", text(&chat)), ("role", text("user")), ("content", text(&shown)), ("model", text(&self.turn.model))])).await;
        if let (Ok(message), Some(root)) = (&id, &self.turn.root)
            && let Some(tree) = self.agents.checkpoint(root.clone()).await
        {
            let _ = self.tell.send(Event::Before { message: message.clone(), root: root.clone(), tree });
        }
        let _ = self.tell.send(Event::Kept { run: self.number, part: 0, id });

        let mut intro = String::new();
        let name = |id: &str| self.names.iter().find(|(known, _)| known == id).map_or_else(|| agent_model(id).map_or(id, |(_, model)| model).to_string(), |(_, name)| name.clone());
        let earlier: Vec<&Message> = earlier.iter().filter(|message| message.role != "system" && !message.content.trim().is_empty()).collect();
        let before = earlier.iter().rfind(|message| !message.yours()).map(|message| message.model()).filter(|model| !model.is_empty() && *model != self.turn.model).map(name);
        if agent_model(&self.turn.model).is_some() {
            // An agent that has no memory of this thread is told what happened.
            if self.turn.session.is_none() && !earlier.is_empty() {
                let mut state = match &self.turn.root {
                    Some(root) => handoff::State::from(&self.agents.git(root.clone()).await),
                    None => handoff::State::default(),
                };
                state.todos = earlier.iter().rfind(|message| !message.todos().is_empty()).map(|message| message.todos().to_vec()).unwrap_or_default();
                let history: Vec<Said> = earlier.iter().map(|message| Said { yours: message.yours(), text: message.content.clone(), model: name(message.model()) }).collect();
                let handoff = handoff::build(&history, before.as_deref(), &state);
                // What it doesn't need to know stays out: keys in pasted logs.
                let (safe, _) = engine::kode_import::redact_text(&handoff.text);
                self.turn.text = handoff::before(&safe, &self.turn.text);
                intro = format!("_{}_", handoff.describe(before.as_deref()));
            }
        } else {
            let mut removed = 0;
            self.turn.history = earlier.iter().map(|message| {
                let mut said = condensed(&message.content);
                if before.is_some() {
                    let (safe, count) = engine::kode_import::redact_text(&said);
                    (said, removed) = (safe, removed + count);
                }
                (message.yours(), said)
            }).collect();
            if removed > 0 {
                intro = format!("_Removed {removed} secret{} from the thread's history before handing it to {}._", if removed == 1 { "" } else { "s" }, name(&self.turn.model));
            }
            // Agents of your own run your plugins' hooks themselves.
            let mut hooked = Vec::new();
            if let Some(root) = &self.turn.root {
                let run = |event| self.agents.hooks(event, root.clone(), chat.clone(), Some(self.turn.text.clone()));
                if earlier.is_empty() { hooked.extend(run("SessionStart").await.1) }
                let (blocked, more) = run("UserPromptSubmit").await;
                if let Some(why) = blocked { return Err(anyhow!("A plugin's hook stopped this message: {why}")) }
                hooked.extend(more);
            }
            self.turn.personal = std::iter::once(std::mem::take(&mut self.turn.personal)).chain(hooked).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
            if let Some(root) = self.turn.root.clone().filter(|_| self.project) {
                let rules = tokio::task::spawn_blocking(move || instructions(&root)).await?;
                self.turn.personal = [rules, std::mem::take(&mut self.turn.personal)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
            }
        }
        let _ = self.tell.send(Event::Ready { run: self.number, turn: Box::new(self.turn), intro });
        Ok(())
    }
}

fn slug(text: &str, most: usize) -> String {
    let words = text.to_lowercase();
    let words: Vec<&str> = words.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).collect();
    words.join("-").chars().take(most).collect::<String>().trim_end_matches('-').to_string()
}

/// "kode/" → "kode/", "kode" → "kode/", "" → ""
pub fn branch_prefix(said: &str) -> String {
    let mut clean = String::new();
    for c in said.trim().chars() {
        let c = if c.is_ascii_alphanumeric() || "._/-".contains(c) { c } else { '-' };
        if c != '-' || !clean.ends_with('-') {
            clean.push(c);
        }
    }
    let clean = clean.trim_start_matches('/');
    if clean.is_empty() || clean.ends_with(['/', '-']) { clean.into() } else { format!("{clean}/") }
}

/// The branch of a thread's new worktree, named after its first message.
fn thread_branch(said: &str, prefix: &str) -> String {
    let words = slug(&said.split_whitespace().take(6).collect::<Vec<_>>().join(" "), 32);
    format!("{}{}-{:04x}", branch_prefix(prefix), if words.is_empty() { "thread" } else { &words }, rand::random::<u16>())
}

fn clean_title(said: &str) -> Option<String> {
    let line = said.trim().lines().next()?;
    let line = line.strip_prefix("Title:").or(line.strip_prefix("title:")).unwrap_or(line);
    let title = line.trim_start_matches(|c: char| "\"'`*#".contains(c) || c.is_whitespace()).trim_end_matches(|c: char| "\"'`*.!".contains(c) || c.is_whitespace());
    (3..=40).contains(&title.chars().count()).then(|| title.to_string())
}

impl Work {
    pub(super) fn submit(&mut self, key: &str, mut prompt: Prompt) {
        if let Some(root) = self.root(key) { prompt.editor = self.editing.told(&root, when::now()); }
        if prompt.text.trim().is_empty() && prompt.files.is_empty() {
            return;
        }
        self.panes.keep(&thread_tab(key));
        if self.thread(key).busy() {
            return self.thread(key).queued.push(prompt);
        }
        self.thread(key).held = false;
        let Some(prompt) = self.for_the_app(key, prompt) else { return };
        let model = self.model_id(key);
        let problem = match self.choices.iter().find(|choice| choice.id == model) {
            _ if self.data.is_none() => Some("You're offline. Try again when you're connected.".to_string()),
            None if model.is_empty() => Some("Turn on an agent in Settings, Agents, or pick a model first.".into()),
            None => Some(format!("{} isn't available. Turn its agent on in Settings, Agents, or pick another model.", self.model_name(&model))),
            Some(choice) if !choice.included => Some(format!("{} is not available on your current plan.", choice.name)),
            Some(_) if agent_model(&model).is_some() && self.root(key).is_none() => Some("Open a project folder to use your own agents.".into()),
            Some(_) => None,
        };
        if let Some(problem) = problem {
            // What you typed comes back, so nothing is lost.
            let thread = self.thread(key);
            (thread.files, thread.notes) = (prompt.files, prompt.notes);
            thread.put_draft(prompt.text);
            return thread.problem = problem;
        }
        self.start(key, prompt, model);
    }

    fn start(&mut self, key: &str, prompt: Prompt, model: String) {
        let (Some(data), Some(agents)) = (self.data.clone(), self.agents.clone()) else { return };
        self.runs += 1;
        let number = self.runs;
        let settings = settings::read();
        let prefs = self.shelf.prefs(key);
        let choice = self.choices.iter().find(|choice| choice.id == model).cloned().unwrap_or_default();
        let ultra = prefs.ultra == Some(true);
        let asked = self.asked_effort(key);
        let root = self.root(key);
        let temporary = prefs.temporary == Some(true);
        let mine = settings.flag("kodeMemory") && !temporary;
        let may_save = mine && settings.flag("kodeMemorySave") && root.is_some();
        let agent = agent_model(&model).map(|(agent, _)| agent.to_string());
        let mut told = vec![self.shelf.bot_of(key).map(|bot| bot.prompt()).unwrap_or_default()];
        told.push(personal::for_project(&self.personal, if mine { &self.memories } else { &[] }, root.as_deref()));
        if may_save {
            told.push("When the user states a lasting preference or a fact about themselves or this project that should apply to future chats (or says \"remember\"), save it with the memory tool, in one short sentence. Don't save secrets, one-off task details or things already in the project's instructions.".into());
        }
        if temporary {
            told.push("This is a temporary chat: it is deleted when the user leaves it. Don't save anything to memory.".into());
        }
        told.retain(|part| !part.is_empty());
        let level = if ultra { choice.highest() } else if asked == "off" && choice.can_disable && agent.is_some() && choice.forms.is_empty() { Some("off".into()) } else { choice.effort(&asked) };
        // Some agents have an id for each level of a model.
        let form = agent.as_ref().and_then(|_| choice.runs(level.as_deref(), settings.flag("kodeFastMode"))).map(str::to_string);
        let turn = Turn {
            chat: key.into(),
            root,
            mode: self.mode(key),
            session: agent.as_deref().filter(|_| prompt.instead_of.is_none()).and_then(|agent| self.shelf.session(key, agent)),
            keeps: choice.keeps(self.wanted_window(key)),
            effort: level.clone(),
            ultra,
            personal: told.join("\n\n"),
            budget: choice.budget(self.wanted_window(key)),
            remembers: may_save && agent.is_none(),
            helpers: self.choices.iter().filter(|choice| choice.included).map(|choice| (choice.id.clone(), choice.name.clone(), choice.logo.clone())).collect(),
            model: model.clone(),
            form,
            ..Turn::default()
        };
        let mut first = String::new();
        let mut leftover = Vec::new();
        if let Some(old) = self.threads.get(key).and_then(|thread| thread.run.as_ref()) {
            leftover = old.unsaved(key);
            if !leftover.is_empty() {
                let steps: Vec<Step> = old.parts.iter().flat_map(|part| part.log.steps().cloned()).collect();
                let note = ledger("the connection failed", &self.model_name(&old.model), &steps);
                if !note.is_empty() {
                    first = format!("{note}\n\n---\n\n");
                }
            }
        }
        if prompt.handed_over {
            first.push_str(HAND_OVER);
        }
        let (keep_now, mut waiting) = tokio::sync::mpsc::unbounded_channel::<(usize, Args)>();
        let (tell, saver) = (self.tell.clone(), data.clone());
        tokio::spawn(async move {
            while let Some((part, fields)) = waiting.recv().await {
                let id = keep(&saver, fields).await;
                let _ = tell.send(Event::Kept { run: number, part, id });
            }
        });
        let run = Run {
            number, model, started: when::now(), heard: when::now(), took: None, parts: vec![Part::new(true, prompt.shown())], todos: Vec::new(), notes: Vec::new(),
            running: None, stopping: false, yielding: false, over: false, joining: VecDeque::new(), keep: keep_now,
        };
        let thread = self.thread(key);
        thread.problem.clear();
        thread.limit = None;
        // What an edited message replaces leaves at once.
        if let Some(at) = prompt.instead_of.as_ref().and_then(|id| thread.messages.iter().position(|message| message.id == *id)) {
            let left: std::collections::HashSet<&str> = thread.messages[..at].iter().map(|message| message.id.as_str()).collect();
            thread.turns = Arc::new(thread.turns.iter().filter(|turn| left.contains(turn.id.as_str())).cloned().collect());
            thread.messages.truncate(at);
        }
        thread.run = Some(run);
        let apart = turn.root.as_deref().filter(|root| key == DRAFT && settings.text("newThreadWorkspace") == "worktree" && !Shelf::is_worktree(root) && !prompt.text.trim().starts_with('/'));
        let apart = apart.map(|root| (thread_branch(&prompt.text, settings.text("branchPrefix")), self.bases.get(root).cloned()));
        let start = Start {
            apart, data, agents, number, prompt, turn, leftover, first, tell: self.tell.clone(), project: settings.flag("kodeProjectInstructions"),
            names: self.choices.iter().map(|choice| (choice.id.clone(), choice.name.clone())).collect(),
        };
        let tell = self.tell.clone();
        tokio::spawn(async move {
            if let Err(error) = start.go().await {
                let _ = tell.send(Event::Failed { run: number, error: error.to_string() });
            }
        });
    }

    fn running(&mut self, number: u64) -> Option<(String, &mut Thread)> {
        self.threads.iter_mut().find(|(_, thread)| thread.run.as_ref().is_some_and(|run| run.number == number)).map(|(key, thread)| (key.clone(), thread))
    }

    /// The draft is a thread of its own now.
    pub(super) fn made(&mut self, number: u64, chat: String, place: Option<String>) {
        let Some((key, _)) = self.running(number) else { return };
        let Some(thread) = self.threads.remove(&key) else { return };
        let folder = place.map(|path| self.shelf.add_folder(&path)).or_else(|| self.panes.draft_project().map(str::to_string));
        self.shelf.move_prefs(DRAFT, &chat);
        // The next new thread starts from the defaults; this one keeps its own.
        let (model, mode) = (thread.run.as_ref().map(|run| run.model.clone()), self.mode(&chat));
        self.shelf.set_prefs(&chat, |prefs| (prefs.model_id, prefs.mode) = (model, Some(mode)));
        if folder.is_some() {
            self.shelf.put_in(&chat, folder.as_deref());
        }
        self.panes.adopt(&chat);
        self.threads.insert(chat, thread);
        self.look();
    }

    pub(super) fn ready(&mut self, number: u64, turn: Turn, intro: String) {
        let Some(agents) = self.agents.clone() else { return };
        let tell = self.tell.clone();
        let Some((_, thread)) = self.running(number) else { return };
        let Some(run) = thread.run.as_mut() else { return };
        if run.stopping {
            return self.heard(number, Heard::Ended(End { stopped: true, ..End::default() }));
        }
        if !intro.is_empty() {
            run.reply().log.note(&intro);
        }
        run.running = Some(agents.run(turn, Arc::new(move |heard| drop(tell.send(Event::Heard(number, heard))))));
    }

    pub(super) fn heard(&mut self, number: u64, mut heard: Heard) {
        // "Reading Fix the cart total", not "Reading a thread".
        if let Heard::Step(step) = &mut heard && let Some(title) = step.other_thread().and_then(|id| self.chats.iter().find(|one| one.id == id)).map(|one| &one.title) {
            step.description = step.description.replace("a thread", title);
        }
        let Some((key, thread)) = self.running(number) else { return };
        let edits = thread.edits;
        let Some(run) = thread.run.as_mut().filter(|run| !run.over) else { return };
        let model = run.model.clone();
        let agent = agent_model(&model).map(|(agent, _)| agent.to_string());
        run.heard = when::now();
        match heard {
            // Words still on their way when you stopped it.
            Heard::Text(_) | Heard::Thought(_) if run.stopping => {}
            Heard::Text(more) => run.reply().log.say(&more),
            Heard::Thought(more) => run.reply().log.think(&more),
            Heard::Step(step) => {
                let log = &mut run.reply().log;
                log.step(step, when::now());
                // Between steps, never in the middle of one or of a sentence.
                let between = !log.steps().any(|step| step.running() || step.waits());
                if between && run.yielding {
                    run.hand_over();
                }
            }
            Heard::Todos(todos) => run.todos = todos,
            Heard::Compacted => run.reply().log.note("_Context compacted_"),
            Heard::Notice(said) => run.notes.push(said),
            Heard::Session(session) => self.shelf.save_session(&key, agent.as_deref().unwrap_or_default(), Some(&session)),
            Heard::Context(used, window) => {
                if let Some(window) = window {
                    self.shelf.save_window(&model, window);
                    self.list_models();
                }
                if let Some(used) = used {
                    self.shelf.save_tokens(&key, agent.is_some(), used as f64);
                }
            }
            Heard::Efforts(levels) => {
                self.shelf.save_efforts(&model, &levels);
                self.shelf.save_efforts(&format!("cli:{}:*", agent.unwrap_or_default()), &levels);
                self.list_models();
            }
            Heard::Picked(id) => {
                let Some(at) = run.joining.iter().position(|(one, _)| *one == id) else { return };
                let Some((_, prompt)) = run.joining.remove(at) else { return };
                let last = run.parts.len() - 1;
                if !run.parts[last].yours {
                    run.parts[last].log.close(true);
                    let content = run.parts[last].content();
                    if content.trim().is_empty() { drop(run.parts.pop()) } else { run.save(&key, last, &content, None) }
                }
                run.parts.push(Part::new(true, prompt.shown()));
                run.save(&key, run.parts.len() - 1, &prompt.shown(), None);
            }
            Heard::Approve(step, reply) => {
                if edits && matches!(step.name.as_str(), "edit_file" | "write_file") {
                    let _ = reply.send(true);
                    return;
                }
                let asked = Asked::approval(step, reply);
                self.ask(&key, asked);
            }
            Heard::Choose(step, reply) => self.ask(&key, Asked::questions(step, reply)),
            Heard::Ended(end) => self.ended(&key, end),
        }
    }

    fn ask(&mut self, key: &str, asked: Asked) {
        self.thread(key).asked.push(asked);
        self.tell_you(key, Kind::Awaiting, String::new());
    }

    fn tell_you(&self, chat: &str, kind: Kind, detail: String) {
        let logo = self.logo_of(chat);
        let said = self.threads.get(chat).and_then(|thread| thread.run.as_ref()).and_then(|run| run.parts.last()).map(|part| part.log.last_words()).unwrap_or_default();
        self.screen.show(Show::Notify { chat: chat.into(), title: self.title(chat), kind, detail, viewed: self.panes.on_screen().contains(&chat), said, logo });
    }

    fn ended(&mut self, key: &str, end: End) {
        let on_screen = self.panes.on_screen().contains(&key);
        let thread = self.thread(key);
        thread.asked.clear();
        let Some(run) = thread.run.as_mut() else { return };
        run.over = true;
        run.took = Some(when::now() - run.started).filter(|took| *took >= 1000.0);
        let late = std::mem::take(&mut run.joining);
        let handed_over = run.yielding && run.stopping;
        let whole = run.parts.iter().filter(|part| part.yours).count() < 2;
        let stopped = end.stopped || run.stopping;
        let error = end.error.filter(|_| !stopped);
        let limit = error.as_deref().and_then(|error| limits::hit(error, end.resets_at, when::now()));
        let (todos, notes) = (run.todos.clone(), std::mem::take(&mut run.notes));
        // After a message sent mid-turn the agent's own copy of the reply holds
        // more than the last part.
        let log = &mut run.reply().log;
        if whole && error.is_none() { log.finish(&end.text) }
        if !notes.is_empty() { log.note(&format!("> {}", notes.join("\n> "))) }
        if stopped { log.note(view::ENDED) }
        if let Some(error) = &error {
            let why = if limit.is_some() { "You reached a usage limit.".into() } else { limits::clean(error) };
            log.note(&view::interrupted("", &why, &todos));
        }
        log.close(error.is_none() && !stopped);
        thread.ended = if stopped { Mood::Stopped } else if error.is_some() { Mood::Failed } else { Mood::None };
        let last = run.parts.len() - 1;
        let content = run.parts[last].content();
        if key == DRAFT {
            // There is no thread to keep it in: your words go back to the box.
            let said = run.parts[0].text.clone();
            thread.run = None;
            thread.problem = error.unwrap_or_default();
            thread.put_draft(said);
            return;
        }
        run.save(key, last, &content, end.tokens);
        let (model, asked) = (run.model.clone(), run.parts.iter().rfind(|part| part.yours).and_then(|part| part.id.clone()));
        let steps: Vec<Step> = run.parts.iter().flat_map(|part| part.log.steps().cloned()).collect();
        for (_, prompt) in late.into_iter().rev() {
            thread.queued.insert(0, prompt);
        }
        if let Some(first) = thread.queued.first_mut().filter(|_| handed_over) {
            first.handed_over = true;
        }
        if let Some(root) = self.root(key) {
            self.look_at_files(asked, None);
            if let Some(agents) = &self.agents {
                if agent_model(&model).is_none() { drop(tokio::spawn(agents.hooks("Stop", root.clone(), key.into(), None))) }
                agents.link(Finished { chat: key.into(), title: self.title(key), model, root: root.clone(), steps, reply: content });
            }
            self.ask_git(root);
        }
        // What you stopped is no news.
        if !on_screen && !stopped {
            self.unseen.insert(key.into());
        }
        if let Some(lifts) = limit {
            // Waits by itself when you asked for that in Settings.
            match lifts.filter(|at| *at > when::now() && settings::read().flag("autoResumeLimited")) {
                Some(at) => self.schedule(key, at + GRACE),
                None => {
                    let accounts = self.other_accounts(key);
                    let agent = self.agent_of(key);
                    self.thread(key).limit = Some(Limit { agent, hit: when::now(), lifts, accounts, lifted: false });
                }
            }
            self.tell_you(key, Kind::Limit, String::new());
            self.screen.show(Show::Spent);
        } else if let Some(error) = error {
            self.tell_you(key, Kind::Failed, limits::clean(&error).chars().take(140).collect());
        } else if !stopped {
            self.tell_you(key, Kind::Finished, String::new());
        }
    }

    pub(super) fn kept(&mut self, number: u64, part: usize, id: Result<String>) {
        let Some((key, thread)) = self.running(number) else { return };
        let Some(run) = thread.run.as_mut() else { return };
        match id {
            Ok(id) => {
                let last = run.over && part + 1 == run.parts.len();
                // A message read halfway: what changes from here on is its own.
                let halfway = (part > 0 && !run.over && run.parts.get(part).is_some_and(|part| part.yours)).then(|| (run.parts[..part].iter().rfind(|part| part.yours).and_then(|part| part.id.clone()), id.clone()));
                if let Some(part) = run.parts.get_mut(part) {
                    part.id = Some(id);
                }
                if last {
                    self.shelf.save_unfinished(&key, None);
                }
                if let (Some((before, message)), Some(root)) = (halfway, self.root(&key)) { self.look_at_files(before, Some((message, root))) }
                self.settle(&key);
            }
            Err(error) => thread.problem = format!("This couldn't be saved to your account. {error}"),
        }
    }

    /// A finished turn leaves once its messages are among the saved ones; then
    /// what was queued goes out.
    pub(super) fn settle(&mut self, key: &str) {
        let done = self.threads.get(key).is_some_and(|thread| thread.run.as_ref().is_some_and(|run| run.over && run.view(&thread.messages, &self.helpers).is_empty()));
        let thread = self.thread(key);
        if done {
            thread.run = None;
        }
        if thread.run.is_none() && !thread.queued.is_empty() && !thread.held {
            let queued = Prompt::merged(std::mem::take(&mut thread.queued));
            self.submit(key, queued);
        }
    }

    /// Into the running turn when the agent can read it there; otherwise that
    /// turn ends after the step it is on, and the next one takes both up.
    pub(super) fn send_now(&mut self, key: &str) {
        let (root, model) = (self.root(key), self.model_id(key));
        let guides = self.guides.get(root.as_deref().unwrap_or_default()).map(|known| known.guides.clone()).unwrap_or_default();
        let thread = self.thread(key);
        if thread.queued.is_empty() {
            return;
        }
        let Some(run) = thread.run.as_mut().filter(|run| !run.over) else {
            thread.held = false;
            return self.settle(key);
        };
        let prompt = Prompt::merged(std::mem::take(&mut thread.queued));
        if let Some(running) = run.running.clone().filter(|_| run.model == model) {
            // Claude Code reports back on it by this name, which has to be a UUID.
            let id = uuid();
            let (told, pictures, _) = compose(&prompt, root.as_deref(), &guides);
            if running.say(&id, &format!("{MID_TURN}{told}"), &pictures) {
                run.joining.push_back((id, prompt));
                return;
            }
        }
        thread.queued.push(prompt);
        run.yielding = true;
    }

    /// Goes on at that time, after a limit.
    pub(super) fn schedule(&mut self, key: &str, at: f64) {
        let Some(agents) = &self.agents else { return };
        let now = when::now();
        let prompt = serde_json::json!({
            "id": format!("sched-{now}-{:04x}", rand::random::<u16>()), "chatId": key, "chatTitle": self.title(key), "text": GO_ON,
            "modelId": self.model_id(key), "mode": self.mode(key), "fireAt": at, "createdAt": now, "reason": "limit",
        });
        self.scheduled = agents.schedule(serde_json::json!({ "op": "add", "prompts": [prompt] }));
        self.thread(key).limit = None;
    }

    pub(super) fn unschedule(&mut self, id: &str) {
        if let Some(agents) = &self.agents {
            self.scheduled = agents.schedule(serde_json::json!({ "op": "remove", "id": id }));
        }
    }

    pub(super) fn send_scheduled(&mut self, id: &str) {
        let Some(due) = self.scheduled.iter().find(|one| one.id == id).cloned() else { return };
        self.unschedule(id);
        self.shelf.set_prefs(&due.chat_id, |prefs| (prefs.model_id, prefs.mode) = (Some(due.model_id), Some(due.mode)));
        self.submit(&due.chat_id, Prompt { text: due.text, ..Prompt::default() });
    }

    /// Sends what waited for its time, in threads that are free.
    pub(super) fn send_due(&mut self) {
        let Some(agents) = self.agents.clone().filter(|_| self.data.is_some()) else { return };
        self.scheduled = agents.schedule(serde_json::json!({ "op": "add", "prompts": [] }));
        for due in self.scheduled.clone() {
            if self.chats_loaded && !self.fresh.contains(&due.chat_id) && !self.chats.iter().any(|chat| chat.id == due.chat_id) {
                self.unschedule(&due.id);
            } else if due.fire_at <= when::now() && !self.threads.get(&due.chat_id).is_some_and(Thread::busy) {
                self.send_scheduled(&due.id);
            }
        }
    }

    fn agent_of(&self, key: &str) -> String {
        agent_model(&self.model_id(key)).map(|(agent, _)| agent.to_string()).unwrap_or_default()
    }

    /// Limits lift, sometimes at another time than the agent said, and what
    /// waits for one waits for the right time. True when something changed.
    pub(super) fn check_limits(&mut self) -> bool {
        let now = when::now();
        let waits: Vec<(String, String, f64, f64)> = self.scheduled.iter().filter(|one| one.reason == "limit").map(|one| {
            (one.id.clone(), agent_model(&one.model_id).map(|(agent, _)| agent.to_string()).unwrap_or_default(), one.created_at, one.fire_at)
        }).collect();
        if waits.is_empty() && !self.threads.values().any(|thread| thread.limit.is_some()) {
            return false;
        }
        let saved = crate::side::usage::saved();
        let account = |agent: &str| saved.iter().find(|one| one.id == agent);
        for (id, agent, hit, at) in waits {
            // Nothing lifts early here: the message goes out by itself.
            if let limits::Now::Lifts(lifts) = limits::check(account(&agent), hit, now)
                && (lifts + GRACE - at).abs() > 120_000.0
                && let Some(agents) = &self.agents
            {
                self.scheduled = agents.schedule(serde_json::json!({ "op": "move", "id": id, "fireAt": lifts + GRACE }));
            }
        }
        for limit in self.threads.values_mut().filter_map(|thread| thread.limit.as_mut()) {
            match limits::check(account(&limit.agent), limit.hit, now) {
                limits::Now::Lifts(at) => (limit.lifts, limit.lifted) = (Some(at), false),
                limits::Now::Lifted => limit.lifted = true,
                limits::Now::Same => limit.lifted |= limit.lifts.is_some_and(|at| at <= now),
            }
        }
        true
    }

    /// Your other accounts with the agent a thread runs on.
    fn other_accounts(&self, key: &str) -> Vec<(String, String)> {
        let model = self.model_id(key);
        let Some((agent, _)) = agent_model(&model) else { return Vec::new() };
        super::models::other_accounts(&settings::read(), &self.providers, agent)
    }

    /// Goes on with the same model on another of your accounts.
    pub(super) fn switch_account(&mut self, key: &str, agent: &str) {
        let model = self.model_id(key);
        let Some((_, name)) = agent_model(&model) else { return };
        let model = format!("cli:{agent}:{name}");
        super::models::activate(&settings::read(), agent);
        self.settings();
        self.shelf.set_prefs(key, |prefs| prefs.model_id = Some(model));
        self.submit(key, Prompt { text: GO_ON.into(), ..Prompt::default() });
    }

    pub(super) fn titled(&mut self, chat: &str, was: &str, title: &str) {
        if self.chats.iter().find(|one| one.id == chat).is_none_or(|one| one.title == was) {
            self.change("kode:updateChatTitle", vec![("chatId", text(chat)), ("title", text(title))]);
        }
    }

    /// Ends the reply, and the sub-agents and threads it started. What you
    /// queued stays.
    pub(super) fn stop(&mut self, key: &str) {
        if let Some(agents) = &self.agents {
            agents.stop_helpers(key);
        }
        for child in self.shelf.children(key).into_iter().filter(|chat| self.at_work(chat)).collect::<Vec<_>>() {
            let waits: Vec<String> = self.scheduled.iter().filter(|one| one.chat_id == child && one.reason == "manual").map(|one| one.id.clone()).collect();
            waits.iter().for_each(|id| self.unschedule(id));
            self.stop(&child);
        }
        let thread = self.thread(key);
        for asked in std::mem::take(&mut thread.asked) {
            asked.decide(false);
        }
        if let Some(run) = thread.run.as_mut().filter(|run| !run.over) {
            thread.held = true;
            run.stopping = true;
            if let Some(running) = &run.running {
                running.stop();
            }
        }
    }

    /// A new thread with everything up to a message, set like the old one.
    pub(super) fn fork(&mut self, chat: String, message: &str) {
        let Some(data) = self.data.clone() else { return };
        let (tell, message, title) = (self.tell.clone(), message.to_string(), format!("{} fork", self.title(&chat)));
        let folder = self.shelf.place(&chat).map(|folder| folder.id.clone());
        let prefs = self.shelf.prefs(&chat);
        tokio::spawn(async move {
            let made: Result<String> = async {
                let all: Vec<Message> = serde_json::from_value(once(&data, "kode:getMessages", args([("chatId", text(&chat))])).await?)?;
                let end = all.iter().position(|one| one.id == message).ok_or_else(|| anyhow!("That message is gone."))?;
                let made = data.change("kode:createChat", args([("title", text(&title))])).await?;
                let made = made.as_str().ok_or_else(|| anyhow!("The thread couldn't be created."))?;
                for one in all[..=end].iter().filter(|one| one.role != "system" && !one.content.is_empty()) {
                    let mut fields = args([("chatId", text(made)), ("role", text(&one.role)), ("content", text(&one.content))]);
                    if !one.model().is_empty() {
                        fields.insert("model".into(), Field::from(one.model().to_string()));
                    }
                    keep(&data, fields).await?;
                }
                Ok(made.to_string())
            }.await;
            let _ = tell.send(match made {
                Ok(id) => Event::Filed { chat: id, folder, prefs: Box::new(prefs) },
                Err(error) => Event::Notice(error.to_string()),
            });
        });
    }

    /// Replies the app didn't get to finish the last time it was open.
    pub(super) fn save_leftovers(&mut self) {
        let Some(data) = self.data.clone() else { return };
        for left in self.shelf.unfinished() {
            if self.threads.get(&left.chat_id).is_some_and(Thread::busy) {
                continue;
            }
            // Cleared first: saved twice would be worse than not at all.
            self.shelf.save_unfinished(&left.chat_id, None);
            let content = view::interrupted(&left.reply, "Kontinue was closed.", &left.todos);
            let mut fields = args([("chatId", text(&left.chat_id)), ("role", text("assistant")), ("content", text(&content))]);
            fields.extend(left.model_id.as_deref().map(|model| ("model".to_string(), text(model))));
            if !left.todos.is_empty() {
                fields.insert("todos".into(), to_convex(serde_json::to_value(&left.todos).unwrap_or_default()));
            }
            let data = data.clone();
            tokio::spawn(async move {
                if let Err(error) = keep(&data, fields).await {
                    tracing::warn!(%error, "an unfinished reply couldn't be saved");
                }
            });
        }
    }

    pub(super) fn filed(&mut self, chat: String, folder: Option<String>, prefs: super::shelf::Prefs) {
        self.shelf.put_in(&chat, folder.as_deref());
        self.shelf.set_prefs(&chat, |mine| *mine = prefs);
        self.act(Do::Open(chat));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_is_named_after_its_first_sentence() {
        assert_eq!(quick_title("  Fix the login.  Then test it"), "Fix the login");
        assert_eq!(quick_title("Add Apple Pay to checkout and have it covered with tests"), "Add Apple Pay to checkout and");
        assert_eq!(quick_title(""), "New chat");
        assert_eq!(quick_title(&"é".repeat(90)).chars().count(), 32);
        assert_eq!(clean_title("Title: \"Fix tab counting.\"\nok").as_deref(), Some("Fix tab counting"));
        assert_eq!((uuid().len(), &uuid()[14..15]), (36, "4"));
    }

    #[test]
    fn a_worktrees_branch_says_what_it_is_for() {
        let branch = thread_branch("Fix the cart, so it adds up right!", "my team");
        assert!(branch.starts_with("my-team/fix-the-cart-so-it-adds-") && branch.len() == 36, "{branch}");
        assert!(thread_branch("?", "").starts_with("thread-"));
    }

    #[test]
    fn what_it_is_doing_names_only_the_file() {
        assert_eq!(short_paths("Edit `src/app/route.ts` now"), "Edit route.ts now");
        assert_eq!(short_paths("Open https://a.com/b"), "Open https://a.com/b");
    }

    #[test]
    fn a_projects_rules_are_read_once_and_only_from_inside_it() {
        let folder = std::env::temp_dir().join(format!("kontinue-rules-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("AGENTS.md"), "Use bun.").unwrap();
        std::fs::write(folder.join("CLAUDE.md"), "@AGENTS.md\n@../secret.md\nBe kind.").unwrap();
        let told = instructions(folder.to_str().unwrap());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(told.matches("Use bun.").count(), 1);
        assert!(told.contains("@../secret.md\nBe kind."));
        assert_eq!(instructions("/nowhere/at/all"), "");
    }
}
