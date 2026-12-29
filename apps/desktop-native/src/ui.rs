// Between the core and the window: turns what the core says into rows the
// window can draw, and clicks into commands. Only what changed is redrawn.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use slint::{ComponentHandle, Model as _, ModelRc, SharedString, StyledText, VecModel, Weak};
use tokio::sync::mpsc::UnboundedSender;

use crate::backend::{Allowance, Chat, Project};
use crate::core::{Command, Event, Gate, Models, Thread, Turn, Update, View};
use crate::markdown::{self, Kind};
use crate::personal::{Personal, STYLES};
use crate::{highlight, when};

mod diff;
mod drawn;
mod agents;
mod bots;
pub mod assistant;
pub mod hosts;
pub mod moves;
pub mod phone;
pub mod welcome;
pub mod bring;
pub mod newtab;
pub mod canvas;
pub mod design;
pub mod web;
mod connect;
pub mod plugins;
pub mod speech;
mod environments;
pub mod files;
mod github;
mod lists;
mod pick;
mod places;
pub mod pictures;
mod quick;
mod remind;
pub mod search;
pub mod settings;
mod shortcuts;
mod menus;
mod motion;
pub mod side;
mod snapshot;
mod snippets;
pub mod terminals;
mod todo;
pub mod tray;
pub mod update;
pub mod work;

pub use kontinue_ui::*;

/// The theme you chose, under the name the first desktop app gave it.
const THEME: &str = "vite-ui-theme";
const THEMES: [&str; 3] = ["system", "light", "dark"];

/// A chat that is still there.
fn knows(chat: &str) -> bool { SHOWN.with_borrow(|shown| shown.list.iter().any(|one| one.id == chat)) }

/// What is on screen, to find what changed. Lives on the window's thread.
#[derive(Default)]
struct Shown {
    turns: Vec<Turn>,
    rows: Rc<VecModel<kontinue_ui::Turn>>,
    live: Rc<VecModel<kontinue_ui::Turn>>,
    live_blocks: Vec<markdown::Block>,
    live_rows: Rc<VecModel<kontinue_ui::Block>>,
    chat: String,
    dark: bool,
    list: Vec<Chat>,
    projects: Vec<Project>,
    chats_loading: bool,
    /// Projects folded away in the sidebar.
    folded: HashSet<String>,
    /// How many chats Recents shows, beyond the first few.
    more: usize,
    models: Models,
}

thread_local!(static SHOWN: RefCell<Shown> = RefCell::default());

pub fn styled(markdown: &str) -> StyledText {
    StyledText::from_markdown(markdown).unwrap_or_else(|_| StyledText::from_plain_text(markdown))
}

/// Slint has no weight for a whole StyledText, so the words are bold.
fn bold(markdown: &str) -> StyledText {
    if markdown.is_empty() { StyledText::default() } else { styled(&format!("**{}**", markdown.replace("**", ""))) }
}

fn model<T: Clone + 'static>(rows: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::new(rows.into_iter().collect::<VecModel<T>>())
}

/// Changes only the rows that differ, so one you type in or point at stays.
fn sync<T: Clone + PartialEq + 'static>(rows: &VecModel<T>, now: Vec<T>) {
    const NEAR: usize = 40;
    for (at, one) in now.iter().enumerate() {
        let Some(old) = rows.row_data(at) else {
            rows.push(one.clone());
            continue;
        };
        if old == *one {
            continue;
        }
        if now[at + 1..].iter().take(NEAR).any(|later| *later == old) {
            rows.insert(at, one.clone());
        } else if let Some(gone) = (1..NEAR).find(|further| rows.row_data(at + further).as_ref() == Some(one)) {
            (0..gone).for_each(|_| drop(rows.remove(at)));
        } else {
            rows.set_row_data(at, one.clone());
        }
    }
    while rows.row_count() > now.len() {
        rows.remove(rows.row_count() - 1);
    }
}

/// In front of the others, whatever it was doing.
pub fn forward(window: &MainWindow) {
    use slint::winit_030::WinitWindowAccessor;
    let _ = window.show();
    window.window().with_winit_window(|window| { window.set_minimized(false); window.focus_window(); });
}

/// The list the window shows, now with these rows.
fn kept<T: Clone + PartialEq + 'static>(shown: ModelRc<T>, now: impl IntoIterator<Item = T>) -> ModelRc<T> {
    let Some(rows) = shown.as_any().downcast_ref::<VecModel<T>>() else { return model(now) };
    sync(rows, now.into_iter().collect());
    shown
}

/// `root` is the project the words are about; "" for none.
fn block(from: &markdown::Block, dark: bool, root: &str) -> kontinue_ui::Block {
    let (kind, text) = match from.kind {
        Kind::Text => (BlockKind::Text, styled(&from.text)),
        Kind::Heading => (BlockKind::Heading, bold(&from.text)),
        Kind::Item => (BlockKind::Item, styled(&from.text)),
        Kind::Code if markdown::is_drawing(&from.label) && !from.unfinished => (BlockKind::Drawing, styled(&highlight::code(&from.text, if from.label == "mermaid" { "" } else { "html" }, dark))),
        Kind::Code => (BlockKind::Code, styled(&highlight::code(&from.text, &from.label, dark))),
        Kind::Table => (BlockKind::Table, StyledText::default()),
        Kind::Rule => (BlockKind::Rule, StyledText::default()),
        Kind::Picture if root.is_empty() => (BlockKind::Text, styled(&markdown::plain(if from.label.is_empty() { &from.text } else { &from.label }))),
        Kind::Picture => (BlockKind::Picture, StyledText::default()),
    };
    let cell = |text: &String, header: bool| if header { bold(text) } else { styled(text) };
    let lines = from.rows.iter().enumerate().map(|(n, row)| TableLine { cells: model(row.iter().map(|text| cell(text, n == 0))) });
    kontinue_ui::Block {
        kind,
        styled: text,
        // Commands run in a project, so there is nothing to run them in without one.
        root: if from.kind == Kind::Picture || from.kind == Kind::Code && !from.unfinished && markdown::is_shell(&from.label) { root.into() } else { SharedString::default() },
        source: if matches!(from.kind, Kind::Code | Kind::Picture) { from.text.as_str().into() } else { SharedString::default() },
        label: from.label.as_str().into(),
        level: from.level,
        quoted: from.quoted,
        lines: model(lines),
    }
}

fn host(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|url| url.host_str().map(|host| host.trim_start_matches("www.").to_string())).unwrap_or_default()
}

fn turn(from: &Turn, blocks: ModelRc<kontinue_ui::Block>) -> kontinue_ui::Turn {
    let sources = from.sources.iter().map(|source| SourceLink { title: source.title.as_str().into(), host: host(&source.url).into(), url: source.url.as_str().into() });
    kontinue_ui::Turn {
        id: from.id.as_str().into(),
        yours: from.yours,
        text: from.text.as_str().into(),
        when: if from.at > 0.0 { when::stamp(from.at, when::now()).into() } else { SharedString::default() },
        blocks,
        sources: model(sources),
        thinking: from.thinking.as_str().into(),
        status: from.status.as_str().into(),
        live: from.live,
    }
}

fn whole_turn(from: &Turn, dark: bool) -> kontinue_ui::Turn {
    let blocks = if from.yours { Vec::new() } else { markdown::blocks(&from.text) };
    turn(from, model(blocks.iter().map(|one| block(one, dark, ""))))
}

/// Makes `rows` match `new`, touching only rows that differ from `old`.
fn update_rows<A: PartialEq, B: Clone + 'static>(rows: &VecModel<B>, old: &[A], new: &[A], make: impl Fn(&A) -> B) {
    // Earlier messages go in at the top; the rest are already there.
    let added = new.len().saturating_sub(old.len());
    if added > 0 && !old.is_empty() && new[added..] == *old {
        for (at, row) in new[..added].iter().enumerate() {
            rows.insert(at, make(row));
        }
        return;
    }
    for (at, row) in new.iter().enumerate() {
        match old.get(at) {
            Some(same) if same == row => {}
            Some(_) => rows.set_row_data(at, make(row)),
            None => rows.push(make(row)),
        }
    }
    while rows.row_count() > new.len() {
        rows.remove(rows.row_count() - 1);
    }
}

impl Shown {
    fn thread(&mut self, app: &App, thread: Thread) {
        if thread.chat != self.chat {
            app.set_editing("".into());
            self.chat = thread.chat.clone();
        }
        let dark = self.dark;
        update_rows(&self.rows, &self.turns, &thread.turns, |one| whole_turn(one, dark));
        self.turns = thread.turns;
        app.set_title(thread.title.as_str().into());
        app.set_earlier(thread.earlier);
        app.set_loading(thread.loading);
        app.set_busy(thread.busy);
        app.set_chat(thread.chat.as_str().into());
        app.set_pinned(self.list.iter().any(|chat| chat.id == thread.chat && chat.pinned()));
        let (percent, stage) = thread.importing.unwrap_or((-1, String::new()));
        app.set_import_percent(percent);
        app.set_import_stage(stage.into());
    }

    fn show_live(&mut self, live: Option<Turn>) {
        motion::along();
        let blocks = live.as_ref().map(|live| markdown::blocks(&live.text)).unwrap_or_default();
        let dark = self.dark;
        update_rows(&self.live_rows, &self.live_blocks, &blocks, |one| block(one, dark, ""));
        self.live_blocks = blocks;
        match live {
            None => self.live.set_vec(Vec::new()),
            Some(live) => {
                let row = turn(&live, self.live_rows.clone().into());
                if self.live.row_count() == 0 { self.live.push(row) } else { self.live.set_row_data(0, row) }
            }
        }
    }

    /// Code is coloured when it is made, so a new theme makes it again.
    fn recolour(&mut self, dark: bool) {
        if self.dark == dark {
            return;
        }
        self.dark = dark;
        for (at, one) in self.turns.iter().enumerate() {
            self.rows.set_row_data(at, whole_turn(one, dark));
        }
        for (at, one) in self.live_blocks.iter().enumerate() {
            self.live_rows.set_row_data(at, block(one, dark, ""));
        }
    }
}

pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

pub fn apply(window: &MainWindow, update: Update) {
    let app = window.global::<App>();
    match update {
        Update::Gate(gate) => {
            app.set_gate_error("".into());
            tray::ready(matches!(gate, Gate::In(_)));
            match gate {
                Gate::Checking => app.set_gate(kontinue_ui::Gate::Checking),
                Gate::Out { error } => {
                    settings::connected(&window.as_weak(), None);
                    app.set_over(Over::None);
                    app.set_page(Page::Work);
                    app.set_draft("".into());
                    app.set_gate_error(error.into());
                    app.set_gate(kontinue_ui::Gate::Out);
                }
                Gate::Waiting { url } => {
                    app.set_gate_url(url.as_str().into());
                    app.set_gate(kontinue_ui::Gate::Waiting);
                    open_link(&url);
                }
                Gate::In(profile) => {
                    search::you(&profile.id);
                    settings::picture(window, &profile.image_url);
                    app.set_name(profile.name.into());
                    app.set_email(profile.email.into());
                    app.set_gate(kontinue_ui::Gate::In);
                }
            }
        }
        Update::Chats { list, projects, loading } => SHOWN.with_borrow_mut(|shown| {
            shown.list = list;
            shown.projects = projects;
            shown.chats_loading = loading;
            shown.sidebar(&app);
        }),
        Update::Tasks(tasks) => {
            remind::heard(tasks.as_deref().unwrap_or_default());
            todo::heard(window, tasks);
        }
        Update::TaskDone(work, problem) => todo::done(window, work, problem),
        // Not while you type: the words you see are newer.
        Update::Personal(personal) => {
            if !TYPING.with(slint::Timer::running) {
                app.set_you_name(personal.name.into());
                app.set_you_about(personal.about.into());
                app.set_you_instructions(personal.instructions.into());
                app.set_you_style(STYLES.iter().position(|(id, ..)| *id == personal.style).unwrap_or(0) as i32);
            }
        }
        Update::Memories(memories, _) => {
            settings::memories(window, memories);
        }
        Update::Import(problem) => {
            app.set_importing(false);
            if problem.is_empty() {
                if app.get_over() == Over::Import {
                    app.set_over(Over::None);
                }
                app.set_page(Page::Chat);
            }
            app.set_import_problem(problem.into());
        }
        Update::Thread(thread) => SHOWN.with_borrow_mut(|shown| shown.thread(&app, thread)),
        Update::Live(live) => SHOWN.with_borrow_mut(|shown| shown.show_live(live)),
        Update::Models(models) => SHOWN.with_borrow_mut(|shown| {
            app.set_plan(capital(&models.list.plan).into());
            app.set_reasoning(models.reasoning);
            app.set_models_problem(models.problem.as_str().into());
            let chosen = models.chosen.clone().unwrap_or_default();
            app.set_model_reasons(chosen.reasoning);
            app.set_model_id(chosen.id.into());
            app.set_model(lists::short(&chosen.name).into());
            app.set_model_provider(chosen.provider.into());
            shown.models = models;
            app.set_labs(model(lists::labs(&shown.models)));
            shown.picker(&app, &app.get_models_view(), "");
        }),
        Update::Attachments(files) => app.set_files(model(files.into_iter().map(|(name, picture, look)| FileRow { name: name.into(), picture, look: look.into() }))),
        Update::Usage(usage) => {
            let line = |one: &Allowance| if one.limit > 0.0 { format!("{} of {}", one.used, one.limit) } else { String::new() };
            let share = |one: &Allowance| if one.limit > 0.0 { (one.used / one.limit) as f32 } else { 0.0 };
            app.set_searches_used(line(&usage.searches).into());
            app.set_searches_share(share(&usage.searches));
            app.set_credits_used(line(&usage.credits).into());
            app.set_credits_share(share(&usage.credits));
            let (note, why) = usage.research().unwrap_or_default();
            app.set_can_research(!note.is_empty());
            app.set_research_note(note.into());
            app.set_research_why(why.into());
        }
        Update::Notice(text) => app.set_notice(text.into()),
        Update::Restore(text) => {
            // Never over something you have typed since.
            if app.get_draft().is_empty() {
                app.set_draft(text.into());
            }
            app.set_focus_composer(app.get_focus_composer() + 1);
        }
    }
}

pub struct Screen(pub Weak<MainWindow>);

impl View for Screen {
    fn show(&self, update: Update) {
        // Fails only when the window is already gone.
        let _ = self.0.upgrade_in_event_loop(move |window| apply(&window, update));
    }
}

/// Something to ask before it is done.
#[derive(Default)]
pub struct Question { pub title: String, pub about: String, pub action: String, pub danger: bool, /** A better way to go ahead: "Save". */ pub first: String }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer { Go, First }

type Then = Box<dyn FnOnce(Answer)>;
thread_local!(static ASKED: RefCell<Option<Then>> = const { RefCell::new(None) });

/// Asks, and goes on only when the answer isn't no.
pub fn confirm(window: &MainWindow, question: Question, then: impl FnOnce(Answer) + 'static) {
    ASKED.with_borrow_mut(|asked| *asked = Some(Box::new(then)));
    let app = window.global::<App>();
    app.set_question(kontinue_ui::Question { title: question.title.into(), about: question.about.into(), action: question.action.into(), danger: question.danger, first: question.first.into() });
    let weak = window.as_weak();
    app.on_answer(move |how| {
        if let Some(window) = weak.upgrade() { window.global::<App>().set_question(Default::default()); }
        let then = ASKED.with_borrow_mut(Option::take);
        if let (Some(then), 1 | 2) = (then, how) { then(if how == 2 { Answer::First } else { Answer::Go }); }
    });
}

/// Web and mail addresses only: a reply can contain any link.
fn open_link(url: &str) {
    if ["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme)) {
        let url = url.to_string();
        std::thread::spawn(move || {
            if let Err(error) = engine::system::open(url) {
                tracing::warn!(%error, "could not open the browser");
            }
        });
    }
}

thread_local! {
    /// Runs while Personalization is being typed in; saves when it stops.
    static TYPING: slint::Timer = slint::Timer::default();
}

fn clipboard<T>(work: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> anyhow::Result<T> {
    // Kept for as long as the app runs: on Linux the text goes when this does.
    thread_local!(static CLIPBOARD: RefCell<Option<arboard::Clipboard>> = const { RefCell::new(None) });
    CLIPBOARD.with_borrow_mut(|clipboard| {
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new()?);
        }
        Ok(work(clipboard.as_mut().unwrap())?)
    })
}

fn copy(text: &str) -> anyhow::Result<()> {
    clipboard(|clipboard| clipboard.set_text(text))
}

/// Copied files or a copied picture. Text is left to the text field: copying
/// from a document often brings a picture of the same words along.
fn copied() -> Option<Command> {
    if let Some(files) = clipboard(|clipboard| clipboard.get().file_list()).ok().filter(|files| !files.is_empty()) {
        return Some(Command::Attach(files));
    }
    if clipboard(|clipboard| clipboard.get_text()).is_ok_and(|text| !text.is_empty()) {
        return None;
    }
    let picture = clipboard(|clipboard| clipboard.get_image()).ok()?;
    Some(Command::Paste(picture.width, picture.height, picture.bytes.into_owned()))
}

/// Connects the window's buttons to the core.
pub fn wire(window: &MainWindow, tell: UnboundedSender<Event>, tell_work: UnboundedSender<crate::work::Event>, web_url: &str) {
    let app = window.global::<App>();
    let theme = window.global::<Theme>();
    SHOWN.with_borrow_mut(|shown| {
        app.set_turns(shown.rows.clone().into());
        app.set_live(shown.live.clone().into());
        shown.dark = theme.get_dark();
    });
    app.set_version(env!("CARGO_PKG_VERSION").into());
    theme.set_mono(if cfg!(target_os = "macos") { "Menlo" } else if cfg!(windows) { "Consolas" } else { "monospace" }.into());
    let mode = engine::device::store().get(THEME).and_then(|mode| THEMES.iter().position(|one| *one == mode));
    theme.set_mode(mode.unwrap_or(0) as i32);
    theme.set_overlay(cfg!(target_os = "macos"));

    let send = move |command| {
        let _ = tell.send(Event::Do(command));
    };
    macro_rules! on {
        ($callback:ident, |$($given:ident),*| $command:expr) => {{
            let send = send.clone();
            app.$callback(move |$($given),*| send($command));
        }};
    }
    on!(on_sign_in, |new_account| Command::SignIn { new_account });
    on!(on_cancel_sign_in, | | Command::CancelSignIn);
    on!(on_sign_out, | | Command::SignOut);
    on!(on_open, |chat| Command::Open(chat.into()));
    on!(on_import, |link| Command::Import(link.into()));
    on!(on_fork, |message| Command::Fork(message.into()));
    on!(on_rewind, |message| Command::Rewind(message.into()));
    on!(on_star, |id| Command::Star(id.into()));
    on!(on_save_project, |id, name, about| Command::SaveProject { id: id.into(), name: name.into(), description: about.into() });
    on!(on_delete_project, |id| Command::DeleteProject(id.into()));
    on!(on_stop, | | Command::Stop);
    on!(on_detach, |at| Command::Detach(usize::try_from(at).unwrap_or(usize::MAX)));
    on!(on_archive, |chat, archived| Command::Archive { chat: chat.into(), archived });
    let picked = send.clone();
    app.on_attach(move || {
        let picked = picked.clone();
        let chosen = slint::spawn_local(async move {
            if let Some(files) = rfd::AsyncFileDialog::new().set_title("Attach files").pick_files().await {
                picked(Command::Attach(files.iter().map(|file| file.path().to_path_buf()).collect()));
            }
        });
        if let Err(error) = chosen {
            tracing::warn!(%error, "could not open the file dialog");
        }
    });
    on!(on_regenerate, | | Command::Regenerate);
    on!(on_edit, |message, text| Command::Edit { message: message.into(), text: text.into() });
    on!(on_show_earlier, | | Command::Earlier);
    on!(on_rename, |chat, title| Command::Rename { chat: chat.into(), title: title.into() });
    on!(on_pin, |chat, pinned| Command::Pin { chat: chat.into(), pinned });
    on!(on_delete, |chat| Command::Delete(chat.into()));
    on!(on_pick_model, |id| Command::PickModel(id.into()));
    on!(on_set_reasoning, |on| Command::Reasoning(on));
    on!(on_retry_models, | | Command::RetryModels);

    let weak = window.as_weak();
    let tell_new = send.clone();
    app.on_new_chat(move |project| {
        tell_new(Command::NewChat((!project.is_empty()).then(|| project.into())));
        if let Some(window) = weak.upgrade() {
            let app = window.global::<App>();
            app.set_focus_composer(app.get_focus_composer() + 1);
        }
    });
    let weak = window.as_weak();
    let sender = send.clone();
    app.on_send(move |text| {
        let Some(window) = weak.upgrade() else { return };
        let app = window.global::<App>();
        let text = match text.trim() {
            "" if app.get_files().row_count() == 0 => return,
            "" => "See the attached files.".into(),
            _ => text,
        };
        app.set_draft("".into());
        if app.get_research() {
            app.set_research(false);
            return sender(Command::Research(text.into()));
        }
        sender(Command::Send { text: text.into(), web: app.get_web() });
    });
    let weak = window.as_weak();
    app.on_open_link(move |url| if let Some(window) = weak.upgrade() { web::follow(&window, &url) });
    let web = web_url.to_string();
    app.on_open_web(move |path| open_link(&format!("{web}{path}")));
    let web = web_url.to_string();
    app.on_open_shared(move |chat| open_link(&format!("{web}/share/{chat}")));
    let weak = window.as_weak();
    let copy_or_say = move |text: &str| {
        if let (Err(error), Some(window)) = (copy(text), weak.upgrade()) {
            window.global::<App>().set_notice(format!("That couldn't be copied. {error}").into());
        }
    };
    let copy = copy_or_say.clone();
    app.on_copy(move |text| copy(&text));
    let (copy, web) = (copy_or_say.clone(), web_url.to_string());
    app.on_copy_link(move |chat| copy(&format!("{web}/share/{chat}")));
    app.on_copy_chat(move || copy_or_say(&SHOWN.with_borrow(|shown| lists::whole_chat(&shown.turns))));
    let paste = send.clone();
    app.on_paste(move || copied().map(&paste).is_some());
    let links = window.global::<kontinue_ui::Links>();
    links.on_any(|text| markdown::linked(&text));
    links.on_show(|text| styled(&markdown::plain(&text)));
    let (weak, save) = (window.as_weak(), send.clone());
    app.on_personal_typed(move || {
        let (weak, save) = (weak.clone(), save.clone());
        TYPING.with(|timer| {
            timer.start(slint::TimerMode::SingleShot, std::time::Duration::from_millis(700), move || {
                let Some(window) = weak.upgrade() else { return };
                let app = window.global::<App>();
                let style = STYLES.get(app.get_you_style() as usize).map_or("default", |(id, ..)| id);
                save(Command::SavePersonal(Personal { name: app.get_you_name().into(), about: app.get_you_about().into(), instructions: app.get_you_instructions().into(), style: style.into() }));
            })
        });
    });
    work::wire(window, tell_work.clone());
    snapshot::wire(window);
    shortcuts::wire(window, tell_work.clone());
    quick::wire(window);
    pick::wire(window);
    environments::wire(window, tell_work.clone());
    agents::wire(window);
    bots::wire(window, tell_work.clone());
    places::wire(window, tell_work.clone());
    lists::wire(window, send.clone());
    SHOWN.with_borrow_mut(|shown| shown.sidebar(&app));
    todo::wire(window, send.clone());
    motion::wire(window);
    github::wire(window, tell_work.clone());
    move_window(window, send, tell_work);
    let weak = window.as_weak();
    app.on_set_theme(move |mode| {
        engine::device::store().set(THEME, THEMES[mode.clamp(0, 2) as usize].into());
        if let Some(window) = weak.upgrade() {
            window.global::<Theme>().set_mode(mode);
        }
    });
    let weak = window.as_weak();
    app.on_dark_changed(move || {
        if let Some(window) = weak.upgrade() {
            let dark = window.global::<Theme>().get_dark();
            SHOWN.with_borrow_mut(|shown| shown.recolour(dark));
            work::recolour(&window);
        }
    });
}

/// The top of the window is ours, so moving and zooming it is too.
fn move_window(window: &MainWindow, send: impl Fn(Command) + 'static, tell_work: UnboundedSender<crate::work::Event>) {
    use slint::winit_030::WinitWindowAccessor;
    let app = window.global::<App>();
    let weak = window.as_weak();
    app.on_step({
        let weak = window.as_weak();
        move |back| {
            let weak = weak.clone();
            // After the key that asked for it has been dealt with.
            slint::Timer::single_shot(std::time::Duration::ZERO, move || if let Some(window) = weak.upgrade() {
                let text: slint::SharedString = if back { slint::platform::Key::Backtab } else { slint::platform::Key::Tab }.into();
                window.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: text.clone() });
                window.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text });
            });
        }
    });
    app.on_drag_window(move || {
        if let Some(window) = weak.upgrade().filter(|_| cfg!(target_os = "macos")) {
            window.window().with_winit_window(|window| window.drag_window());
        }
    });
    let weak = window.as_weak();
    app.on_zoom_window(move || {
        if let Some(window) = weak.upgrade().filter(|_| cfg!(target_os = "macos")) {
            window.window().set_maximized(!window.window().is_maximized());
        }
    });
    let weak = window.as_weak();
    window.window().on_winit_window_event(move |window, event| {
        use slint::winit_030::winit::event::WindowEvent;
        let Some(ours) = weak.upgrade() else { return slint::winit_030::EventResult::Propagate };
        let app = ours.global::<App>();
        if let WindowEvent::Focused(on) = event { places::focused(*on); }
        match event {
            WindowEvent::ModifiersChanged(now) => shortcuts::held(now.state()),
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => if shortcuts::pressed(&ours, event) { return slint::winit_030::EventResult::PreventDefault },
            // Another screen; our own zoom goes on top of its size.
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(true) => { let weak = weak.clone(); slint::Timer::single_shot(std::time::Duration::ZERO, move || if let Some(window) = weak.upgrade() { shortcuts::rescale(&window) }); }
            WindowEvent::Resized(_) => {
                let full = window.with_winit_window(|window| window.fullscreen().is_some()).unwrap_or_default();
                app.set_full_screen(full);
            }
            WindowEvent::HoveredFile(_) => app.set_dropping(true),
            WindowEvent::HoveredFileCancelled => app.set_dropping(false),
            WindowEvent::DroppedFile(file) => {
                app.set_dropping(false);
                if app.get_gate() != kontinue_ui::Gate::In {
                } else if app.get_page() == Page::Work {
                    work::attach(&ours, vec![file.clone()], |what| drop(tell_work.send(crate::work::Event::Do(what))));
                } else {
                    app.set_over(Over::None);
                    app.set_page(Page::Chat);
                    send(Command::Attach(vec![file.clone()]));
                }
            }
            _ => {}
        }
        slint::winit_030::EventResult::Propagate
    });
}
