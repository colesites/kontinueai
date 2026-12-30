// Remote control: your phone, or the web, starts and steers threads here.
//
// Nothing listens on this computer. It tells your account that it is on, looks
// for what your other devices ask, does it, and shows them how each thread
// stands. What comes from afar never runs freer than "asks before commands".
// The other half is `kodeRemote.ts` in the shared backend.

use super::steps::Step;
use super::*;

const REGISTERED: &str = "kode.remote-registered";
/// The account thinks a computer is gone after 75 seconds without a sign.
const BEAT: f64 = 30_000.0;
const AGAIN: f64 = 30_000.0;
/// The shortest time between two looks at what changed, and two of the words.
const LOOK: f64 = 300.0;
const WORDS: f64 = 1_000.0;
const MOST_THREADS: usize = 300;
const MOST_MODELS: usize = 80;
const MOST_STEPS: usize = 30;
const MOST_WORDS: usize = 12_000;
const MODES: [&str; 3] = ["supervised", "auto_edits", "plan"];

pub enum News {
    Computer(String),
    Registered { told: Value, done: Result<(), String> },
    /// What your other devices ask, and which threads they look at.
    Host(Value),
    Shared { what: Value, done: bool },
    /// The account doesn't know this computer any more.
    Lost,
    #[cfg(test)]
    On(bool),
}

/// How a thread looked when it was last told.
struct Shown { mark: Value, words: String, asks: Vec<String>, idle: bool, at: f64 }

#[derive(Default)]
pub struct Remote {
    /// Tests say it here, so they don't change each other's settings.
    set: Option<bool>,
    computer: Option<String>,
    asking: bool,
    /// What the account knows about this computer.
    told: Value,
    not_before: f64,
    up: bool,
    beat: f64,
    shared: Value,
    sharing: bool,
    follow: Option<JoinHandle<()>>,
    handled: HashSet<String>,
    watched: Vec<(String, f64)>,
    shown: HashMap<String, Shown>,
    /// Threads whose turn began on another device.
    theirs: HashSet<String>,
    awake: bool,
    looked: f64,
}

impl Drop for Remote {
    fn drop(&mut self) { self.rest(); }
}

impl Remote {
    /// Off, or signed out: nothing is told or done any more.
    pub fn rest(&mut self) {
        if let Some(follow) = self.follow.take() { follow.abort(); }
        (self.up, self.sharing, self.asking) = (false, false, false);
        (self.told, self.shared) = (Value::Null, Value::Null);
        self.watched.clear();
        self.shown.clear();
        self.theirs.clear();
        self.stay_awake(false);
    }

    fn stay_awake(&mut self, on: bool) {
        if std::mem::replace(&mut self.awake, on) == on || self.set.is_some() { return }
        // It starts or ends a small program.
        std::thread::spawn(move || if let Err(error) = engine::remote_host::kode_keep_awake(on, Some("remote".into())) { tracing::warn!(error, "this computer may fall asleep") });
    }
}

fn fields(value: Value) -> crate::backend::Args {
    if let convex::Value::Object(fields) = crate::backend::to_convex(value) { fields } else { args([]) }
}

fn cut(text: &str, most: usize) -> &str { text.char_indices().nth(most).map_or(text, |(end, _)| &text[..end]) }

/// A question the way the phone and the web draw it.
fn question(asked: &Value, fallback: &str) -> Value {
    let text = |value: &Value, key: &str| value[key].as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string);
    let options: Vec<Value> = asked["options"].as_array().into_iter().flatten().filter_map(|one| {
        let label = text(one, "label").or_else(|| text(one, "value"))?;
        let mut option = json!({ "value": one["value"].as_str().unwrap_or(&label), "label": label });
        if let Some(about) = text(one, "description") { option["description"] = about.into(); }
        Some(option)
    }).collect();
    let kind = match asked["kind"].as_str().unwrap_or_default() {
        _ if asked["multiple"] == true => "multi",
        "multi" => "multi",
        "confirm" => "confirm",
        "text" => "text",
        _ if options.is_empty() => "text",
        _ => "choice",
    };
    let mut out = json!({ "question": text(asked, "question").unwrap_or_else(|| fallback.into()), "kind": kind, "options": options });
    if asked["allowOther"] == true { out["allowOther"] = true.into(); }
    if let Some(hint) = text(asked, "placeholder") { out["placeholder"] = hint.into(); }
    out
}

/// What a thread waits for.
fn waits(asked: &Asked) -> Value {
    let step: &Step = &asked.step;
    let arg = |key: &str| step.args.get(key).and_then(Value::as_str).unwrap_or_default().trim();
    if asked.card.approve {
        let (command, path) = (arg("command"), arg("path"));
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let title = match step.name.as_str() {
            _ if !command.is_empty() => "Kode wants to run a command".to_string(),
            "edit_file" => format!("Kode wants to edit {file}"),
            "write_file" => format!("Kode wants to create {file}"),
            _ => "Kode wants to take an action".into(),
        };
        let detail = [command, path, &step.description].into_iter().find(|text| !text.is_empty()).unwrap_or_default();
        return json!({ "id": step.id, "kind": "approval", "title": title, "detail": cut(detail, 2_000) });
    }
    let form: Vec<Value> = step.args.get("questions").and_then(Value::as_array).into_iter().flatten().filter(|one| one["question"].is_string()).map(|one| question(one, &step.description)).collect();
    let questions = if form.len() > 1 { form } else { vec![question(&Value::Object(step.args.clone()), &step.description)] };
    json!({ "id": step.id, "kind": "question", "title": questions[0]["question"], "questions": questions })
}

impl Work {
    pub(super) fn remote(&mut self, news: News) {
        match news {
            News::Computer(name) => (self.remote.computer, self.remote.asking) = (Some(name), false),
            News::Registered { told, done } => {
                self.remote.asking = false;
                match done {
                    Ok(()) => self.registered(told),
                    Err(error) => {
                        tracing::warn!(error, "remote control can't be turned on or off yet");
                        self.remote.not_before = when::now() + AGAIN;
                    }
                }
            }
            News::Host(host) => self.host(host),
            News::Shared { what, done } => {
                self.remote.sharing = false;
                if done { self.remote.shared = what }
            }
            News::Lost => (self.remote.told, self.remote.not_before) = (Value::Null, when::now() + AGAIN / 3.0),
            #[cfg(test)]
            News::On(on) => (self.remote.set, self.remote.computer) = (Some(on), Some("Test".into())),
        }
    }

    /// Once a second: says that this computer is here, and what is on it.
    pub(super) fn remote_second(&mut self) {
        let Some(data) = self.data.clone() else { return };
        let all = settings::read();
        let store = engine::device::store();
        let on = self.remote.set.unwrap_or_else(|| all.flag("remoteControl"));
        if !on && self.remote.up { self.remote.rest() }
        // Never turned on: the account needn't hear of it.
        if !on && (self.remote.set.is_some() || store.get(REGISTERED).is_none()) { return }
        let now = when::now();
        let Some(computer) = self.remote.computer.clone() else {
            if !std::mem::replace(&mut self.remote.asking, true) {
                let tell = self.tell.clone();
                std::thread::spawn(move || tell.send(Event::Remote(News::Computer(engine::remote_host::kode_computer_name().unwrap_or_else(|| "My computer".into())))));
            }
            return;
        };
        let platform = if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" };
        let chosen = all.text("remoteDeviceName").trim();
        let model = Some(all.text("defaultKodeModel")).filter(|model| !model.is_empty()).unwrap_or(engine::api::KODE_MODEL);
        let me = json!({
            "deviceId": desk::device(), "name": if chosen.is_empty() { &computer } else { chosen }, "platform": platform, "appVersion": env!("CARGO_PKG_VERSION"), "enabled": on,
            "models": self.choices.iter().filter(|one| one.included && one.issue.is_empty()).take(MOST_MODELS).map(|one| json!({ "id": one.id, "name": one.name })).collect::<Vec<_>>(), "defaultModelId": model,
        });
        if self.remote.told != me && !self.remote.asking && now >= self.remote.not_before {
            self.remote.asking = true;
            let (change, tell) = (data.change("kodeRemote:registerDevice", fields(me.clone())), self.tell.clone());
            tokio::spawn(async move { tell.send(Event::Remote(News::Registered { told: me, done: change.await.map(drop).map_err(|error| error.to_string()) })) });
        }
        if !self.remote.up { return }
        if now - self.remote.beat >= BEAT {
            self.remote.beat = now;
            let (change, tell) = (data.change("kodeRemote:heartbeat", fields(json!({ "deviceId": desk::device() }))), self.tell.clone());
            tokio::spawn(async move { if change.await.is_err() { let _ = tell.send(Event::Remote(News::Lost)); } });
        }
        self.share(&data);
        self.mirror();
    }

    fn registered(&mut self, told: Value) {
        let on = told["enabled"] == true;
        let device = told["deviceId"].clone();
        self.remote.told = told;
        if self.remote.set.is_none() { engine::device::store().apply([(REGISTERED.to_string(), on.then(|| "1".to_string()))]); }
        if !on { return self.remote.rest() }
        let Some(data) = self.data.clone() else { return };
        self.remote.beat = when::now();
        if std::mem::replace(&mut self.remote.up, true) { return }
        // What was at work when the app last closed isn't any more.
        let reset = data.change("kodeRemote:resetRuns", fields(json!({ "deviceId": device })));
        tokio::spawn(async move { let _ = reset.await; });
        let tell = self.tell.clone();
        self.remote.follow = Some(data.follow("kodeRemote:hostState", fields(json!({ "deviceId": device })), Box::new(move |answer| if let Ok(host) = answer { let _ = tell.send(Event::Remote(News::Host(host))); })));
    }

    /// Project names, and which thread sits where.
    fn share(&mut self, data: &Arc<dyn Data>) {
        if !self.chats_loaded || self.remote.sharing || self.seconds % 2 == 1 { return }
        let mut chats: Vec<&Chat> = self.chats.iter().filter(|chat| !chat.archived && !self.shelf.is_helper(&chat.id)).collect();
        chats.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
        let what = json!({
            "deviceId": desk::device(),
            "projects": self.shelf.folders().iter().map(|one| json!({ "key": one.id, "name": one.name })).collect::<Vec<_>>(),
            "chats": chats.iter().take(MOST_THREADS).map(|chat| json!({ "chatId": chat.id, "projectKey": self.shelf.place(&chat.id).map(|folder| &folder.id) })).collect::<Vec<_>>(),
        });
        if self.remote.shared == what { return }
        self.remote.sharing = true;
        let (change, tell) = (data.change("kodeRemote:syncWorkspace", fields(what.clone())), self.tell.clone());
        tokio::spawn(async move {
            let done = change.await.inspect_err(|error| tracing::warn!(%error, "your other devices don't see the newest threads")).is_ok();
            tell.send(Event::Remote(News::Shared { what, done }))
        });
    }

    // ── What your other devices ask ─────────────────────────────────────────

    fn host(&mut self, host: Value) {
        if !self.remote.up { return }
        let watched = host["watchers"].as_array().into_iter().flatten().filter_map(|one| Some((one["chatId"].as_str()?.to_string(), one["until"].as_f64()?)));
        self.remote.watched = watched.collect();
        for command in host["commands"].as_array().into_iter().flatten() {
            let Some(id) = command["id"].as_str().filter(|id| !self.remote.handled.contains(*id)).map(str::to_string) else { continue };
            self.remote.handled.insert(id.clone());
            let done = self.obey(command);
            let Some(data) = &self.data else { return };
            let mut answer = json!({ "commandId": id, "ok": done.is_ok() });
            if let Err(why) = done { answer["error"] = why.into(); }
            let change = data.change("kodeRemote:completeCommand", fields(answer));
            tokio::spawn(async move { let _ = change.await; });
        }
        self.remote.looked = 0.0;
        self.mirror();
    }

    fn obey(&mut self, command: &Value) -> Result<(), &'static str> {
        let said = |key: &str| command[key].as_str().unwrap_or_default().trim().to_string();
        if command["expiresAt"].as_f64().is_some_and(|until| until < when::now()) { return Err("It reached your computer too late.") }
        let (chat, step) = (said("chatId"), said("stepId"));
        let waiting = |work: &Self, approve: bool| work.threads.get(&chat).is_some_and(|thread| thread.asked.iter().any(|one| one.card.id == step && one.card.approve == approve && one.open()));
        match command["kind"].as_str().unwrap_or_default() {
            "send" => {
                let words = said("text");
                if words.is_empty() { return Err("The message was empty.") }
                if command["newChat"] == true {
                    let project = said("projectKey");
                    if self.shelf.folders().iter().any(|one| one.id == project) { self.shelf.put_in(&chat, Some(&project)); }
                    // The list takes a moment to show a new thread.
                    self.fresh.insert(chat.clone());
                } else if self.chats_loaded && !self.fresh.contains(&chat) && !self.chats.iter().any(|one| one.id == chat) {
                    return Err("That thread isn't on this computer.");
                }
                let mode = MODES.into_iter().find(|mode| *mode == said("mode")).unwrap_or(MODES[0]);
                let model = Some(said("modelId")).filter(|model| !model.is_empty()).unwrap_or_else(|| self.model_id(&chat));
                self.remote.theirs.insert(chat.clone());
                let title = self.title(&chat);
                self.put_in_line(&chat, &title, words, &model, mode, when::now());
                self.send_due();
            }
            "approve" => {
                if !waiting(self, true) { return Err("That request isn't waiting anymore.") }
                let yes = command["approved"] == true;
                self.reply(&chat, &step, |asked| asked.decide(yes));
            }
            "answer" => {
                if !waiting(self, false) { return Err("That question isn't waiting anymore.") }
                let values = command["values"].as_array().into_iter().flatten().filter_map(|one| one.as_str().map(str::to_string)).collect();
                self.reply(&chat, &step, |asked| asked.give(values));
            }
            "stop" => {
                for id in self.scheduled.iter().filter(|one| one.chat_id == chat && one.reason == "manual").map(|one| one.id.clone()).collect::<Vec<_>>() { self.unschedule(&id); }
                self.stop(&chat);
            }
            _ => return Err("This version of Kontinue can't do that."),
        }
        Ok(())
    }

    // ── How threads stand ───────────────────────────────────────────────────

    /// Tells your other devices what changed: at once for a step or a question,
    /// and the words of a reply only while someone reads along.
    pub(super) fn mirror(&mut self) {
        let now = when::now();
        if !self.remote.up || now - self.remote.looked < LOOK { return }
        self.remote.looked = now;
        let Some(data) = self.data.clone() else { return };
        let mut chats: BTreeSet<String> = self.threads.iter().filter(|(chat, thread)| *chat != DRAFT && (thread.busy() || !thread.asked.is_empty())).map(|(chat, _)| chat.clone()).collect();
        self.remote.stay_awake(!chats.is_empty());
        chats.extend(self.remote.shown.keys().cloned());
        for chat in chats {
            let thread = self.threads.get(&chat);
            let pending: Vec<Value> = thread.into_iter().flat_map(|thread| &thread.asked).filter(|one| one.open()).map(waits).collect();
            let status = if !pending.is_empty() { "awaiting" } else if thread.is_some_and(Thread::busy) { "running" } else { "idle" };
            let idle = status == "idle";
            let run = thread.and_then(|thread| thread.run.as_ref()).filter(|_| !idle);
            let (words, steps) = run.map(Run::seen).unwrap_or_default();
            let steps: Vec<Value> = steps.iter().skip(steps.len().saturating_sub(MOST_STEPS)).map(|step| json!({ "id": step.id, "name": step.name, "label": cut(if step.description.is_empty() { &step.name } else { &step.description }, 300), "state": step.state })).collect();
            let asks: Vec<String> = pending.iter().filter_map(|one| one["id"].as_str().map(str::to_string)).collect();
            let mark = json!([status, asks, steps.iter().map(|step| json!([step["id"], step["state"]])).collect::<Vec<_>>()]);
            let reads = self.remote.watched.iter().any(|(one, until)| *one == chat && *until > now);
            let before = self.remote.shown.get(&chat);
            let news = before.is_none_or(|before| before.mark != mark) || (reads && before.is_some_and(|before| before.words != words && now - before.at >= WORDS));
            if !news { continue }

            let far = self.remote.theirs.contains(&chat) || !crate::notify::in_front();
            let fresh = pending.iter().find(|one| before.is_none_or(|before| !before.asks.iter().any(|id| one["id"] == id.as_str())));
            let tell = match fresh {
                _ if !far => None,
                Some(ask) => Some((if ask["kind"] == "approval" { "Kode needs your OK" } else { "Kode has a question" }, format!("{}: {}", self.title(&chat), ask["title"].as_str().unwrap_or_default()))),
                None => (idle && before.is_some_and(|before| !before.idle)).then(|| ("Kode finished", self.title(&chat))),
            };
            let tail = words.char_indices().rev().nth(MOST_WORDS - 1).map_or(0, |(at, _)| at);
            let mut said = json!({ "deviceId": desk::device(), "chatId": chat, "status": status, "text": if reads || status == "awaiting" { &words[tail..] } else { "" }, "steps": steps, "pending": pending });
            if let Some(run) = run { said["modelId"] = run.model().into(); }
            if let Some((title, body)) = tell { said["notify"] = json!({ "title": title, "body": body }); }
            let change = data.change("kodeRemote:publishRun", fields(said));
            // A thread that isn't saved yet, or no connection: the next change tells it.
            tokio::spawn(async move { let _ = change.await; });
            if idle {
                self.remote.theirs.remove(&chat);
                self.remote.shown.remove(&chat);
            } else {
                self.remote.shown.insert(chat, Shown { mark, words, asks, idle, at: now });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_look_as_they_do_on_the_phone() {
        assert_eq!(
            question(&json!({ "question": " Which? ", "options": [{ "label": "A" }, { "value": "b", "description": "the second" }, {}], "allowOther": true }), ""),
            json!({ "question": "Which?", "kind": "choice", "options": [{ "value": "A", "label": "A" }, { "value": "b", "label": "b", "description": "the second" }], "allowOther": true })
        );
        let kind = |asked: Value| question(&asked, "Go on?")["kind"].clone();
        assert_eq!((kind(json!({})), kind(json!({ "kind": "confirm" })), kind(json!({ "multiple": true, "options": [] }))), (json!("text"), json!("confirm"), json!("multi")));
        assert_eq!(question(&json!({}), "Go on?")["question"], "Go on?");
    }
}
