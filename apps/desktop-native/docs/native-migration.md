# Kontinue Desktop, native

The replacement for `apps/desktop` (Tauri + React): one Rust program that draws its own window.
No Tauri, Electron or React. Two things are web pages by nature and use the web view that macOS and Windows
already have (WebKit, WebView2; nothing is bundled): the browser and the canvas of Design. `apps/desktop` keeps shipping until the gaps below are closed or
you agree to drop them. Nothing in it has been deleted.

## Where it stands (29 December 2026)

About 46,000 lines of Rust and 18,000 of Slint. The engine (agents, git, worktrees, schedules, reviews, MCP,
plugins, snapshots) is one copy of code, in `apps/desktop/src-tauri`, used by both apps.

| Area | In the native app |
|---|---|
| Account | Sign in and up in the browser, sign out, session in the keychain |
| Chat | Live list, streaming, stop, edit and resend, answer again, fork, rewind, projects, share, import, personalization, memory, saved copy for reading offline |
| Replies | Markdown, tables, coloured code, maths, diagrams, interactive views, pictures of the project, sources, deep research with progress. Shell blocks have Run |
| Models | From the server with your plan's limits; none is named in the app |
| Workspaces | Projects, threads, split panes, tabs, queue, permissions, plans, to-dos, sub-agents and their threads, handoff between agents, limits and when they lift, working / settled / snoozed, bots |
| After a reply | Files it changed, rewind of chat and code, pull request bar (checks, merge, clean up, fix by itself) |
| Side panel | Environment, files, changes, commit and pull request, AI review (also by itself; it remembers what you never want reported, and warns before a pull request), pull requests of GitHub, GitLab and Bitbucket |
| Phone | An Apple simulator in a tab: tap, scroll, type, light and dark, links, install, a picture into your message. Agents have it as a tool in phone-app projects. Android is written and has not been tried |
| Browser | Tabs beside a thread, phone and tablet widths, notes on a page for an agent, your local servers, "Open in Design". Every agent has it as a tool, and it asks before clicking on a site that isn't yours |
| Design | See below |
| Editor and terminal | Both our own; formatting, completion, tabs, terminal agents |
| Agents | Claude Code, Codex, Cursor, Gemini, Antigravity, OpenCode and other ACP agents, own API keys, accounts, usage |
| Plugins | Plugins, skills, connected apps, MCP servers, hooks |
| Other screens | Tasks (list, board, calendar, pull requests and issues), automations, webhooks, activity, Assistant as one conversation, Canvas, first questions, Getting started |
| System | Tray, menus, `kontinueai://` links, one copy at a time, shortcuts you can change, dictation, reading aloud, "Ask about your screen", remote control from web and phone, moving a project to another computer, updates, storage clean-up |

## Design

A design is real HTML and CSS on a canvas, not shapes that have to be turned into code later.

- **You draw or an agent draws**, with any model, in up to four versions at once. It gets your project's
  tokens, components and pages first (`src/design/project.rs`), so new screens look like your app.
- **Start from a page that exists**: "Open in Design" copies a running page with only the CSS it uses.
- **Rules, not copies.** A change can be for one element or for everything of its kind; colours are the
  project's tokens, with their dark values; hover and other states, and other widths, are the page's own.
- **Build with agent** (`src/design/handoff.rs`) writes `.kode/designs/<name>/` into the project: a picture of every
  screen at every width, light and dark, the HTML and CSS, the size and style of every element, the files, and
  the project's own tokens and components. The pictures also go into the agent's first message.
- **It is checked** (`src/design/compare.rs`). `design_check` opens the built page at the design's size, compares every
  element and the picture, and answers with a score and what differs. The agent repeats that until it is 97 or
  more. You see the score in Design, with both pictures and the differences marked.

Not promised: 100 for every page. Real data has other lengths, and a font you haven't installed is replaced.

## What is still only in the old app

Every command (31), every setting (87) and every call to the engine (181) of the old app was compared with this one on
29 December. These are left, and need your word: build them, or agree to leave them out.

| Missing | Why, and what there is instead |
|---|---|
| Design and the browser on Linux | Its web view (WebKitGTK) needs a GTK window, which this isn't. Local servers open in your own browser |
| Designs made in the old app | They are in its web view's storage. Design here starts empty |

One thing works differently: small interactive views in a reply are shown as a picture, and are live after "Open".
On Linux they and Mermaid diagrams show as code, with the same "Open".

**The old app's folder can't be deleted as it is.** `engine/` compiles the Rust files in `apps/desktop/src-tauri/src`, and
some defaults are read from `apps/desktop/src/lib/settings-defaults.json`. They move here first.

## Before it can replace the old app

1. **Deploy the web app and Convex first.** `GET /api/desktop/models`, `/api/assistant/reply` and the assistant's conversation
   (`assistantChat.ts`) are new, and the native app needs them.
2. **Ship the current Tauri code as an update before this app.** Up to 0.2.0-alpha.2 settings live in the web
   view's own storage. The current code moves them to `~/.kontinue/device`, which both apps read. Someone who
   jumps straight from alpha.2 signs in once more and has their chats and project list, but not their settings.
3. **Run it on a real account.** All checks so far use a pretend server, database and agents.
4. **Run it on Windows and Linux.** It has only ever run on an Intel Mac. `desktop-native-checks.yml` compiles
   and tests on all three, and has not run yet because this folder isn't on GitHub.
5. **Installers, signing, notarisation.** `package/mac.sh` makes an unsigned Mac app for yourself. The app updates itself from
   `latest-native.json` of a GitHub release (`src/update.rs`); none has been published yet.

## Why Slint

| | Slint 1.19 | Iced |
|---|---|---|
| Interface | Own markup, compiled into Rust; live preview | Rust code |
| Screen readers | Built in on all three systems | Not finished |
| Text | Selectable styled text, input methods | Rich text, weaker selection |
| Menus and tray | Native menu bar, tray icon | Separate crates |
| Stability | 1.x, no breaking changes | 0.x, breaks between releases |
| Licence | Free for closed desktop apps with attribution | MIT |

**Slint**, for screen readers, native menus and a stable API.

Its limits, and what we do about them:

- `StyledText` has no headings, tables, quotes or code blocks, so `markdown.rs` splits a reply into
  blocks and the window draws each kind. Text can be selected within a block, not across blocks.
- No code editor or terminal exists for it, so both are ours: `src/ui/files.rs` with `src/edit`, and `src/term`.
- **Attribution is a licence condition.** The royalty-free licence asks for the `AboutSlint` widget where
  people can find it (the About window, from the menu bar and the gear menu) or a badge on the download page.
  Removing it means buying a licence.

## How it is built

```
ui/*.slint       what you see; no network, files or keys
src/ui.rs, ui/   core -> rows on screen, clicks -> commands
src/core.rs      chats: one task that owns all their state
src/work/        Workspaces: one task; `Do` in, `Show` out, `Agents` runs the agents
src/side/        the side panel: one task, the same way
src/prefs/       every settings page, as data
src/web/         the system's web view: src/ui/web.rs is the browser with it
src/design/      designs, what agents are asked, the hand-over and the check
src/api.rs       Kontinue's server      src/backend.rs  Convex, live
src/auth/        browser sign-in, Clerk, keychain
engine/          builds ../desktop/src-tauri/src with the feature `native`
host/            stands in for the few parts of Tauri the engine calls
```

The window's thread only draws. The three tasks never touch the window, so the tests run the whole app without one.
`ui/` is a crate of its own because Slint's generated code is by far the slowest part to compile.

**Security.** The program holds only public values: addresses and Clerk's publishable key. The sign-in and your own
API keys are in the system keychain. The browser's answer must carry a random value made for that sign-in, and works
once. Plans, limits and billing are checked by the server. Links in replies open only if they are web or mail
addresses. Signing out deletes the saved chats.

## Building

```
cargo run --profile quick # development: .env.development, or `bun run dev:desktop-native`
cargo build --release     # production: .env.production
cargo test
cargo test -- --ignored   # also asks the real database, signed out
KONTINUE_PREVIEW=/tmp/shots cargo run    # pictures of every screen, no account needed

# Fast while changing things: the screens are read when it starts, not compiled
SLINT_LIVE_PREVIEW=1 cargo run --features slint/live-preview --target-dir target/live
```

Both env files are ignored by git and use the same names as `apps/desktop`. CI sets
`KONTINUE_CLERK_PUBLISHABLE_KEY`, `KONTINUE_CONVEX_URL` and `KONTINUE_WEB_APP_URL` instead.

`KONTINUE_DRIVE=/folder` (debug builds, or the feature `drive`) works the running app from a file, signed in to an
account in memory; the steps are at the top of `src/preview/drive.rs`. Never ship a build with `drive`.

## Measurements

29 December 2026, Intel Mac with 12 threads, release builds. The old app's numbers are from 27 December, signed out.

| | Native, signed in, project open | Tauri 0.2.0-alpha.2 code |
|---|---|---|
| First screen | 0.8–1.0 s | 0.45–0.7 s until its window, before its page has loaded |
| Your projects and models there | 1.1–1.5 s (about 3 s before the last check was remembered) | not measured |
| Memory | 107 MB, about 128 MB in use, 172 MB after one long reply; steady over eight messages | about 225 MB, 4 processes |
| CPU at rest | 1 % | about 1 % |
| CPU while an agent works | 19 % of one core | not measured |
| Program file | 80 MB | 37 MB |

So: about half the memory, a window that comes up a little later, and a bigger file. Most of the start is macOS
opening a window and the graphics driver; `KONTINUE_LOG=kontinue_desktop=debug` prints each step. Not measured:
a real account, very long chats, scrolling, Windows and Linux.

On the Mac it draws with Metal (Slint's Skia renderer). Windows and Linux use OpenGL.
