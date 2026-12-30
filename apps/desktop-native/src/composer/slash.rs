// `/` commands: the built-in ones, yours, those of plugins, and skills. One
// becomes a chip on the message, and turns into its full text for the model.

use serde_json::Value;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind { #[default] Command, Skill }

/// A line of the list, and what a chip is made of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry { pub kind: Kind, pub name: String, pub about: String, /** Where it is from: "you", "project", a plugin. */ pub tag: String }

/// Something that turns into a longer text: a command's, or a skill's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Guide { pub entry: Entry, pub body: String }

/// name, what it does, what the model is told.
const BUILT_IN: [(&str, &str, &str); 9] = [
    ("review", "Review code for bugs, correctness, and quality", "Review the relevant code carefully for bugs, correctness, edge cases, security issues, and maintainability. Report concrete problems with file/line references and suggest specific fixes, ordered by severity."),
    ("test", "Generate tests for the code", "Generate comprehensive tests for the code in question using the project's existing test framework. Cover the main paths, error handling, and edge cases."),
    ("explain", "Explain how the code works", "Explain how the relevant code works, clearly and concisely: its purpose, key data flow, and any non-obvious behavior or gotchas."),
    ("fix", "Find and fix a bug or error", "Diagnose and fix the bug or error described. First identify the root cause, then make the minimal change and verify it (add a regression test if practical)."),
    ("refactor", "Refactor without changing behavior", "Refactor the relevant code to be cleaner and more maintainable without changing its behavior. Prefer small, safe changes and explain the rationale."),
    ("commit", "Write a commit message for the current changes", "Inspect the current git changes (status and diff) and write a concise, conventional commit message describing them."),
    ("plan", "Investigate, then propose an implementation plan", "Investigate the current state of the code and propose a concrete implementation plan: numbered steps naming the files you'll touch and how you'll verify each step."),
    ("help", "Explain what Kode can do", "Briefly explain what you can help with in this project, and list the slash commands and installed skills that are available."),
    ("skills", "List the installed skills", "List the installed skills and summarize what each one is for."),
];

/// Commands from `kode_list_user_commands` and `plugin_list`, yours before a
/// plugin's and a project's before yours.
pub fn guides(yours: &Value, plugins: &Value) -> Vec<Guide> {
    let list = |all: &Value, tag: &str| -> Vec<Guide> {
        let said = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_string();
        all.as_array().into_iter().flatten().map(|one| Guide { entry: Entry { kind: Kind::Command, name: said(one, "name"), about: said(one, "description"), tag: tag.into() }, body: said(one, "body") }).collect()
    };
    let mut all = list(&yours["project"], "project");
    all.extend(list(&yours["user"], "you"));
    for plugin in plugins.as_array().into_iter().flatten().filter(|one| one["enabled"] == true) {
        all.extend(list(&plugin["commands"], plugin["name"].as_str().unwrap_or_default()));
    }
    all
}

pub fn skill(name: &str, about: &str, text: String, in_project: bool) -> Guide {
    Guide { entry: Entry { kind: Kind::Skill, name: name.into(), about: about.into(), tag: if in_project { "project" } else { "user" }.into() }, body: text }
}

/// "claude_work" → "switch-claude-work".
pub fn switch_name(account: &str) -> String {
    let mut name = String::from("switch-");
    for one in account.to_lowercase().chars() {
        match one {
            'a'..='z' | '0'..='9' | '-' => name.push(one),
            _ if name.ends_with('-') && name.len() > 7 => {}
            _ => name.push('-'),
        }
    }
    name
}

/// Everything `/` offers. `accounts` are those of agents with more than one:
/// id, label, and the agent's name.
pub fn entries(guides: &[Guide], accounts: &[(String, String, String)]) -> Vec<Entry> {
    let own = |name: &str, about: &str| Entry { name: name.into(), about: about.into(), ..Entry::default() };
    let mut all: Vec<Entry> = BUILT_IN.iter().map(|(name, about, _)| own(name, about)).collect();
    all.push(own("triage", "Something's broken? Diagnose and fix it with Claude Code or Codex"));
    all.push(own("switch", if accounts.is_empty() { "Switch accounts (add a second account in Settings, Agents)" } else { "Switch to the next account of this provider" }));
    all.extend(accounts.iter().map(|(id, label, agent)| own(&switch_name(id), &format!("Use the {label} account ({agent})"))));
    for guide in guides {
        if guide.entry.kind == Kind::Skill || !all.iter().any(|one| one.name == guide.entry.name) {
            all.push(guide.entry.clone());
        }
    }
    all
}

/// Those that fit what was typed after the `/`.
pub fn matching<'a>(all: &'a [Entry], words: &str) -> Vec<&'a Entry> {
    let words = words.to_lowercase();
    all.iter().filter(|one| one.name.to_lowercase().starts_with(&words) || one.about.to_lowercase().contains(&words)).collect()
}

/// "better-auth" → "Better Auth"; commands keep their name.
pub fn title(entry: &Entry) -> String {
    if entry.kind == Kind::Command { return entry.name.clone() }
    let words = entry.name.split(['-', '_', ' ']).filter(|word| !word.is_empty());
    words.map(|word| { let mut letters = word.chars(); letters.next().map(|one| one.to_uppercase().chain(letters).collect::<String>()).unwrap_or_default() }).collect::<Vec<_>>().join(" ")
}

/// The chips as they go in front of the message.
pub fn typed(chips: &[Entry], text: &str) -> String {
    let names = chips.iter().map(|chip| format!("/{}", chip.name)).chain((!text.trim().is_empty()).then(|| text.to_string()));
    names.collect::<Vec<_>>().join(" ")
}

/// A `/name` the message starts with, and what comes after it.
pub fn leading(text: &str) -> Option<(String, &str)> {
    let rest = text.strip_prefix('/')?;
    let end = rest.find(|one: char| !one.is_ascii_alphanumeric() && one != '-').unwrap_or(rest.len());
    // "/usr_x" is no name, and neither is "/-".
    let next = rest[end..].chars().next();
    if next.is_some_and(|one| one == '_') { return None }
    let name = rest[..end].trim_end_matches('-');
    (!name.is_empty()).then(|| (name.to_lowercase(), rest[name.len()..].trim()))
}

/// The message as the model gets it. A `/` nobody knows stays as it is.
pub fn expand(text: &str, guides: &[Guide]) -> String {
    let Some((name, rest)) = leading(text) else { return text.into() };
    let or = |other: &str| if rest.is_empty() { other.to_string() } else { rest.to_string() };
    if let Some((_, _, told)) = BUILT_IN.iter().find(|one| one.0 == name) {
        return format!("{told}\n\n{}", or("Apply this to the current task."));
    }
    let find = |kind: Kind| guides.iter().find(|guide| guide.entry.kind == kind && guide.entry.name.eq_ignore_ascii_case(&name));
    if let Some(command) = find(Kind::Command) {
        let body = command.body.trim();
        return if body.contains("$ARGUMENTS") { body.replace("$ARGUMENTS", rest) } else if rest.is_empty() { body.into() } else { format!("{body}\n\n{rest}") };
    }
    let Some(skill) = find(Kind::Skill) else { return text.into() };
    format!("Use the skill \"{}\" for this task and follow it over generic advice.\n\n{}\n\n---\n\n{}", skill.entry.name, skill.body, or("Apply this skill to the task at hand."))
}

pub fn triage(problem: &str, report: &str) -> String {
    let problem = Some(problem.trim()).filter(|said| !said.is_empty()).unwrap_or("Not described. Check the tools and project below for anything missing, outdated or failing.");
    format!("Something in this setup is broken. Find the cause and fix it.\n\nWhat's wrong: {problem}\n\n{}\n\nHow to work:\n\
        - Reproduce the problem first (run the failing command), then fix the cause, not the symptom.\n\
        - Prefer the project's own package manager and scripts.\n\
        - Ask before anything destructive: deleting files, resetting git, uninstalling tools, or changing global config.\n\
        - Never print secrets or environment variable values.\n\
        - Finish with what was wrong, what you changed, and how to check it's fixed.", report.trim())
}

/// Which account "/switch words" means: by id or label, exact, then its start,
/// then any part. No words go to the next one.
pub fn account<'a>(accounts: &'a [(String, String)], current: &str, words: &str) -> Option<&'a (String, String)> {
    let plain = |said: &str| said.to_lowercase().split(|one: char| !one.is_ascii_alphanumeric()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let words = plain(words);
    if words.is_empty() {
        let at = accounts.iter().position(|(id, _)| id == current).map_or(0, |at| at + 1);
        return accounts.get(at % accounts.len().max(1));
    }
    let by = |fits: &dyn Fn(&str) -> bool| accounts.iter().find(|(id, label)| fits(&plain(id)) || fits(&plain(label)));
    by(&|said| said == words).or_else(|| by(&|said| said.starts_with(&words))).or_else(|| by(&|said| said.contains(&words)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn known() -> Vec<Guide> {
        let yours = json!({ "project": [{ "name": "ship", "description": "Ship it", "body": "Ship $ARGUMENTS now." }], "user": [{ "name": "ship", "description": "Mine", "body": "x" }, { "name": "tidy", "description": "Tidy", "body": "Tidy up." }] });
        let plugins = json!([{ "name": "extra", "enabled": true, "commands": [{ "name": "review", "description": "Other", "body": "no" }, { "name": "lint", "description": "Lint", "body": "Lint." }] }, { "name": "off", "enabled": false, "commands": [{ "name": "never", "body": "" }] }]);
        let mut all = guides(&yours, &plugins);
        all.push(skill("better-auth", "Sign in", "# Skill: better-auth\n\nDo it well.".into(), false));
        all
    }

    #[test]
    fn a_built_in_name_wins_and_plugins_that_are_off_stay_out() {
        let all = entries(&known(), &[("claude_work".into(), "Work".into(), "Claude Code".into())]);
        let names: Vec<&str> = all.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names[9..], ["triage", "switch", "switch-claude-work", "ship", "tidy", "lint", "better-auth"]);
        assert_eq!(all.iter().filter(|one| one.name == "ship").map(|one| one.tag.as_str()).collect::<Vec<_>>(), ["project"]);
        assert_eq!(matching(&all, "re").iter().map(|one| one.name.as_str()).take(2).collect::<Vec<_>>(), ["review", "refactor"]);
        assert_eq!(title(all.last().unwrap()), "Better Auth");
    }

    #[test]
    fn commands_turn_into_what_they_say() {
        let known = known();
        assert!(expand("/review", &known).ends_with("ordered by severity.\n\nApply this to the current task."));
        assert_eq!(expand("/ship the cart", &known), "Ship the cart now.");
        assert_eq!(expand("/tidy src", &known), "Tidy up.\n\nsrc");
        assert!(expand("/better-auth add login", &known).ends_with("Do it well.\n\n---\n\nadd login"));
        assert_eq!(expand("/nobody knows", &known), "/nobody knows");
        assert_eq!(expand("see /review", &known), "see /review");
        assert_eq!(typed(&[Entry { name: "review".into(), ..Entry::default() }], " "), "/review");
    }

    #[test]
    fn an_account_is_found_by_part_of_its_name() {
        let accounts = [("claude".to_string(), "Personal".to_string()), ("claude_work".into(), "Work (Pro)".into())];
        assert_eq!(account(&accounts, "claude", "").unwrap().0, "claude_work");
        assert_eq!(account(&accounts, "claude_work", "").unwrap().0, "claude");
        assert_eq!(account(&accounts, "claude", "work").unwrap().0, "claude_work");
        assert_eq!(account(&accounts, "claude", "claude-work").unwrap().0, "claude_work");
        assert_eq!(account(&accounts, "claude", "nobody"), None);
    }
}
