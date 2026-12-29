// One turn of the agent, from your message to its closing report.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use super::rules::{self, Args, Todo};
use super::skills::{self, Skill};
use super::text::{cap_tool_result, strip_artifacts, trim_tool_results, ContentFilter};
use super::{allow, prompts, tools, AgentEvent, AgentRequest, AgentResult, ExtraTool, Host, Step};
use crate::device::settings;
use crate::providers::{SAVER_RULES, ULTRA_RULES};
use crate::{subagents, threads};
use crate::{KodeChatRequest, KodeChatResponse, KodeStreamEvent};

/// Steps a turn may take, normally and with Ultra.
const DEFAULT_STEPS: usize = 80;
const ULTRA_STEPS: usize = 200;
/// A cut-off reply is continued at most this many times in a row.
const MAX_CONTINUATIONS: usize = 3;
/// Remind the model of its checklist after this many calls without an update.
const CHECKLIST_NUDGE_AFTER: usize = 5;
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(1_500), Duration::from_millis(4_000)];
const NOTHING_SAID: &str = "I couldn't finish that turn. Ask me to continue and I'll pick up from here.";

/// The network or the provider hiccuped. Usage limits, sign-in problems and
/// bad requests are not worth trying again.
fn is_transient(error: &str) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static FINAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\[\[limit-reset|\[\[auth-expired|usage limit|limit reached|plan|sign in|unauthori[sz]ed|forbidden|invalid|unknown model").expect("valid pattern")
    });
    static HICCUP: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)stream interrupted|request failed|error sending request|connection|timed? ?out|overloaded|temporarily|try again|\b(429|500|502|503|504|520|522|524)\b|empty response").expect("valid pattern")
    });
    !FINAL.is_match(error) && HICCUP.is_match(error)
}

fn mode_change_note(mode: &str) -> String {
    let what = match mode {
        "plan" => "Plan mode: read-only. Do not edit files or run commands; finish the plan instead.",
        "supervised" | "ask" => "Supervised: every edit and command now asks the user first.",
        "auto_edits" => "Accept edits: file edits run without asking; commands and deletes still ask.",
        "auto" => "Auto: edits and routine commands run without asking; deletes and risky commands ask.",
        "full_access" => "Full access: edits and commands run without asking.",
        other => &format!("Mode is now {other}."),
    };
    format!("(The user changed the permission mode during this turn. {what} Continue the task under it.)")
}

/// For the last allowed step: stop, and say what is left.
fn step_limit_prompt(todos: &[Todo]) -> String {
    let left: Vec<String> = todos.iter().filter(|todo| todo.open()).map(|todo| format!("\"{}\"", todo.title)).collect();
    let list = if left.is_empty() { String::new() } else { format!(" Still open: {}.", left.join(", ")) };
    format!("You have reached the step limit for this turn, so stop working now and write the closing report: what you did, and what is not done yet.{list} End by telling the user to send \"continue\" to carry on from there. Do not list tool names.")
}

fn looks_like_report(text: &str) -> bool {
    use regex::Regex;
    use std::sync::LazyLock;
    static DID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(did|done|finished|completed|changed|updated|fixed|added|removed)\b").expect("valid pattern")
    });
    static LEFT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(not done|didn't|did not|left|remaining|couldn't|could not|nothing left|everything is done|still pending)\b").expect("valid pattern")
    });
    text.trim().chars().count() > 40 && DID.is_match(text) && LEFT.is_match(text)
}

fn user(text: impl Into<Value>) -> Value {
    json!({ "role": "user", "content": text.into() })
}

fn assistant(text: &str) -> Value {
    json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { text.into() } })
}

/// A tool call the model made.
pub struct Call {
    id: String,
    pub name: String,
    pub args: Args,
}

fn calls_in(reply: &KodeChatResponse) -> Vec<Call> {
    let calls = reply.tool_calls.as_ref().and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    calls
        .iter()
        .map(|call| Call {
            id: call["id"].as_str().unwrap_or("").to_string(),
            name: call["function"]["name"].as_str().unwrap_or("").to_string(),
            args: match &call["function"]["arguments"] {
                Value::String(raw) => serde_json::from_str(raw).unwrap_or_default(),
                Value::Object(args) => args.clone(),
                _ => Args::new(),
            },
        })
        .collect()
}

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Working,
    /// Only the closing report is left.
    Report,
}

/// What has been said on screen this turn.
#[derive(Default)]
struct Screen {
    filter: ContentFilter,
    this_call: String,
    said_before: bool,
}

impl Screen {
    fn show(&mut self, host: &impl Host, text: String) {
        if text.is_empty() {
            return;
        }
        // Text from an earlier step is already there: a new paragraph, not
        // glued to its end.
        if self.this_call.trim().is_empty() && self.said_before && !text.trim().is_empty() {
            host.emit(AgentEvent::Text { delta: "\n\n".into() });
        }
        self.said_before |= !text.trim().is_empty();
        self.this_call.push_str(&text);
        host.emit(AgentEvent::Text { delta: text });
    }

    fn push(&mut self, host: &impl Host, delta: &str) {
        let ready = self.filter.push(delta);
        self.show(host, ready);
    }

    /// The reply ended: show the held-back rest. Returns all it said.
    fn end(&mut self, host: &impl Host) -> String {
        let rest = self.filter.flush();
        self.show(host, rest);
        self.filter = ContentFilter::default();
        std::mem::take(&mut self.this_call)
    }
}

/// The mode now, and messages sent since the last look.
struct Live {
    mode: String,
    sent: Vec<Value>,
}

async fn look(host: &impl Host, fallback: &str, take: bool) -> Live {
    let answer = host.ask("state", json!({ "take": take })).await.unwrap_or_default();
    if answer["stopped"] == true {
        host.stop();
    }
    Live {
        mode: answer["mode"].as_str().unwrap_or(fallback).to_string(),
        sent: answer["sent"].as_array().cloned().unwrap_or_default(),
    }
}

fn tools_for(request: &AgentRequest, mode: &str) -> Vec<Value> {
    if request.project_root.is_none() || request.mode == "design" {
        return Vec::new();
    }
    if request.answer_only {
        let quiet = |tool: &Value| !matches!(tools::name_of(tool), "update_todos" | "ask_options");
        return tools::for_mode("plan").into_iter().filter(quiet).collect();
    }
    let mut all = tools::for_mode(mode);
    if mode != "plan" {
        all.extend(request.mcp_tools.iter().cloned());
        all.extend(request.extra_tools.iter().map(|tool| tool.definition.clone()));
        if !request.subagents.is_empty() {
            all.push(subagents::definition(&request.subagents));
            all.extend(threads::definitions(&request.subagents));
        }
        #[cfg(feature = "native")]
        if request.chat_id.is_some() {
            all.extend(crate::pages::definitions(request.project_root.as_deref()));
        }
    }
    all
}

/// The parts of the system prompt that don't depend on the mode are built once.
struct Prompt {
    start: String,
    answer_only: bool,
}

impl Prompt {
    fn new(request: &AgentRequest, skills: &[Skill]) -> Self {
        let extra = request.extra_system_context.as_deref().unwrap_or("");
        if request.answer_only {
            return Self { start: extra.to_string(), answer_only: true };
        }
        let mut start = skills::context(request.project_root.as_deref(), skills);
        let active: Vec<String> =
            request.active_skills.iter().filter_map(|name| skills::find(skills, name)).map(Skill::render).collect();
        if !active.is_empty() {
            start.push_str("\n\nACTIVE SKILLS — you are using these skills for this task. Follow them over generic advice.\n");
            start.push_str(&active.join("\n\n---\n\n"));
        }
        if !extra.is_empty() {
            start.push_str(&format!("\n\n{extra}"));
        }
        let list = |rules: &[&str]| rules.iter().map(|rule| format!("\n- {rule}")).collect::<String>();
        if request.ultra {
            start.push_str(&format!("\n\nULTRA MODE{}\n- Your sub-agent tool is run_subagents.", list(&ULTRA_RULES)));
        }
        if request.token_saver {
            start.push_str(&format!("\n\nTOKEN SAVER{}", list(&SAVER_RULES)));
        }
        Self { start, answer_only: false }
    }

    fn for_mode(&self, mode: &str) -> String {
        if self.answer_only {
            return self.start.clone();
        }
        let plan = if mode == "plan" { format!("\n\n{}", prompts::PLAN_MODE) } else { String::new() };
        format!("{}{plan}\n\n{}\n\n{}{}", self.start, prompts::CLARIFY, prompts::FINISH, prompts::ARTIFACT_HINT)
    }
}

/// The model's own words, as the saved reply. Repeats are dropped.
fn closing_text(said: &[String], fallback: &str) -> String {
    let mut unique: Vec<&str> = Vec::new();
    for text in said {
        if unique.last() != Some(&text.as_str()) {
            unique.push(text);
        }
    }
    let prose = unique.join("\n\n").trim().to_string();
    if prose.is_empty() { fallback.to_string() } else { prose }
}

pub async fn run(host: &impl Host, request: AgentRequest) -> Result<AgentResult, String> {
    let root = request.project_root.as_deref();
    let mut messages = request.history.clone();
    let content = request.user_content.clone().filter(|parts| parts.as_array().is_none_or(|parts| !parts.is_empty()));
    messages.push(user(content.unwrap_or_else(|| request.user_text.as_str().into())));

    let mut mode = request.mode.clone();
    let has_tools = root.is_some() && mode != "design";
    let mut offered = tools_for(&request, &mode);
    let skills = skills::load(host.app(), root, &request.disabled_skills);
    let prompt = Prompt::new(&request, &skills);
    // A real task starts with a tool, usually the checklist: weaker models
    // otherwise paste code into the chat instead of acting.
    let start_with_tool =
        has_tools && !request.answer_only && (mode == "plan" || rules::implies_file_work(&request.user_text));

    let steps = request.max_iterations.unwrap_or(if request.ultra { ULTRA_STEPS } else { DEFAULT_STEPS }).max(1);
    let screen = Mutex::new(Screen::default());
    let mut phase = Phase::Working;
    let mut todos: Vec<Todo> = Vec::new();
    let mut since_checklist = 0;
    let mut did_work = false;
    let mut continuations = 0;
    let mut said: Vec<String> = Vec::new();
    let mut result =
        AgentResult { content: String::new(), usage: None, tokens_consumed: 0, loaded_skills: Vec::new(), stopped: false };

    for step in 0..steps {
        let live = look(host, &mode, step > 0).await;
        if host.stopped() {
            result.stopped = true;
            break;
        }
        // Sent while the last step ran: part of the work from here on, and
        // the reply to it starts in a new bubble.
        if !live.sent.is_empty() {
            messages.extend(live.sent.into_iter().map(user));
            screen.lock().unwrap().said_before = false;
            phase = Phase::Working;
        }
        if request.context_budget.is_some() || request.token_saver {
            trim_tool_results(&mut messages, request.context_budget.unwrap_or(0), request.token_saver);
        }
        if live.mode != mode && live.mode != "design" {
            mode = live.mode;
            offered = tools_for(&request, &mode);
            if step > 0 {
                messages.push(user(mode_change_note(&mode)));
            }
        }

        let last_step = step + 1 == steps;
        let finishing = last_step || phase == Phase::Report;
        if last_step && phase != Phase::Report {
            messages.push(user(step_limit_prompt(&todos)));
        }
        let with_tools = !finishing && !offered.is_empty();
        let chat = KodeChatRequest {
            model_id: request.model_id.clone(),
            messages: messages.clone(),
            tools: with_tools.then(|| offered.clone().into()),
            // Not the checklist itself: asking you first must stay possible.
            tool_choice: with_tools.then(|| if step == 0 && start_with_tool { "required" } else { "auto" }.into()),
            system_context: Some(prompt.for_mode(&mode)),
            reasoning_enabled: request.reasoning_enabled,
            kontinue_server: Some(true),
            session_token: None,
            fast: Some(request.fast),
            kontinue_surface: Some("kode".into()),
            reasoning_effort: request.reasoning_effort.clone(),
        };
        let reply = call_model(host, chat, &screen).await?;
        let shown = screen.lock().unwrap().end(host);
        let Some(reply) = reply else {
            // Stopped mid-reply: keep what it had written.
            said.extend(Some(shown.trim().to_string()).filter(|text| !text.is_empty()));
            result.stopped = true;
            break;
        };
        result.tokens_consumed += reply.usage.as_ref().and_then(|usage| {
            usage.total_tokens.or_else(|| Some(usage.input_tokens.unwrap_or(0) + usage.output_tokens.unwrap_or(0)))
        }).unwrap_or(0);
        let calls = calls_in(&reply);
        let text = strip_artifacts(&reply.content);
        said.extend(Some(text.trim().to_string()).filter(|text| !text.is_empty()));
        result.usage = reply.usage.or(result.usage);

        if calls.is_empty() && !last_step {
            // Cut off with nothing to run: ask for the rest instead of ending
            // on half a sentence.
            if reply.truncated {
                continuations += 1;
                if continuations > MAX_CONTINUATIONS {
                    return Err("The model kept getting cut off before finishing its reply. This usually means a single step was too large. Ask it to continue in smaller steps, or switch models.".into());
                }
                messages.extend([assistant(&text), user(prompts::CONTINUE_CUT_OFF)]);
                continue;
            }
            continuations = 0;
            if phase == Phase::Working {
                let had_task = !request.answer_only && (did_work || !todos.is_empty());
                if todos.iter().any(Todo::open) {
                    messages.extend([assistant(&text), user(prompts::CHECKLIST_UNFINISHED)]);
                    continue;
                }
                if had_task && !looks_like_report(&text) {
                    phase = Phase::Report;
                    messages.extend([assistant(&text), user(prompts::CLOSING_REPORT)]);
                    continue;
                }
            }
            // A last look: a message sent while this reply was being written.
            let sent = look(host, &mode, true).await.sent;
            if !sent.is_empty() {
                if !text.is_empty() {
                    messages.push(assistant(&text));
                }
                messages.extend(sent.into_iter().map(user));
                screen.lock().unwrap().said_before = false;
                phase = Phase::Working;
                continue;
            }
        }
        if finishing || calls.is_empty() {
            break;
        }
        continuations = 0;

        let mut asked = assistant(&text);
        asked["tool_calls"] = reply.tool_calls.unwrap_or_default();
        messages.push(asked);
        let updates_checklist = calls.iter().any(|call| call.name == "update_todos");
        did_work |= calls.iter().any(|call| call.name != "update_todos");
        since_checklist = if updates_checklist { 0 } else { since_checklist + calls.len() };

        for call in calls {
            let mode = look(host, &mode, false).await.mode;
            if host.stopped() {
                break;
            }
            let turn = Turn { host, request: &request, skills: &skills, mode: &mode };
            let output = turn.call(&call, &mut todos).await;
            if call.name == "load_skill" && skills::find(&skills, rules::text(&call.args, "name")).is_some() {
                result.loaded_skills.push(rules::text(&call.args, "name").to_string());
            }
            let output = if request.token_saver { cap_tool_result(output) } else { output };
            messages.push(json!({ "role": "tool", "tool_call_id": call.id, "content": output }));
        }
        if since_checklist >= CHECKLIST_NUDGE_AFTER && todos.iter().any(|todo| todo.status == "in_progress") {
            since_checklist = 0;
            messages.push(user(prompts::PROGRESS_CHECK));
        }
    }

    result.stopped |= host.stopped();
    result.content = closing_text(&said, if result.stopped { "_Stopped._" } else { NOTHING_SAID });
    Ok(result)
}

/// One reply, with two more tries when the network or provider hiccups.
/// None when you stopped it.
async fn call_model(host: &impl Host, chat: KodeChatRequest, screen: &Mutex<Screen>) -> Result<Option<KodeChatResponse>, String> {
    let on_event = |event: KodeStreamEvent| {
        if host.stopped() {
            return;
        }
        match event {
            KodeStreamEvent::Reasoning { delta } => host.emit(AgentEvent::Reasoning { delta }),
            KodeStreamEvent::Content { delta } => screen.lock().unwrap().push(host, &delta),
        }
    };
    let mut delays = RETRY_DELAYS.into_iter();
    loop {
        let reply = tokio::select! {
            biased;
            () = host.until_stopped() => return Ok(None),
            reply = host.chat(chat.clone(), &on_event) => reply,
        };
        let error = match reply {
            Ok(reply) => return Ok(Some(reply)),
            Err(error) => error,
        };
        let Some(delay) = delays.next().filter(|_| is_transient(&error)) else { return Err(error) };
        tokio::select! {
            () = host.until_stopped() => return Ok(None),
            () = tokio::time::sleep(delay) => {}
        }
    }
}

// ─── Tool calls ─────────────────────────────────────────────────────────────

struct Turn<'a, H: Host> {
    host: &'a H,
    request: &'a AgentRequest,
    skills: &'a [Skill],
    mode: &'a str,
}

impl<H: Host> Turn<'_, H> {
    fn show(&self, step: &Step) {
        self.host.emit(AgentEvent::Step { step: step.clone() });
    }

    /// Show how a step ended; returns what the model is told.
    fn end(&self, mut step: Step, state: &'static str, output: String) -> String {
        step.state = state;
        step.result = Some(output.clone());
        self.show(&step);
        output
    }

    fn finish(&self, step: Step, output: Result<String, String>) -> String {
        match output {
            Ok(output) => self.end(step, "done", output),
            Err(error) => format!("Error: {}", self.end(step, "error", error)),
        }
    }

    /// Ask you. Err holds what the model is told when you say no.
    async fn approve(&self, step: &mut Step, declined: &str) -> Result<(), String> {
        step.state = "pending-approval";
        step.remember = allow::can_remember(&step.name, &step.args);
        self.show(step);
        let answer = self.host.ask("approval", json!({ "step": step })).await.unwrap_or_default();
        step.state = "running";
        step.remember = None;
        if answer["approved"] == true {
            return Ok(());
        }
        Err(match answer["note"].as_str().filter(|note| !note.is_empty()) {
            Some(note) => format!("{declined} They said what to do instead: {note}"),
            None => declined.to_string(),
        })
    }

    /// One call, with the plugins' hooks around it.
    async fn call(&self, call: &Call, todos: &mut Vec<Todo>) -> String {
        let extra = self.request.extra_tools.iter().find(|tool| tools::name_of(&tool.definition) == call.name);
        let about = json!({ "name": call.name, "args": call.args });
        let mut step = Step {
            id: call.id.clone(),
            name: call.name.clone(),
            args: call.args.clone(),
            description: rules::describe(&call.name, &call.args),
            state: "running",
            result: None,
            remember: None,
        };
        let root = self.request.project_root.as_deref();
        let session = self.request.chat_id.as_deref().unwrap_or_default();
        if let Some(root) = root {
            if let Some(reason) = self.host.hook(root, session, call, None).await.blocked {
                return self.end(step, "rejected", format!("Blocked by a plugin hook: {reason}"));
            }
        }
        if extra.is_some() {
            let label = self.host.ask("describe", about).await.unwrap_or_default();
            step.description = label.as_str().map_or(step.description, str::to_string);
        }
        let output = match extra {
            Some(tool) => self.app_tool(tool, step).await,
            None if call.name == subagents::TOOL && !self.request.subagents.is_empty() => self.sub_agents(step).await,
            None if threads::answers(&call.name) && (!threads::TOOLS.contains(&call.name.as_str()) || !self.request.subagents.is_empty()) => self.threads(step).await,
            None => self.built_in(step, todos).await,
        };
        let Some(root) = root else { return output };
        let notes = self.host.hook(root, session, call, Some(&output)).await.context;
        std::iter::once(output).chain(notes).collect::<Vec<_>>().join("\n\n")
    }

    /// Ask first in the modes that ask. Err holds what the model is told.
    async fn may_start(&self, mut step: Step, ask: bool) -> Result<Step, String> {
        if self.mode == "plan" {
            let refused = format!("Refused: {} is not allowed in Plan mode (read-only).", step.name);
            return Err(self.end(step, "rejected", refused));
        }
        if ask && matches!(self.mode, "supervised" | "ask") {
            if let Err(told) = self.approve(&mut step, "The user declined.").await {
                return Err(self.end(step, "rejected", told));
            }
        }
        self.show(&step);
        Ok(step)
    }

    async fn sub_agents(&self, mut step: Step) -> String {
        step.description = subagents::describe(&step.args);
        let step = match self.may_start(step, true).await {
            Ok(step) => step,
            Err(told) => return told,
        };
        let (Some(app), Some(root)) = (self.host.app(), self.request.project_root.as_deref()) else {
            return self.finish(step, Err("Open a project first.".into()));
        };
        let chat = self.request.chat_id.clone();
        let output = subagents::run_tool(app, root, &step.args, &self.request.subagents, chat, self.host.until_stopped()).await;
        self.finish(step, output)
    }

    async fn threads(&self, mut step: Step) -> String {
        step.description = threads::describe(&step.name, &step.args);
        let asks = step.name != threads::READ;
        #[cfg(feature = "native")]
        let asks = asks && !(crate::pages::TOOLS.contains(&step.name.as_str()) && crate::pages::only_looks(&step.name, &step.args));
        let step = match self.may_start(step, asks).await {
            Ok(step) => step,
            Err(told) => return told,
        };
        let Some(app) = self.host.app() else {
            return self.finish(step, Err("This needs Kontinue's window.".into()));
        };
        let who = threads::Who { chat: self.request.chat_id.clone(), root: self.request.project_root.clone() };
        let output = tokio::select! {
            output = threads::call(app, &step.name, &step.args, &who) => output,
            () = self.host.until_stopped() => Err("Stopped.".into()),
        };
        self.finish(step, output)
    }

    async fn app_tool(&self, tool: &ExtraTool, step: Step) -> String {
        let step = match self.may_start(step, tool.needs_approval).await {
            Ok(step) => step,
            Err(told) => return told,
        };
        let answer = self.host.ask("tool", json!({ "name": step.name, "args": step.args })).await;
        let answer = answer.map(|output| output.as_str().unwrap_or("").to_string());
        self.finish(step, answer)
    }

    async fn built_in(&self, mut step: Step, todos: &mut Vec<Todo>) -> String {
        let (host, app, root) = (self.host, self.host.app(), self.request.project_root.as_deref());
        let name = step.name.clone();
        if let Some((server, tool)) = name.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
            return self.mcp(step, server, tool).await;
        }
        if tools::is_web(&name) {
            self.show(&step);
            let output = tools::web(host, &name, &step.args).await;
            return self.finish(step, output);
        }
        match name.as_str() {
            "update_todos" => {
                *todos = rules::normalize_todos(step.args.get("todos"));
                host.emit(AgentEvent::Todos { todos: todos.clone() });
                return format!("Updated plan ({} item{}).", todos.len(), if todos.len() == 1 { "" } else { "s" });
            }
            "ask_options" => {
                step.state = "pending-options";
                self.show(&step);
                let picked = host.ask("options", json!({ "step": step })).await.unwrap_or_default();
                let picked: Vec<&str> = picked.as_array().map(Vec::as_slice).unwrap_or_default().iter().filter_map(Value::as_str).collect();
                let output = match picked.is_empty() {
                    true => "User did not select anything.".to_string(),
                    false => format!("User selected: {}", picked.join(", ")),
                };
                return self.end(step, "done", output);
            }
            "load_skill" | "read_skill_file" => {
                let wanted = rules::text(&step.args, "name");
                let path = rules::text(&step.args, "path");
                let output = match skills::find(self.skills, wanted) {
                    None => {
                        let all: Vec<&str> = self.skills.iter().map(|skill| skill.name.as_str()).collect();
                        format!("No skill named \"{wanted}\". Available: {}", all.join(", "))
                    }
                    Some(skill) if name == "load_skill" => {
                        let files: String = skill.files(app, root).iter().map(|file| format!("\n- {file}")).collect();
                        format!("{}{}", skill.render(), if files.is_empty() { files } else { format!("\n\nAvailable files:{files}") })
                    }
                    Some(skill) => skill.read(app, root, path).unwrap_or_else(|error| format!("Could not read {path}: {error}")),
                };
                return self.end(step, "done", output);
            }
            _ => {}
        }
        let Some(root) = root else {
            return self.end(step, "error", "No project folder is open, so file tools are unavailable.".into());
        };
        // Also when the model names a tool it wasn't offered.
        if !rules::allowed_in(&name, self.mode) || self.request.answer_only && rules::needs_approval(&name, "supervised", &step.args) {
            return self.end(step, "rejected", format!("Refused: {name} is not allowed in Plan mode (read-only)."));
        }
        if rules::needs_approval(&name, self.mode, &step.args) && !allow::is_allowed(&settings::read(), root, &name, &step.args) {
            if let Err(told) = self.approve(&mut step, "The user rejected this action.").await {
                return self.end(step, "rejected", told);
            }
        }
        self.show(&step);
        let output = tools::run(host, &name, &step.args, root, self.request.chat_id.as_deref(), self.mode).await;
        let output = self.finish(step, output);
        if output.is_empty() { "(done)".into() } else { output }
    }

    /// Tools of connected servers ask once; the answer is remembered.
    async fn mcp(&self, mut step: Step, server: &str, tool: &str) -> String {
        if self.mode == "plan" || self.request.answer_only {
            let refused = format!("Refused: {} is not allowed in Plan mode (read-only).", step.name);
            return self.end(step, "rejected", refused);
        }
        let name = step.name.clone();
        let saved = self.host.ask("mcpPermission", json!({ "name": name })).await.unwrap_or_default();
        if saved == "deny" {
            return self.end(step, "rejected", "Blocked by a saved permission.".into());
        }
        if self.mode != "full_access" && saved != "allow" {
            let answer = self.approve(&mut step, "The user rejected this action.").await;
            // Stopping the turn is not a "never".
            if !self.host.stopped() {
                let permission = if answer.is_ok() { "allow" } else { "deny" };
                self.host.emit(AgentEvent::McpPermission { name, permission });
            }
            if let Err(told) = answer {
                return self.end(step, "rejected", told);
            }
        }
        self.show(&step);
        match self.host.mcp(server, tool, Value::Object(step.args.clone())).await {
            Ok(result) => {
                let (content, failed) = tools::mcp_result(&result);
                let content = self.end(step, "done", content);
                if failed { format!("Error: {content}") } else { content }
            }
            Err(error) => self.finish(step, Err(error)),
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
