// The loop against a scripted model and a scripted window.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use tauri::AppHandle;

use super::*;
use crate::plugin_hooks::Outcome;
use crate::KodeChatUsage;

type Answers = Box<dyn Fn(&str, &Value) -> Value + Send + Sync>;

struct Script {
    replies: Mutex<VecDeque<Result<KodeChatResponse, String>>>,
    asked: Mutex<Vec<KodeChatRequest>>,
    events: Mutex<Vec<AgentEvent>>,
    answers: Answers,
    stopped: AtomicBool,
}

impl Script {
    fn new(replies: Vec<Result<KodeChatResponse, String>>, answers: impl Fn(&str, &Value) -> Value + Send + Sync + 'static) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            asked: Default::default(),
            events: Default::default(),
            answers: Box::new(answers),
            stopped: AtomicBool::new(false),
        }
    }

    /// The state each tool step ended in.
    fn ends(&self) -> Vec<(String, &'static str, String)> {
        let events = self.events.lock().unwrap();
        let steps = events.iter().filter_map(|event| match event {
            AgentEvent::Step { step } => step.result.clone().map(|result| (step.name.clone(), step.state, result)),
            _ => None,
        });
        steps.collect()
    }

    fn shown(&self) -> String {
        let events = self.events.lock().unwrap();
        events.iter().filter_map(|event| if let AgentEvent::Text { delta } = event { Some(delta.as_str()) } else { None }).collect()
    }

    /// The messages of the nth model call.
    fn sent(&self, call: usize) -> String {
        Value::from(self.asked.lock().unwrap()[call].messages.clone()).to_string()
    }

    fn calls(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

impl Host for Script {
    fn emit(&self, event: AgentEvent) {
        self.events.lock().unwrap().push(event);
    }
    async fn ask(&self, kind: &'static str, payload: Value) -> Result<Value, String> {
        Ok((self.answers)(kind, &payload))
    }
    async fn hook(&self, _: &str, _: &str, call: &Call, result: Option<&str>) -> Outcome {
        let ask = |kind| (self.answers)(kind, &json!({ "name": call.name }));
        match result {
            None => Outcome { blocked: ask("hookBefore").as_str().map(str::to_string), context: Vec::new() },
            Some(_) => Outcome { blocked: None, context: ask("hookAfter").as_str().map(str::to_string).into_iter().collect() },
        }
    }
    async fn chat(&self, request: KodeChatRequest, on_event: &(dyn Fn(KodeStreamEvent) + Send + Sync)) -> Result<KodeChatResponse, String> {
        self.asked.lock().unwrap().push(request);
        let next = self.replies.lock().unwrap().pop_front();
        let Some(reply) = next else {
            // Out of script: a reply that hangs half way, until it is stopped.
            on_event(KodeStreamEvent::Content { delta: "Half of a long sentence".into() });
            self.stop();
            return std::future::pending().await;
        };
        if let Ok(reply) = &reply {
            on_event(KodeStreamEvent::Content { delta: reply.content.clone() });
        }
        reply
    }
    async fn mcp(&self, _: &str, tool: &str, _: Value) -> Result<Value, String> {
        Ok(json!({ "content": [{ "type": "text", "text": format!("ran {tool}") }] }))
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
    async fn until_stopped(&self) {
        while !self.stopped() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    }
    fn app(&self) -> Option<&AppHandle> {
        None
    }
}

fn says(content: &str) -> Result<KodeChatResponse, String> {
    calls(content, &[])
}

fn calls(content: &str, tools: &[(&str, Value)]) -> Result<KodeChatResponse, String> {
    let list: Vec<Value> = tools
        .iter()
        .enumerate()
        .map(|(i, (name, args))| json!({ "id": format!("c{i}"), "type": "function", "function": { "name": name, "arguments": args.to_string() } }))
        .collect();
    Ok(KodeChatResponse {
        content: content.into(),
        reasoning: None,
        usage: Some(KodeChatUsage { input_tokens: Some(8), output_tokens: Some(2), reasoning_tokens: None, total_tokens: Some(10) }),
        resolved_model_id: "m".into(),
        tool_calls: (!list.is_empty()).then(|| list.into()),
        finish_reason: None,
        truncated: false,
    })
}

const REPORT: &str = "I added the file you asked for. Nothing left to do on this one.";

/// A project folder of its own, removed afterwards.
struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("kode-agent-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn request(&self, mode: &str, more: Value) -> AgentRequest {
        let mut request = json!({
            "runId": "r", "modelId": "m", "history": [], "userText": "say hello", "mode": mode, "projectRoot": self.0,
        });
        request.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
        serde_json::from_value(request).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(path: &str) -> (&'static str, Value) {
    ("write_file", json!({ "path": path, "content": "hi" }))
}

fn nothing(_: &str, _: &Value) -> Value {
    Value::Null
}

#[tokio::test]
async fn works_until_the_report() {
    let project = Project::new();
    let script = Script::new(vec![calls("On it.", &[write("a.txt")]), says(REPORT)], nothing);
    let result = run(&script, project.request("auto_edits", json!({ "userText": "add a file" }))).await.unwrap();
    assert_eq!(std::fs::read_to_string(project.0.join("a.txt")).unwrap(), "hi");
    assert_eq!(result.content, format!("On it.\n\n{REPORT}"));
    assert_eq!(script.shown(), result.content);
    assert_eq!((result.tokens_consumed, result.stopped), (20, false));
    let asked = script.asked.lock().unwrap();
    assert_eq!(asked[0].tool_choice, Some("required".into()));
    assert_eq!(asked[1].tool_choice, Some("auto".into()));
    assert_eq!(asked[1].messages.last().unwrap()["content"], "Wrote a.txt");
    let changed = script.events.lock().unwrap().iter().any(|event| matches!(event, AgentEvent::FileChange { .. }));
    assert!(changed);
}

#[tokio::test]
async fn a_no_leaves_the_project_alone_and_passes_on_the_note() {
    let project = Project::new();
    let script = Script::new(vec![calls("", &[write("a.txt")]), says(REPORT)], |kind, _| match kind {
        "approval" => json!({ "approved": false, "note": "use b.txt" }),
        _ => Value::Null,
    });
    run(&script, project.request("supervised", json!({}))).await.unwrap();
    assert!(!project.0.join("a.txt").exists());
    assert_eq!(script.ends()[0].1, "rejected");
    assert!(script.sent(1).contains("use b.txt"));
}

#[tokio::test]
async fn no_answer_is_a_no() {
    let project = Project::new();
    let script = Script::new(vec![calls("", &[write("a.txt")]), says(REPORT)], nothing);
    run(&script, project.request("supervised", json!({}))).await.unwrap();
    assert!(!project.0.join("a.txt").exists());
}

#[tokio::test]
async fn a_saved_rule_runs_its_command_without_asking_and_nothing_else() {
    let project = Project::new();
    let rules = json!([{ "root": project.0, "tool": "run_command", "pattern": "touch", "createdAt": 1 }]);
    crate::device::settings::settings_update(json!({ "kodeAllowRules": rules }).as_object().unwrap().clone());
    let commands = [("run_command", json!({ "command": "touch a" })), ("run_command", json!({ "command": "touch b & touch c" })), ("run_command", json!({ "command": "git status" }))];
    let offered = std::sync::Arc::new(Mutex::new(Vec::new()));
    let seen = offered.clone();
    let script = Script::new(vec![calls("", &commands), says(REPORT)], move |kind, about| {
        if kind == "approval" {
            seen.lock().unwrap().push(about["step"]["remember"].clone());
        }
        Value::Null
    });
    run(&script, project.request("supervised", json!({}))).await.unwrap();
    assert!(project.0.join("a").exists() && !project.0.join("b").exists());
    // Two commands at once can't be remembered; one can.
    assert_eq!(*offered.lock().unwrap(), [Value::Null, json!("git status")]);
    assert_eq!(script.ends().iter().map(|end| end.1).collect::<Vec<_>>(), ["done", "rejected", "rejected"]);
}

#[tokio::test]
async fn plan_mode_refuses_even_tools_it_never_offered() {
    let project = Project::new();
    let app_tool = json!({ "definition": { "function": { "name": "run_subagents" } } });
    let tools = [write("a.txt"), ("run_command", json!({ "command": "touch b" })), ("run_subagents", json!({})), ("mcp__x__do", json!({}))];
    let script = Script::new(vec![calls("", &tools), says(REPORT)], |kind, _| match kind {
        "approval" => json!({ "approved": true }),
        _ => Value::Null,
    });
    run(&script, project.request("plan", json!({ "extraTools": [app_tool] }))).await.unwrap();
    assert_eq!(std::fs::read_dir(&project.0).unwrap().count(), 0);
    assert_eq!(script.ends().iter().map(|end| end.1).collect::<Vec<_>>(), ["rejected"; 4]);
}

#[tokio::test]
async fn an_answer_only_run_never_changes_anything() {
    let project = Project::new();
    let script = Script::new(vec![calls("", &[write("a.txt")]), says("Looks fine.")], nothing);
    let request = project.request("full_access", json!({ "answerOnly": true, "extraSystemContext": "Review it." }));
    let result = run(&script, request).await.unwrap();
    assert!(!project.0.join("a.txt").exists());
    assert_eq!(result.content, "Looks fine.");
    assert_eq!(script.asked.lock().unwrap()[0].system_context.as_deref(), Some("Review it."));
}

#[tokio::test]
async fn a_mode_change_applies_to_the_next_step() {
    let project = Project::new();
    let looks = AtomicUsize::new(0);
    let script = Script::new(vec![calls("", &[write("a.txt")]), calls("", &[write("b.txt")]), says(REPORT)], move |kind, _| match kind {
        // Before step one, its call, then before step two.
        "state" if looks.fetch_add(1, Ordering::Relaxed) >= 2 => json!({ "mode": "plan" }),
        "state" => json!({ "mode": "full_access" }),
        _ => Value::Null,
    });
    run(&script, project.request("full_access", json!({}))).await.unwrap();
    assert!(project.0.join("a.txt").exists() && !project.0.join("b.txt").exists());
    assert!(script.sent(1).contains("The user changed the permission mode"));
    assert!(script.asked.lock().unwrap()[1].system_context.as_ref().unwrap().contains("PLAN MODE"));
}

#[tokio::test]
async fn an_unfinished_checklist_keeps_it_going() {
    let project = Project::new();
    let list = |status: &str| ("update_todos", json!({ "todos": [{ "title": "One", "status": status }] }));
    let script = Script::new(
        vec![calls("", &[list("in_progress")]), says("Done for now."), calls("", &[list("completed")]), says("Fine."), says(REPORT)],
        nothing,
    );
    let result = run(&script, project.request("auto", json!({}))).await.unwrap();
    assert!(script.sent(2).contains("unfinished items"));
    assert!(script.sent(4).contains("closing report"));
    assert!(script.asked.lock().unwrap()[4].tools.is_none());
    assert!(result.content.ends_with(REPORT));
}

#[tokio::test]
async fn the_last_step_says_what_is_left() {
    let project = Project::new();
    let list = ("update_todos", json!({ "todos": [{ "title": "Add the store" }, { "title": "Dropped", "status": "cancelled" }] }));
    let script = Script::new(vec![calls("", &[list]), says("Stopped at the store.")], nothing);
    run(&script, project.request("auto", json!({ "maxIterations": 2 }))).await.unwrap();
    let asked = script.asked.lock().unwrap()[1].messages.last().unwrap()["content"].to_string();
    assert!(asked.contains(r#"Still open: \"Add the store\"."#) && !asked.contains("Dropped"));
    assert!(!step_limit_prompt(&[]).contains("Still open"));
}

#[tokio::test]
async fn a_cut_off_reply_is_continued_but_not_forever() {
    let cut = || says("Half").map(|reply| KodeChatResponse { truncated: true, ..reply });
    let project = Project::new();
    let script = Script::new(vec![cut(), says("the rest")], nothing);
    let result = run(&script, project.request("auto", json!({}))).await.unwrap();
    assert!(script.sent(1).contains("did not run"));
    assert_eq!(result.content, "Half\n\nthe rest");

    let script = Script::new(vec![cut(), cut(), cut(), cut()], nothing);
    assert!(run(&script, project.request("auto", json!({}))).await.unwrap_err().contains("cut off"));
}

#[tokio::test(start_paused = true)]
async fn hiccups_are_retried_and_refusals_are_not() {
    let project = Project::new();
    let down = || Err("OpenRouter returned 503: overloaded".to_string());
    let script = Script::new(vec![down(), down(), says("Hello")], nothing);
    assert_eq!(run(&script, project.request("auto", json!({}))).await.unwrap().content, "Hello");

    let script = Script::new(vec![Err("You've reached your weekly usage limit.\n[[limit-reset:123]]".into()), says("no")], nothing);
    assert!(run(&script, project.request("auto", json!({}))).await.is_err());
    assert_eq!(script.calls(), 1);

    for error in ["Kontinue stream interrupted: connection reset", "Kontinue request failed: error sending request", "The model provider returned an error. Try again."] {
        assert!(is_transient(error), "{error}");
    }
    for error in ["Sign in to use Kode.\n[[auth-expired]]", "Unknown Kode model.", "Invalid request body."] {
        assert!(!is_transient(error), "{error}");
    }
}

#[tokio::test]
async fn stopping_keeps_what_was_written() {
    let project = Project::new();
    let script = Script::new(vec![], nothing);
    let result = run(&script, project.request("auto", json!({}))).await.unwrap();
    assert!(result.stopped);
    assert_eq!(result.content, "Half of a long sentence");
}

#[tokio::test]
async fn stopping_skips_the_calls_that_have_not_started() {
    let project = Project::new();
    let looks = AtomicUsize::new(0);
    let script = Script::new(vec![calls("", &[write("a.txt"), write("b.txt"), write("c.txt")])], move |kind, _| match kind {
        // The third look is the one before b.txt.
        "state" => json!({ "stopped": looks.fetch_add(1, Ordering::Relaxed) >= 2 }),
        _ => Value::Null,
    });
    let result = run(&script, project.request("full_access", json!({}))).await.unwrap();
    assert!(result.stopped && project.0.join("a.txt").exists());
    assert!(!project.0.join("b.txt").exists() && !project.0.join("c.txt").exists());
    assert_eq!(result.content, "_Stopped._");
}

#[tokio::test]
async fn messages_sent_meanwhile_join_the_work() {
    let project = Project::new();
    let sent = AtomicBool::new(false);
    let script = Script::new(vec![says("First answer."), says("Second answer.")], move |kind, payload| match kind {
        "state" if payload["take"] == true && !sent.swap(true, Ordering::Relaxed) => json!({ "sent": ["and this?"] }),
        _ => Value::Null,
    });
    let result = run(&script, project.request("auto", json!({}))).await.unwrap();
    assert!(script.sent(1).contains("and this?"));
    assert_eq!(result.content, "First answer.\n\nSecond answer.");
}

#[tokio::test]
async fn plugins_can_block_a_call_and_add_to_its_result() {
    let project = Project::new();
    let script = Script::new(vec![calls("", &[write("a.txt"), ("list_dir", json!({}))]), says(REPORT)], |kind, payload| match kind {
        "hookBefore" if payload["name"] == "write_file" => json!("not here"),
        "hookAfter" => json!("a note"),
        _ => Value::Null,
    });
    let request = project.request("full_access", json!({}));
    run(&script, request).await.unwrap();
    assert!(!project.0.join("a.txt").exists());
    assert!(script.sent(1).contains("Blocked by a plugin hook: not here"));
    assert!(script.sent(1).contains(r"(empty directory)\n\na note"));
}

#[tokio::test]
async fn server_tools_ask_once_and_remember() {
    let project = Project::new();
    let with = |saved: &'static str| {
        Script::new(vec![calls("", &[("mcp__x__do", json!({}))]), says(REPORT)], move |kind, _| match kind {
            "mcpPermission" => json!(saved),
            "approval" => json!({ "approved": true }),
            _ => Value::Null,
        })
    };
    let asked = with("");
    run(&asked, project.request("auto", json!({}))).await.unwrap();
    assert_eq!(asked.ends()[0].2, "ran do");
    let remembered = asked.events.lock().unwrap().iter().any(|event| matches!(event, AgentEvent::McpPermission { permission: "allow", .. }));
    assert!(remembered);
    let denied = with("deny");
    run(&denied, project.request("full_access", json!({}))).await.unwrap();
    assert_eq!(denied.ends()[0].1, "rejected");
}

#[tokio::test]
async fn without_a_project_it_is_a_plain_chat() {
    let project = Project::new();
    let script = Script::new(vec![says("Hello")], nothing);
    run(&script, project.request("auto", json!({ "projectRoot": null }))).await.unwrap();
    assert!(script.asked.lock().unwrap()[0].tools.is_none());
}

/// The window reads these by name (src/lib/kode-agent.ts, and its test).
#[test]
fn events_look_the_way_the_window_reads_them() {
    let step = Step { id: "c".into(), name: "read_file".into(), args: Default::default(), description: "Read".into(), state: "done", result: Some("x".into()), remember: None };
    let usage = KodeChatUsage { input_tokens: Some(1), output_tokens: None, reasoning_tokens: None, total_tokens: None };
    let result = AgentResult { content: "ok".into(), usage: Some(usage), tokens_consumed: 3, loaded_skills: vec![], stopped: false };
    let events = [
        AgentEvent::Text { delta: "a".into() },
        AgentEvent::Step { step },
        AgentEvent::FileChange { root: "/p".into(), path: "a".into(), kind: "write".into() },
        AgentEvent::McpPermission { name: "mcp__x__do".into(), permission: "allow" },
        AgentEvent::Ask { call_id: 7, kind: "state", payload: json!({ "take": true }) },
        AgentEvent::Done { result },
        AgentEvent::Failed { message: "no".into() },
    ];
    assert_eq!(
        serde_json::to_value(events).unwrap(),
        json!([
            { "type": "text", "delta": "a" },
            { "type": "step", "step": { "id": "c", "name": "read_file", "args": {}, "description": "Read", "state": "done", "result": "x" } },
            { "type": "fileChange", "root": "/p", "path": "a", "kind": "write" },
            { "type": "mcpPermission", "name": "mcp__x__do", "permission": "allow" },
            { "type": "ask", "callId": 7, "kind": "state", "payload": { "take": true } },
            { "type": "done", "result": { "content": "ok", "usage": { "input_tokens": 1, "output_tokens": null, "reasoning_tokens": null, "total_tokens": null }, "tokensConsumed": 3, "loadedSkills": [], "stopped": false } },
            { "type": "failed", "message": "no" },
        ])
    );
}
