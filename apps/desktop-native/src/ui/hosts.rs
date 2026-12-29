// The tokens for GitLab and Bitbucket: asked for once, kept in the keychain by
// the engine, and never read back here.

use engine::git_hosts;
use kontinue_ui::Hosts;
use slint::ComponentHandle;

use super::settings::later;
use super::{App, MainWindow, Over};

/// "[[needs-token:gitlab:gitlab.com]] Add a token" → which one, where, and the words.
pub fn needs(problem: &str) -> Option<(&str, &str, &str)> {
    let (_, rest) = problem.split_once(git_hosts::NEEDS_TOKEN)?;
    let (which, words) = rest.split_once("]]")?;
    let (kind, host) = which.split_once(':')?;
    matches!(kind, "gitlab" | "bitbucket").then_some((kind, host, words.trim()))
}

/// Only a name of a computer: what someone pasted may be a whole address.
fn host_of(typed: &str) -> String {
    let bare = typed.trim().trim_start_matches("https://").trim_start_matches("http://");
    bare.split('/').next().unwrap_or_default().split(':').next().unwrap_or_default().to_lowercase()
}

pub fn open(window: &MainWindow, kind: &str, host: &str) {
    let ui = window.global::<Hosts>();
    (ui.set_kind(kind.into()), ui.set_address(host.into()), ui.set_saved(false), ui.set_busy(false), ui.set_problem("".into()));
    window.global::<App>().set_over(Over::HostToken);
    let host = host.to_string();
    later(window, async move { tokio::task::spawn_blocking(move || git_hosts::kode_git_host_token_status(host)).await.unwrap_or(false) }, |window, saved| window.global::<Hosts>().set_saved(saved));
}

fn set(window: &MainWindow, token: String) {
    let ui = window.global::<Hosts>();
    let (kind, host) = (ui.get_kind().to_string(), host_of(&ui.get_address()));
    if host.is_empty() { return ui.set_problem("Type the address of your GitLab, like gitlab.com.".into()) }
    let gone = token.is_empty();
    (ui.set_busy(true), ui.set_problem("".into()));
    later(window, async move { tokio::task::spawn_blocking(move || git_hosts::kode_git_host_token_set(host, kind, token)).await.unwrap_or_else(|_| Err("It wasn't saved.".into())) }, move |window, done| {
        let ui = window.global::<Hosts>();
        ui.set_busy(false);
        match done {
            Ok(()) => {
                window.global::<App>().set_over(Over::None);
                window.global::<App>().set_notice(if gone { "The token is removed." } else { "Saved in your keychain." }.into());
                window.global::<super::Work>().invoke_refresh(kontinue_ui::PanelTab::Pulls);
            }
            Err(problem) => ui.set_problem(problem.into()),
        }
    });
}

pub fn wire(window: &MainWindow) {
    let weak = window.as_weak();
    window.global::<kontinue_ui::Side>().on_add_token(move |which| if let (Some(window), Some((kind, host))) = (weak.upgrade(), which.split_once(':')) { open(&window, kind, host) });
    let ui = window.global::<Hosts>();
    let weak = window.as_weak();
    ui.on_save(move |email, token| {
        let Some(window) = weak.upgrade() else { return };
        let (email, token) = (email.trim(), token.trim());
        set(&window, if window.global::<Hosts>().get_kind() == "bitbucket" { format!("{email}:{token}") } else { token.into() });
    });
    let weak = window.as_weak();
    ui.on_remove(move || if let Some(window) = weak.upgrade() { set(&window, String::new()) });
    let weak = window.as_weak();
    ui.on_help(move || {
        let Some(window) = weak.upgrade() else { return };
        let ui = window.global::<Hosts>();
        let to = if ui.get_kind() == "bitbucket" { "https://support.atlassian.com/bitbucket-cloud/docs/create-an-api-token/".into() } else { format!("https://{}/-/user_settings/personal_access_tokens?name=Kontinue&scopes=api", Some(host_of(&ui.get_address())).filter(|host| !host.is_empty()).unwrap_or("gitlab.com".into())) };
        super::open_link(&to);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_which_token_is_missing() {
        assert_eq!(needs("[[needs-token:gitlab:git.shop.dev]] Add a token."), Some(("gitlab", "git.shop.dev", "Add a token.")));
        assert_eq!((needs("Not signed in."), needs("[[needs-token:other:x]] y")), (None, None));
        assert_eq!((host_of(" https://Git.Shop.dev:8443/group/x "), host_of("gitlab.com")), ("git.shop.dev".to_string(), "gitlab.com".to_string()));
    }
}
