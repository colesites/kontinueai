// Threads an agent works with: it starts them on any model, writes to them and
// reads them. They stand under its own thread, and you can open each. Every
// agent gets the same three tools, the CLI ones through Kontinue's MCP server.

use std::time::Duration;

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::agent::Args;
use crate::inbox::{first_line, published};
use crate::subagents::{names, resolve, Model};
use crate::{desk, schedule};

pub const START: &str = "start_thread";
pub const MESSAGE: &str = "message_thread";
pub const READ: &str = "read_thread";
pub const TOOLS: [&str; 3] = [START, MESSAGE, READ];

const LOOK_EVERY: Duration = Duration::from_secs(1);

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub fields: Value,
    pub required: &'static [&'static str],
}

pub fn tools(longest: u64) -> Vec<Tool> {
    let s = |about: &str| json!({ "type": "string", "description": about });
    vec![
        Tool {
            name: START,
            about: "Start a new Kontinue thread with a first prompt and go on with your own work. It stands under your thread, the user sees it live and can open it. Call it once per thread when the user asks for threads, for another chat, or for several models each in a chat of its own; not on your own idea, since every thread uses the user's tokens. It knows nothing of this conversation, so write a complete prompt. Answers with its id for read_thread and message_thread.",
            fields: json!({
                "prompt": s("The first message."),
                "model": s("Name or id from list_models, as the user said it. Leave out to use the model of this thread."),
                "title": s("A short title."),
                "project_path": s("Folder of the project. Defaults to this one."),
            }),
            required: &["prompt"],
        },
        Tool {
            name: MESSAGE,
            about: "Send a message to another Kontinue thread. If it is at work, it reads the message once it is done.",
            fields: json!({ "thread_id": s("Its id, from start_thread or list_threads."), "message": s("The message.") }),
            required: &["thread_id", "message"],
        },
        Tool {
            name: READ,
            about: "Read another Kontinue thread: whether it is still at work, what it is doing, and what it said last. With wait_seconds it answers once the thread is done, which costs less than asking again and again.",
            fields: json!({
                "thread_id": s("Its id, from start_thread or list_threads."),
                "wait_seconds": { "type": "number", "description": format!("How long to wait for it to finish, up to {longest}. 0 (default) answers now.") },
                "messages": { "type": "number", "description": "How many of its last messages to read (default 2)." },
            }),
            required: &["thread_id"],
        },
    ]
}

/// The same tools for Kode's own agent.
pub fn definitions(models: &[Model]) -> Vec<Value> {
    let define = |tool: Tool| {
        let mut about = tool.about.to_string();
        if tool.name == START {
            about.push_str(&format!(" Models: {}.", names(models)));
        }
        json!({ "type": "function", "function": { "name": tool.name, "description": about, "parameters": { "type": "object", "properties": tool.fields, "required": tool.required } } })
    };
    tools(LONGEST_WAIT).into_iter().map(define).collect()
}

/// Tools the window answers: threads, and in the native app its browser too.
pub fn answers(name: &str) -> bool {
    #[cfg(feature = "native")]
    if crate::pages::TOOLS.contains(&name) {
        return true;
    }
    TOOLS.contains(&name)
}

pub const LONGEST_WAIT: u64 = 1_800;

pub fn describe(name: &str, args: &Args) -> String {
    let said = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default();
    #[cfg(feature = "native")]
    if crate::pages::TOOLS.contains(&name) {
        return crate::pages::describe(name, args);
    }
    match name {
        START => {
            let title = if said("title").is_empty() { first_line(said("prompt"), 60) } else { said("title").into() };
            format!("Start thread {title}")
        }
        MESSAGE => "Write to a thread".into(),
        _ => "Read a thread".into(),
    }
}

/// Whose tool call it is.
#[derive(Debug, Clone, Default)]
pub struct Who {
    pub chat: Option<String>,
    pub root: Option<String>,
}

fn said<'a>(args: &'a Args, key: &str) -> Option<&'a str> {
    args.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty())
}

pub async fn call(app: &AppHandle, name: &str, args: &Args, who: &Who) -> Result<String, String> {
    match name {
        START => start(app, args, who).await,
        MESSAGE => message(app, args, who).await,
        READ => read(args).await,
        #[cfg(feature = "native")]
        _ if crate::pages::TOOLS.contains(&name) => crate::pages::call(name, args, who).await,
        _ => Err(format!("Unknown tool: {name}")),
    }
}

async fn start(app: &AppHandle, args: &Args, who: &Who) -> Result<String, String> {
    let known = published();
    let prompt = said(args, "prompt").ok_or("prompt is required")?;
    let project = said(args, "project_path").or(who.root.as_deref()).ok_or("project_path is required")?;
    let model = match said(args, "model") {
        None => None,
        Some(asked) => match resolve(&[asked.to_string()], &known.models).0.pop() {
            Some(model) => Some(model),
            None => return Err(format!("There is no model \"{asked}\" here. Choose from: {}.", names(&known.models))),
        },
    };
    let title = said(args, "title").map_or_else(|| first_line(prompt, 60), str::to_string);
    let asked = json!({ "projectPath": project, "title": title, "parentChatId": who.chat, "modelId": model.as_ref().map(|model| &model.id) });
    let made = desk::ask("newThread", asked).await?;
    let id = made.as_str().or(made["chatId"].as_str()).ok_or("No thread was made.")?.to_string();
    // The window says what it runs on: like the thread that asked, unless a model was named.
    let given = |key: &str| made[key].as_str().filter(|text| !text.is_empty()).map(str::to_string);
    let model_id = given("modelId").or(model.map(|model| model.id)).unwrap_or(known.default_model);
    let mode = given("mode").unwrap_or_else(|| "supervised".into());
    let on = known.models.iter().find(|model| model.id == model_id).map_or(model_id.clone(), |model| model.name.clone());
    schedule::queue(app, id.clone(), title.clone(), prompt.into(), model_id, &mode, "manual");
    Ok(format!("Thread {id} started: \"{title}\" on {on}. The user sees it in Kontinue. {READ} says how it goes."))
}

async fn message(app: &AppHandle, args: &Args, who: &Who) -> Result<String, String> {
    let (id, text) = (said(args, "thread_id").ok_or("thread_id is required")?, said(args, "message").ok_or("message is required")?);
    if who.chat.as_deref() == Some(id) {
        return Err("That is this thread.".into());
    }
    let known = published();
    let now = desk::ask("readThread", json!({ "chatId": id, "messages": 0 })).await?;
    let title = now["title"].as_str().map(str::to_string).or_else(|| known.title(id)).ok_or_else(|| format!("No thread {id}. Use list_threads to find one."))?;
    let model = now["modelId"].as_str().map_or(known.default_model, str::to_string);
    schedule::queue(app, id.into(), title.clone(), text.into(), model, now["mode"].as_str().unwrap_or("supervised"), "manual");
    let when = if now["state"] == "working" { " It reads it once it is done with what it is doing." } else { "" };
    Ok(format!("Sent to \"{title}\".{when}"))
}

async fn read(args: &Args) -> Result<String, String> {
    let id = said(args, "thread_id").ok_or("thread_id is required")?;
    let number = |key: &str, or: u64, most: u64| args.get(key).and_then(Value::as_f64).map_or(or, |n| n.max(0.0) as u64).min(most);
    let until = tokio::time::Instant::now() + Duration::from_secs(number("wait_seconds", 0, LONGEST_WAIT));
    let ask = || desk::ask("readThread", json!({ "chatId": id, "messages": number("messages", 2, 40) }));
    loop {
        let now = ask().await?;
        if now["state"] != "working" || tokio::time::Instant::now() >= until {
            return report(&now);
        }
        tokio::time::sleep(LOOK_EVERY).await;
    }
}

/// How a thread stands, for the agent that asked.
fn report(now: &Value) -> Result<String, String> {
    let title = now["title"].as_str().ok_or("This version of Kontinue can't read threads.")?;
    let doing = now["doing"].as_str().filter(|text| !text.is_empty()).map(|text| format!(": {text}")).unwrap_or_default();
    let mut parts = vec![match now["state"].as_str() {
        Some("working") => format!("\"{title}\" is still at work{doing}."),
        Some("needs") => format!("\"{title}\" waits for the user's answer or approval{doing}."),
        Some("failed") => format!("\"{title}\" stopped before it was done, because of an error."),
        Some("stopped") => format!("The user stopped \"{title}\"."),
        _ => format!("\"{title}\" is done."),
    }];
    for message in now["messages"].as_array().into_iter().flatten() {
        let whose = if message["role"] == "user" { "Asked" } else { "It said" };
        parts.push(format!("{whose}:\n{}", message["text"].as_str().unwrap_or_default()));
    }
    Ok(parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_says_how_it_stands_and_what_was_said() {
        let now = json!({ "title": "Fix CI", "state": "working", "doing": "Running tests", "messages": [{ "role": "user", "text": "Fix it" }, { "role": "assistant", "text": "On it" }] });
        assert_eq!(report(&now).unwrap(), "\"Fix CI\" is still at work: Running tests.\n\nAsked:\nFix it\n\nIt said:\nOn it");
        assert_eq!(report(&json!({ "title": "A", "state": "done" })).unwrap(), "\"A\" is done.");
        assert!(report(&Value::Null).is_err());
    }

    #[test]
    fn a_step_names_the_thread() {
        let args = |value: Value| value.as_object().cloned().unwrap();
        assert_eq!(describe(START, &args(json!({ "prompt": "Add CI\nmore" }))), "Start thread Add CI");
        assert_eq!(describe(START, &args(json!({ "prompt": "x", "title": "CI" }))), "Start thread CI");
    }
}
