// Works the running app from a file, to see what it really does. Only in debug
// builds and with the feature `drive`.
// `KONTINUE_DRIVE=folder` reads folder/do.txt whenever it appears, one step a line:
//   click X Y · right X Y · move X Y · drag X Y X Y · hold X Y X Y · let X Y · scroll X Y BY · type WORDS · key NAME · newline · cmd LETTER · size W H · wait SECONDS · shot NAME

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, SharedString, Timer, TimerMode};

use crate::ui::MainWindow;

fn step(window: &MainWindow, line: &str, folder: &std::path::Path) -> anyhow::Result<u32> {
    let (what, rest) = line.split_once(' ').unwrap_or((line, ""));
    let numbers: Vec<f32> = rest.split(' ').filter_map(|one| one.parse().ok()).collect();
    let at = LogicalPosition::new(numbers.first().copied().unwrap_or_default(), numbers.get(1).copied().unwrap_or_default());
    let on = window.window();
    let press = |key: SharedString| {
        on.dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
        on.dispatch_event(WindowEvent::KeyReleased { text: key });
    };
    match what {
        "click" | "right" => {
            let button = if what == "click" { PointerEventButton::Left } else { PointerEventButton::Right };
            on.dispatch_event(WindowEvent::PointerMoved { position: at });
            on.dispatch_event(WindowEvent::PointerPressed { position: at, button });
            on.dispatch_event(WindowEvent::PointerReleased { position: at, button });
        }
        "drag" => {
            let to = LogicalPosition::new(numbers.get(2).copied().unwrap_or_default(), numbers.get(3).copied().unwrap_or_default());
            on.dispatch_event(WindowEvent::PointerMoved { position: at });
            on.dispatch_event(WindowEvent::PointerPressed { position: at, button: PointerEventButton::Left });
            on.dispatch_event(WindowEvent::PointerMoved { position: to });
            on.dispatch_event(WindowEvent::PointerReleased { position: to, button: PointerEventButton::Left });
        }
        // A drag in parts, to look at it on the way: hold X Y X Y, move X Y, let X Y.
        "hold" => {
            let to = LogicalPosition::new(numbers.get(2).copied().unwrap_or_default(), numbers.get(3).copied().unwrap_or_default());
            on.dispatch_event(WindowEvent::PointerMoved { position: at });
            on.dispatch_event(WindowEvent::PointerPressed { position: at, button: PointerEventButton::Left });
            on.dispatch_event(WindowEvent::PointerMoved { position: to });
        }
        "let" => on.dispatch_event(WindowEvent::PointerReleased { position: at, button: PointerEventButton::Left }),
        "move" => on.dispatch_event(WindowEvent::PointerMoved { position: at }),
        "scroll" => on.dispatch_event(WindowEvent::PointerScrolled { position: at, delta_x: 0.0, delta_y: numbers.get(2).copied().unwrap_or_default() }),
        "type" => rest.chars().for_each(|letter| press(letter.into())),
        "newline" => {
            let held: SharedString = Key::Shift.into();
            on.dispatch_event(WindowEvent::KeyPressed { text: held.clone() });
            press(Key::Return.into());
            on.dispatch_event(WindowEvent::KeyReleased { text: held });
        }
        "key" => press(match rest {
            "enter" => Key::Return.into(),
            "escape" => Key::Escape.into(),
            "tab" => Key::Tab.into(),
            "down" => Key::DownArrow.into(),
            "up" => Key::UpArrow.into(),
            _ => Key::Backspace.into(),
        }),
        "cmd" => {
            let held: SharedString = Key::Control.into();
            on.dispatch_event(WindowEvent::KeyPressed { text: held.clone() });
            press(rest.into());
            on.dispatch_event(WindowEvent::KeyReleased { text: held });
        }
        // A shortcut by its id, and items of the menu bar.
        "run" => window.global::<crate::ui::MenuKeys>().invoke_run(rest.into()),
        "menu" => window.global::<crate::ui::MenuKeys>().invoke_menu(rest.into()),
        "press" => window.global::<crate::ui::MenuKeys>().invoke_press(rest.into(), false),
        // The menu with the app's name, and a pick in it by number.
        #[cfg(target_os = "macos")]
        "appmenu" => tracing::info!(titles = ?crate::menubar::read(rest.parse().ok()), "app menu"),
        "keys" => window.global::<crate::ui::MenuKeys>().invoke_recorded(rest.into()),
        // Shows dictation without turning a microphone on: talk starting, listening, finishing or off.
        "talk" => {
            use kontinue_ui::{Speech, Talk};
            let speech = window.global::<Speech>();
            let pane = window.global::<crate::ui::Work>().get_panes().row_data(0).map(|pane| pane.id).unwrap_or_default();
            speech.set_owner(if window.global::<crate::ui::App>().get_page() == kontinue_ui::Page::Chat { "chat".into() } else { pane });
            speech.set_talk(match rest { "starting" => Talk::Starting, "listening" => Talk::Listening, "finishing" => Talk::Finishing, _ => Talk::Idle });
            speech.set_time("0:07".into());
            let loud = (0..160).map(|at| { let at = at as f32; ((at * 0.35).sin() * (at * 0.11).cos()).abs() * if (at as i32 / 24) % 3 == 1 { 0.05 } else { 0.9 } });
            speech.set_wave(slint::ModelRc::new(slint::VecModel::from_iter(loud)));
        }
        "size" => on.set_size(slint::LogicalSize::new(at.x, at.y)),
        // The web view isn't in the window's own picture: it takes its own, and
        // `js` writes what a line of script answers next to the pictures.
        "webshot" | "js" | "tool" => crate::ui::web::driven(window, what, rest, folder),
        "wait" => return Ok((at.x * 10.0) as u32),
        "tray" => crate::ui::tray::picture(&folder.join(format!("{rest}.ppm")))?,
        "shot" => super::save(window, folder.join(format!("{rest}.ppm")))?,
        _ => {}
    }
    Ok(1)
}

/// With a program at folder/bin/claude, that one plays Claude Code: no account
/// is used and nothing is spent. Settings to start with are in folder/settings.json.
pub fn stand_in(folder: &std::path::Path) {
    if let Some(settings) = std::fs::read(folder.join("settings.json")).ok().and_then(|text| serde_json::from_slice(&text).ok()) {
        engine::device::settings::settings_update(settings);
    }
    let program = folder.join("bin/claude");
    if program.is_file() {
        let claude = serde_json::json!([{ "id": "claude", "kind": "claude", "label": "Claude Code", "enabled": true, "builtIn": true, "config": { "binaryPath": program } }]);
        engine::device::settings::settings_update([("kodeProviders".to_string(), claude), ("autoResumeLimited".to_string(), false.into())].into_iter().collect());
    }
}

/// Signs in to an account in memory, with the project in folder/project.
pub fn sign_in(window: &MainWindow, folder: &std::path::Path, tell: &tokio::sync::mpsc::UnboundedSender<crate::work::Event>, side: &tokio::sync::mpsc::UnboundedSender<crate::side::Event>) {
    use crate::work::{Do, Event};
    let profile = crate::auth::Profile { id: "u".into(), email: "sam@example.com".into(), name: "Sam Example".into(), image_url: String::new() };
    crate::ui::apply(window, crate::core::Update::Gate(crate::core::Gate::In(profile)));
    let data = std::sync::Arc::new(super::local::Local::default());
    let _ = side.send(crate::side::Event::Connected(data.clone()));
    let _ = tell.send(Event::Connected(data.clone()));
    crate::ui::settings::connected(&window.as_weak(), Some(data));
    // `tasks.json` in the test folder: what the server would say.
    let known = std::fs::read(folder.join("tasks.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    crate::ui::apply(window, crate::core::Update::Tasks(known.unwrap_or_default()));
    let _ = tell.send(Event::Do(Do::AddFolder(folder.join("project"))));
}

pub fn start(window: &MainWindow, folder: PathBuf) {
    let (weak, timer) = (window.as_weak(), Box::leak(Box::new(Timer::default())));
    let (mut steps, mut rest) = (VecDeque::<String>::new(), 0u32);
    let (began, mut ready) = (std::time::Instant::now(), false);
    timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(window) = weak.upgrade() else { return };
        // Steps wait until the project and a model are there, as a person would.
        if !ready {
            let work = window.global::<crate::ui::Work>();
            if work.get_root().is_empty() || !work.get_panes().iter().any(|pane| !pane.model.is_empty()) { return }
            ready = true;
            crate::reached("project and models known");
            let _ = std::fs::write(folder.join("ready.txt"), began.elapsed().as_millis().to_string());
        }
        let script = folder.join("do.txt");
        if let Ok(more) = std::fs::read_to_string(&script) {
            let _ = std::fs::remove_file(&script);
            steps.extend(more.lines().map(str::to_string));
        }
        if rest > 0 {
            rest -= 1;
        } else if let Some(line) = steps.pop_front() {
            match step(&window, &line, &folder) {
                Ok(wait) => rest = wait,
                Err(error) => tracing::error!(%error, line, "that step failed"),
            }
            if steps.is_empty() {
                let _ = std::fs::write(folder.join("done.txt"), "");
            }
        }
    });
}
