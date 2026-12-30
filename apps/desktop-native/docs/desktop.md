# Kontinue Desktop

One Rust program that draws its own window. No Tauri, Electron or React. Two things are web pages by nature
and use the web view the system has (WebKit, WebView2, WebKitGTK; nothing is bundled): the browser and the
canvas of Design. It took the place of the Tauri app in `apps/desktop`, which was deleted on 29 December 2026;
its last version is in git, before the commit that removed it.

## What is in it

| Area | |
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

## Differences between systems

| | Mac | Windows | Linux |
|---|---|---|---|
| Browser, Design | WebKit | WebView2 | WebKitGTK, in an X11 window. On Wayland the app runs through XWayland for this; without that, local servers open in your own browser and Design says why it can't open |
| Videos in Canvas | AVFoundation | Media Foundation | GStreamer; a video in a format it lacks a plugin for opens in your own player |
| Phone | Apple simulator, needs Xcode | Android only, not tried | Android only, not tried |
| Updates itself | yes | yes, through the installer | the AppImage; .deb and .rpm are got from the website |
| Menu bar | the system's | in the window | in the window |

An AppImage sets library paths for itself. `engine::system::command` and `open` take them off again for
everything the app starts (agents, git, terminals, your browser); start programs through those two only.

Small interactive views in a reply are shown as a picture, and are live after "Open".

## Coming from a version up to 0.2

Those kept settings, drafts, the layout and designs in their web view. The first start reads them out of there once
(`src/before.rs`) and starts again. Sign-ins stay behind, so people sign in once more. The update reaches them
because the release keeps the same name, id (`ai.kontinue.desktop`), program name, signing key and `latest.json`.

## Releasing

1. `node apps/desktop-native/package/check-convex.mjs` says whether the live backend has what the app calls. Deploy Convex and
   then the web app first (`GET /api/desktop/models`, `/api/assistant/reply`).
2. Raise the version in `Cargo.toml`.
3. Run "Desktop release" in GitHub Actions. It builds for all three systems and puts everything in a draft.
4. Try the installers of the draft, then publish it. That is what ships it: installed copies ask
   `releases/latest/download/latest.json`.

`package/build.sh` makes the same files for the computer it runs on. Without Apple's certificate the Mac app is not
notarised and macOS warns on the first opening.

**Tried on Linux** (Ubuntu 22.04, X11, 29 December 2026): the browser, Design, a video, coming from 0.2, all tests, and the
three installers. **Not tried yet:** a real account from start to end, a real Windows computer (it compiles for it), Wayland,
and the release workflow itself.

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

- Away from the Mac Slint draws the menu bar in the window. `absolute-position` counts from above it, the page's own
  `y` from below it; `App.show` and `TipLayer` take the difference off.
- `StyledText` has no headings, tables, quotes or code blocks, so `markdown.rs` splits a reply into
  blocks and the window draws each kind. Text can be selected within a block, not across blocks.
- No code editor or terminal exists for it, so both are ours: `src/ui/files.rs` with `src/edit`, and `src/term`.
- **Attribution is a licence condition.** The royalty-free licence asks for the `AboutSlint` widget in the app or
  its badge on a public page where visitors easily find it. It is on the website's `/launches` page, under "Built with";
  taking it off there too means buying a licence.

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
engine/          agents, git, worktrees, schedules, reviews, MCP, plugins, snapshots
host/            stands in for the few parts of Tauri the engine still calls by name
package/         installers, signing and the release
```

The window's thread only draws. The three tasks never touch the window, so the tests run the whole app without one.
`ui/` is a crate of its own because Slint's generated code is by far the slowest part to compile.

**Security.** The program holds only public values: addresses and Clerk's publishable key. The sign-in and your own
API keys are in the system keychain. The browser's answer must carry a random value made for that sign-in, and works
once. Plans, limits and billing are checked by the server. Links in replies open only if they are web or mail
addresses. Signing out deletes the saved chats.

## Building

```
cargo run --profile quick # development: .env.development, or `bun run dev:desktop`
cargo build --release     # production: .env.production
cargo test
cargo test -- --ignored   # also asks the real database, signed out
KONTINUE_PREVIEW=/tmp/shots cargo run    # pictures of every screen, no account needed

# Fast while changing things: the screens are read when it starts, not compiled
SLINT_LIVE_PREVIEW=1 cargo run --features slint/live-preview --target-dir target/live
```

Both env files are ignored by git and hold `VITE_CLERK_PUBLISHABLE_KEY`, `VITE_CONVEX_URL` and `VITE_WEB_APP_URL`. CI sets
`KONTINUE_CLERK_PUBLISHABLE_KEY`, `KONTINUE_CONVEX_URL` and `KONTINUE_WEB_APP_URL` instead.

`KONTINUE_DRIVE=/folder` (debug builds, or the feature `drive`) works the running app from a file, signed in to an
account in memory; the steps are at the top of `src/preview/drive.rs`. Never ship a build with `drive`.

## Measurements

29 December 2026, Intel Mac with 12 threads, release builds. The Tauri app's numbers are from 27 December, signed out.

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
