# Moving the desktop app to Rust

> **Replaced.** This plan kept React for the window. Kontinue Desktop now moves to a native app without a
> web view: see `apps/desktop-native/docs/native-migration.md`. The Rust engine described here is what that
> app will reuse.

## Where it is now (December 2026)

The app is a Rust program (Tauri 2) that draws its interface in the system's web view.

| Part | Language |
| --- | --- |
| Windows, menus, files, git, terminals, browser tabs, agent processes, MCP, plugins, secrets, updates | Rust |
| Kode's agent: model turns, tools, permission rules, approvals, retries, skills (`src-tauri/src/agent`) | Rust |
| Review: the change, context, project checks, what the agents are asked, which findings hold up (`src-tauri/src/review`) | Rust |
| Snapshots, alert sounds, activity, dev servers, on all three systems | Rust |
| Everything kept on this computer: settings, layout, drafts, queues (`src-tauri/src/device`, in `~/.kontinue/device`) | Rust |
| Providers: which agents there are, their health, models and launch arguments (`src-tauri/src/providers`) | Rust |
| Prompt queue, subagents, worktree setup, requests from other agents (`schedule.rs`, `subagents`, `worktrees.rs`, `inbox.rs`) | Rust |
| Background jobs: automations, pull request watching and Auto-fix, storage cleanup (`automations.rs`, `prs`, `cleanup.rs`) | Rust |
| Permission rules and plugin hooks (`agent/allow.rs`, `plugin_hooks.rs`) | Rust |
| Putting a turn together: history, compaction, hand-offs, personal context (`submit-prompt.tsx`, `kode-compact.ts`, `kode-handoff.ts`, `kode-personal.ts`) | TypeScript |
| Imported sessions, skill and plugin stores, Design, remote control (`kode-import*.ts`, `kode-marketplace.ts`, `kode-plugins.ts`, `kode-designs.ts`, `kode-remote-host.tsx`): the window's half; files and network are Rust | TypeScript |
| Your account: sign-in, saving chats, memories, webhooks (Clerk and Convex) | TypeScript |
| Interface: every screen, the editor (Monaco), Markdown | React |

A run in Rust talks to its window through `src-tauri/src/session.rs` and `src/lib/rust-run.ts`: one command to start, one stream of events back, questions the window answers, and a stop.

Work Rust starts by itself (a queued prompt, an automation, a merged pull request) uses `src-tauri/src/desk.rs`: one line per page, on which Rust asks for the things only your account can do. A question about your threads is answered with "still loading" until they have arrived, so nothing is deleted or started on an empty list.

Every stored entry has one owner. Rust's own entries reach the window through `device::put`; the window shows them and sends changes as commands.

## What "fully Rust" can mean

1. **Rust engine, React interface.** Everything that decides, runs or stores something is Rust. The web view only draws and sends clicks.
2. **Rust interface too** (GPUI, Slint, Dioxus). A rewrite of every screen, with no replacement for Monaco, streamed Markdown, Clerk's sign-in or Convex's live queries that is ready to drop in.

This plan is for the first. It keeps the rules in one place the web view can't get around, and takes work off the thread that draws. The second can still follow, because by then the interface holds no logic.

## Order

Each step ships by itself. The TypeScript it replaces is deleted in the same change, so there are never two engines.

| Step | Moves | From | Why in this order |
| --- | --- | --- | --- |
| 1. Kode's agent loop (done) | Model turns, tool calls, approvals, step limits, retries | `kode-agent.ts`, `kode-tools.ts`, `kode-chat.ts` | Its tools already ran in Rust; every call crossed to the web view and back |
| 2. Runs and queues (done) | What is running, queued prompts, subagents, schedules | `kode-run-state.ts`, `kode-fanout.ts`, `kode-orchestration.ts`, `kode-schedule.ts` | See below: needs saving a chat without the web view |
| 3. Agent providers (done) | Instances, versions, sessions, launch arguments | `kode-cli.ts`, `kode-byok.ts` | The processes are already Rust; this removes the copy of their state |
| 4. Review prompts and batching (done) | Asking the model, parsing, merging | `kode-review.ts`, `kode-auto-review.ts` | Small once step 1 can call a model from Rust |
| 5. Settings and local state (done) | Preferences, drafts, panes | `app-settings.ts`, `kode-drafts.ts`, `kode-panes.ts` | Touches every screen, so last |
| 6. Background jobs, permission rules, hooks (done) | Automations, pull requests, cleanup | `kode-automations.ts`, `kode-pr-watcher.ts`, `kode-cleanup.ts`, `kode-permissions.ts`, `kode-hooks.ts` | They run when nobody is looking |
| 7. Putting a turn together | History, compaction, hand-off, context | `submit-prompt.tsx`, `kode-compact.ts`, `kode-handoff.ts` | Tied to the chat on screen and to messages saved in Convex |
| 8. Imports and stores | Reading, matching and syncing sessions; skills | `kode-import*.ts`, `kode-marketplace.ts` | Large, rarely used, no safety rules in them |

### What still needs the window

A finished reply is saved to Convex with a sign-in token that only Clerk's JavaScript can renew, and it lasts a minute. A run could go on in Rust without its window, but nothing could save it. So a page that loads ends the runs its last load left (`run_stop_all`), and the part of the reply already received is recovered from its checkpoint, as before. A longer-lived device token from our server would lift that; it is a change to sign-in, not to the desktop app.

Convex stays in TypeScript. The Rust client can take over live queries after that, if keeping them in the web view turns out to cost something.

## Rules for each step

- Port the module's tests first and run both versions against them.
- One Tauri command to start, one event stream back. No shared state.
- Approvals are checked in Rust, so nothing in the web view can skip one.
- Build on macOS, Windows and Linux before merging.
