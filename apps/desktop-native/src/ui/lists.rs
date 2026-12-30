// What the sidebar, the model picker and the search box list.

use slint::ComponentHandle;

use super::{App, ArchivedRow, Choice, Lab, MainWindow, ModelRow, Over, RowKind, SHOWN, Shown, SideRow, kept, model};
use crate::backend::Chat;
use crate::core::{Command, Models, Turn};
use crate::{shared_link, when};

/// Chats Recents shows at first, and how many more each time.
const RECENT: usize = 20;

const LABS: [(&str, &str); 12] = [
    ("kontinue", "Kontinue"),
    ("anthropic", "Anthropic"),
    ("openai", "OpenAI"),
    ("google", "Google"),
    ("xai", "xAI"),
    ("deepseek", "DeepSeek"),
    ("moonshotai", "Moonshot AI"),
    ("zai", "Z.ai"),
    ("alibaba", "Alibaba"),
    ("minimax", "MiniMax"),
    ("mistral", "Mistral"),
    ("perplexity", "Perplexity"),
];

/// "Claude Opus 4" is "Opus 4" beside the Claude mark.
pub fn short(name: &str) -> &str {
    name.strip_prefix("Claude ").filter(|rest| !rest.is_empty()).unwrap_or(name)
}

pub fn labs(models: &Models) -> Vec<Lab> {
    let mut found: Vec<(usize, &str)> = Vec::new();
    for one in &models.list.models {
        if !found.iter().any(|(_, id)| *id == one.provider) {
            found.push((LABS.iter().position(|(id, _)| *id == one.provider).unwrap_or(LABS.len()), &one.provider));
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(rank, id)| Lab { id: id.into(), name: LABS.get(rank).map_or(id, |(_, name)| name).into() }).collect()
}

/// Every word appears somewhere in the text.
fn has(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    words.to_lowercase().split_whitespace().all(|word| text.contains(word))
}

/// The conversation as Markdown, for pasting somewhere else.
pub fn whole_chat(turns: &[Turn]) -> String {
    turns.iter().map(|turn| format!("**{}**\n\n{}", if turn.yours { "You" } else { "Kontinue" }, turn.text)).collect::<Vec<_>>().join("\n\n---\n\n")
}

fn chat_row(chat: &Chat, inside: bool, now: f64) -> SideRow {
    SideRow { kind: RowKind::Chat, id: chat.id.as_str().into(), title: chat.title.as_str().into(), when: when::age(chat.active_at(), now).into(), pinned: chat.pinned(), inside, folded: false }
}

/// Pinned first, the last pinned on top; then the latest.
fn ordered<'a>(chats: impl Iterator<Item = &'a Chat>) -> Vec<&'a Chat> {
    let mut chats: Vec<_> = chats.filter(|chat| !chat.archived).collect();
    let pinned = |chat: &Chat| chat.pinned_at.unwrap_or(0.0);
    chats.sort_by(|a, b| pinned(b).total_cmp(&pinned(a)).then(b.active_at().total_cmp(&a.active_at())));
    chats
}

impl Shown {
    pub fn sidebar(&mut self, app: &App) {
        let now = when::now();
        let say = |title: &str, inside| SideRow { kind: RowKind::None, title: title.into(), inside, ..SideRow::default() };
        let mut rows = vec![SideRow { kind: RowKind::Projects, ..SideRow::default() }];
        if self.projects.is_empty() {
            rows.push(say("Group related chats in a project", false));
        }
        for project in &self.projects {
            let folded = self.folded.contains(&project.id);
            rows.push(SideRow { kind: RowKind::Project, id: project.id.as_str().into(), title: project.name.as_str().into(), folded, ..SideRow::default() });
            if folded {
                continue;
            }
            let inside = ordered(self.list.iter().filter(|chat| chat.project_id.as_ref() == Some(&project.id)));
            if inside.is_empty() {
                rows.push(say("No chats yet", true));
            }
            rows.extend(inside.into_iter().map(|chat| chat_row(chat, true, now)));
        }
        rows.push(SideRow { kind: RowKind::Recents, ..SideRow::default() });
        // One whose project isn't here (archived on the web) still has to be somewhere.
        let loose = ordered(self.list.iter().filter(|chat| !chat.project_id.as_ref().is_some_and(|id| self.projects.iter().any(|project| project.id == *id))));
        if loose.is_empty() {
            rows.push(say(if self.chats_loading { "Loading" } else { "Chats you start show up here" }, false));
        }
        let shown = RECENT + self.more;
        rows.extend(loose.iter().take(shown).map(|chat| chat_row(chat, false, now)));
        if loose.len() > shown {
            rows.push(SideRow { kind: RowKind::More, ..SideRow::default() });
        }
        app.set_rows(kept(app.get_rows(), rows));
        let archived = self.list.iter().filter(|chat| chat.archived);
        app.set_archived(model(archived.map(|chat| ArchivedRow { id: chat.id.as_str().into(), title: chat.title.as_str().into(), when: when::date(chat.active_at()).into() })));
    }

    /// `view` is "" for every model, "*" for the starred ones, or a lab.
    pub fn picker(&self, app: &App, view: &str, words: &str) {
        let searching = !words.trim().is_empty();
        app.set_models_search(searching);
        app.set_models_view(view.into());
        let mut rows = Vec::new();
        for lab in labs(&self.models) {
            let starred = |id: &String| self.models.starred.contains(id);
            let fits = |one: &&crate::models::Model| match view {
                _ if one.provider != lab.id.as_str() => false,
                _ if searching => has(&format!("{} {} {} {}", one.name, lab.name, one.provider, one.id), words),
                "" => true,
                "*" => starred(&one.id),
                only => one.provider == only,
            };
            let models: Vec<_> = self.models.list.models.iter().filter(fits).collect();
            // The rail already says whose they are when it shows one lab.
            if !models.is_empty() && (searching || matches!(view, "" | "*")) {
                rows.push(ModelRow { heading: lab.name.clone(), ..ModelRow::default() });
            }
            rows.extend(models.into_iter().map(|one| ModelRow {
                heading: "".into(),
                id: one.id.as_str().into(),
                name: short(&one.name).into(),
                provider: one.provider.as_str().into(),
                about: one.description.as_str().into(),
                included: one.included,
                starred: starred(&one.id),
            }));
        }
        app.set_models(model(rows));
    }
}

pub fn wire(window: &MainWindow, send: impl Fn(Command) + Clone + 'static) {
    let app = window.global::<App>();
    macro_rules! on {
        ($callback:ident, |$window:ident, $app:ident, $shown:ident $(, $given:ident)*| $body:block) => {{
            let weak = window.as_weak();
            app.$callback(move |$($given),*| {
                let Some($window) = weak.upgrade() else { return };
                let $app = $window.global::<App>();
                SHOWN.with_borrow_mut(|$shown| $body)
            });
        }};
    }
    on!(on_fold, |window, app, shown, project| {
        let project = project.to_string();
        if !shown.folded.remove(&project) {
            shown.folded.insert(project);
        }
        shown.sidebar(&app);
    });
    on!(on_show_more, |window, app, shown| {
        shown.more += RECENT;
        shown.sidebar(&app);
    });
    on!(on_show_models, |window, app, shown, view, words| { shown.picker(&app, &view, &words) });
    on!(on_import_typed, |window, app, shown, link| {
        let _ = &shown;
        let from = shared_link::check(&link).map(|url| shared_link::provider(&url)).unwrap_or_default();
        app.set_import_from(if from == "unknown" { "" } else { from }.into());
    });
    on!(on_edit_project, |window, app, shown, id| {
        let project = shown.projects.iter().find(|project| project.id == id.as_str()).cloned().unwrap_or_default();
        app.set_about_id(id);
        app.set_about_title(project.name.into());
        app.set_about_text(project.description.unwrap_or_default().into());
        app.set_over(Over::EditProject);
    });
    on!(on_list_projects, |window, app, shown, chat| {
        let current = shown.list.iter().find(|one| one.id == chat.as_str()).and_then(|chat| chat.project_id.clone()).unwrap_or_default();
        let row = |id: &str, label: &str| Choice { id: format!("project:{id}").into(), label: label.into(), chosen: id == current };
        app.set_choices(model(std::iter::once(row("", "No project")).chain(shown.projects.iter().map(|project| row(&project.id, &project.name)))));
    });
    let move_to = send.clone();
    let weak = window.as_weak();
    app.on_choose(move |id| {
        let Some(window) = weak.upgrade() else { return };
        let project = id.strip_prefix("project:").unwrap_or_default();
        move_to(Command::MoveChat { chat: window.global::<App>().get_about_id().into(), project: (!project.is_empty()).then(|| project.into()) });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_wants_every_word() {
        assert!(has("Chats Trip to Lisbon", "lisbon trip"));
        assert!(!has("Chats Trip to Lisbon", "lisbon food"));
    }

    #[test]
    fn pinned_chats_come_first_and_archived_ones_are_elsewhere() {
        let chat = |id: &str, pinned: f64, at: f64, archived| Chat { id: id.into(), title: id.into(), archived, pinned_at: Some(pinned), last_message_at: Some(at), project_id: None, updated_at: at, created_at: None, import_source: Default::default() };
        let list = [chat("old", 0.0, 1.0, false), chat("new", 0.0, 2.0, false), chat("gone", 0.0, 9.0, true), chat("pin", 5.0, 0.0, false)];
        assert_eq!(ordered(list.iter()).iter().map(|chat| chat.id.as_str()).collect::<Vec<_>>(), ["pin", "new", "old"]);
    }
}
