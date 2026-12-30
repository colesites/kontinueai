// The example the current app's reference pictures show, for comparing.

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::ui::{AgentGroup, AgentLine, Block, BlockKind, ChangeKind, ChangeLine, MainWindow, Pane, Part, PartKind, StepGroup, StepLine, TabKind, TodoLine, Side, UsageLine, Work, WorkEntry, WorkKind, WorkRow, WorkTab, WorkTurn, styled};

fn list<T: Clone + 'static>(rows: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(rows.into_iter().collect::<VecModel<T>>())
}

fn row(kind: WorkKind, id: &str, title: &str, when: &str, logo: &str, gap: f32) -> WorkRow {
    WorkRow { kind, id: id.into(), title: title.into(), when: when.into(), logo: logo.into(), gap, ..Default::default() }
}

fn words(text: &str, first: bool) -> Part {
    Part { kind: PartKind::Block, block: Block { kind: BlockKind::Text, styled: styled(text), ..Default::default() }, first, ..Default::default() }
}

fn agent(name: &str, logo: &str, line: &str, files: &str, done: bool, time: &str) -> AgentLine {
    AgentLine { id: name.into(), run: name.into(), chat: name.into(), name: name.into(), logo: logo.into(), line: line.into(), files: files.into(), tone: if done { 2 } else { 1 }, working: !done, state: if done { "Done" } else { "Working" }.into(), time: time.into(), ..Default::default() }
}

pub fn fill(window: &MainWindow) {
    let work = window.global::<Work>();
    let thread = |id: &str, title: &str, when: &str, logo: &str, gap| row(WorkKind::Thread, id, title, when, logo, gap);
    work.set_rows(list([
        row(WorkKind::Bots, "", "Bots", "", "", 0.0),
        row(WorkKind::NoBots, "", "", "", "", 0.0),
        row(WorkKind::Projects, "", "Projects", "", "", 12.0),
        row(WorkKind::Project, "p1", "acme-store", "", "", 0.0),
        thread("k1", "Add Apple Pay to checkout", "1m", "claude", 2.0),
        thread("k2", "Fix double charge on retry", "6m", "openai", 2.0),
        thread("k3", "Speed up product search", "34m", "openai", 2.0),
        thread("k4", "Upgrade to React 19", "3h", "claude", 2.0),
        row(WorkKind::Project, "p2", "acme-api", "", "", 8.0),
        thread("k5", "Rate-limit the public API", "9m", "claude", 2.0),
        thread("k6", "Webhook retries with backoff", "5h", "cursor", 2.0),
        row(WorkKind::Project, "p3", "acme-mobile", "", "", 8.0),
        thread("k7", "Offline cart on Android", "1d", "cursor", 2.0),
        thread("k8", "Push notification deep links", "2d", "kontinue", 2.0),
        row(WorkKind::Loose, "", "No project", "", "", 8.0),
        thread("k9", "Relay", "12m", "claude", 2.0),
    ]));
    work.set_chat("k1".into());
    work.set_project_count(3);
    work.set_computer("Ada's MacBook".into());
    let agents = [
        agent("Codex", "openai", "Payment intent API is ready", "4 files +128 −22", true, "3m 00s"),
        agent("Cursor", "cursor", "Building the button and its loading state", "2 files +86 −16", false, "4m 10s"),
        agent("Antigravity", "antigravity", "Writing checkout tests", "", false, "4m 10s"),
    ];
    let todo = |title: &str, state| TodoLine { title: title.into(), state };
    let plan = [todo("Read the checkout flow", 2), todo("Split the work into worktrees", 2), todo("Review each branch", 1), todo("Run the full checkout suite", 0)];
    let step = |icon, text: &str, command| StepLine { id: text.into(), icon, text: text.into(), command, result: "ok".into(), ..Default::default() };
    let asked = WorkTurn { id: "1".into(), yours: true, text: "Add Apple Pay to checkout. Have Codex write the payment intent API, Cursor build the button, and Antigravity cover it with tests. You review and merge.".into(), when: "2:38 AM".into(), ..Default::default() };
    let answer = WorkTurn {
        id: "2".into(),
        when: "2:39 AM".into(),
        parts: list([
            Part { kind: PartKind::Plan, head: "Finished 2 of 4 steps of the plan".into(), todos: list(plan.clone()), ..Default::default() },
            Part { kind: PartKind::Steps, head: "Worked for 1m 00s".into(), sub: "Read 2 files and ran 1 command".into(), entries: list([WorkEntry { steps: StepGroup { head: "Read 1 file and ran 1 command".into(), icon: 9, steps: list([step(3, "Read app/checkout/page.tsx", false), step(0, "pnpm test checkout", true)]), ..Default::default() }, ..Default::default() }]), ..Default::default() },
            words("Checkout already creates a payment intent, so Apple Pay can reuse it. I split the work in three, each in its own worktree so nobody edits the same files.", true),
        ]),
        ..Default::default()
    };
    let live = WorkTurn {
        live: true,
        parts: list([
            Part { kind: PartKind::Waiting, head: "Working for 1s".into(), ..Default::default() },
            Part { kind: PartKind::Steps, entries: list([WorkEntry { group: AgentGroup { stays: true, id: "g".into(), head: "3 agents".into(), about: "2 working".into(), time: "4m 10s".into(), running: true, agents: list(agents.clone()) }, ..Default::default() }]), ..Default::default() },
            words("The API branch is in and its tests pass. I'm reviewing the button while the tests finish.", false),
        ]),
        ..Default::default()
    };
    let tab = |id: &str, title: &str, logo: &str, active| WorkTab { id: id.into(), kind: TabKind::Thread, title: title.into(), logo: logo.into(), closable: true, active, ..Default::default() };
    work.set_panes(list([Pane {
        id: "p1".into(),
        w: 1.0,
        h: 1.0,
        focused: true,
        corner: true,
        tabs: list([tab("a", "Add Apple Pay to checkout", "claude", true), tab("b", "Fix double charge on retry", "openai", false)]),
        kind: TabKind::Thread,
        chat: "k1".into(),
        turns: list([asked, answer]),
        live: list([live]),
        busy: true,
        plan: list(plan),
        plan_count: "2 of 4".into(),
        project: "acme-store".into(),
        folder: "/acme".into(),
        branch: "feat/apple-pay".into(),
        model: "Opus 5.6".into(),
        logo: "claude".into(),
        effort: "High".into(),
        mode_name: "Ask first".into(),
        context: "0.2%".into(),
        context_share: 0.002,
        ..Default::default()
    }]));
    work.set_root("/acme".into());
    work.set_repo(true);
    work.set_branch("feat/apple-pay".into());
    work.set_ahead(2);
    work.set_added(214);
    work.set_removed(38);
    let side = window.global::<Side>();
    let change = |name: &str, folder: &str, mark: &str, added, removed| ChangeLine { kind: ChangeKind::File, path: format!("{folder}/{name}").into(), name: name.into(), folder: folder.into(), mark: mark.into(), added, removed, ..Default::default() };
    side.set_changes(list([
        ChangeLine { kind: ChangeKind::Group, name: "Changes".into(), count: 2, ..Default::default() },
        change("page.tsx", "app/checkout", "M", 120, 38), change("apple-pay.ts", "lib", "A", 94, 0),
    ]));
    side.set_count(2);
    side.set_agents(list(agents));
    side.set_agents_working(2);
    work.set_context_about("2K of 1M".into());
    work.set_context_share(0.002);
    side.set_apps("None".into());
    let usage = |logo: &str, value: &str, action: &str| UsageLine { id: logo.into(), name: crate::ui::capital(logo).into(), logo: logo.into(), value: value.into(), action: action.into(), tone: 0 };
    side.set_usage(list([usage("kontinue", "31%", ""), usage("claude", "", ""), usage("openai", "", ""), usage("cursor", "", "Turn on")]));
    side.set_usage_known(true);
}
