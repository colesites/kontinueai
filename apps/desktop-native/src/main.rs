// Kontinue for the desktop: a native window. Only the browser and the canvas of
// Design are web pages, in the system's own web view (web/).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod attachments;
mod auth;
mod backend;
mod composer;
mod config;
mod core;
mod edit;
mod film;
mod highlight;
mod links;
mod market;
mod maths;
mod markdown;
mod before;
mod menubar;
mod models;
mod notify;
mod fonts;
mod personal;
mod prefs;
#[cfg(any(debug_assertions, feature = "drive"))]
mod preview;
mod reply;
mod side;
mod update;
mod speech;
mod term;
mod shared_link;
mod single;
mod storage;
mod streaming;
mod tasks;
#[cfg(test)]
mod test_server;
mod ui;
mod when;
mod work;
mod design;
mod phone;
mod web;

use std::sync::Arc;

use anyhow::{Context, Result};
use slint::ComponentHandle;

fn data_file() -> Result<std::path::PathBuf> {
    let folder = dirs::data_dir().context("This system has no place for app data.")?;
    let name = if cfg!(any(debug_assertions, feature = "drive")) { "ai.kontinue.native.dev" } else { "ai.kontinue.native" };
    Ok(folder.join(name).join("kontinue.db"))
}

/// How far starting has come, for `KONTINUE_LOG=kontinue_desktop=debug`.
pub fn reached(what: &str) {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    tracing::debug!(ms = BEGAN.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64, "start: {what}");
}

fn main() -> Result<()> {
    // Agents start this same program as their way back to Kontinue. That is a
    // small helper they talk to, and must never open a window.
    if std::env::args().any(|word| word == "--kode-mcp") {
        engine::run_mcp_server();
        return Ok(());
    }
    // The screen of a simulator is drawn by a helper too, see phone/apple.rs.
    #[cfg(target_os = "macos")]
    if let [_, what, phone, developer] = std::env::args().collect::<Vec<_>>().as_slice() && what == phone::SCREEN {
        phone::apple::run(phone, developer);
        return Ok(());
    }
    engine::system::prepare();
    let filter = tracing_subscriber::EnvFilter::try_from_env("KONTINUE_LOG").unwrap_or_else(|_| "warn,kontinue_desktop=info".into());
    tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).init();
    reached("begun");

    // A copy driven for a test, or taking pictures, keeps its things elsewhere.
    #[cfg(any(debug_assertions, feature = "drive"))]
    let alone = ["KONTINUE_DRIVE", "KONTINUE_PREVIEW"].iter().all(|name| std::env::var_os(name).is_none());
    #[cfg(not(any(debug_assertions, feature = "drive")))]
    let alone = true;
    let only = match data_file()?.parent().filter(|_| alone).map(|folder| single::start(folder, links::given().as_deref())) {
        Some(Ok(single::Start::Again)) => return Ok(()),
        Some(Ok(single::Start::First(only))) => Some(only),
        Some(Err(error)) => { tracing::warn!(%error, "can't tell whether Kontinue is open already"); None }
        None => None,
    };

    let config = config::Config::load()?;
    let store = storage::Store::open(&data_file()?).or_else(|error| {
        // A damaged file must not keep you out; this time nothing is remembered.
        tracing::error!(%error, "app data can't be opened");
        storage::Store::in_memory()
    })?;
    reached("saved data read");
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let http = reqwest::Client::builder()
        .user_agent(concat!("Kontinue-Desktop/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()?;
    let clerk = Arc::new(auth::Clerk::new(http.clone(), &config.clerk_url));
    let api = api::Api::new(http, &config.web_url, clerk.clone());

    reached("network ready");
    #[cfg(target_os = "macos")]
    {
        // The app's own background runs up behind the traffic lights.
        use slint::winit_030::winit::platform::macos::WindowAttributesExtMacOS;
        let overlay = |window: slint::winit_030::winit::window::WindowAttributes| window.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true);
        slint::BackendSelector::new().with_winit_window_attributes_hook(overlay).select()?;
    }
    // Pages can only be laid into an X window (src/web/linux.rs). Wayland
    // desktops run those as well; KONTINUE_WAYLAND=1 asks for a window without pages.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() && std::env::var_os("KONTINUE_WAYLAND").is_none() {
        use slint::winit_030::winit::{event_loop::EventLoop, platform::x11::EventLoopBuilderExtX11};
        let mut events = EventLoop::with_user_event();
        events.with_x11();
        slint::BackendSelector::new().with_winit_event_loop_builder(events).select()?;
    }
    reached("system ready");
    let window = ui::MainWindow::new()?;
    // Once the app has started: that is when macOS gives a program outside a
    // bundle its place in the Dock, with a plain picture.
    #[cfg(target_os = "macos")]
    slint::invoke_from_event_loop(dock_icon)?;
    reached("window made");
    let connect: core::Connect = {
        let (url, clerk) = (config.convex_url.clone(), clerk.clone());
        Arc::new(move || {
            let (url, clerk) = (url.clone(), clerk.clone());
            Box::pin(async move { backend::Backend::connect(&url, clerk).await })
        })
    };

    // Driven from a file, it keeps nothing where yours is.
    #[cfg(any(debug_assertions, feature = "drive"))]
    if let Ok(folder) = std::env::var("KONTINUE_DRIVE") {
        engine::device::FOLDER.get_or_init(|| std::path::Path::new(&folder).join("device"));
        preview::drive::stand_in(std::path::Path::new(&folder));
    }

    // The engine: agents, git, terminals, and what this computer remembers.
    tauri::async_runtime::set(runtime.handle().clone());
    let app = tauri::AppHandle::default();
    engine::start(&app);
    reached("engine started");
    if let Err(error) = engine::api::set_base_url(config.web_url.clone()) {
        tracing::warn!(%error, "the engine keeps its own web address");
    }
    let hire = {
        let (app, clerk) = (app.clone(), clerk.clone());
        Arc::new(move |data| Arc::new(work::run::Local { app: app.clone(), clerk: clerk.clone(), data }) as Arc<dyn work::run::Agents>) as work::Hire
    };
    let shelf = work::shelf::Shelf::open(Arc::new(work::shelf::Device));
    let (workspaces, tell_work, work_events) = work::Work::new(Arc::new(ui::work::Screen(window.as_weak())), shelf, hire.clone());
    let (panel, tell_side, side_events) = side::Side::new(Arc::new(ui::side::Screen(window.as_weak())), tell_work.clone(), app.clone(), hire.clone(), side::small_model(clerk.clone()));
    let clerk_too = clerk.clone();
    let (heard, heard_too) = (tell_work.clone(), tell_side.clone());
    app.on_event(move |name, value| {
        let _ = heard_too.send(side::Event::Engine(name.into(), value.clone()));
        let _ = heard.send(work::Event::Engine(name.into(), value));
    });
    app.on_notify(|title, body| notify::show(title, body));

    reached("projects read");
    let connect = work::also(connect, tell_work.clone(), tell_side.clone(), {
        let window = window.as_weak();
        move |data| ui::settings::connected(&window, Some(data))
    });
    let screen = Arc::new(work::Both { chat: ui::Screen(window.as_weak()), tell: tell_work.clone(), side: tell_side.clone(), store: store.clone() });
    let (core, tell, events) = core::Core::new(screen, store.clone(), clerk, api, &config.web_url, connect);
    ui::wire(&window, tell.clone(), tell_work.clone(), &config.web_url);
    {
        let tell = tell.clone();
        ui::newtab::wire(&window, store.clone());
        ui::search::wire(&window, store.clone(), move |command| drop(tell.send(core::Event::Do(command))));
    }
    ui::bring::wire(&window, app.clone());
    ui::settings::wire(&window, app.clone(), tell_work.clone(), tell_side.clone(), move |command| drop(tell.send(core::Event::Do(command))), &config.web_url);
    ui::welcome::wire(&window);
    ui::hosts::wire(&window);
    {
        let tell = tell_work.clone();
        ui::moves::wire(&window, move |what| drop(tell.send(work::Event::Do(what))));
    }
    ui::plugins::wire(&window, app.clone(), &config.web_url);
    // Calls to the web app as you, for what isn't a chat.
    let call: ui::canvas::Caller = {
        let (clerk, web) = (clerk_too.clone(), config.web_url.clone());
        Arc::new(move |call| {
            let (clerk, web) = (clerk.clone(), web.clone());
            Box::pin(async move {
                let token = clerk.token("", false).await.map_err(|_| "Sign in first.".to_string())?;
                match call {
                    ui::canvas::Call::Post(path, body) => engine::api::post(path.into(), token, body).await,
                    ui::canvas::Call::Upload { name, kind, bytes } => ui::canvas::upload(&web, token, name, kind, bytes).await,
                }
            })
        })
    };
    ui::assistant::wire(&window, &config.web_url, call.clone());
    ui::canvas::wire(&window, &config.web_url, call);
    {
        let (to_browser, to_design) = (tell_work.clone(), tell_work.clone());
        let to_phones = tell_work.clone();
        ui::phone::wire(&window, move |what| drop(to_phones.send(work::Event::Do(what))));
        ui::web::wire(&window, move |what| drop(to_browser.send(work::Event::Do(what))));
        ui::design::wire(&window, runtime.handle().clone(), hire, move |what| drop(to_design.send(work::Event::Do(what))));
    }
    ui::speech::wire(&window, runtime.handle().clone(), {
        let clerk = clerk_too;
        Arc::new(move |path, body| {
            let clerk = clerk.clone();
            Box::pin(async move {
                let token = clerk.token("", false).await.map_err(|_| "Sign in to use dictation.".to_string())?;
                engine::api::post(path.into(), token, body).await
            })
        })
    });
    ui::side::wire(&window, tell_side.clone(), tell_work.clone());
    ui::files::wire(&window, tell_work.clone());
    ui::terminals::wire(&window, tell_work.clone(), app.clone());
    reached("buttons wired");
    #[cfg(any(debug_assertions, feature = "drive"))]
    if let Ok(folder) = std::env::var("KONTINUE_PREVIEW") {
        preview::start(&window, folder.into());
        window.run()?;
        return Ok(());
    }
    #[cfg(any(debug_assertions, feature = "drive"))]
    let drive = std::env::var("KONTINUE_DRIVE").ok().map(std::path::PathBuf::from);
    #[cfg(any(debug_assertions, feature = "drive"))]
    if let Some(folder) = &drive {
        preview::drive::start(&window, folder.clone());
        preview::drive::sign_in(&window, folder, &tell_work, &tell_side);
    }
    #[cfg(not(any(debug_assertions, feature = "drive")))]
    let drive: Option<std::path::PathBuf> = None;
    if drive.is_none() {
        runtime.spawn(core.run(events));
    }
    runtime.spawn(workspaces.run(work_events));
    runtime.spawn(panel.run(side_events));
    let engine_app = app.clone();
    runtime.spawn(async move {
        // The first answer starts the checks; later ones arrive as events.
        if let Ok(state) = serde_json::to_value(engine::providers::providers_state(engine_app).await) {
            let _ = tell_side.send(side::Event::Engine("providers-changed".into(), state.clone()));
            let _ = tell_work.send(work::Event::Engine("providers-changed".into(), state));
        }
    });
    if let Some(only) = only {
        let window = window.as_weak();
        only.called(move |link| drop(window.upgrade_in_event_loop(move |window| links::opened(&window, link.as_deref()))));
    }
    links::listen(&window);
    links::show(&window);
    let weak = window.as_weak();
    menubar::listen(move || if let Some(window) = weak.upgrade() { ui::forward(&window); window.global::<ui::MenuKeys>().invoke_menu("update".into()) });
    ui::tray::wire(&window);
    ui::update::wire(&window);
    reached("tray made");
    window.show()?;
    reached("window asked for");
    before::bring(&window, ui::design::folder());
    #[cfg(any(debug_assertions, feature = "drive"))]
    if std::env::var("KONTINUE_BEFORE").is_ok_and(|what| what == "pretend") {
        let window = window.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(500), move || if let Some(window) = window.upgrade() { before::pretend(&window) });
    }
    slint::Timer::single_shot(std::time::Duration::ZERO, || {
        reached("event loop running");
        slint::Timer::single_shot(std::time::Duration::from_millis(1), || reached("first screen drawn"));
    });
    // Closing the window may leave the app in the menu bar; quitting ends this.
    slint::run_event_loop_until_quit()?;
    let _ = window.hide();
    engine::stop(&app);
    // Work in the background doesn't keep the app open.
    runtime.shutdown_timeout(std::time::Duration::from_millis(500));
    if ui::update::again() { update::again()?; }
    Ok(())
}

/// Our icon in the Dock, also when the app runs outside a bundle and has none.
#[cfg(target_os = "macos")]
fn dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    let Some(here) = MainThreadMarker::new() else { return };
    let picture = objc2_foundation::NSData::with_bytes(include_bytes!("../assets/icon-mac.png"));
    let Some(icon) = objc2_app_kit::NSImage::initWithData(objc2_app_kit::NSImage::alloc(), &picture) else { return };
    // SAFETY: on the main thread, with a picture that is there.
    unsafe { objc2_app_kit::NSApplication::sharedApplication(here).setApplicationIconImage(Some(&icon)) };
}

#[cfg(all(test, windows))]
mod icon {
    use windows::{Win32::System::LibraryLoader::{FindResourceW, LoadResource, LockResource, SizeofResource}, core::PCWSTR};

    /// Without them, shortcuts show an empty window and Task Manager the file's name.
    #[test]
    fn the_program_carries_our_icon_and_name() {
        // Number 1 among the icons (kind 14) and versions (kind 16), in the program that runs this.
        let [icon, version] = [14, 16].map(|kind: usize| unsafe { FindResourceW(None, PCWSTR(1 as _), PCWSTR(kind as _)) });
        assert!(!icon.is_invalid() && !version.is_invalid());
        // SAFETY: it stays in memory as long as the program runs, and is that long.
        let bytes = unsafe { std::slice::from_raw_parts(LockResource(LoadResource(None, version).unwrap()) as *const u8, SizeofResource(None, version) as usize) };
        let words: Vec<u16> = bytes.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
        assert!(String::from_utf16_lossy(&words).contains("FileDescription\0\0Kontinue AI"));
    }
}
