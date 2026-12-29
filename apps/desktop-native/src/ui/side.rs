// The panel beside the threads and the bar at the bottom, on screen: turns
// what src/side says into rows, and clicks into commands.

use std::cell::RefCell;
use std::sync::Arc;

use kontinue_ui::{Category, ChangeKind, ChangeLine, CheckLine, CodeLine, CommentLine, FileLine, FindingLine, JobLine, PullLine, StepLine2, Tone, UsageLine};
use serde_json::{Value, json};
use slint::{ComponentHandle, Weak};
use tokio::sync::mpsc::UnboundedSender;

use super::menus::{List, Mark, chosen, danger, heading, item, off, plain, rule, say};
use super::work::{DESK, Desk};
use super::{App, MainWindow, MenuLineItem, Over, PanelTab, Side, Work, copy, kept, model, styled};
use crate::side::pulls::{CheckState, Pull};
use crate::side::review::{CATEGORIES, Finding, Review};
use crate::side::tree::Naming;
use crate::side::usage::Plan;
use crate::side::{Do, Event, Goal, Job, Pulls, Reviewing, Server, ShipDo, Shipping, Show, Step, Tab, bin, tree, usage};
use crate::when;
use crate::work;

const SCOPES: [(&str, &str); 6] = [("uncommitted", "All changes"), ("staged", "Staged"), ("unstaged", "Unstaged"), ("branch", "Whole branch"), ("commit", "One commit"), ("file", "One file")];
const METHODS: [(&str, &str); 3] = [("squash", "Squash and merge"), ("merge", "Create a merge commit"), ("rebase", "Rebase and merge")];

#[derive(Default)]
struct Shown {
    root: String,
    git: Arc<Value>,
    /// What the panel was last told is in front.
    told: String,
    grouped: bool,
    /// "Staged" and "Not staged", folded away.
    shut: [bool; 2],
    pulls: Pulls,
    reviewing: Reviewing,
    plans: Vec<Plan>,
    all: Vec<(String, String, String, bool)>,
    checking: bool,
    apps: Vec<(&'static str, &'static str)>,
    app: String,
    servers: Vec<Server>,
    here: Vec<Server>,
    jobs: Vec<Job>,
    activity: Option<Vec<(String, usize, f64, u64)>>,
    held: bool,
    drafts: i32,
}

thread_local!(static SHOWN: RefCell<Shown> = RefCell::default());

pub struct Screen(pub Weak<MainWindow>);

impl crate::side::Screen for Screen {
    fn show(&self, what: Show) {
        let _ = self.0.upgrade_in_event_loop(move |window| DESK.with_borrow(|desk| SHOWN.with_borrow_mut(|shown| shown.show(&window, desk, what))));
    }
}

fn mark(status: &str) -> &'static str {
    match status {
        "" => "",
        "added" => "A",
        "deleted" => "D",
        "renamed" => "R",
        "untracked" => "U",
        _ => "M",
    }
}

fn number(value: &Value, key: &str) -> i32 { value[key].as_i64().unwrap_or_default() as i32 }
fn files(git: &Value) -> impl Iterator<Item = &Value> { git["files"].as_array().into_iter().flatten() }

/// "node /…/.bin/vite --port 3210" → "vite --port 3210"
fn short_command(command: &str) -> String {
    let parts: Vec<&str> = command.split_whitespace().collect();
    let runner = |word: &str| ["node", "bun", "deno", "python", "python3", "ruby", "sh", "bash", "zsh"].contains(&tree::name(word));
    let from = usize::from(parts.len() > 1 && runner(parts[0]) && parts[1].contains('/') && !parts[1].starts_with('-'));
    let words: Vec<&str> = parts.iter().skip(from).enumerate().map(|(at, word)| if at == 0 { tree::name(word) } else { word }).collect();
    words.join(" ").chars().take(80).collect()
}

fn elapsed(from: f64) -> String {
    match ((when::now() - from) / 1000.0).max(0.0) as u64 {
        seconds @ 0..60 => format!("{seconds}s"),
        seconds @ 60..3600 => format!("{}m", seconds / 60),
        seconds => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
}

fn bytes(size: u64) -> String {
    if size >= 1 << 30 { format!("{:.1} GB", size as f64 / (1u64 << 30) as f64) } else { format!("{} MB", (size as f64 / (1 << 20) as f64).round()) }
}

fn job(one: &Job) -> JobLine {
    let running = one.status == "running";
    JobLine {
        id: one.id.as_str().into(), name: one.name.as_deref().unwrap_or(&one.command).into(), port: one.port.map(|port| port.to_string()).unwrap_or_default().into(),
        note: if running { elapsed(one.started_at) } else if one.status == "exited" { "done".into() } else { one.status.clone() }.into(), server: running && one.port.is_some(), stops: running, pid: 0,
    }
}

fn server(one: &Server) -> JobLine {
    let name = short_command(&one.command);
    JobLine { name: if name.is_empty() { format!("Process {}", one.pid) } else { name }.into(), port: one.port.to_string().into(), server: true, stops: true, pid: one.pid as i32, ..JobLine::default() }
}

fn finding(one: &Finding, open: bool, on_disk: bool) -> FindingLine {
    let words = |label: &str, text: &Option<String>| text.as_deref().map(|text| styled(&format!("**{label}** {text}"))).unwrap_or_default();
    let trimmed = |code: &str| code.trim_matches('\n').lines().map(str::to_string).collect::<Vec<_>>();
    let change = one.original.as_deref().filter(|_| on_disk).map(|original| {
        let removed = trimmed(original).into_iter().map(|code| CodeLine { added: false, code: code.into() });
        let added = one.replacement.as_deref().filter(|code| !code.trim().is_empty()).map(trimmed).unwrap_or_default().into_iter().map(|code| CodeLine { added: true, code: code.into() });
        removed.chain(added).collect::<Vec<_>>()
    });
    FindingLine {
        id: one.id.as_str().into(), title: styled(&one.title), rank: one.rank() as i32, open, state: one.state.as_str().into(), note: one.note.as_deref().unwrap_or_default().into(),
        body: styled(&one.body), why: words("Why it matters:", &one.why), fix: words("Fix:", &one.fix), has_body: !one.body.is_empty(), has_why: one.why.is_some(), has_fix: one.fix.is_some(),
        change: model(change.unwrap_or_default()), line: one.line.unwrap_or_default() as i32, path: one.file.as_str().into(), ..FindingLine::default()
    }
}

fn how(review: &Review) -> String {
    if review.running() || review.skills.is_empty() {
        return String::new();
    }
    let mut out = vec![format!("Looked at: {}.", review.skills.iter().map(|skill| skill.replace('-', " ")).collect::<Vec<_>>().join(", "))];
    if !review.tools.is_empty() { out.push(format!("Ran: {}.", review.tools.join(", "))); }
    if !review.tool_errors.is_empty() { out.push(format!("Couldn't run: {}", review.tool_errors.join("; "))); }
    if review.rejected > 0 { out.push(format!("{} left out because the code didn't support {}.", review.rejected, if review.rejected == 1 { "it" } else { "them" })); }
    out.join("\n")
}

impl Shown {
    fn show(&mut self, window: &MainWindow, desk: &Desk, what: Show) {
        let (side, app, work) = (window.global::<Side>(), window.global::<App>(), window.global::<Work>());
        let mut menus: &[&str] = &[];
        match what {
            Show::Files { rows, loading, problem, finding, held } => {
                self.held = held;
                super::quick::stale();
                side.set_files_loading(loading);
                side.set_files_problem(problem.into());
                side.set_finding(finding);
                side.set_files(kept(side.get_files(), rows.into_iter().map(|row| FileLine {
                    icon: super::pictures::file_icon(&row.path),
                    path: row.path.into(), place: row.place.into(), level: row.level, folder: row.folder, open: row.open,
                    mark: mark(&row.mark).into(), tone: Tone::Quiet, current: row.current, naming: row.naming, stem: row.name.rfind('.').filter(|at| *at > 0 && !row.folder).unwrap_or(row.name.len()) as i32, name: row.name.into(),
                })));
            }
            Show::Git(git) => {
                side.set_git_busy(git.busy.into());
                side.set_git_problem(git.problem.into());
                side.set_git_notice(git.notice.into());
                side.set_writing(git.writing);
                side.set_grouped(git.grouped);
                self.grouped = git.grouped;
                self.changes(&side);
            }
            Show::Message(message) => side.set_message(message.into()),
            Show::Pulls(pulls) => {
                self.pulls = *pulls;
                self.show_pulls(&side);
                menus = &["pulls", "merge-how", "pull"];
            }
            Show::Review(reviewing) => {
                let before = self.reviewing.review.as_ref().map(|review| &review.findings);
                let now = reviewing.review.as_ref().map(|review| &review.findings);
                if before != now { super::files::findings(window, now.map_or(&[], |found| found)); }
                self.reviewing = *reviewing;
                self.show_review(&side, desk);
            }
            Show::Usage { plans, known, loading, all } => {
                side.set_usage(kept(side.get_usage(), plans.iter().map(|plan| UsageLine { id: plan.id.as_str().into(), name: plan.name.as_str().into(), logo: plan.logo.as_str().into(), value: plan.value.as_str().into(), action: plan.action.as_str().into(), tone: plan.tone })));
                side.set_usage_known(known);
                side.set_usage_loading(loading);
                side.set_usage_asks(all.len() > 1);
                (self.plans, self.all, self.checking) = (plans, all, loading);
                menus = &["plan", "usage"];
            }
            Show::Here { computer, apps, first } => {
                work.set_computer(computer.as_str().into());
                side.set_computer(computer.into());
                let name = apps.iter().find(|(id, _)| *id == first).map_or("", |(_, name)| name);
                side.set_opener(name.into());
                side.set_opener_logo(if first == "cursor" { "cursor" } else { "" }.into());
                side.set_opener_terminal(["ghostty", "iterm", "warp", "terminal"].contains(&first.as_str()));
                side.set_more_openers(apps.len() > 1);
                (self.apps, self.app) = (apps, first);
            }
            Show::Awake(on) => side.set_awake(on),
            Show::Servers(servers) => {
                side.set_ports(servers.len() as i32);
                super::web::servers(window, servers.iter().map(|one| (one.port.to_string(), one.command.split_whitespace().next().map(|name| name.rsplit('/').next().unwrap_or(name)).unwrap_or("Server").to_string(), crate::side::tree::name(&one.root).to_string())).collect());
                self.servers = servers;
                menus = &["servers"];
            }
            Show::Jobs { servers, jobs } => {
                (self.here, self.jobs) = (servers, jobs);
                self.show_jobs(&side);
            }
            Show::Activity(rows) => {
                self.activity = Some(rows);
                menus = &["activity"];
            }
            Show::Ship(ship) => self.show_ship(&side, &app, ship.map(|ship| *ship)),
            Show::Tab(tab) => {
                work.set_panel(true);
                work.set_panel_tab(panel(tab));
            }
            Show::Notice(said) => app.set_notice(said.into()),
        }
        // A menu that lists this shows it at once.
        let open: String = work.get_menu().into();
        if menus.contains(&open.as_str()) && matches!(app.get_over(), Over::Work | Over::WorkAbove | Over::WorkBefore) {
            let subject: String = work.get_menu_for().into();
            if let Some(list) = self.list(desk, &open, &subject) {
                super::menus::put(&work, list);
            }
        }
    }

    fn changes(&self, side: &Side) {
        let all: Vec<&Value> = files(&self.git).collect();
        let staged = all.iter().filter(|file| file["staged"] == true).count();
        let mut rows = Vec::new();
        for (at, on) in [true, false].into_iter().enumerate() {
            let mut part: Vec<&Value> = all.iter().filter(|file| file[if on { "staged" } else { "unstaged" }] == true).copied().collect();
            if part.is_empty() {
                continue;
            }
            let name = if on { "Staged" } else if staged > 0 { "Not staged" } else { "Changes" };
            rows.push(ChangeLine { kind: ChangeKind::Group, name: name.into(), staged: on, count: part.len() as i32, shut: self.shut[at], ..ChangeLine::default() });
            if self.shut[at] {
                continue;
            }
            let path = |file: &Value| file["path"].as_str().unwrap_or_default().to_string();
            if self.grouped {
                part.sort_by_key(|file| tree::parent(&path(file)).to_string());
            }
            let mut last = None;
            for file in part {
                let path = path(file);
                let folder = tree::parent(&path).to_string();
                if self.grouped && last.as_ref() != Some(&folder) {
                    rows.push(ChangeLine { kind: ChangeKind::Folder, name: if folder.is_empty() { "Project folder".into() } else { folder.as_str().into() }, ..ChangeLine::default() });
                    last = Some(folder.clone());
                }
                rows.push(ChangeLine {
                    kind: ChangeKind::File, name: tree::name(&path).into(), folder: folder.into(), mark: mark(file["status"].as_str().unwrap_or("modified")).into(), staged: on,
                    added: number(file, "additions"), removed: number(file, "deletions"), inside: self.grouped, path: path.into(), ..ChangeLine::default()
                });
            }
        }
        side.set_count(all.len() as i32);
        side.set_staged(staged as i32);
        let remote = self.git["remoteUrl"].as_str().unwrap_or_default();
        side.set_remote(!remote.is_empty());
        side.set_github(remote.contains("github.com"));
        side.set_changes(kept(side.get_changes(), rows));
    }

    fn show_jobs(&self, side: &Side) {
        let running = |port: bool| self.jobs.iter().filter(move |one| one.status == "running" && one.port.is_some() == port);
        side.set_servers(kept(side.get_servers(), running(true).map(job).chain(self.here.iter().map(server))));
        let finished: Vec<&Job> = self.jobs.iter().filter(|one| one.status != "running").collect();
        side.set_finished(finished.len() as i32);
        let more = if side.get_show_finished() { finished } else { Vec::new() };
        side.set_jobs(kept(side.get_jobs(), running(false).chain(more).map(job)));
    }

    fn show_pulls(&self, side: &Side) {
        let pulls = &self.pulls;
        let row = |pull: &Pull| {
            let (_, ready, tone) = pull.ready();
            let open = pull.url == pulls.open;
            use crate::side::pulls::Tone as From;
            PullLine {
                number: pull.number as i32, title: pull.title.as_str().into(), url: pull.url.as_str().into(), ready: ready.into(),
                tone: match tone { From::Good => Tone::Good, From::Wait => Tone::Wait, From::Bad => Tone::Bad, From::Quiet => Tone::Quiet },
                branch: pull.head_ref_name.as_str().into(), base: pull.base_ref_name.as_str().into(), added: pull.additions, removed: pull.deletions,
                state: match pull.state.as_str() { "MERGED" => 2, "CLOSED" => 3, _ if pull.is_draft => 1, _ => 0 },
                open, live: pull.live(), needs_work: pull.needs_work(), thread: pulls.threads.get(&pull.url.to_lowercase()).map(|(_, title)| title.as_str().into()).unwrap_or_default(),
                busy: if open { pulls.busy.as_str().into() } else { "".into() }, problem: if open { pulls.failed.as_str().into() } else { "".into() },
                checks: model(if open { pull.checks() } else { Vec::new() }.into_iter().map(|(name, state)| CheckLine { name: name.into(), tone: match state { CheckState::Failed => Tone::Bad, CheckState::Running => Tone::Wait, CheckState::Passed => Tone::Good } })),
                comments: model(pulls.comments.iter().filter(|_| open).map(|one| CommentLine {
                    author: one.author.as_str().into(), body: one.body.trim().chars().take(600).collect::<String>().into(),
                    place: one.path.as_ref().map(|path| one.line.map_or(path.clone(), |line| format!("{path}:{line}"))).unwrap_or_default().into(),
                })),
            }
        };
        side.set_pulls(model(pulls.list.iter().map(row)));
        side.set_pulls_known(pulls.known);
        side.set_pulls_loading(pulls.loading);
        let needs = super::hosts::needs(&pulls.problem);
        side.set_pulls_problem(needs.map_or(pulls.problem.as_str(), |(_, _, words)| words).into());
        side.set_pulls_token(needs.map(|(kind, host, _)| format!("{kind}:{host}")).unwrap_or_default().into());
        side.set_pulls_all(pulls.all);
        side.set_merge_method(pulls.method.as_str().into());
    }

    fn show_review(&self, side: &Side, desk: &Desk) {
        let view = &self.reviewing;
        let kind = view.scope["kind"].as_str().unwrap_or("uncommitted");
        let text = |key: &str| view.scope[key].as_str().unwrap_or_default();
        side.set_scope_kind(SCOPES.iter().find(|(id, _)| *id == kind).map_or("All changes", |(_, name)| name).into());
        side.set_scope_more(match kind {
            "branch" if text("base").is_empty() => "Compared with the default branch".into(),
            "branch" => format!("Compared with {}", text("base")).into(),
            "commit" => view.commits.iter().find(|(sha, _)| sha == text("sha")).map(|(sha, title)| format!("{} {title}", &sha[..7.min(sha.len())])).unwrap_or_default().into(),
            "file" => text("path").into(),
            _ => "".into(),
        });
        let changed = files(&self.git).count() > 0;
        side.set_can_review(match kind { "commit" => !text("sha").is_empty(), "branch" => true, _ => changed });
        let settings = engine::device::settings::read();
        let wanted = [settings.text("reviewModelId"), settings.text("defaultKodeModel")].into_iter().find(|id| !id.is_empty()).unwrap_or("kontinue/kode-1.0").to_string();
        let (name, logo) = desk.lists.models.iter().find(|one| one.id == wanted).map(|one| (one.name.clone(), one.logo.clone())).unwrap_or(("Kode 1.0".into(), "kontinue".into()));
        side.set_review_model(name.into());
        side.set_review_logo(logo.into());
        let Some(review) = &view.review else {
            side.set_reviewed(false);
            side.set_reviewing(false);
            side.set_open_findings(0);
            return;
        };
        side.set_reviewed(true);
        side.set_reviewing(review.running());
        side.set_review_doing(review.activity.as_str().into());
        side.set_review_time(elapsed(review.started_at).into());
        side.set_review_title(review.title().into());
        side.set_has_summary(!review.summary.is_empty());
        side.set_review_summary(styled(&review.summary));
        side.set_review_problem(if view.problem.is_empty() { review.error.as_deref().unwrap_or_default() } else { &view.problem }.into());
        side.set_review_stopped(if review.state == "stopped" { "Stopped before it finished." } else { "" }.into());
        let more = review.skipped.len().saturating_sub(2);
        side.set_review_skipped(if review.skipped.is_empty() { String::new() } else { format!("Too large to review: {}{}", review.skipped.iter().take(2).cloned().collect::<Vec<_>>().join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }) }.into());
        side.set_review_how(how(review).into());
        side.set_review_pr(review.pull().map(|number| format!("#{number}")).unwrap_or_default().into());
        side.set_posting(view.busy);
        side.set_posted(view.posted);
        let open = review.findings.iter().filter(|one| one.open());
        side.set_open_findings(open.clone().count() as i32);
        side.set_serious_findings(open.filter(|one| one.serious()).count() as i32);
        side.set_fixes_sent(review.findings.iter().any(|one| one.state == "sent"));
        side.set_categories(model(CATEGORIES.iter().filter_map(|(id, name)| {
            let mine: Vec<&Finding> = review.findings.iter().filter(|one| one.category == *id).collect();
            Some(Category { id: (*id).into(), name: (*name).into(), count: mine.len() as i32, rank: mine.iter().map(|one| one.rank()).min()? as i32, shown: view.show == *id })
        })));
        let on_disk = !matches!(review.scope["kind"].as_str(), Some("pr" | "commit"));
        let mut by_file: Vec<(&str, Vec<&Finding>)> = Vec::new();
        for one in review.findings.iter().filter(|one| view.show.is_empty() || one.category == view.show) {
            match by_file.iter_mut().find(|(file, _)| *file == one.file) {
                Some((_, list)) => list.push(one),
                None => by_file.push((&one.file, vec![one])),
            }
        }
        side.set_findings(model(by_file.into_iter().flat_map(|(file, list)| {
            let head = FindingLine { heading: true, name: tree::name(file).into(), folder: tree::parent(file).into(), path: file.into(), ..FindingLine::default() };
            std::iter::once(head).chain(list.into_iter().map(|one| finding(one, view.open.contains(&one.id), on_disk))).collect::<Vec<_>>()
        })));
    }

    fn show_ship(&mut self, side: &Side, app: &App, ship: Option<Shipping>) {
        let Some(ship) = ship else {
            self.drafts = 0;
            return;
        };
        if app.get_over() != Over::Ship && ship.steps.is_empty() && self.drafts == 0 {
            app.set_over(Over::Ship);
        }
        side.set_ship_goal(ship.goal as i32);
        side.set_ship_about(if ship.branch.is_empty() { String::new() } else if ship.on_default { format!("On {}", ship.branch) } else { format!("On {}, into {}", ship.branch, ship.base) }.into());
        let serious = self.reviewing.review.iter().flat_map(|review| &review.findings).filter(|one| one.open() && one.serious()).count();
        side.set_ship_findings(match serious { 0 => String::new(), 1 => "The last review found a serious problem that is still open.".into(), n => format!("The last review found {n} serious problems that are still open.") }.into());
        side.set_shipping(ship.drafts > 0);
        side.set_ship_new_branch(ship.on_default);
        side.set_ship_drafting(ship.drafting);
        side.set_ship_left(ship.left as i32);
        side.set_ship_everything(ship.everything);
        side.set_ship_draft(ship.as_draft);
        side.set_ship_nothing(ship.files == 0);
        side.set_ship_problem(ship.problem.as_str().into());
        side.set_ship_url(ship.url.as_str().into());
        side.set_ship_done(!ship.steps.is_empty() && ship.steps.iter().all(|(_, step)| *step == Step::Done));
        side.set_ship_running(ship.steps.iter().any(|(_, step)| *step == Step::Doing));
        side.set_ship_steps(kept(side.get_ship_steps(), ship.steps.iter().map(|(text, step)| StepLine2 { text: text.as_str().into(), state: *step as i32 })));
        // Words you changed meanwhile are yours; a draft only fills what is as it was.
        if ship.drafts != self.drafts {
            side.set_ship_branch(ship.draft.branch.into());
            side.set_ship_message(ship.draft.message.into());
            side.set_ship_title(ship.draft.title.into());
            side.set_ship_body(ship.draft.body.into());
            self.drafts = ship.drafts;
        }
    }

    // ── Menus ───────────────────────────────────────────────────────────────

    fn list(&self, desk: &Desk, name: &str, subject: &str) -> Option<List> {
        let list = |items: Vec<MenuLineItem>, wide: f32| Some(List { items, wide, ..List::default() });
        let bare = |id: &str, label: &str| MenuLineItem { id: id.into(), label: label.into(), ..plain() };
        match name {
            "commit" => {
                let mut items = vec![bare("commit", "Commit")];
                let remote = self.git["remoteUrl"].as_str().unwrap_or_default();
                if !remote.is_empty() { items.push(bare("push", "Commit and push")); }
                if remote.contains("github.com") { items.push(bare("pr", "Commit and create a pull request")); }
                list(items, 240.0)
            }
            "openers" => list(self.apps.iter().map(|(id, name)| {
                let mark = if ["ghostty", "iterm", "warp", "terminal"].contains(id) { Mark::Terminal } else { Mark::Code };
                let one = item(id, name, mark);
                chosen(if *id == "cursor" { MenuLineItem { logo: "cursor".into(), icon: -1, ..one } } else { one }, *id == self.app)
            }).collect(), 208.0),
            "checkout" => {
                let git = desk.branches.get(subject).cloned().unwrap_or_default();
                let trees: Vec<&Value> = git["worktrees"].as_array().into_iter().flatten().filter(|tree| tree["path"] != subject).collect();
                let mut items = Vec::new();
                if !trees.is_empty() {
                    items.push(heading("Start a thread in"));
                    items.extend(trees.iter().map(|tree| item(&format!("in:{}", tree["path"].as_str().unwrap_or_default()), tree["branch"].as_str().unwrap_or_default(), Mark::Fork)));
                    items.push(rule());
                }
                items.extend([item("worktree", "New worktree", Mark::Add), item("show", if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" }, Mark::Folder), item("copy", "Copy path", Mark::Copy)]);
                list(items, 260.0)
            }
            "file" | "folder" => {
                let mut items = Vec::new();
                if name == "file" {
                    items.extend([bare("open", "Open"), bare("beside", "Open to the side"), bare("outside", "Open in its default app")]);
                    if files(&self.git).any(|file| file["path"] == subject) { items.push(bare("changes", "See changes")); }
                    items.push(rule());
                }
                items.extend([bare("new-file", "New file…"), bare("new-folder", "New folder…"), rule(), bare("attach", "Add to chat"), bare("show", if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" }), rule()]);
                items.extend([bare("cut", "Cut"), bare("copy", "Copy"), off(bare("paste", "Paste"), !self.held), bare("duplicate", "Duplicate"), rule()]);
                items.extend([bare("path", "Copy path"), bare("relative", "Copy relative path"), rule(), bare("rename", "Rename…"), danger(bare("trash", &format!("Move to {}", bin().trim_start_matches("the "))))]);
                list(items, 220.0)
            }
            "pulls" => list(vec![chosen(bare("open", "Open"), !self.pulls.all), chosen(bare("all", "Open and closed"), self.pulls.all)], 180.0),
            "merge-how" => list(METHODS.iter().map(|(id, name)| chosen(bare(id, name), *id == self.pulls.method)).collect(), 208.0),
            "pull-bar" => {
                let (pane, url) = subject.split_once(' ')?;
                let pull = desk.panes.iter().find(|one| one.id == pane)?.pulls.iter().find(|pull| pull.url == url)?;
                let how = engine::device::settings::read().text("prMergeMethod").to_string();
                let mut items = vec![heading("Merge with")];
                items.extend(METHODS.iter().map(|(id, name)| chosen(bare(&format!("how:{id}"), name), *id == how)));
                items.extend([rule(), chosen(bare(if pull.auto_fix { "fix:off" } else { "fix:on" }, "Fix new problems by itself"), pull.auto_fix)]);
                if !pull.here && !pull.head.is_empty() { items.push(bare("switch", "Check out its branch")) }
                items.extend([rule(), bare("web", "Open in the browser"), bare("forget", "Not this thread's")]);
                list(items, 238.0)
            }
            "pull" => {
                let pull = self.pulls.list.iter().find(|pull| pull.url == subject)?;
                let mut items = Vec::new();
                if pull.live() {
                    items.extend([bare("approve", "Approve"), bare("request_changes", "Request changes"), bare("comment", "Comment")]);
                    let key = subject.to_lowercase();
                    if self.pulls.threads.contains_key(&key) {
                        items.push(chosen(bare("auto-fix", "Fix new problems by itself"), self.pulls.fixes_itself.contains(&key)));
                    }
                    items.push(rule());
                }
                items.push(item("browser", "Open in the browser", Mark::Outside));
                list(items, 224.0)
            }
            "review-scope" => list(SCOPES.iter().map(|(id, name)| chosen(bare(id, name), self.reviewing.scope["kind"] == *id)).collect(), 180.0),
            "review-of" => {
                let scope = &self.reviewing.scope;
                let items = match scope["kind"].as_str()? {
                    "branch" => {
                        let git = desk.branches.get(&self.root).cloned().unwrap_or_default();
                        let all = git["branches"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|branch| git["current"] != *branch);
                        std::iter::once(chosen(bare("base:", "The default branch"), scope["base"].is_null())).chain(all.map(|branch| chosen(bare(&format!("base:{branch}"), branch), scope["base"] == *branch))).collect()
                    }
                    "commit" => self.reviewing.commits.iter().map(|(sha, title)| chosen(bare(&format!("sha:{sha}"), &format!("{} {title}", &sha[..7.min(sha.len())])), scope["sha"] == sha.as_str())).collect(),
                    _ => files(&self.git).filter_map(|file| file["path"].as_str()).map(|path| chosen(bare(&format!("path:{path}"), path), scope["path"] == path)).collect(),
                };
                list(items, 340.0)
            }
            "review-model" => {
                let now = engine::device::settings::read().text("reviewModelId").to_string();
                list(desk.lists.models.iter().map(|one| chosen(off(MenuLineItem { logo: one.logo.as_str().into(), note: one.about.as_str().into(), ..bare(&one.id, &one.name) }, !one.issue.is_empty()), one.id == now)).collect(), 300.0)
            }
            "plan" => self.plan(subject),
            "usage" => {
                let mut items: Vec<MenuLineItem> = self.all.iter().map(|(id, name, logo, on)| chosen(MenuLineItem { logo: logo.as_str().into(), ..bare(id, name) }, *on)).collect();
                items.extend([rule(), item("agents", "Add an agent", Mark::Add)]);
                list(items, 240.0)
            }
            "activity" => {
                let Some(rows) = &self.activity else { return list(vec![say("Reading")], 320.0) };
                let line = |name: &str, cpu: f64, memory: u64| MenuLineItem { note: format!("{}%   {}", if cpu < 10.0 { format!("{cpu:.1}") } else { format!("{cpu:.0}") }, bytes(memory)).into(), ..say(name) };
                let total = MenuLineItem { off: false, ..line("Activity", rows.iter().map(|row| row.2).sum(), rows.iter().map(|row| row.3).sum()) };
                list([total, rule()].into_iter().chain(rows.iter().map(|(name, count, cpu, memory)| line(&if *count > 1 { format!("{name} +{}", count - 1) } else { name.clone() }, *cpu, *memory))).collect(), 320.0)
            }
            "servers" if self.servers.is_empty() => list(vec![say("No servers are running in your projects.")], 320.0),
            "servers" => {
                let project = |root: &str| desk.lists.projects.iter().find(|folder| folder.path == root).map(|folder| folder.name.clone()).unwrap_or("Project".into());
                list(self.servers.iter().map(|one| MenuLineItem {
                    about: format!("{}, {}", project(&one.root), short_command(&one.command)).into(),
                    end: format!("stop:{}:{}", one.pid, one.root).into(), end_icon: Mark::Stop as i32, end_label: format!("Stop localhost:{}", one.port).into(),
                    ..item(&format!("port:{}", one.port), &format!("localhost:{}", one.port), Mark::Outside)
                }).collect(), 320.0)
            }
            _ => None,
        }
    }

    /// A plan of the bar, with every limit it has.
    fn plan(&self, id: &str) -> Option<List> {
        let plan = self.plans.iter().find(|plan| plan.id == id)?;
        let now = when::now();
        let mut items = vec![MenuLineItem { logo: plan.logo.as_str().into(), label: plan.name.as_str().into(), note: super::capital(&plan.plan).into(), ..plain() }];
        let limits = plan.limits.iter().map(|limit| {
            let used = usage::now_used(limit, now);
            MenuLineItem { bar: true, label: limit.label.as_str().into(), note: usage::beside(limit, now).into(), share: used as f32 / 100.0, tone: if used >= 90.0 { 2 } else if used >= 75.0 { 1 } else { 0 }, ..plain() }
        });
        items.extend(limits);
        let mut foot = String::new();
        if plan.limits.is_empty() {
            match plan.action.as_str() {
                "Sign in" => foot = format!("{} says this account is signed out.", plan.name),
                "Turn on" => {
                    foot = "Cursor keeps usage on cursor.com. Kontinue can ask for it with the sign-in the Cursor app saved on this computer. It is sent only to cursor.com.".into();
                    items.push(item("show", "Show Cursor usage", Mark::Gauge));
                }
                _ if !plan.spent.is_empty() => items.extend(plan.spent.iter().map(|spent| MenuLineItem {
                    note: usage::spent_long(spent).into(),
                    ..say(&if spent.days == 0 { "Today".into() } else { format!("Last {} days", spent.days) })
                })),
                _ => items.push(say(if self.checking { "Checking" } else { "No usage reported yet." })),
            }
        }
        items.push(rule());
        items.push(if plan.action.is_empty() { item("all", "All usage", Mark::Gauge) } else { item("agents", "All agents", Mark::Settings) });
        Some(List { items, wide: 288.0, foot, ..List::default() })
    }
}

fn panel(tab: Tab) -> PanelTab {
    match tab { Tab::Environment => PanelTab::Environment, Tab::Files => PanelTab::Files, Tab::Changes => PanelTab::Changes, Tab::Review => PanelTab::Review, Tab::Pulls => PanelTab::Pulls }
}

fn tab(from: PanelTab) -> Tab {
    match from { PanelTab::Environment => Tab::Environment, PanelTab::Files => Tab::Files, PanelTab::Changes => Tab::Changes, PanelTab::Review => Tab::Review, PanelTab::Pulls => Tab::Pulls }
}

pub fn list(desk: &Desk, name: &str, subject: &str) -> Option<List> { SHOWN.with_borrow(|shown| shown.list(desk, name, subject)) }

thread_local! {
    static SEND: RefCell<Option<UnboundedSender<Event>>> = const { RefCell::new(None) };
    static WORK: RefCell<Option<UnboundedSender<work::Event>>> = const { RefCell::new(None) };
}

fn tell(what: Do) { SEND.with_borrow(|send| if let Some(send) = send { drop(send.send(Event::Do(what))) }) }
fn tell_work(what: work::Do) { WORK.with_borrow(|send| if let Some(send) = send { drop(send.send(work::Event::Do(what))) }) }

/// The file you look at: the tree shows where it is.
pub fn current(path: &str) { tell(Do::Current(path.into())) }

/// A turn of this thread changed files there.
pub fn changed(chat: String, root: String) { tell(Do::Changed { chat, root }) }

/// Another thread or folder is in front, or git says something else.
pub fn front(window: &MainWindow, desk: &Desk, title: &str) {
    let front = &desk.front;
    // This comes with every part of a reply; the panel only has work to do when
    // something else is in front or git says something new.
    let told = format!("{}\n{}\n{title}\n{}", front.root, front.chat, desk.lists.models.len());
    if SHOWN.with_borrow(|shown| shown.told == told && Arc::ptr_eq(&shown.git, &front.git)) { return }
    SHOWN.with_borrow_mut(|shown| {
        (shown.root, shown.git, shown.told) = (front.root.clone(), front.git.clone(), told);
        let side = window.global::<Side>();
        side.set_worktree(front.root.contains("/.kontinue/worktrees/"));
        shown.changes(&side);
        shown.show_review(&side, desk);
    });
    tell(Do::Front { root: front.root.clone(), chat: front.chat.clone(), title: title.into(), git: front.git.clone() });
}

/// How much of every plan is used, from the accounts themselves.
pub fn ask_usage() { tell(Do::Usage { all: false }) }

fn root() -> String { SHOWN.with_borrow(|shown| shown.root.clone()) }

fn reveal(path: &str) {
    let path = path.to_string();
    std::thread::spawn(move || {
        let mut run = if cfg!(target_os = "macos") {
            let mut run = std::process::Command::new("open");
            run.arg("-R").arg(&path);
            run
        } else if cfg!(windows) {
            let mut run = std::process::Command::new("explorer");
            run.arg(format!("/select,{path}"));
            run
        } else {
            let mut run = std::process::Command::new("xdg-open");
            run.arg(std::path::Path::new(&path).parent().unwrap_or(std::path::Path::new("/")));
            run
        };
        if let Err(error) = run.status() {
            tracing::warn!(%error, "the folder can't be shown");
        }
    });
}

/// Something chosen from one of these menus. False when it isn't one of them.
pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    let app = window.global::<App>();
    let subject = subject.to_string();
    let put = |text: &str| if let Err(error) = copy(text) { app.set_notice(format!("That couldn't be copied. {error}").into()) };
    let (what, rest) = id.split_once(':').unwrap_or((id, ""));
    match (menu, what) {
        ("commit", "commit") => tell(Do::Commit { push: false }),
        ("commit", "push") => {
            let branch = SHOWN.with_borrow(|shown| shown.git["branch"].as_str().map(str::to_string));
            tell(if crate::side::ship::is_default(branch.as_deref(), None) { Do::Ship(ShipDo::Open(Goal::Push)) } else { Do::Commit { push: true } });
        }
        ("commit", _) => tell(Do::Ship(ShipDo::Open(Goal::Pull))),
        ("openers", _) => tell(Do::OpenWith(id.into())),
        ("checkout", "in") => tell_work(work::Do::Folder(rest.into())),
        ("checkout", "worktree") => {
            let work = window.global::<Work>();
            let pane = DESK.with_borrow(|desk| desk.front.pane.clone());
            work.invoke_list_menu("worktree".into(), pane.into());
            app.set_over(Over::Work);
        }
        ("checkout", "show") => reveal(&subject),
        ("checkout", _) => put(&subject),
        ("file" | "folder", _) => {
            let root = root();
            let dir = if menu == "folder" { subject.clone() } else { tree::parent(&subject).to_string() };
            match id {
                "open" | "beside" => tell_work(work::Do::OpenFile { root, path: subject, keep: true, beside: id == "beside" }),
                "outside" => tell(Do::OpenOutside(subject)),
                "changes" => tell_work(work::Do::OpenDiff(Some(subject))),
                "new-file" | "new-folder" => tell(Do::Name(Naming::New { dir, folder: id == "new-folder" })),
                "attach" => tell_work(work::Do::Attach { pane: DESK.with_borrow(|desk| desk.front.pane.clone()), files: vec![std::path::Path::new(&root).join(&subject)] }),
                "show" => reveal(&format!("{root}/{subject}")),
                "cut" | "copy" => tell(Do::Hold { path: subject, moves: id == "cut" }),
                "paste" => tell(Do::Paste(dir)),
                "duplicate" => tell(Do::Duplicate(subject)),
                "path" => put(&format!("{root}/{subject}")),
                "relative" => put(&subject),
                "rename" => tell(Do::Name(Naming::Rename { path: subject, folder: menu == "folder" })),
                _ => {
                    let bin = bin().trim_start_matches("the ");
                    let name = subject.rsplit('/').next().unwrap_or(&subject);
                    let about = if super::files::unsaved_in(&root, &subject) { "Your unsaved changes are lost." } else if menu == "folder" { "Everything in this folder goes with it." } else { "" };
                    let question = super::Question { title: format!("Move {name} to the {bin}?"), about: about.into(), action: format!("Move to {bin}"), danger: true, ..Default::default() };
                    let tell = tell.clone();
                    super::confirm(window, question, move |_| tell(Do::Trash(subject)));
                }
            }
        }
        ("pulls", _) => tell(Do::AllPulls(id == "all")),
        ("merge-how", _) => tell(Do::MergeWith(id.into())),
        ("pull-bar", "how") => tell(Do::MergeWith(rest.into())),
        ("pull-bar", _) => if let Some((pane, url)) = subject.split_once(' ') { window.global::<Work>().invoke_pull(pane.into(), url.into(), id.into()) },
        ("pull", "approve") => tell(Do::Judge { url: subject, action: "approve", words: String::new() }),
        ("pull", "browser") => super::open_link(&subject),
        ("pull", "auto-fix") => {
            let on = SHOWN.with_borrow(|shown| !shown.pulls.fixes_itself.contains(&subject.to_lowercase()));
            tell(Do::AutoFix { url: subject, on });
        }
        ("pull", _) => {
            let side = window.global::<Side>();
            side.set_judging_url(subject.into());
            side.set_judging(id.into());
        }
        ("review-scope", _) => {
            let first = SHOWN.with_borrow(|shown| files(&shown.git).find_map(|file| file["path"].as_str().map(str::to_string)));
            tell(Do::Scope(if id == "file" { json!({ "kind": id, "path": first }) } else { json!({ "kind": id }) }));
            if id == "branch" {
                super::menus::ask_branches(window.as_weak(), root());
            }
        }
        ("review-of", "base") => tell(Do::Scope(json!({ "kind": "branch", "base": (!rest.is_empty()).then_some(rest) }))),
        ("review-of", "sha") => tell(Do::Scope(json!({ "kind": "commit", "sha": rest }))),
        ("review-of", _) => tell(Do::Scope(json!({ "kind": "file", "path": rest }))),
        ("review-model", _) => {
            tell_work(work::Do::Set("reviewModelId".into(), id.into()));
            DESK.with_borrow(|desk| SHOWN.with_borrow(|shown| shown.show_review(&window.global::<Side>(), desk)));
        }
        ("plan", "show") => tell(Do::SignIn(subject)),
        ("plan", "all") => super::settings::open(window, "usage"),
        ("plan" | "usage", "agents") => super::settings::open(window, "providers"),
        ("plan", _) => {}
        ("usage", _) => tell(Do::HidePlan(id.into())),
        ("servers", "port") => super::web::show(window, rest),
        ("servers", "stop") => {
            if let Some((pid, root)) = rest.split_once(':') {
                tell(Do::StopServer { root: root.into(), pid: pid.parse().unwrap_or_default() });
            }
        }
        ("activity" | "servers", _) => {}
        _ => return false,
    }
    true
}

pub fn wire(window: &MainWindow, send: UnboundedSender<Event>, to_work: UnboundedSender<work::Event>) {
    SEND.with_borrow_mut(|kept| *kept = Some(send));
    WORK.with_borrow_mut(|kept| *kept = Some(to_work));
    let (side, work) = (window.global::<Side>(), window.global::<Work>());
    // One list from the start: a new one would close the name you are typing.
    side.set_files(model(Vec::<FileLine>::new()));
    macro_rules! on {
        ($callback:ident, |$($given:ident),*| $command:expr) => { side.$callback(move |$($given),*| tell($command)); };
    }
    let weak = window.as_weak();
    side.on_message_typed(move || if let Some(window) = weak.upgrade() { tell(Do::Message(window.global::<Side>().get_message().into())) });
    on!(on_commit, |push| Do::Commit { push });
    on!(on_push, | | Do::Push);
    on!(on_fetch, | | Do::Fetch);
    let paths = |wanted: &dyn Fn(&Value) -> bool| SHOWN.with_borrow(|shown| files(&shown.git).filter(|file| wanted(file)).flat_map(|file| [&file["path"], &file["oldPath"]].into_iter().filter_map(|path| path.as_str().map(str::to_string)).collect::<Vec<_>>()).collect::<Vec<_>>());
    on!(on_stage, |path, on| Do::Stage { paths: paths(&|file| file["path"] == path.as_str()), on });
    on!(on_stage_all, |on| Do::Stage { paths: paths(&|file| file[if on { "unstaged" } else { "staged" }] == true), on });
    on!(on_discard, |path| Do::Discard(SHOWN.with_borrow(|shown| files(&shown.git).filter(|file| file["unstaged"] == true && (path.is_empty() || file["path"] == path.as_str())).cloned().collect())));
    let weak = window.as_weak();
    side.on_fold_group(move |staged| if let Some(window) = weak.upgrade() {
        SHOWN.with_borrow_mut(|shown| {
            let at = usize::from(!staged);
            shown.shut[at] = !shown.shut[at];
            shown.changes(&window.global::<Side>());
        });
    });
    on!(on_write, | | Do::Write);
    on!(on_group, |on| Do::GroupChanges(on));
    side.on_open_diff(|path| tell_work(work::Do::OpenDiff((!path.is_empty()).then(|| path.into()))));
    on!(on_ship, |goal| Do::Ship(ShipDo::Open(goal_of(goal))));

    on!(on_fold, |path| Do::Fold(path.into()));
    on!(on_fold_all, | | Do::FoldAll);
    side.on_open_file(|path, keep| tell_work(work::Do::OpenFile { root: root(), path: path.into(), keep, beside: false }));
    on!(on_find, |words| Do::Find(words.into()));
    on!(on_new, |folder| Do::Name(Naming::New { dir: String::new(), folder }));
    on!(on_named, |name| Do::Named(name.into()));
    on!(on_not_named, | | Do::NotNamed);

    on!(on_pull, |url| Do::Pull(url.into()));
    on!(on_merge, |url| Do::Merge(url.into()));
    on!(on_judge, |url, action, words| Do::Judge { url: url.into(), action: if action == "request_changes" { "request_changes" } else { "comment" }, words: words.trim().into() });
    on!(on_fix_pull, |url| Do::FixPull(url.into()));
    on!(on_review_pull, |url| Do::ReviewPull(url.into()));
    side.on_open_thread(|url| if let Some((chat, _)) = SHOWN.with_borrow(|shown| shown.pulls.threads.get(&url.to_lowercase()).cloned()) { tell_work(work::Do::Open(chat)) });

    on!(on_review, | | Do::Review);
    on!(on_again, | | Do::Again);
    on!(on_stop_review, | | Do::StopReview);
    on!(on_show_category, |id| Do::Show(id.into()));
    on!(on_unfold, |id| Do::Unfold(id.into()));
    let open = |wanted: fn(&Finding) -> bool| SHOWN.with_borrow(|shown| shown.reviewing.review.iter().flat_map(|review| &review.findings).filter(|one| one.open() && wanted(one)).map(|one| one.id.clone()).collect::<Vec<_>>());
    on!(on_finding_do, |id, what| {
        let id: String = id.into();
        match what.as_str() {
            "dismiss" => Do::Mark { ids: vec![id], state: "dismissed" },
            "learn" => Do::Learn(id),
            "restore" => Do::Mark { ids: vec![id], state: "open" },
            "fix" => Do::Fix(vec![id]),
            "ask" => Do::Ask(id),
            "apply" => Do::Apply(id),
            "dismiss-all" => Do::Mark { ids: open(|_| true), state: "dismissed" },
            "fix-serious" => Do::Fix(open(Finding::serious)),
            _ => Do::Fix(open(|_| true)),
        }
    });
    on!(on_recheck, | | Do::Recheck);
    on!(on_post, | | Do::Post);

    on!(on_open_with, | | Do::OpenWith(SHOWN.with_borrow(|shown| shown.app.clone())));
    on!(on_stop_job, |id, pid| if id.is_empty() { Do::StopServer { root: root(), pid: pid as u32 } } else { Do::StopTask(id.into()) });
    let weak = window.as_weak();
    side.on_open_port(move |port| if let Some(window) = weak.upgrade() { super::web::show(&window, &format!("http://localhost:{port}")) });

    on!(on_read_usage, | | Do::Usage { all: true });
    on!(on_set_awake, | | Do::Awake);
    on!(on_activity, |on| Do::Activity(on));

    on!(on_ship_to, |goal| Do::Ship(ShipDo::Goal(goal_of(goal))));
    on!(on_ship_all, |on| Do::Ship(ShipDo::Everything(on)));
    on!(on_ship_as_draft, |on| Do::Ship(ShipDo::AsDraft(on)));
    on!(on_ship_close, | | Do::Ship(ShipDo::Close));
    let weak = window.as_weak();
    side.on_ship_go(move || if let Some(window) = weak.upgrade() {
        let side = window.global::<Side>();
        tell(Do::Ship(ShipDo::Go(crate::side::ship::Draft { branch: side.get_ship_branch().into(), message: side.get_ship_message().into(), title: side.get_ship_title().into(), body: side.get_ship_body().into() })));
    });

    let weak = window.as_weak();
    work.on_open_panel(move |to| if let Some(window) = weak.upgrade() {
        window.global::<Work>().set_panel_tab(to);
        tell(Do::Tab(tab(to)));
    });
    work.on_refresh(|to| tell(Do::Refresh(tab(to))));
    let weak = window.as_weak();
    work.on_open_local(move |place| if let Some(window) = weak.upgrade() && !place.trim().is_empty() { super::web::show(&window, &place) });
}

fn goal_of(goal: i32) -> Goal { match goal { 0 => Goal::Commit, 1 => Goal::Push, _ => Goal::Pull } }

/// Menus that need something read first.
pub fn before(window: &MainWindow, name: &str, subject: &str) {
    match name {
        "checkout" => super::menus::ask_branches(window.as_weak(), subject.into()),
        "activity" => {
            SHOWN.with_borrow_mut(|shown| shown.activity = None);
            tell(Do::Activity(true));
        }
        "servers" => tell(Do::Servers),
        "plan" => tell(Do::Usage { all: true }),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_named_by_what_it_runs() {
        assert_eq!(short_command("/usr/bin/node /a/node_modules/.bin/vite --port 3210"), "vite --port 3210");
        assert_eq!((short_command("cargo run"), short_command("node -e x")), ("cargo run".into(), "node -e x".into()));
        assert_eq!((bytes(1 << 30), bytes(5 << 20)), ("1.0 GB".into(), "5 MB".into()));
    }
}
