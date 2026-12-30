// An account that lives in memory, for working the app without yours.

use std::sync::{Arc, Mutex};

use anyhow::Result;
use convex::Value as Field;
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use crate::backend::{Args, Data, Heard};
use crate::when;

#[derive(Default)]
struct Kept { chats: Vec<Value>, messages: Vec<(String, Value)>, listeners: Vec<(&'static str, Args, Arc<Mutex<Heard>>)>, count: usize, assistant: Option<Value>, talk: Option<Vec<Value>> }

#[derive(Default)]
pub struct Local(Arc<Mutex<Kept>>);

fn text(args: &Args, key: &str) -> String {
    if let Some(Field::String(text)) = args.get(key) { text.clone() } else { String::new() }
}

/// A conversation of two days, as the server would tell it.
fn conversation() -> Vec<Value> {
    if std::env::var_os("KONTINUE_DRIVE").is_some_and(|folder| std::fs::read_to_string(std::path::Path::new(&folder).join("assistant.json")).is_ok_and(|text| text.contains("empty"))) { return Vec::new() }
    let ago = |minutes: f64| when::now() - minutes * 60_000.0;
    vec![
        json!({ "_id": "b1", "kind": "brief", "status": "seen", "title": "Monday brief", "body": "**Two things need you today.**\n\n- The checkout build has failed since *Friday*. The last commit that worked is `a41f0c2`.\n- Sam asks for the invoice from May.\n\nYou have one meeting, the design review at 14:00. Nothing else changed over the weekend.", "source": null, "url": "", "createdAt": ago(1500.0) }),
        json!({ "_id": "u1", "kind": "user", "status": "seen", "title": "", "body": "Which invoice does Sam mean?", "about": { "_id": "b1", "title": "Monday brief" }, "createdAt": ago(1490.0) }),
        json!({ "_id": "r1", "kind": "reply", "status": "seen", "title": "", "body": "Invoice **2026-051** for the May retainer. Sam's accountant can't find it, and you sent it on 2 June.\n\nI can send it again with a short note if you like.", "createdAt": ago(1489.0) }),
        json!({ "_id": "d1", "kind": "action", "status": "done", "title": "Sent the May invoice to Sam again", "body": "", "source": "gmail", "url": "", "createdAt": ago(1480.0) }),
        json!({ "_id": "c1", "kind": "alert", "status": "new", "title": "A review was asked of you", "body": "Ada wants your eyes on **Faster totals** before the release on Thursday. It changes 4 files.", "source": "github", "url": "https://github.com", "createdAt": ago(35.0) }),
        json!({ "_id": "a1", "kind": "action", "status": "pending", "title": "Close the stale pull request", "body": "Nobody has touched it for 40 days.", "source": "github", "url": "", "actionSummary": "Closes pull request 14 with a short, friendly note. It can be opened again.", "createdAt": ago(34.0) }),
        json!({ "_id": "a2", "kind": "action", "status": "failed", "title": "Reply to Sam", "body": "", "source": "gmail", "url": "", "actionSummary": "Sends the reply you two wrote yesterday.", "result": "Gmail asked you to connect again.", "createdAt": ago(12.0) }),
    ]
}

fn text_of(value: &Value) -> &str { value.as_str().unwrap_or_default() }

impl Kept {
    /// A small assistant: it writes back, a few words at a time.
    fn talk(&mut self, mutation: &str, args: &Args) -> Value {
        self.count += 1;
        let (count, said, id) = (self.count, text(args, "text"), text(args, "itemId") + &text(args, "replyId"));
        let all = self.talk.get_or_insert_with(conversation);
        if mutation == "assistantChat:clear" { all.clear(); return Value::Null }
        if mutation == "assistantChat:say" {
            let about = all.iter().find(|one| one["_id"] == text(args, "about").as_str()).map(|one| json!({ "_id": one["_id"], "title": if one["title"] == "" { &one["body"] } else { &one["title"] } }));
            all.push(json!({ "_id": format!("u-{count}"), "kind": "user", "status": "seen", "title": "", "body": said, "about": about, "createdAt": when::now() }));
            let reply = format!("r-{count}");
            all.push(json!({ "_id": reply, "kind": "reply", "status": "running", "title": "", "body": "", "working": "", "createdAt": when::now() + 1.0 }));
            // "web" is answered by the web app, which this account can't reach.
            return json!({ "replyId": if said == "web" { json!(reply) } else { Value::Null } });
        }
        if let Some(one) = all.iter_mut().find(|one| one["_id"] == id.as_str()) {
            match mutation {
                "assistant:approve" => one["status"] = json!("done"),
                "assistant:dismiss" => one["status"] = json!("dismissed"),
                "assistantChat:stop" => { one["status"] = json!("seen"); one["result"] = json!("Stopped") }
                "assistantChat:fail" => { one["status"] = json!("failed"); one["result"] = json!(text(args, "why")) }
                "assistantChat:retry" => { one["status"] = json!("running"); one["result"] = Value::Null; one["body"] = json!("") }
                _ => {}
            }
        }
        Value::Null
    }

    /// The next few words of every answer being written.
    fn write_on(&mut self) -> bool {
        const WORDS: &str = "You're free on **Thursday** from 10:00 to 12:30.\n\n1. The design review moved to 14:00\n2. Ada's pull request is ready, and its checks passed\n3. Nothing in your mail needs an answer before the evening\n\nShall I put the release notes in the first hour?";
        let mut busy = false;
        for one in self.talk.iter_mut().flatten().filter(|one| one["kind"] == "reply" && one["status"] == "running") {
            busy = true;
            let (age, have) = (when::now() - one["createdAt"].as_f64().unwrap_or_default(), text_of(&one["body"]).chars().count());
            if age < 700.0 { continue }
            if age < 2500.0 { one["working"] = json!("Reading Google Calendar"); continue }
            one["working"] = json!("");
            one["body"] = json!(WORDS.chars().take(have + 14).collect::<String>());
            if have >= WORDS.chars().count() { one["status"] = json!("seen") }
        }
        busy
    }

    fn answer(&self, query: &str, args: &Args) -> Value {
        let chat = text(args, "chatId");
        let of = || -> Vec<&Value> { self.messages.iter().filter(|(of, _)| *of == chat).map(|(_, message)| message).collect() };
        match query {
            "kode:getUserChats" => json!(self.chats),
            "kode:getMessages" => json!(of()),
            "kode:getRecentMessages" => json!({ "messages": of(), "hasMore": false }),
            // Numbers for the settings pages, the same as in the reference pictures.
            "kodeUsage:getUsage" => {
                let (now, hour) = (when::now(), 3_600_000.0);
                json!({
                    "plan": "pro", "session": { "used": 24, "limit": 100, "resetAt": now + 2.0 * hour }, "weekly": { "used": 31, "limit": 100, "resetAt": now + 96.0 * hour }, "relaxed": { "used": 0, "limit": 0 },
                    "creditsMicros": 0, "credits": { "balance": 0, "autoUse": false, "monthSpent": 0, "monthlyLimit": 0, "monthResetAt": now + 216.0 * hour },
                })
            }
            "connectors:listConnectors" => json!([{ "provider": "github", "connected": true, "accountLabel": "octocat" }, { "provider": "gmail", "connected": true }, { "provider": "notion", "connected": false }]),
            "assistant:get" => self.assistant(),
            // `assistant.json` in the test folder: "empty" starts without a word.
            "assistantChat:list" => json!({ "items": self.talk.clone().unwrap_or_else(conversation), "more": self.talk.is_none() }),
            // `moves.json` in the test folder: projects from another computer.
            "kodeProjectMoves:listProjectMoves" => std::env::var_os("KONTINUE_DRIVE").and_then(|folder| serde_json::from_slice(&std::fs::read(std::path::Path::new(&folder).join("moves.json")).ok()?).ok()).unwrap_or(json!([])),
            "canvas:getCredits" => json!({ "available": 182.0 }),
            "canvas:getMyLikes" => json!(["p2"]),
            "canvas:listPublished" | "canvas:listMyCreations" => {
                let mine = query == "canvas:listMyCreations";
                // `canvas.json` in the test folder: what the server would say.
                let real = std::env::var_os("KONTINUE_DRIVE").and_then(|folder| serde_json::from_slice::<Value>(&std::fs::read(std::path::Path::new(&folder).join("canvas.json")).ok()?).ok());
                if let Some(real) = real { return real[if mine { "mine" } else { "all" }].clone() }
                let of = |(n, (picture, prompt)): (usize, &(&str, &str))| json!({ "_id": format!("{}{n}", if mine { "m" } else { "p" }), "mediaType": if n == 3 { "video" } else { "image" }, "mediaUrl": format!("https://picsum.photos/id/{picture}/1200/800.jpg"), "prompt": prompt, "modelId": if n == 3 { "kontinue/k-video-1.0" } else { "kontinue/k-image-1.0" }, "aspectRatio": "3:2", "duration": 5.0, "ownerName": "Ada", "likeCount": 7.0 - n as f64, "createdAt": when::now() - 5_000_000.0 * n as f64, "isPublished": !mine || n == 0 });
                let all = [("10", "A forest lake at first light"), ("15", "A waterfall seen from far above"), ("28", "Mist over pines"), ("29", "Clouds rolling over a mountain ridge"), ("37", "A cliff over the sea"), ("49", "An old harbour town"), ("57", "Winter field")];
                json!({ "page": all.iter().take(if mine { 3 } else { 7 }).enumerate().map(of).collect::<Vec<_>>(), "isDone": mine, "continueCursor": "" })
            }
            _ => Value::Null,
        }
    }

    fn assistant(&self) -> Value {
        let settings = self.assistant.clone().unwrap_or_else(|| json!({ "enabled": false, "timezone": "UTC", "briefEnabled": true, "briefTime": "08:00", "briefDays": [1.0, 2.0, 3.0, 4.0, 5.0], "watchEnabled": true, "watchEveryHours": 4.0, "sources": [], "deliverEmail": false, "deliverPush": true }));
        let on = settings["enabled"] == true;
        json!({ "settings": settings, "canUse": true, "canWatch": true, "minWatchHours": 2.0, "nextBriefAt": if on { json!(when::now() + 50_000_000.0) } else { Value::Null }, "nextWatchAt": if on { json!(when::now() + 5_000_000.0) } else { Value::Null } })
    }

    fn change(&mut self, mutation: &str, args: &Args) -> String {
        self.count += 1;
        let (id, chat) = (format!("local-{}", self.count), text(args, "chatId"));
        match mutation {
            "kode:createChat" => self.chats.push(json!({ "_id": id, "title": text(args, "title"), "updatedAt": when::now() })),
            "kode:importSession" => {
                let said = args.get("messages").cloned().map(Value::from).unwrap_or_default();
                self.chats.push(json!({ "_id": id, "title": text(args, "title"), "updatedAt": when::now(), "importSource": { "provider": text(args, "provider") } }));
                for (at, one) in said.as_array().into_iter().flatten().enumerate() {
                    self.messages.push((id.clone(), json!({ "_id": format!("{id}-{at}"), "role": one["role"], "content": one["content"], "createdAt": one["timestamp"].as_f64().unwrap_or_else(when::now), "metadata": { "model": text(args, "model") } })));
                }
            }
            "kode:addMessage" => self.messages.push((chat, json!({
                "_id": id, "role": text(args, "role"), "content": text(args, "content"), "createdAt": when::now(), "metadata": { "model": text(args, "model") },
            }))),
            "kode:deleteMessagesAfter" => {
                let (from, inclusive) = (text(args, "messageId"), matches!(args.get("inclusive"), Some(Field::Boolean(true))));
                if let Some(at) = self.messages.iter().position(|(_, one)| one["_id"] == from.as_str()) {
                    let chat = self.messages[at].0.clone();
                    let mut index = 0;
                    self.messages.retain(|(of, _)| { index += 1; *of != chat || index <= at + usize::from(!inclusive) });
                }
            }
            "kode:updateChatTitle" | "kode:toggleChatPin" | "kode:setChatArchived" => {
                for one in self.chats.iter_mut().filter(|one| one["_id"] == chat.as_str()) {
                    match mutation {
                        "kode:updateChatTitle" => one["title"] = json!(text(args, "title")),
                        "kode:toggleChatPin" => one["pinnedAt"] = if one["pinnedAt"].is_null() { json!(when::now()) } else { Value::Null },
                        _ => one["archived"] = json!(matches!(args.get("archived"), Some(Field::Boolean(true)))),
                    }
                }
            }
            "assistant:save" => self.assistant = args.get("settings").cloned().map(Value::from),
            "kode:deleteChat" => self.chats.retain(|one| one["_id"] != chat.as_str()),
            _ => {}
        }
        id
    }
}

impl Local {
    fn tell(&self) {
        // Told outside the lock: hearing can ask for more.
        let answers: Vec<_> = {
            let kept = self.0.lock().unwrap();
            kept.listeners.iter().map(|(query, args, heard)| (heard.clone(), kept.answer(query, args))).collect()
        };
        answers.into_iter().for_each(|(heard, answer)| heard.lock().unwrap()(Ok(answer)));
    }
}

impl Data for Local {
    fn follow(&self, query: &'static str, args: Args, heard: Heard) -> JoinHandle<()> {
        self.0.lock().unwrap().listeners.push((query, args, Arc::new(Mutex::new(heard))));
        self.tell();
        tauri::async_runtime::spawn(async {})
    }

    fn change(&self, mutation: &'static str, args: Args) -> BoxFuture<'static, Result<Value>> {
        if mutation.starts_with("assistantChat:") || matches!(mutation, "assistant:approve" | "assistant:dismiss") {
            let came = self.0.lock().unwrap().talk(mutation, &args);
            self.tell();
            if mutation == "assistantChat:say" && came["replyId"].is_null() {
                let on = Local(self.0.clone());
                tauri::async_runtime::spawn(async move {
                    while on.0.lock().unwrap().write_on() { on.tell(); tokio::time::sleep(std::time::Duration::from_millis(150)).await }
                    on.tell();
                });
            }
            return Box::pin(async move { Ok(came) });
        }
        let id = self.0.lock().unwrap().change(mutation, &args);
        self.tell();
        Box::pin(async move { Ok(json!(id)) })
    }

    fn act(&self, _: &'static str, _: Args) -> BoxFuture<'static, Result<Value>> {
        Box::pin(async { Ok(Value::Null) })
    }
}
