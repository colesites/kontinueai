// The settings pages, in the words of the app this one replaces.

use engine::device::settings::Settings;
use serde_json::{Map, Value};

use super::{Button, Card, Facts, Kind, Part, Row, THIS, Toggle, Tone, agents, at_home, bytes, choices, chosen, many, usage};
use crate::personal::Memory;
use crate::ui::tray::NAME;
use crate::update::State;
use crate::when;

const ALPHA: &str = "Kontinue AI is in alpha: features may change and some things may break. Report problems from Help → Report a Problem.";
const MAC: bool = cfg!(target_os = "macos");

/// What "Restore defaults" on General puts back. Agents and the rest are left alone.
const GENERAL: [&str; 11] = ["showTips", "updates", "trayIcon", "sendOnEnter", "showTurnNavigator", "confirmDelete", "autoResumeLimited", "projectOrder", "addProjectDir", "confirmUnpin", "autoArchiveInactiveDays"];

pub fn restored() -> Map<String, Value> {
    let usual = Settings::from_value(Value::Object(Map::new()));
    GENERAL.iter().map(|key| (key.to_string(), usual.value(key).clone())).collect()
}

pub fn page(id: &str, settings: &Settings, facts: &Facts) -> Vec<Card> {
    match id {
        "general" => general(settings, facts),
        "providers" => agents::page(settings, facts),
        "personalization" => personalization(settings, facts),
        "agents" => specialists(facts),
        "remote" => remote(settings, facts),
        "source-control" => git(settings, facts),
        "terminal" => terminal(settings, facts),
        "storage" => storage(settings, facts),
        "snapshots" => snapshots(settings, facts),
        "appearance" => appearance(settings),
        "notifications" => notifications(settings, facts),
        "skills" => vec![Card { plain: true, ..Card::new("", vec![Row::of(Kind::Plugins, "plugins")]) }],
        "mcp" => vec![Card { plain: true, ..Card::new("", vec![Row::of(Kind::Servers, "servers")]) }],
        "automations" => automations(settings, facts),
        "data" => data(facts),
        "usage" => usage::page(settings, facts),
        "account" => account(facts),
        _ => Vec::new(),
    }
}

fn link(id: &str, text: &str) -> Button { Button::new(id, text).icon("outside") }

fn general(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let enter = if settings.flag("sendOnEnter") { "Enter sends. Shift+Enter adds a new line." } else if MAC { "⌘ Enter sends. Enter adds a new line." } else { "Ctrl Enter sends. Enter adds a new line." };
    vec![
        updates(settings, facts),
        Card::new(NAME.0, vec![Row::new("trayIcon", NAME.1, NAME.2).flag(settings)]),
        Card::new("Chat", vec![
            Row::new("sendOnEnter", "Send messages with", enter).segments(settings),
            Row::new("showTurnNavigator", "Message navigator", "The marks at the left of a long thread that jump between your messages.").flag(settings),
        ]),
        Card::new("Projects and threads", vec![
            Row::new("projectOrder", "Project order", "Order of projects in the sidebar and the command palette.").menu(settings, 170.0),
            Row::new("addProjectDir", "Add project starts in", "Folder the Add project browser opens in. Leave empty for \"~/\".").typed(settings.text("addProjectDir"), "~/", 256.0).mono(),
            Row::new("autoArchiveInactiveDays", "Auto-archive inactive threads", "Kode threads with no activity for this long move to Data, Archived. Pinned threads stay.").menu(settings, 170.0),
        ]),
        Card::new("Learning Kontinue", vec![
            Row::new("showTips", "Tips", "A short tip beside the thread list when it is of use, each one once.").flag(settings),
            Row::new("started", "Getting started", "What there is to set up and try.").button(Button::new("open", "Open")),
            Row::new("setup", "Onboarding", "Your agent, how much it may do alone, and the look.").button(Button::new("open", "Ask again")),
        ]),
        Card::new("Confirmations", vec![
            Row::new("confirmUnpin", "Unpin confirmation", "Ask before unpinning a chat.").flag(settings),
            Row::new("confirmDelete", "Delete confirmation", "Ask before deleting a chat and its history.").flag(settings),
        ]),
        Card::new("About", vec![
            Row::new("about", "Kontinue AI", ALPHA).button(link(&format!("web:{website}", website = crate::links::to("website")), "Website")),
            Row::new("made-with", "Version and credits", "What this app is made with.").button(Button::new("show", "Show")),
            Row::new("privacy", "Privacy policy", "How we handle your data.").button(link(&format!("web:{}/legal/privacy-policy", crate::links::to("website")), "View policy")),
            Row::new("terms", "Terms of service", "The terms for using Kontinue and Kode.").button(link(&format!("web:{}/legal/terms-of-service", crate::links::to("website")), "View terms")),
        ]),
    ]
}

/// The app, its version and the one that comes next.
fn updates(settings: &Settings, facts: &Facts) -> Card {
    let mut app = Row { label: "Kontinue AI".into(), note: facts.version.clone(), ..Row::of(Kind::Update, "update") };
    let look = |text: &str| Button::new("look", text).icon("reload");
    let mut rows = Vec::new();
    match &facts.update {
        State::Unknown => (app.about, app.buttons) = ("Not checked yet.".into(), vec![look("Check for updates")]),
        State::Checking => (app.about, app.busy) = ("Looking for a new version".into(), true),
        State::Current => (app.about, app.about_tone, app.buttons) = ("You have the newest version.".into(), Tone::Good, vec![look("Check again")]),
        State::Nothing => (app.about, app.buttons) = ("No version of this app has been published yet, so there is nothing newer.".into(), vec![look("Check again")]),
        State::Found(one) => {
            app.about = if one.at > 0.0 { format!("{} is available, from {}.", one.version, when::date(one.at)) } else { format!("{} is available.", one.version) };
            app.buttons = vec![Button::new("get", if crate::update::can() { "Update" } else { "Get it" }).icon("download").primary()];
        }
        State::Getting(one, share) => {
            (app.about, app.busy, app.share) = (format!("Getting {}, {:.0}%", one.version, share * 100.0), true, *share);
        }
        State::Ready(version) => {
            (app.about, app.about_tone) = (format!("{version} is ready. It starts the next time you open Kontinue."), Tone::Good);
            app.buttons = vec![Button::new("restart", "Restart now").primary()];
        }
        State::Failed(why) => (app.about, app.about_tone, app.buttons) = (why.clone(), Tone::Bad, vec![look("Try again")]),
    }
    rows.push(app);
    if let State::Found(one) = &facts.update && !one.notes.is_empty() {
        rows.push(Row { label: format!("New in {}", one.version), about: crate::markdown::bare(&one.notes), ..Row::of(Kind::Words, "notes") });
    }
    let how = match settings.text("updates") { "off" => "It never looks on its own.", "install" => "It looks a few times a day and puts new versions in place. They start when you open the app again.", _ => "It looks a few times a day and tells you. You choose when to update." };
    rows.push(Row::new("updates", "New versions", how).segments(settings));
    rows.push(Row::new("changelog", "What's new", "Every version and what changed in it.").button(link(&format!("web:{}", crate::links::to("changelog")), "Changelog")));
    Card::new("Updates", rows)
}

/// How automations run. The automations themselves have their own screen.
fn automations(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let paused = settings.flag("automationsPaused");
    let mut list: Vec<Row> = facts.automations.iter().map(|one| {
        let next = if paused { "Paused".to_string() } else if one.enabled { format!("Next {}", when::due(one.next_run_at, when::now())) } else { "Off".into() };
        Row::new(&format!("automation:{}", one.id), &one.name, &format!("{}, {}", one.when(), next.to_lowercase()))
            .button(Button::new("run", "Run now")).button(Button::new("edit", "Edit")).toggle(Toggle::stuck(one.enabled, paused))
    }).collect();
    if list.is_empty() { list.push(Row::empty("No automations yet", "Give an agent work that comes back: a morning review, a weekly clean-up, a check every hour.")) }
    vec![
        Card::new("Running", vec![
            Row::new("automationsPaused", "Pause all automations", "Nothing starts on its own until you turn this off. Run now still works.").flag(settings),
            Row::new("automationsLateHours", "Missed runs", &format!("When {THIS} was off or asleep at the time: how late a run may still start.")).menu(settings, 170.0),
            Row::new("keepAwake", &format!("Keep {THIS} awake"), "Automations run here, so they wait while it sleeps.").flag(settings),
        ]),
        Card::new("New automations", vec![
            Row::new("automationMode", "Permissions they start with", "Nobody is there to say yes while they run. You can change it for each one.").menu(settings, 170.0),
        ]),
        Card::new("Your automations", list).count(if facts.automations.is_empty() { String::new() } else { facts.automations.len().to_string() })
            .action(Button::new("automations-new", "New").icon("add")).action(Button::new("automations-open", "Open automations")),
    ]
}

fn appearance(settings: &Settings) -> Vec<Card> {
    let font = if MAC { "System uses San Francisco. Figtree is Kontinue's rounded typeface." } else { "System uses your computer's own typeface. Figtree is Kontinue's rounded one." };
    vec![
        Card::new("Theme", vec![Row::of(Kind::Themes, "theme")]),
        Card::new("Text", vec![
            Row::new("interfaceFont", "Interface font", font).segments(settings),
            Row::new("textSize", "Text size", "Scales all text and controls in the app.").segments(settings),
        ]),
        Card::new("Motion", vec![Row::new("reduceMotion", "Reduce motion", "Turn off animations and transitions.").flag(settings)]),
    ]
}

fn notifications(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let alerts = format!("{} when a Kode thread finishes, fails, hits a usage limit or needs your input.", if MAC { "macOS alerts" } else { "Alerts" });
    let mut threads = vec![Row::new("threadNotifications", "Thread notifications", &alerts).menu(settings, 184.0)];
    // The system's own alert sounds. Some Linux desktops have none.
    if !facts.sounds.is_empty() {
        let mut row = Row::new("notificationSound", "Sound", "Play a sound when a thread finishes, fails or needs you, even with alerts off.").flag(settings);
        if settings.flag("notificationSound") {
            (row.select, row.select_wide) = (settings.text("notificationSoundName").into(), 120.0);
            row = row.button(Button::new("play", "").icon("speak").hint("Play"));
        }
        threads.push(row);
    }
    threads.push(Row::new("inAppNotifications", "In-app notifications", "Show a toast when another thread finishes or needs you while Kontinue is focused.").flag(settings));
    threads.push(Row::new("autoResumeLimited", "Auto-resume limited threads", "When a thread hits a usage limit with a known reset time, queue the prompt to resend then. See it in Scheduled tasks.").flag(settings));
    vec![
        Card::new("Threads", threads),
        Card::new("Tasks", vec![Row::new("taskReminders", "Task reminders", &format!("Show a notification on {THIS} when a task's reminder is due.")).flag(settings)]),
    ]
}

fn folder_name(path: &str) -> &str { path.rsplit(['/', '\\']).find(|part| !part.is_empty()).unwrap_or(path) }

fn memory(one: &Memory) -> Row {
    Row { label: one.content.clone(), ..Row::of(Kind::Memory, &format!("memory:{}", one.id)) }.note(&one.from())
}

fn personalization(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let you = &facts.personal;
    let area = |id: &str, label: &str, value: &str, hint: &str, about: &str| Row { value: value.into(), hint: hint.into(), kind: Kind::Area, ..Row::new(id, label, about) };
    let style = choices("responseStyle").into_iter().find(|one| one.value == you.style.as_str()).unwrap_or_else(|| choices("responseStyle").remove(0));
    let mut about_you = vec![
        Row::new("you:name", "What should Kode call you?", "").typed(&you.name, "Your name", 224.0),
        area("you:about", "What should Kode know about you?", &you.about, "Your role, experience, the stack you work in. For example: Senior frontend developer, mostly React and TypeScript, new to Rust.", ""),
        area("you:instructions", "How should Kode respond?", &you.instructions, "For example: Use bun, not npm. Prefer small focused commits. Explain risky changes before making them.",
            "Sent with every message, to Kode's models and your own agents (Claude Code, Codex, Cursor and others), and shared with Kontinue on the web and your phone."),
    ];
    about_you.push(Row { select: style.label, select_wide: 170.0, ..Row::new("responseStyle", "Response style", style.about) });

    let mut memories = vec![
        Row::new("kodeMemory", "Use memory", "Kode remembers your preferences and project facts across chats, with every model and agent. The same memory as Kontinue on the web and your phone.").flag(settings),
        Row::new("kodeMemorySave", "Let Kode save memories", "Kode saves things you say should last (\"remember…\", \"always use bun\"). Off: only what you add here.")
            .toggle(Toggle::stuck(settings.flag("kodeMemorySave"), !settings.flag("kodeMemory"))),
        Row { hint: "Add a memory for all chats…".into(), ..Row::of(Kind::Add, "memory") },
    ];
    if facts.memories.is_empty() {
        memories.push(Row::empty("Nothing remembered yet", "Kode saves memories as you work, or add your own above."));
    }
    let mut scopes: Vec<Option<&str>> = facts.memories.iter().map(|one| one.scope.as_deref()).collect();
    scopes.sort();
    scopes.dedup();
    for scope in scopes {
        let mut heading = Row { label: scope.map_or("All chats", folder_name).into(), ..Row::of(Kind::Group, &format!("scope:{}", scope.unwrap_or_default())) };
        if scope.is_some() { heading = heading.button(Button::new("forget", "Forget project")); }
        memories.push(heading);
        memories.extend(facts.memories.iter().filter(|one| one.scope.as_deref() == scope).map(memory));
    }
    let mut memory = Card::new("Memory", memories);
    if !facts.memories.is_empty() { memory = memory.action(Button::new("forget-all", "Forget all").icon("trash")); }

    let rules = settings.value("kodeAllowRules").as_array().cloned().unwrap_or_default();
    let mut allowed: Vec<Row> = rules.iter().enumerate().map(|(at, rule)| {
        let text = |key: &str| rule[key].as_str().unwrap_or_default();
        let tool = if text("tool") == "run_command" { "Command" } else { text("tool") };
        Row { mono_label: true, ..Row::new(&format!("rule:{at}"), text("pattern"), &format!("{tool} in {}", folder_name(text("root")))) }.button(Button::new("remove", "Remove").danger())
    }).collect();
    if allowed.is_empty() {
        allowed.push(Row::empty("No saved permissions", "When Kode asks before running a command, choose \"Always allow\" to skip the question for that command in that project next time."));
    }
    vec![
        Card::new("About you", about_you),
        Card::new("Project instructions", vec![
            Row::new("kodeProjectInstructions", "Follow project instruction files", "Kode's own models read KODE.md, AGENTS.md, CLAUDE.md, .kode/instructions.md from the project folder, like Claude Code reads CLAUDE.md and Codex reads AGENTS.md. Your own agents already read theirs.").flag(settings),
        ]),
        memory,
        Card::new("Allowed without asking", allowed),
    ]
}

/// The specialists of the chat side: id, name, icon, what they are for.
pub const SPECIALISTS: [(&str, &str, &str, &str); 4] = [
    ("research", "Research Agent", "research", "Deep research, web search, citations, and report generation."),
    ("coding", "Coding Agent", "code-xml", "Code generation, debugging, architecture, and code review."),
    ("marketing", "Marketing Agent", "megaphone", "Content, branding, campaigns, SEO, and product launches."),
    ("assistant", "Personal Assistant", "calendar-check", "Scheduling, reminders, productivity, and follow-ups."),
];

fn specialists(facts: &Facts) -> Vec<Card> {
    vec![Card::new("", SPECIALISTS.iter().map(|(id, name, icon, about)| {
        let id = format!("specialist:{id}");
        let starting = facts.busy == id;
        Row { framed: true, short: true, ..Row::new(&id, name, about) }.icon(icon).button(Button::new("start", if starting { "Starting" } else { "New chat" }).off(starting))
    }).collect())]
}

fn git(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let tool = |id: &str| facts.tools.as_ref().and_then(|all| all.as_array()?.iter().find(|one| one["id"] == id));
    let (git, gh) = (tool("git"), tool("gh"));
    let failed = facts.errors.contains_key("tools");
    let version = |one: Option<&Value>| one.and_then(|one| one["version"].as_str()).unwrap_or_default().to_string();
    let here = |one: Option<&Value>| one.is_some_and(|one| one["available"] == true);
    let waiting = facts.tools.is_none();
    let missing = if MAC { "Not found. Install the Xcode Command Line Tools (xcode-select --install)." } else { "Not found. Install Git from git-scm.com." };
    let get_gh = if MAC { "brew install gh" } else { "cli.github.com" };
    let standing = |text: String| if waiting { "Checking".into() } else if failed { "Couldn't check.".into() } else { text };
    let mark = |row: Row, ok: bool| Row { busy: waiting, dot: (!waiting).then_some(if ok { Tone::Good } else { Tone::Faint }), ..row };
    let signed_in = gh.is_some_and(|one| one["signedIn"] == true);
    let signed_out = here(gh) && gh.is_some_and(|one| one["signedIn"] == false);
    let who = gh.and_then(|one| one["detail"].as_str());
    let hub = if !here(gh) { format!("GitHub CLI not found. Install it ({get_gh}), then run gh auth login. Needed for pull requests.") }
        else if signed_in { format!("Signed in as {}", who.unwrap_or("your account")) } else { who.unwrap_or("Not signed in. Run gh auth login.").into() };
    let mut control = Vec::new();
    if let Some(error) = facts.errors.get("tools") { control.push(Row::problem(error)) }
    control.push(mark(Row { mono_note: true, ..Row::new("git", "Git", &standing(if here(git) { "Available".into() } else { missing.into() })) }.note(version(git)), here(git)));
    let shown = Some(version(gh)).filter(|one| !one.is_empty()).map(|one| format!("gh {one}")).unwrap_or_default();
    let mut hub = mark(Row { mono_note: true, ..Row::new("gh", "GitHub", &standing(hub)) }.note(shown), here(gh) && !signed_out);
    if signed_out { (hub.said, hub.said_tone) = ("Not signed in".into(), Tone::Careful); }
    control.push(hub);
    control.push(Row::new("tokens", "GitLab and Bitbucket", "With an access token, kept in your keychain. The Pull requests panel also asks for one when you open a project hosted there.").button(Button::new("gitlab", "GitLab")).button(Button::new("bitbucket", "Bitbucket")));

    let prefix = crate::work::branch_prefix(settings.text("branchPrefix"));
    let mut review = vec![
        picker("reviewModelId", "Review with", "The agent that reads your changes when you press Review.", settings, facts),
        Row::new("reviewDoubleCheck", "Double-check findings", "A second pass tries to prove each finding wrong, and drops the ones it can. Fewer false alarms, about twice the usage.").flag(settings),
    ];
    if settings.flag("reviewDoubleCheck") {
        review.push(picker("reviewSecondModelId", "Double-check with", "Another company's model catches more, because it doesn't share the reviewer's blind spots.", settings, facts));
    }
    review.push(Row::new("autoReview", "Review finished threads", "Starts a review whenever a thread that changed files is done. It counts toward that agent's usage.").flag(settings));
    review.push(Row::new("autoReviewCommits", "Review each commit", "Yours and an agent's, in the project that is open.").flag(settings));
    if settings.flag("autoReview") || settings.flag("autoReviewCommits") {
        review.push(Row::new("autoFixCritical", "Fix critical findings", "Sends them to an agent right after those reviews. It asks before editing if its thread is set to ask.").flag(settings));
    }
    vec![
        Card::new("Version control", control).action(Button::new("tools", "Refresh").icon("reload").off(facts.waits("tools"))),
        Card::new("Worktrees and branches", vec![
            Row::new("newThreadWorkspace", "New threads start in", "A new worktree gives each thread its own folder and branch, named from your first message. Also switchable from the composer's Work in menu.").menu(settings, 170.0),
            Row::new("worktreeFromOrigin", "Start from origin", "Create new worktrees from the latest origin/<current branch> instead of your local branch. Falls back to local if the fetch fails.").flag(settings),
            Row::new("branchPrefix", "Branch prefix", &format!("For branches Kode names (new worktrees, sub-agents). For example, kode/ gives {prefix}fix-login-a1b2. Leave empty for no prefix."))
                .typed(settings.text("branchPrefix"), "No prefix", 176.0).mono(),
        ]),
        Card::new("Pull requests", vec![
            Row::new("prAutoFixDefault", "Auto-fix new pull requests", "When a Kode chat opens a PR, send new CI failures, merge conflicts and review comments back into that chat so the agent fixes them. You can still turn it off per PR.").flag(settings),
            Row::new("autoArchiveMerged", "Auto-archive merged threads", "When a PR a Kode thread opened merges, archive that thread (unless it's open). Find it in Data, Archived.").flag(settings),
            Row::new("prPollSeconds", "Check pull requests", "How often Kode checks the PRs your chats opened while the app is open.").menu(settings, 170.0),
            Row::new("prMergeMethod", "Default merge method", "Listed first when you merge from the Pull requests panel.").menu(settings, 170.0),
        ]),
        Card::new("Code review", review),
        watched(facts),
        Card::new("Diffs", vec![
            Row::new("diffHideWhitespace", "Hide whitespace changes", "The Changes panel ignores whitespace-only edits.").flag(settings),
            Row::new("diffDefaultCollapsed", "Default diff file state", "Start with files expanded or collapsed in the Changes panel.").menu(settings, 170.0),
            Row::new("diffLayout", "Diff layout", "Stacked or side by side. The toggle in the Changes toolbar changes this too.").segments(settings),
        ]),
    ]
}

/// A model to pick, as in the message box.
pub fn picker(key: &str, label: &str, about: &str, settings: &Settings, facts: &Facts) -> Row {
    let id = settings.text(key);
    let fall = if key == "reviewSecondModelId" { settings.text("reviewModelId") } else { "" };
    let known = |id: &str| facts.models.iter().find(|one| !id.is_empty() && one.id == id);
    let (name, logo) = match known(id).or_else(|| known(fall)).or_else(|| known(engine::api::KODE_MODEL)) {
        Some(one) => (one.name.clone(), one.logo.clone()),
        None => (crate::work::models::bare_name(if id.is_empty() { engine::api::KODE_MODEL } else { id }).to_string(), "kontinue".into()),
    };
    // Only the model new threads start with says how hard it thinks.
    let level = if key == "defaultKodeModel" { known(id).or_else(|| known(engine::api::KODE_MODEL)).and_then(|one| one.level(settings.text("kodeReasoning"))) } else { None };
    Row { select: name, extra: logo, hint: level.map(|level| crate::work::models::effort_name(&level).to_string()).unwrap_or_default(), quiet: true, ..Row::new(key, label, about) }
}

pub fn mode(key: &str, about: &str, settings: &Settings) -> Row {
    let icon = match settings.text(key) { "plan" => "steps", "auto_edits" => "edit", "auto" => "usage", "full_access" => "fast", _ => "locked" };
    Row { select: chosen(key, settings), extra: format!("icon:{icon}"), quiet: true, ..Row::new(key, "Permissions", about) }
}

fn watches() -> Vec<Value> {
    let saved: Value = engine::device::store().json("kode.pr-watch");
    saved["watches"].as_object().map(|all| all.values().filter(|one| one["url"].is_string()).cloned().collect()).unwrap_or_default()
}

fn finished(watch: &Value) -> bool { watch["state"] == "MERGED" || watch["state"] == "CLOSED" }

fn watched(facts: &Facts) -> Card { watched_from(watches(), facts) }

pub(super) fn watched_from(mut all: Vec<Value>, facts: &Facts) -> Card {
    let done = all.iter().filter(|one| finished(one)).count();
    all.retain(|one| facts.show_done || !finished(one));
    all.sort_by(|a, b| finished(a).cmp(&finished(b)).then(b["lastCheckedAt"].as_f64().unwrap_or_default().total_cmp(&a["lastCheckedAt"].as_f64().unwrap_or_default())));
    let mut rows: Vec<Row> = all.iter().map(|watch| {
        let text = |key: &str| watch[key].as_str().unwrap_or_default();
        let count = |key: &str| watch["checks"][key].as_u64().unwrap_or_default();
        let number = watch["number"].as_u64().map(|number| format!("#{number} ")).unwrap_or_default();
        let title = if text("title").is_empty() { text("url") } else { text("title") };
        let mut about = Vec::new();
        if !text("head").is_empty() { about.push(format!("{} → {}", text("head"), text("base"))) }
        if count("total") > 0 {
            about.push(if count("failed") > 0 { format!("{} failing", count("failed")) } else if count("pending") > 0 { format!("{} running", count("pending")) } else { "checks passed".into() });
        }
        let thread = facts.pull_threads.get(text("url"));
        if let Some((_, title)) = thread { about.push(if title.is_empty() { "Open chat".into() } else { title.clone() }) }
        let (state, tone) = match text("state") { "MERGED" => ("Merged", Tone::Plain), "CLOSED" => ("Closed", Tone::Faint), _ => ("Open", Tone::Good) };
        let mut row = Row { short: true, ..Row::new(&format!("pull:{}", text("url")), &format!("{number}{title}"), &about.join(", ")) }.icon("pull").tag(state, tone);
        if watch["conflicting"] == true { row.tag2 = "Conflicts".into() }
        if thread.is_some() { row = row.button(Button::new("chat", "Open chat")) }
        row = row.button(Button::new(&format!("web:{}", text("url")), "").icon("outside").hint("Open on the web"));
        if !finished(watch) { (row.toggle_label, row.toggle) = ("Auto-fix".into(), Toggle::of(watch["autoFix"] == true)) }
        row
    }).collect();
    let title = if rows.is_empty() { "Watched pull requests".to_string() } else { format!("Watched pull requests ({})", rows.len()) };
    if rows.is_empty() { rows.push(Row::empty("No pull requests", "PRs a Kode chat opens show up here, with their checks and Auto-fix.")) }
    let card = Card::new(&title, rows);
    if done == 0 { return card }
    card.action(Button::new("show-done", &if facts.show_done { "Hide merged and closed".to_string() } else { format!("Show merged and closed ({done})") }))
}

fn terminal(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let editor = |key: &str| &facts.editor[key];
    let flag = |key: &str, label: &str, about: &str| Row::new(&format!("editor.{key}"), label, about).toggle(Toggle::of(editor(key) == true));
    let size = editor("fontSize").as_f64().unwrap_or(12.5).floor();
    vec![
        Card::new("Terminal", vec![
            Row::new("terminalFontSize", "Text size", "").menu(settings, 110.0),
            Row::new("terminalCursor", "Cursor", "").segments(settings),
            Row::new("terminalCopyOnSelect", "Copy on select", "Text you select goes to the clipboard.").flag(settings),
            Row::new("terminalScrollback", "Scrollback", "Lines kept above the screen in each terminal.").menu(settings, 110.0),
        ]),
        Card::new("Editor", vec![
            Row { select: format!("{size} px"), select_wide: 110.0, ..Row::new("editor.fontSize", "Text size", "") },
            flag("formatOnSave", "Format on save", "With the project's own formatter when it has one."),
            flag("autoCloseTags", "Close tags", "Typing > adds the closing tag. Renaming one end renames the other."),
            flag("wordWrap", "Wrap long lines", ""),
            flag("minimap", "Minimap", ""),
            flag("whitespace", "Show spaces and tabs", ""),
        ]),
    ]
}

fn snapshots(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let on = settings.flag("snapshotsEnabled");
    let mut about = "Capture a window and start a Kode thread with it: the screenshot plus the front app's buttons, fields and labels as text, so the agent can read the screen.".to_string();
    if !on { about += " Turn this on to set up snapshots." }
    let mut cards = vec![Card::new("Snapshots", vec![Row::new("snapshotsEnabled", "Snapshots", &about).flag(settings)])];
    if !on { return cards }
    let keys = if facts.snapshot_keys.is_empty() { "Unbound".to_string() } else { facts.snapshot_keys.clone() };
    cards.push(Card::new("Capture", vec![
        Row { mono_said: true, ..Row::new("snapshot-keys", "Shortcut", "Works anywhere in Kode.") }.said(keys).button(Button::new("shortcuts", "Change")),
        Row::new("snapshotDelay", "Countdown", "Time to switch to the app you want before the capture.").segments(settings),
        Row::new("snapshotIncludeTree", "Include accessibility tree", "Sends the front app's interface as text. Lets the agent name exact buttons and fields; makes the first message longer.").flag(settings),
        Row::new("snapshotSaveImage", "Save screenshot to the project", "Keeps the full-size PNG in the project so the agent can open it again. A smaller copy is always attached.").flag(settings),
    ]));
    cards.push(Card::new("Snapshot threads", vec![
        picker("snapshotModel", "Model", "The model a snapshot thread runs on.", settings, facts),
        mode("snapshotMode", "How much the agent may do in a snapshot thread without asking.", settings),
    ]));
    if MAC {
        cards.push(Card::new("macOS access", vec![
            Row::new("access:screen", "Screen Recording", "Needed for the screenshot. macOS asks the first time you capture.").button(link("open", "Open")),
            Row::new("access:accessibility", "Accessibility", "Needed to read the front app's buttons and fields.").button(link("open", "Open")),
        ]));
    }
    cards
}

/// "today", "yesterday", "3 days ago".
fn ago(seconds: f64, now: f64) -> String {
    if seconds <= 0.0 { return String::new() }
    match ((now / 1000.0 - seconds) / 86_400.0).floor() as i64 { ..=0 => "today".into(), 1 => "yesterday".into(), days => format!("{days} days ago") }
}

const INKS: [u32; 8] = [0xe07a5f, 0x5aa9ff, 0x4fc587, 0xf2b84b, 0x3fb6a8, 0xc7c7cf, 0xd98c4a, 0x7b8794];

fn size(value: &Value) -> f64 { value["bytes"].as_f64().unwrap_or_default() }

fn storage(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let rules_on = ["cleanupDeletedThreads", "cleanupMerged", "cleanupUnchanged"].iter().any(|key| settings.flag(key)) || settings.number("cleanupInactiveDays") > 0.0 || settings.number("cleanupAttachmentsDays") > 0.0;
    let keep = if settings.text("cleanupKeep") == "none" { "Matching worktrees are removed even with uncommitted edits. Those edits are lost." } else { "Kept worktrees are listed under Last run. Ignored files, including .env, go with the worktree." };
    let cleaning = facts.busy == "cleanup";
    let mut cleanup = vec![Row { busy: cleaning, ..Row::new("cleanup", "Delete now", if rules_on { "Runs the rules above now. They also run on their own every few hours while Kontinue is open." } else { "Turn on a cleanup rule to use this." }) }
        .button(Button::new("run", "Delete now").off(!rules_on || cleaning))];
    let last: Value = engine::device::store().json("kode.cleanup.last-run");
    if last["at"].is_number() { cleanup.push(last_run(&last, facts.unfolded.contains("last-run"))) }
    if let Some(error) = facts.errors.get("cleanup") { cleanup.push(Row::problem(error)) }

    let trees = facts.worktrees.as_deref().unwrap_or_default();
    let mut rows: Vec<Row> = trees.iter().map(|tree| {
        let text = |key: &str| tree[key].as_str().unwrap_or_default();
        let changes = tree["changes"].as_u64().unwrap_or_default();
        let id = format!("tree:{}", text("path"));
        let busy = facts.busy == id;
        let about = format!("{}, changed {}, {}", bytes(size(tree)), ago(tree["modified"].as_f64().unwrap_or_default(), facts.now), at_home(text("path")));
        let mut row = Row { mono_note: true, short: true, busy, ..Row::new(&id, text("repo"), &about) }.icon("branch").note(text("branch"));
        if changes > 0 { row = row.tag(format!("{changes} uncommitted"), Tone::Careful) }
        row.button(Button::new("reveal", "").icon("folder-open").hint(REVEAL)).button(Button::new("remove", "").icon("trash").danger().off(busy).hint("Remove worktree"))
    }).collect();
    if facts.worktrees.is_none() { rows.push(Row { busy: true, ..Row::words("Measuring…") }) }
    else if rows.is_empty() { rows.push(Row::empty("No worktrees", "Threads started in a new worktree, and sub-agents, get their own checkout here.")) }
    if let Some(error) = facts.errors.get("worktrees") { rows.push(Row::problem(error)) }
    let count = if trees.is_empty() { String::new() } else { format!(" ({}, {})", trees.len(), bytes(trees.iter().map(size).sum())) };

    vec![
        Card::new("Worktrees", vec![
            Row::new("worktreeLocation", "Worktree location", "Folder where new worktrees are created, like ~/worktrees. Existing worktrees stay where they are. Leave empty for ~/.kontinue/worktrees.")
                .typed(settings.text("worktreeLocation"), "Default", 224.0).mono(),
            Row::new("cleanupDeletedThreads", "Delete worktrees with deleted threads", "Remove worktrees no thread uses anymore (deleted or archived). The branch is kept.").flag(settings),
            Row::new("cleanupInactiveDays", "Delete inactive worktrees", "Remove worktrees after their threads have been inactive for this long. Branches and thread history are kept.").menu(settings, 120.0),
            Row::new("cleanupMerged", "Delete merged worktrees", "Remove worktrees whose pull request has merged.").flag(settings),
            Row::new("cleanupUnchanged", "Delete unchanged worktrees", "Remove worktrees with no commits beyond the default branch and no local edits.").flag(settings),
            Row::new("cleanupKeep", "Keep worktrees with local changes", keep).menu(settings, 174.0),
        ]),
        Card::new("Artifacts", vec![
            Row::new("cleanupAttachmentsDays", "Delete old attachments and snapshots", "Files Kode saved in your projects' .kode/attachments folders (pasted images, snapshots). Nothing else in a project is touched.").menu(settings, 120.0),
        ]),
        Card::new("Cleanup", cleanup),
        Card::new(&format!("Worktrees on {THIS}{count}"), rows).action(Button::new("worktrees", "Refresh").icon("reload").off(facts.waits("worktrees"))),
        disk(settings, facts),
        app_data(),
    ]
}

pub const REVEAL: &str = if MAC { "Show in Finder" } else if cfg!(windows) { "Show in File Explorer" } else { "Show in the file manager" };

fn last_run(last: &Value, open: bool) -> Row {
    let all = |key: &str| last[key].as_array().cloned().unwrap_or_default();
    let (removed, kept, errors) = (all("removed"), all("kept"), all("errors"));
    let files = last["attachments"]["removed"].as_u64().unwrap_or_default();
    let files = if files > 0 { format!(", {files} files ({})", bytes(size(&last["attachments"]))) } else { String::new() };
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
    let mut lines: Vec<String> = removed.iter().map(|one| format!("Removed {}, {}, {}", text(one, "branch"), text(one, "reason"), bytes(size(one)))).collect();
    lines.extend(kept.iter().map(|one| format!("Kept {}, {}", text(one, "branch"), text(one, "reason"))));
    lines.extend(errors.iter().filter_map(|one| one.as_str().map(str::to_string)));
    if lines.is_empty() { lines.push("Nothing matched.".into()) }
    let at = last["at"].as_f64().unwrap_or_default();
    Row { label: "Last run".into(), open, value: lines.join("\n"), ..Row::of(Kind::History, "last-run") }
        .note(format!("{} removed, {} kept{files}, {}, {}", removed.len(), kept.len(), when::date(at), when::of_day(&when::time_of(at))))
}

fn disk(settings: &Settings, facts: &Facts) -> Card {
    const OWN: [(&str, &str, &str); 6] = [
        ("worktrees", "Worktrees", ""), ("plugins", "Plugins", "Installed Kode plugins."), ("skills", "Skills", "Your own skills."), ("commands", "Commands", "Your own slash commands."),
        ("kode", "Kode data", "Hook events and other Kode state."), ("acp-agents", "Agent downloads", "Agents Kontinue installed from the ACP Registry, like Antigravity."),
    ];
    let own = facts.disk.as_deref().unwrap_or_default();
    let ours: f64 = own.iter().map(size).sum();
    let mut agents: Vec<&Value> = facts.disks.values().flatten().collect();
    agents.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let ink = |id: &str| INKS[if id == "kontinue" { 0 } else { super::facts::MEASURED.iter().position(|one| *one == id).map_or(0, |at| at + 1) } % INKS.len()];
    let text = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
    let mut slices: Vec<(String, String, f64)> = Vec::new();
    if facts.disk.is_some() { slices.push(("kontinue".into(), "Kontinue".into(), ours)) }
    slices.extend(agents.iter().map(|one| (text(one, "id"), text(one, "name"), size(one))));
    let total: f64 = slices.iter().map(|one| one.2).sum();
    let mut from = 0.0;
    let parts = slices.iter().map(|(id, name, size)| {
        let share = size / total.max(1.0);
        let part = Part { name: name.clone(), said: bytes(*size), from: from as f32, share: share as f32, ink: ink(id) };
        from += share;
        part
    }).collect();
    let mut rows = vec![Row {
        about: "Kontinue's own data, plus the sessions, caches and installed versions each coding agent keeps in its own folders. Agent folders are shown for reference; manage or clear them from each agent.".into(),
        parts, busy: facts.waits("disk"), said: "Measuring the agents' folders…".into(), ..Row::of(Kind::Shares, "disk")
    }];
    if let Some(error) = facts.errors.get("disk") { rows.push(Row::problem(error)) }
    let fold = |id: &str, name: &str, about: String, size: f64| {
        let key = format!("disk:{id}");
        Row { folds: true, open: facts.unfolded.contains(&key), mono_about: true, short: true, accent: Some(ink(id)), mono_said: true, ..Row::new(&key, name, &about) }.said(bytes(size))
    };
    let part = |path: String, label: String, about: String, said: f64, of: f64, id: &str| Row {
        label, about, share: (said / of.max(1.0)) as f32, ink: ink(id), toggle: if said > 0.0 { Toggle::None } else { Toggle::StuckOff }, ..Row::of(Kind::Part, &format!("path:{path}"))
    }.said(bytes(said));
    if facts.disk.is_some() {
        let elsewhere = Some(settings.text("worktreeLocation").trim()).filter(|place| !place.is_empty()).map(|place| format!(", {place}")).unwrap_or_default();
        let row = fold("kontinue", "Kontinue", format!("~/.kontinue{elsewhere}"), ours);
        let open = row.open;
        rows.push(row);
        rows.extend(own.iter().filter(|_| open).map(|one| {
            let id = text(one, "id");
            let (label, about) = OWN.iter().find(|(known, ..)| *known == id).map_or((id.clone(), String::new()), |(_, label, about)| (label.to_string(), about.to_string()));
            part(text(one, "path"), label, if id == "worktrees" { at_home(&text(one, "path")) } else { about }, size(one), ours, "kontinue")
        }));
    }
    for agent in agents {
        let id = text(agent, "id");
        let folders = agent["folders"].as_array().cloned().unwrap_or_default();
        let row = fold(&id, &text(agent, "name"), folders.iter().map(|one| at_home(&text(one, "path"))).collect::<Vec<_>>().join(", "), size(agent));
        let open = row.open;
        rows.push(row);
        for folder in folders.iter().filter(|_| open) {
            rows.push(Row { mono_label: true, share: -1.0, ..part(text(folder, "path"), at_home(&text(folder, "path")), String::new(), size(folder), 1.0, &id) });
            rows.extend(folder["children"].as_array().into_iter().flatten().map(|child| Row { bare: true, ..part(text(child, "path"), text(child, "id"), String::new(), size(child), size(folder), &id) }));
        }
    }
    let total = if facts.disk.is_some() && !facts.disks.is_empty() { format!(", {}", bytes(total)) } else { String::new() };
    Card::new(&format!("Disk usage on {THIS}{total}"), rows).action(Button::new("disk", "Refresh").icon("reload").off(facts.waits("disk")))
}

fn app_data() -> Card {
    let done = watches().iter().filter(|one| finished(one)).count();
    let about = if done > 0 { format!("{} still remembered by the PR watcher.", many(done, "merged or closed PR")) } else { "Nothing to clean up.".into() };
    Card::new(&format!("App data on {THIS}"), vec![
        Row { mono_said: true, ..Row::new("state", "Preferences and local state", "Settings, queued tasks, PR watches, drafts and layout. Chats live in your account, not here.") }.said(bytes(engine::device::store().size() as f64)),
        Row::new("pulls-done", "Finished pull requests", &about).button(Button::new("clear", "Clear").off(done == 0)),
    ])
}

fn data(facts: &Facts) -> Vec<Card> {
    let mut rows: Vec<Row> = facts.archived.iter().map(|(id, title, when, thread)| {
        Row { short: true, ..Row::new(&format!("archived:{id}"), title, &format!("{}, {when}", if *thread { "Thread" } else { "Chat" })) }
            .button(Button::new("restore", "Restore")).button(Button::new("delete", "").icon("trash").hint("Delete permanently"))
    }).collect();
    if rows.is_empty() { rows.push(Row::words("Nothing archived. Archive a chat from its menu in the sidebar.")) }
    let clear = if facts.cleared { "Cleared. Preferences are back to their defaults." } else { "Puts preferences, favorite models and the layout back to how they came. Your chats and account stay." };
    let mut local = Row::new("clear", "Clear local data", clear);
    if facts.sure == "clear" { local = local.button(Button::new("cancel", "Cancel")) }
    let local = local.button(Button::new("clear", "Clear").danger());
    let count = if facts.archived.is_empty() { String::new() } else { facts.archived.len().to_string() };
    vec![Card::new("Archived", rows).count(count), Card::new("This device", vec![local])]
}

fn account(facts: &Facts) -> Vec<Card> {
    let name = if facts.name.is_empty() { "Your account" } else { &facts.name };
    let letter = if facts.name.is_empty() { &facts.email } else { &facts.name }.chars().next().unwrap_or('?').to_uppercase().to_string();
    let plan = if facts.plan.is_empty() { "Free" } else { &facts.plan };
    vec![
        Card { ..Card::new("", vec![Row { label: name.into(), about: facts.email.clone(), value: letter, picture: facts.picture.clone(), tag: plan.into(), ..Row::of(Kind::Person, "you") }]) },
        Card::new("", vec![
            Row::new("billing", "Plan and billing", "Change plan, payment method or invoices.").button(link("web:/pricing", if plan == "Free" { "Upgrade" } else { "Manage" })),
            Row::new("profile", "Profile and security", "Name, email, password and sessions.").button(link("web:/settings", "Open on web")),
            Row::new("leave", "Sign out", "Signs out of Kontinue on this device.").button(Button::new("sign-out", "Sign out").icon("leave").danger()),
        ]),
    ]
}

const ONLINE_FOR: f64 = 75_000.0;

fn online(device: &Value, now: f64) -> bool { device["lastSeenAt"].as_f64().is_some_and(|at| now - at < ONLINE_FOR) }

fn seen(device: &Value, now: f64) -> String {
    if online(device, now) { return "Online".into() }
    let Some(at) = device["lastSeenAt"].as_f64() else { return "Offline".into() };
    match ((now - at) / 60_000.0).floor() as i64 {
        minutes @ ..60 => format!("Seen {}m ago", minutes.max(1)),
        minutes @ ..1440 => format!("Seen {}h ago", minutes / 60),
        minutes => format!("Seen {}d ago", minutes / 1440),
    }
}

pub fn remote_link(facts: &Facts) -> String { format!("{}/kode/{}", facts.web.trim_end_matches('/'), facts.device) }

fn remote(settings: &Settings, facts: &Facts) -> Vec<Card> {
    let on = settings.flag("remoteControl");
    let own = facts.devices.iter().find(|one| one["deviceId"] == facts.device.as_str());
    let up = own.is_some_and(|one| online(one, facts.now));
    let mut switch = Row::new("remoteControl", "Remote control", "Start and steer threads here from your phone or the web while Kontinue is open. Your files and keys stay on this computer, and commands still ask you first.").flag(settings);
    if on { switch = switch.tag(if up { "Online" } else { "Connecting" }, if up { Tone::Good } else { Tone::Careful }) }
    let mut cards = vec![Card::new("", vec![
        switch,
        Row::new("remoteDeviceName", "Computer name", "How this computer shows up on your other devices.").typed(settings.text("remoteDeviceName"), &facts.computer, 224.0),
    ])];
    if on {
        let name = Some(settings.text("remoteDeviceName")).filter(|name| !name.is_empty()).unwrap_or(&facts.computer);
        let copied = facts.copied == "remote";
        cards.push(Card::new("Connect your phone", vec![Row {
            label: "Scan with your phone's camera".into(),
            about: format!("It opens {name} on the web. In the Kontinue app, open Kode and pick {name}. Use the account you use here."),
            picture: remote_link(facts), ..Row::of(Kind::Scan, "scan")
        }.button(Button::new("copy", if copied { "Copied" } else { "Copy link" }).icon(if copied { "check" } else { "copy" })).button(Button::new("open", "Open in browser"))]));
    }
    let others: Vec<Row> = facts.devices.iter().filter(|one| one["deviceId"] != facts.device.as_str()).map(|one| {
        let text = |key: &str| one[key].as_str().unwrap_or_default();
        let (said, tone) = if one["enabled"] == true { (seen(one, facts.now), if online(one, facts.now) { Tone::Good } else { Tone::Plain }) } else { ("Off".into(), Tone::Plain) };
        let about = if text("appVersion").is_empty() { String::new() } else { format!("Kode {}", text("appVersion")) };
        Row::new(&format!("device:{}", text("deviceId")), text("name"), &about).icon(if text("platform") == "macos" { "laptop" } else { "monitor" }).tag(said, tone).button(Button::new("remove", "Remove"))
    }).collect();
    if !others.is_empty() { cards.push(Card::new("Your other computers", others)) }
    cards
}
