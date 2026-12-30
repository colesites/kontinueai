// Several agents working for one turn: Kode's own sub-agents, which the engine
// runs, the ones a CLI agent runs inside its turn, and threads it started. They
// show as one group in the reply, with a row for each.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

use super::steps::{Step, elapsed, grouped};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status { #[default] Waiting, Working, /** For you. */ Needs, Done, Failed, Stopped }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AgentView {
    /// Of its run, to stop it; empty when only its own agent can.
    pub run: String,
    pub key: String,
    pub name: String,
    pub logo: String,
    /// The model, where the name says something else.
    pub model: String,
    /// What it was asked.
    pub task: String,
    /// It is a thread of its own, not a sub-agent.
    pub thread: bool,
    /// What it said last, or what went wrong.
    pub line: String,
    /// "4 files +128 −22"
    pub files: String,
    pub status: Status,
    /// Its own thread, once there is one.
    pub chat: String,
    /// How long it has worked.
    pub time: String,
    /// What it did, with finished steps in a row together.
    pub steps: Vec<Vec<Step>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupView { pub key: String, pub time: String, pub agents: Vec<AgentView> }

impl GroupView {
    fn count(&self, status: Status) -> usize { self.agents.iter().filter(|one| one.status == status).count() }

    pub fn running(&self) -> bool { self.count(Status::Working) + self.count(Status::Waiting) + self.count(Status::Needs) > 0 }

    /// "3 agents", "1 thread"
    pub fn head(&self) -> String {
        let one = if self.agents.iter().all(|one| one.thread) { "thread" } else { "sub-agent" };
        format!("{} {one}{}", self.agents.len(), if self.agents.len() == 1 { "" } else { "s" })
    }

    /// "2 working, 1 waiting"; empty once they all finished well.
    pub fn summary(&self) -> String {
        let parts = [(Status::Needs, "waiting for you"), (Status::Working, "working"), (Status::Waiting, "waiting"), (Status::Failed, "failed")];
        parts.iter().map(|(status, word)| (self.count(*status), word)).filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect::<Vec<_>>().join(", ")
    }
}

/// What a stretch of work shows, from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// One step, or finished ones in a row.
    Steps(Vec<Step>),
    Agents(GroupView),
    /// What it said on the way.
    Said(String),
    Thought(String),
}

// ── The engine's sub-agents ─────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Run {
    id: String,
    model_name: String,
    provider: Option<String>,
    status: String,
    chat_id: Option<String>,
    preview: String,
    error: Option<String>,
    files: Option<u32>,
    additions: u32,
    deletions: u32,
    started_at: f64,
    finished_at: Option<f64>,
    steps: Vec<Step>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Group { id: String, parent_chat_id: Option<String>, prompt: String, created_at: f64, runs: Vec<Run> }

/// Steps kept for a run, as many as the engine keeps.
const MOST_STEPS: usize = 60;

/// Every group started since the app opened, newest first, and how the threads
/// that agents started stand.
#[derive(Debug, Default)]
pub struct Helpers { groups: Vec<Group>, threads: Vec<AgentView> }

impl Run {
    fn status(&self) -> Status {
        match self.status.as_str() { "queued" => Status::Waiting, "starting" | "running" => Status::Working, "done" => Status::Done, "stopped" => Status::Stopped, _ => Status::Failed }
    }

    fn view(&self, now: f64) -> AgentView {
        let status = self.status();
        AgentView {
            run: self.id.clone(),
            key: self.id.clone(),
            name: self.model_name.clone(),
            logo: self.provider.clone().unwrap_or_default(),
            model: String::new(),
            task: String::new(),
            thread: false,
            line: self.error.clone().unwrap_or_else(|| self.preview.clone()).replace('\n', " "),
            files: self.files.filter(|n| *n > 0).map(|n| format!("{n} file{} +{} −{}", if n == 1 { "" } else { "s" }, self.additions, self.deletions)).unwrap_or_default(),
            status,
            chat: self.chat_id.clone().unwrap_or_default(),
            time: if status == Status::Waiting { String::new() } else { elapsed(self.finished_at.unwrap_or(now) - self.started_at) },
            steps: grouped(&self.steps).into_iter().map(<[Step]>::to_vec).collect(),
        }
    }
}

impl Helpers {
    /// Takes a change in, and says whose thread it is about.
    pub fn fold(&mut self, change: Value) -> Option<String> {
        if change["type"] == "group" {
            let group: Group = serde_json::from_value(change["group"].clone()).ok()?;
            let parent = group.parent_chat_id.clone();
            self.groups.retain(|one| one.id != group.id);
            self.groups.insert(0, group);
            return parent;
        }
        let run: Run = serde_json::from_value(change["run"].clone()).ok()?;
        let group = self.groups.iter_mut().find(|one| change["groupId"] == one.id.as_str())?;
        let known = group.runs.iter_mut().find(|one| one.id == run.id)?;
        let mut steps = std::mem::take(&mut known.steps);
        if let Ok(step) = serde_json::from_value::<Step>(change["step"].clone()) {
            match steps.iter_mut().find(|one| one.id == step.id) {
                Some(old) => *old = step,
                None => steps.push(step),
            }
            steps.drain(..steps.len().saturating_sub(MOST_STEPS));
        }
        *known = Run { steps, ..run };
        group.parent_chat_id.clone()
    }

    /// How threads that agents started stand now. Says whether that changed.
    pub fn threads(&mut self, now: Vec<AgentView>) -> bool {
        let changed = self.threads != now;
        self.threads = now;
        changed
    }

    /// The thread a step started, known by the id the agent was told.
    fn thread_of(&self, step: &Step) -> Option<&AgentView> {
        let said = step.starts_thread().then_some(step.result.as_deref())??;
        self.threads.iter().find(|one| said.contains(&one.chat))
    }

    /// Threads whose sub-agents are at work.
    pub fn busy(&self) -> HashSet<&str> {
        let working = |group: &&Group| group.runs.iter().any(|run| matches!(run.status(), Status::Working | Status::Waiting));
        self.groups.iter().filter(working).filter_map(|group| group.parent_chat_id.as_deref()).collect()
    }

    /// The ones a thread started.
    pub fn of(&self, chat: &str, now: f64) -> Vec<AgentView> {
        self.groups.iter().filter(|group| !chat.is_empty() && group.parent_chat_id.as_deref() == Some(chat)).flat_map(|group| group.runs.iter().map(|run| run.view(now))).collect()
    }

    /// The group a `run_subagents` call started, found by its task. None when
    /// it ran before the app opened: only the saved result is left then.
    fn started_by(&self, step: &Step, now: f64) -> Option<GroupView> {
        let task = step.args.get("task")?.as_str()?.trim();
        let group = self.groups.iter().find(|group| step.is_fan_out() && group.prompt == task)?;
        let mut view = GroupView { key: group.id.clone(), time: String::new(), agents: group.runs.iter().map(|run| AgentView { task: group.prompt.clone(), ..run.view(now) }).collect() };
        if view.running() { view.time = elapsed(now - group.created_at); }
        Some(view)
    }

    fn steps(&self, group: &[Step], now: f64) -> Entry {
        let agents = match group { [one] => self.started_by(one, now), _ => None };
        agents.map_or_else(|| Entry::Steps(group.to_vec()), Entry::Agents)
    }

    /// The steps of a turn, with each sub-agent's gathered into one group where
    /// the first of them appeared.
    pub fn entries(&self, steps: &[Step], now: f64) -> Vec<Entry> {
        let mut out = Vec::new();
        let mut plain: Vec<Step> = Vec::new();
        let flush = |plain: &mut Vec<Step>, out: &mut Vec<Entry>| {
            // Threads started one after the other stand together.
            let mut rest: &[Step] = plain;
            while let Some(at) = rest.iter().position(|step| self.thread_of(step).is_some()) {
                let many = rest[at..].iter().take_while(|step| self.thread_of(step).is_some()).count();
                out.extend(grouped(&rest[..at]).into_iter().map(|group| self.steps(group, now)));
                let started = &rest[at..at + many];
                let agents = started.iter().filter_map(|step| self.thread_of(step).map(|one| AgentView { task: step.args.get("prompt").and_then(Value::as_str).unwrap_or_default().into(), ..one.clone() }));
                out.push(Entry::Agents(GroupView { key: started[0].id.clone(), time: String::new(), agents: agents.collect() }));
                rest = &rest[at + many..];
            }
            out.extend(grouped(rest).into_iter().map(|group| self.steps(group, now)));
            plain.clear();
        };
        let mut owners: Vec<&str> = Vec::new();
        for owner in steps.iter().filter_map(Step::owner) { if !owners.contains(&owner) { owners.push(owner); } }
        let mut placed = owners.is_empty();
        for step in steps {
            let inside = step.owner().is_some() || owners.contains(&step.id.as_str());
            // The launcher's own row says nothing the group doesn't.
            if !owners.is_empty() && (inside || step.description == "subagent") {
                if !std::mem::replace(&mut placed, true) {
                    flush(&mut plain, &mut out);
                    out.push(Entry::Agents(inside_a_turn(steps, &owners)));
                }
            } else {
                plain.push(step.clone());
            }
        }
        flush(&mut plain, &mut out);
        out
    }
}

/// Each step starts with its sub-agent's task: "Review app (Kimi): read".
fn split_title(description: &str) -> (Option<&str>, &str) {
    match description.rfind(": ").filter(|at| *at > 0) { Some(at) => (Some(&description[..at]), &description[at + 2..]), None => (None, description) }
}

fn inside_a_turn(steps: &[Step], owners: &[&str]) -> GroupView {
    let agents = owners.iter().map(|owner| {
        let parent = steps.iter().find(|step| step.id == *owner);
        let mut own: Vec<Step> = steps.iter().filter(|step| step.owner() == Some(owner)).cloned().collect();
        let title = split_title(&own[0].description).0.map(str::to_string);
        let running = own.iter().any(Step::running) || parent.is_some_and(Step::running);
        let failed = parent.is_some_and(|step| step.state == "error") || own.iter().all(|step| step.state == "error");
        for step in &mut own { step.description = split_title(&step.description).1.to_string(); }
        let tail = || format!("Sub-agent {}", &owner[owner.len().saturating_sub(6)..]);
        AgentView {
            key: owner.to_string(),
            name: parent.map(|step| step.description.clone()).filter(|text| !text.is_empty()).or(title).unwrap_or_else(tail),
            line: format!("{} step{}", own.len(), if own.len() == 1 { "" } else { "s" }),
            status: if running { Status::Working } else if failed { Status::Failed } else { Status::Done },
            task: parent.and_then(|step| step.args.get("prompt")?.as_str()).unwrap_or_default().into(),
            steps: grouped(&own).into_iter().map(<[Step]>::to_vec).collect(),
            ..AgentView::default()
        }
    }).collect();
    GroupView { key: owners[0].to_string(), time: String::new(), agents }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(id: &str, name: &str, says: &str, state: &str) -> Step {
        serde_json::from_value(json!({ "id": id, "name": name, "description": says, "state": state, "args": { "task": " Add it " } })).unwrap()
    }

    fn run(id: &str, status: &str) -> Value {
        json!({ "id": id, "modelId": "m", "modelName": "Codex", "provider": "openai", "status": status, "chatId": null, "worktree": null, "branch": "b", "preview": "On\nit", "reply": "", "error": null, "files": 4, "additions": 128, "deletions": 22, "startedAt": 1000.0, "finishedAt": null })
    }

    #[test]
    fn a_group_follows_its_runs() {
        let mut helpers = Helpers::default();
        let mut first = run("r1", "running");
        first["steps"] = json!([]);
        let mut second = run("r2", "queued");
        second["steps"] = json!([]);
        let group = json!({ "id": "g", "parentChatId": "c", "prompt": "Add it", "mode": "auto_edits", "createdAt": 1000.0, "runs": [first, second] });
        assert_eq!(helpers.fold(json!({ "type": "group", "group": group })).as_deref(), Some("c"));
        for state in ["running", "done"] {
            let step = json!({ "id": "s1", "name": "bash", "description": "Run: ls", "state": state });
            assert_eq!(helpers.fold(json!({ "type": "run", "groupId": "g", "run": run("r1", "running"), "step": step })).as_deref(), Some("c"));
        }
        let entries = helpers.entries(&[step("a", "read_file", "Read a", "done"), step("b", "mcp__kontinue__run_subagents", "Start", "running")], 9000.0);
        let [Entry::Steps(_), Entry::Agents(view)] = &entries[..] else { panic!("{entries:?}") };
        assert_eq!((view.summary().as_str(), view.time.as_str(), view.running()), ("1 working, 1 waiting", "8s", true));
        let one = &view.agents[0];
        assert_eq!((one.files.as_str(), one.line.as_str(), one.steps.len(), one.steps[0][0].state.as_str()), ("4 files +128 −22", "On it", 1, "done"));
        assert_eq!(helpers.busy(), HashSet::from(["c"]));
        assert!(helpers.of("", 0.0).is_empty() && helpers.of("c", 0.0).len() == 2);
        helpers.fold(json!({ "type": "run", "groupId": "g", "run": run("r1", "done"), "step": null }));
        helpers.fold(json!({ "type": "run", "groupId": "g", "run": run("r2", "stopped"), "step": null }));
        assert!(helpers.busy().is_empty());
    }

    #[test]
    fn threads_it_started_stand_together_and_follow() {
        let started = |id: &str, chat: &str| Step { result: Some(format!("Thread {chat} started: \"A\"")), ..step(id, "mcp__kontinue__start_thread", "Started thread A", "done") };
        let thread = |chat: &str, status| AgentView { chat: chat.into(), key: chat.into(), name: chat.into(), thread: true, status, ..AgentView::default() };
        let steps = [step("1", "Read", "Read a", "done"), started("2", "c1"), started("3", "c2"), started("4", "gone"), step("5", "Read", "Read b", "done")];
        let mut helpers = Helpers::default();
        assert!(helpers.threads(vec![thread("c1", Status::Working), thread("c2", Status::Needs)]));
        assert!(!helpers.threads(vec![thread("c1", Status::Working), thread("c2", Status::Needs)]));
        let entries = helpers.entries(&steps, 0.0);
        let [Entry::Steps(_), Entry::Agents(view), Entry::Steps(rest)] = &entries[..] else { panic!("{entries:?}") };
        assert_eq!((view.head().as_str(), view.summary().as_str(), rest.len()), ("2 threads", "1 waiting for you, 1 working", 2));
    }

    #[test]
    fn a_call_from_before_shows_its_saved_result() {
        let entries = Helpers::default().entries(&[step("b", "run_subagents", "Start", "done")], 0.0);
        assert!(matches!(&entries[..], [Entry::Steps(steps)] if steps.len() == 1));
    }

    #[test]
    fn agents_inside_a_turn_become_one_group() {
        let steps = [
            step("1", "read_file", "Read a", "done"),
            step("toolu_1", "Task", "Review the app", "running"),
            step("toolu_1:x", "Read", "Read b", "done"),
            step("ses_2:y", "read", "Check docs (Kimi): read", "error"),
            step("toolu_1:z", "Bash", "Run: ls", "running"),
            step("functions.read:0", "Read", "Read c", "done"),
        ];
        let entries = Helpers::default().entries(&steps, 0.0);
        let [Entry::Steps(a), Entry::Agents(view), Entry::Steps(b)] = &entries[..] else { panic!("{entries:?}") };
        assert_eq!((a.len(), b.len()), (1, 1));
        let rows: Vec<_> = view.agents.iter().map(|one| (one.name.as_str(), one.status, one.line.as_str())).collect();
        assert_eq!(rows, [("Review the app", Status::Working, "2 steps"), ("Check docs (Kimi)", Status::Failed, "1 step")]);
        assert_eq!(view.agents[1].steps[0][0].description, "read");
    }
}
