// The pool and what each run leaves behind, against a scripted app.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::work::unattended_answer;
use super::*;

#[derive(Default)]
struct Script {
    /// By model: what it answers. A missing one works until it is stopped.
    replies: HashMap<&'static str, Result<&'static str, &'static str>>,
    working: AtomicUsize,
    most: AtomicUsize,
    saved: Mutex<Vec<Record>>,
    tasks: Mutex<Vec<String>>,
}

fn step(id: &str, state: &'static str) -> Step {
    Step { id: id.into(), name: "Read".into(), args: Default::default(), description: format!("Read {id}"), state, result: None, remember: None }
}

impl Helpers for Script {
    fn changed(&self, _: Change) {}

    async fn worktree(&self, root: &str, branch: &str) -> Result<String, String> {
        if branch.contains("no-place") { Err("Not a git repository.".into()) } else { Ok(format!("{root}-trees/{branch}")) }
    }

    async fn setup(&self, _: &str, _: &Report, _: &Stop) -> String {
        "[setup failed]\n\n".into()
    }

    async fn work(&self, job: Job, report: Report, stop: &Stop) -> Result<Reply, String> {
        let now = self.working.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        self.tasks.lock().unwrap().push(job.task);
        tokio::time::sleep(Duration::from_millis(5)).await;
        report(News::Text("Half".into()));
        report(News::Step(step("a", "running")));
        report(News::Step(step("a", "done")));
        let ended = match self.replies.get(job.model_id.as_str()) {
            Some(Ok(text)) => {
                report(News::Declined("git push".into()));
                report(News::Declined("git push".into()));
                Ok(Reply { text: text.to_string(), stopped: false })
            }
            Some(Err(error)) => Err(error.to_string()),
            None => {
                stop.until().await;
                Ok(Reply { text: String::new(), stopped: true })
            }
        };
        self.working.fetch_sub(1, Ordering::SeqCst);
        ended
    }

    async fn changes(&self, _: &str) -> Option<(usize, u32, u32)> {
        Some((2, 10, 3))
    }

    async fn save(&self, record: Record) -> Result<String, String> {
        let mut saved = self.saved.lock().unwrap();
        saved.push(record);
        Ok(format!("chat-{}", saved.len()))
    }
}

fn model(id: &str, name: &str) -> Model {
    Model { id: id.into(), name: name.into(), provider: None }
}

fn begin(script: &Arc<Script>, mode: &str, models: Vec<Model>) -> Started {
    start(script.clone(), Start { root: "/app".into(), prompt: "Fix  the login".into(), models, mode: mode.into(), parent_chat_id: Some("p".into()) })
}

#[tokio::test]
async fn at_most_six_run_at_once_and_all_of_them_finish() {
    let script = Arc::new(Script { replies: HashMap::from([("m", Ok("Did it."))]), ..Default::default() });
    let runs = begin(&script, "auto_edits", vec![model("m", "M"); 10]).finished().await;
    assert_eq!(runs.iter().filter(|run| run.status == Status::Done).count(), 10);
    assert_eq!(script.most.load(Ordering::SeqCst), MAX_PARALLEL);
    let branches: std::collections::HashSet<_> = runs.iter().map(|run| &run.branch).collect();
    assert_eq!(branches.len(), 10);
}

#[tokio::test]
async fn a_run_is_saved_with_its_work_and_what_it_skipped() {
    let script = Arc::new(Script { replies: HashMap::from([("m", Ok("Did it."))]), ..Default::default() });
    let run = begin(&script, "auto_edits", vec![model("m", "Model M")]).finished().await.remove(0);
    assert_eq!((run.chat_id.as_deref(), run.files, run.additions, run.reply.as_str()), (Some("chat-1"), Some(2), 10, "Did it."));
    let saved = script.saved.lock().unwrap().remove(0);
    assert_eq!((saved.title.as_str(), saved.root.as_str()), ("Fix the login · Model M", run.worktree.as_deref().unwrap()));
    assert_eq!(saved.reply, "Did it.\n\n> Ran without you, so these needed approval and were skipped: git push.");
    assert_eq!(saved.steps.iter().map(|step| step.state).collect::<Vec<_>>(), ["done"]);
    assert_eq!(script.tasks.lock().unwrap()[0], "[setup failed]\n\nFix  the login");
}

#[tokio::test]
async fn read_only_runs_stay_in_the_project() {
    let script = Arc::new(Script { replies: HashMap::from([("m", Ok("Looks fine."))]), ..Default::default() });
    let runs = begin(&script, "plan", vec![model("m", "M")]).finished().await;
    assert_eq!((runs[0].worktree.as_deref(), runs[0].files), (None, None));
    assert_eq!(script.saved.lock().unwrap()[0].root, "/app");
    assert_eq!(script.tasks.lock().unwrap()[0], "Fix  the login");
    assert!(report(&runs, &["llama".into()], &[]).contains("Skipped: llama (not available).\n\n### M: done\nRead-only, in the project folder\nReply:\nLooks fine."));
}

#[tokio::test]
async fn failures_keep_what_was_done_and_leave_no_empty_chats() {
    let script = Arc::new(Script { replies: HashMap::from([("bad", Err("Limit reached."))]), ..Default::default() });
    let runs = begin(&script, "auto_edits", vec![model("bad", "Bad"), model("bad", "No place")]).finished().await;
    assert_eq!(runs.iter().map(|run| run.status).collect::<Vec<_>>(), [Status::Error, Status::Error]);
    assert_eq!((runs[0].error.as_deref(), runs[1].error.as_deref()), (Some("Limit reached."), Some("Not a git repository.")));
    let saved = script.saved.lock().unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].reply, "Half\n\n> Failed: Limit reached.");
}

#[tokio::test]
async fn stopping_ends_running_ones_and_the_ones_still_waiting() {
    let script = Arc::new(Script::default());
    let mut started = begin(&script, "auto_edits", vec![model("m", "M"); 8]);
    while script.working.load(Ordering::SeqCst) < MAX_PARALLEL {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    started.stop();
    let runs = tokio::time::timeout(Duration::from_secs(5), started.finished()).await.unwrap();
    assert!(runs.iter().all(|run| run.status == Status::Stopped && run.finished_at.is_some()));
    assert_eq!(script.tasks.lock().unwrap().len(), MAX_PARALLEL);
    assert_eq!(script.saved.lock().unwrap()[0].reply, "Half");
}

#[test]
fn branch_names_are_short_and_safe() {
    assert_eq!(branch_name("kode/", "Fix the login bug on Safari!", "Claude Opus 4.6", "k3f90"), "kode/fix-the-login-bug-on-saf-claude-opus-4-6-k3f90");
    assert_eq!(branch_name("kode/", "???", "", "a1"), "kode/task-model-a1");
    assert_eq!(["kode", "kode/", " me x ", "/a-", ""].map(branch_prefix), ["kode/", "kode/", "me-x/", "a-", ""]);
    assert_eq!((base36(0), base36(35), base36(36 * 36)), ("0".into(), "z".into(), "100".to_string()));
}

#[test]
fn asked_for_names_find_their_model() {
    let all = [model("kode/k-ai", "K-AI 1.0"), model("cli:claude:opus", "Claude Opus 4.6"), model("cli:codex:gpt-5.5", "GPT-5.5 (Codex)")];
    let asked = ["claude opus", "codex", "cli:claude:opus", "llama", " "].map(String::from);
    let (found, unknown) = resolve(&asked, &all);
    assert_eq!(found, [all[1].clone(), all[2].clone()]);
    assert_eq!(unknown, ["llama"]);
    assert_eq!((mode_or_default(Some("plan")), mode_or_default(Some("supervised"))), ("plan".into(), "auto_edits".to_string()));
}

#[test]
fn nobody_is_there_to_say_yes() {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let report: Report = {
        let heard = heard.clone();
        Arc::new(move |news| if let News::Declined(what) = news { heard.lock().unwrap().push(what) })
    };
    assert_eq!(unattended_answer("approval", &json!({ "step": { "name": "run_command", "description": "" } }), &report), json!({ "approved": false }));
    assert_eq!(unattended_answer("options", &json!({}), &report), json!([]));
    assert_eq!(*heard.lock().unwrap(), ["run_command"]);
}
