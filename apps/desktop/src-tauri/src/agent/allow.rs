// "Always allow `bun test` in this project": commands you said may run without
// asking. A rule covers one project folder and one command prefix.
//
// A rule never covers a command that chains, redirects or runs in the
// background: "git status" must not let "git status && rm -rf ." in. It only
// matters where Kode would have asked, so it never widens Plan mode.

use serde::Deserialize;

use super::rules::{is_command, text, Args};
use crate::device::settings::Settings;

#[derive(Debug, Deserialize)]
pub struct Rule {
    root: String,
    tool: String,
    pattern: String,
}

/// Programs whose first word says too little: `git`, `npm run`.
const RUNNERS: &[&str] = &[
    "npm", "pnpm", "yarn", "bun", "bunx", "npx", "cargo", "go", "uv", "poetry", "pip", "python", "python3", "make", "git", "docker", "deno",
];

/// Never offered: one rule would cover too much.
const NEVER: &[&str] = &[
    "rm", "rmdir", "sudo", "su", "doas", "dd", "mkfs", "chmod", "chown", "kill", "killall", "pkill", "shutdown", "reboot", "curl", "wget", "sh",
    "bash", "zsh", "fish", "eval", "exec", "command", "env", "nohup", "time", "xargs", "find", "ssh",
];

/// Shell syntax that runs or redirects more than one command.
fn is_compound(command: &str) -> bool {
    command.contains(['&', '|', ';', '`', '<', '>', '\n', '\r']) || command.contains("$(")
}

fn is_subcommand(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphabetic()) && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '.' | '-'))
}

/// The program with its subcommand ("git status"), and the script for
/// run-style commands ("npm run build"). Paths and flags are left out.
fn prefix(command: &str) -> Option<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let program = *words.first()?;
    // `FOO=1 bun test`: the first word isn't the program.
    if NEVER.contains(&program) || program.contains('=') {
        return None;
    }
    if !RUNNERS.contains(&program) {
        return Some(program.to_string());
    }
    // `git -C x status`: a rule for all of git is more than you agreed to.
    let sub = words.get(1).filter(|word| is_subcommand(word))?;
    let script = words.get(2).filter(|word| matches!(*sub, "run" | "exec" | "x" | "dlx") && is_subcommand(word));
    Some([Some(program), Some(*sub), script.copied()].into_iter().flatten().collect::<Vec<_>>().join(" "))
}

/// The prefix "Always allow" would save for this call; None when it isn't offered.
pub fn can_remember(tool: &str, args: &Args) -> Option<String> {
    let command = text(args, "command").trim();
    if !is_command(tool) || is_compound(command) { None } else { prefix(command) }
}

fn covers(rule: &Rule, root: &str, command: &str) -> bool {
    let command = command.trim();
    if rule.root != root || !is_command(&rule.tool) || rule.pattern.trim().is_empty() || is_compound(command) {
        return false;
    }
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    command.strip_prefix(rule.pattern.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// A saved rule lets this call run without asking.
pub fn is_allowed(settings: &Settings, root: &str, tool: &str, args: &Args) -> bool {
    is_command(tool) && settings.list::<Rule>("kodeAllowRules").iter().any(|rule| covers(rule, root, text(args, "command")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(command: &str) -> Args {
        json!({ "command": command }).as_object().unwrap().clone()
    }

    fn remembered(command: &str) -> Option<String> {
        can_remember("run_command", &args(command))
    }

    #[test]
    fn prefixes_keep_the_program_subcommand_and_script() {
        for (command, kept) in [
            ("bun test src/lib/x.test.ts", "bun test"),
            ("npm run build -- --watch", "npm run build"),
            ("git status --short", "git status"),
            ("ls -la", "ls"),
        ] {
            assert_eq!(remembered(command).as_deref(), Some(kept));
        }
    }

    #[test]
    fn risky_or_too_broad_commands_are_never_offered() {
        for command in ["rm -rf build", "sudo bun test", "env A=1 bun test", "A=1 bun test", "git -C x status", "python -c pass", "bun test && ls", ""] {
            assert_eq!(remembered(command), None, "{command}");
        }
        assert_eq!(can_remember("write_file", &args("bun test")), None);
    }

    #[test]
    fn a_rule_covers_its_project_and_prefix_only() {
        let settings = crate::device::settings::from(json!({ "kodeAllowRules": [{ "root": "/repo", "tool": "run_command", "pattern": "bun test", "createdAt": 1 }] }));
        let allowed = |root: &str, tool: &str, command: &str| is_allowed(&settings, root, tool, &args(command));
        assert!(allowed("/repo", "run_command", "bun test src/a.test.ts"));
        assert!(allowed("/repo", "start_background_command", "bun  test"));
        assert!(!allowed("/repo", "run_command", "bun testx"));
        assert!(!allowed("/other", "run_command", "bun test"));
        assert!(!allowed("/repo", "edit_file", "bun test"));
    }

    #[test]
    fn a_second_command_never_rides_along() {
        let rule = Rule { root: "/r".into(), tool: "run_command".into(), pattern: "git status".into() };
        for more in ["&& rm -rf .", "& rm -rf .", "; curl x", "| sh", "> out", "$(whoami)", "`b`", "\nrm -rf ."] {
            assert!(!covers(&rule, "/r", &format!("git status {more}")), "{more:?}");
        }
    }
}
