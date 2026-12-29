// What a commit or pull request says before you change it: from the diff,
// written by Kontinue's own small model, or from the names of the files.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Info { pub branch: Option<String>, pub default_branch: Option<String>, pub status: String, pub diff: String, pub commits: String }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft { pub branch: String, pub message: String, pub title: String, pub body: String }

pub const ASK: &str = "You write git metadata for a developer's change. Reply with only a JSON object:\n{\"branch\": \"kontinue/<2-5 word kebab-case summary>\", \"commitMessage\": \"<imperative subject, max 72 chars>\\n\\n<optional short body>\", \"title\": \"<pull request title, max 72 chars>\", \"body\": \"<pull request description in Markdown: a one-line summary, then a short bullet list of what changed>\"}\nDescribe what changed and why, from the diff. No marketing words, no emoji.";

/// Only what is staged, from `git status --short`.
pub fn staged(status: &str) -> String {
    status.lines().filter(|line| line.chars().next().is_some_and(|mark| !" ?!".contains(mark))).collect::<Vec<_>>().join("\n")
}

/// How many files have changes that aren't staged.
pub fn not_staged(status: &str) -> usize {
    status.lines().filter(|line| line.len() > 3 && line.as_bytes()[1] != b' ').count()
}

pub fn is_default(branch: Option<&str>, default: Option<&str>) -> bool {
    branch.is_none_or(|branch| branch.is_empty() || Some(branch) == default || branch == "main" || branch == "master")
}

pub fn branch_name(text: &str) -> String {
    let plain: String = text.to_lowercase().chars().filter(|c| !"'’".contains(*c)).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let words: Vec<&str> = plain.split('-').filter(|word| !word.is_empty()).take(6).collect();
    let slug: String = words.join("-").chars().take(48).collect();
    format!("kontinue/{}", if slug.is_empty() { "changes" } else { slug.trim_end_matches('-') })
}

fn files(status: &str) -> Vec<&str> {
    status.lines().filter_map(|line| line.get(3..)).map(|path| path.trim().split(" -> ").last().unwrap_or_default()).filter(|path| !path.is_empty()).collect()
}

/// Without a model: the thread's title, or the files.
pub fn plain(info: &Info, thread: &str) -> Draft {
    let files = files(&info.status);
    let subject = match (thread.trim(), files.as_slice()) {
        ("", [one]) => format!("Update {one}"),
        ("", many) => format!("Update {} files", many.len()),
        (title, _) => title.split_whitespace().collect::<Vec<_>>().join(" "),
    };
    let title = if subject.chars().count() > 72 { format!("{}…", subject.chars().take(69).collect::<String>().trim_end()) } else { subject };
    let list: Vec<String> = files.iter().take(20).map(|file| format!("- `{file}`")).collect();
    let more = if files.len() > 20 { format!("\n- …and {} more", files.len() - 20) } else { String::new() };
    let body = if !files.is_empty() { format!("## Changes\n\n{}{more}\n", list.join("\n")) } else if !info.commits.is_empty() { format!("## Commits\n\n{}", info.commits) } else { String::new() };
    Draft { branch: branch_name(if thread.trim().is_empty() { &title } else { thread }), message: title.clone(), title, body }
}

pub fn question(info: &Info, thread: &str) -> String {
    let or = |text: &str| if text.trim().is_empty() { "(none)".to_string() } else { text.to_string() };
    format!("{ASK}\n\nChat: {}\n\nFiles:\n{}\n\nCommits on this branch:\n{}\n\nDiff:\n{}", or(thread), or(&info.status), or(&info.commits), info.diff)
}

/// Reads the model's answer; what is missing or unusable stays as it was.
pub fn read(answer: &str, plain: Draft) -> Draft {
    let object = answer.find('{').zip(answer.rfind('}')).filter(|(start, end)| start < end).and_then(|(start, end)| serde_json::from_str::<Value>(&answer[start..=end]).ok());
    let Some(object) = object else { return plain };
    let text = |key: &str, otherwise: String| object[key].as_str().map(str::trim).filter(|text| !text.is_empty()).map_or(otherwise, str::to_string);
    let branch = text("branch", plain.branch.clone());
    let usable = !branch.starts_with('-') && branch.chars().all(|c| c.is_ascii_alphanumeric() || "_./-".contains(c));
    Draft {
        branch: if usable { branch } else { plain.branch },
        message: text("commitMessage", plain.message),
        title: text("title", plain.title).chars().take(120).collect(),
        body: text("body", plain.body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_without_a_model_says_what_changed() {
        let info = Info { status: " M src/cart.ts\nR  old.ts -> new.ts\n?? notes.md".into(), ..Info::default() };
        let draft = plain(&info, "");
        assert_eq!((draft.title.as_str(), draft.branch.as_str()), ("Update 3 files", "kontinue/update-3-files"));
        assert!(draft.body.contains("- `new.ts`") && !draft.body.contains("old.ts"));
        assert_eq!(plain(&info, "Fix the login redirect!").branch, "kontinue/fix-the-login-redirect");
        assert_eq!((staged(&info.status).as_str(), not_staged(&info.status)), ("R  old.ts -> new.ts", 2));
    }

    #[test]
    fn a_models_draft_can_only_give_a_safe_branch() {
        let plain = Draft { branch: "kontinue/a".into(), message: "m".into(), title: "t".into(), body: "b".into() };
        let draft = read("Sure: {\"branch\": \"--force x\", \"title\": \"Add totals\", \"commitMessage\": \"\"} ok", plain.clone());
        assert_eq!((draft.branch.as_str(), draft.title.as_str(), draft.message.as_str()), ("kontinue/a", "Add totals", "m"));
        assert_eq!(read("no json", plain.clone()), plain);
        assert!(is_default(Some("main"), None) && is_default(Some("trunk"), Some("trunk")) && !is_default(Some("fix"), Some("main")));
    }
}
