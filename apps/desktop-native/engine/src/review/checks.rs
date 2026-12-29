// The project's own tools, for the changed files only. Each runs only when the
// project uses it and it is installed; nothing is downloaded and no code
// leaves the computer. What they report is certain, so it isn't argued about.

use super::diff::FileChange;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Serialize, Clone)]
pub struct Problem {
    pub tool: &'static str,
    pub file: String,
    pub line: u32,
    pub severity: &'static str,
    pub category: &'static str,
    pub title: String,
    pub rule: String,
}

#[derive(Debug, Serialize, Default)]
pub struct Checked {
    pub problems: Vec<Problem>,
    /// Tools that ran.
    pub ran: Vec<&'static str>,
    /// Tools that were meant to run and couldn't: "tsc: took too long".
    pub failed: Vec<String>,
}

fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, extension)| extension)
}
const SCRIPT: &[&str] = &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

/// The closest folder at or above `file` (inside the project) with one of `names`.
fn nearest(root: &Path, file: &str, names: &[&str]) -> Option<PathBuf> {
    let full = root.join(file);
    full.ancestors().skip(1).take_while(|dir| dir.starts_with(root)).find(|dir| names.iter().any(|name| dir.join(name).exists())).map(Path::to_path_buf)
}

/// A tool the project installed for itself. Monorepos keep it further up.
fn local(dir: &Path, name: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{name}.cmd") } else { name.to_string() };
    dir.ancestors().take(6).map(|dir| dir.join("node_modules/.bin").join(&name)).find(|path| path.exists())
}

async fn run(program: &Path, dir: &Path, args: &[String], input: Option<String>) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;
    let mut command = crate::system::async_command(program);
    command.current_dir(dir).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let work = async move {
        if let (Some(mut stdin), Some(text)) = (child.stdin.take(), input) {
            // A tool that stops reading early still has an answer.
            let _ = stdin.write_all(text.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    let output = tokio::time::timeout(PATIENCE, work).await.map_err(|_| "took too long".to_string())?.map_err(|error| error.to_string())?;
    // Linters exit with 1 when they find something; what they printed decides.
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    if text.trim().is_empty() && !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(error.lines().find(|line| !line.trim().is_empty()).unwrap_or("failed").trim().chars().take(160).collect());
    }
    Ok(text)
}

fn relative(root: &Path, dir: &Path, path: &str) -> String {
    let path = dir.join(path.trim_start_matches("./"));
    path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/")
}

/// Changed files by the folder their tool is set up in.
fn grouped(root: &Path, files: &[FileChange], extensions: &[&str], config: &[&str]) -> BTreeMap<PathBuf, Vec<String>> {
    let mut groups: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for file in files.iter().filter(|file| extensions.contains(&extension(&file.path)) && root.join(&file.path).is_file()) {
        if let Some(dir) = nearest(root, &file.path, config) {
            let full = root.join(&file.path);
            let inside = full.strip_prefix(&dir).unwrap_or(&full).to_string_lossy().into_owned();
            // Never read as an option.
            groups.entry(dir).or_default().push(format!("./{inside}"));
        }
    }
    groups
}

type Found = Result<Vec<Problem>, String>;

async fn tsc(root: &Path, files: &[FileChange]) -> Option<Found> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)\((\d+),\d+\): error (TS\d+): (.+)$").expect("valid pattern"));
    let mut found = Vec::new();
    let mut ran = false;
    for dir in grouped(root, files, &["ts", "tsx", "mts", "cts"], &["tsconfig.json"]).into_keys().take(4) {
        let Some(program) = local(&dir, "tsc") else { continue };
        ran = true;
        let args = ["--noEmit", "--pretty", "false", "-p", "."].map(String::from);
        match run(&program, &dir, &args, None).await {
            Ok(out) => found.extend(out.lines().filter_map(|line| {
                let hit = LINE.captures(line)?;
                Some(Problem { tool: "TypeScript", file: relative(root, &dir, &hit[1]), line: hit[2].parse().ok()?, severity: "high", category: "bug", title: hit[4].to_string(), rule: hit[3].to_string() })
            })),
            Err(error) => return Some(Err(error)),
        }
    }
    ran.then_some(Ok(found))
}

async fn eslint(root: &Path, files: &[FileChange]) -> Option<Found> {
    let config = ["eslint.config.js", "eslint.config.mjs", "eslint.config.cjs", "eslint.config.ts", ".eslintrc.json", ".eslintrc.js", ".eslintrc.cjs", ".eslintrc.yml", ".eslintrc"];
    let mut found = Vec::new();
    let mut ran = false;
    for (dir, paths) in grouped(root, files, SCRIPT, &config).into_iter().take(4) {
        let Some(program) = local(&dir, "eslint") else { continue };
        ran = true;
        let mut args = vec!["--format".to_string(), "json".to_string()];
        args.extend(paths);
        let out = match run(&program, &dir, &args, None).await {
            Ok(out) => out,
            Err(error) => return Some(Err(error)),
        };
        let Ok(Value::Array(reports)) = serde_json::from_str(&out) else { return Some(Err("answered with something other than a report".into())) };
        for report in &reports {
            for message in report["messages"].as_array().into_iter().flatten() {
                let error = message["severity"] == 2;
                found.push(Problem {
                    tool: "ESLint",
                    file: relative(root, &dir, report["filePath"].as_str().unwrap_or("")),
                    line: message["line"].as_u64().unwrap_or(1) as u32,
                    severity: if error { "medium" } else { "low" },
                    category: if error { "bug" } else { "quality" },
                    title: message["message"].as_str().unwrap_or("").to_string(),
                    rule: message["ruleId"].as_str().unwrap_or("").to_string(),
                });
            }
        }
    }
    ran.then_some(Ok(found))
}

async fn biome(root: &Path, files: &[FileChange]) -> Option<Found> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^::(error|warning|notice) title=([^,]*),file=([^,]*),line=(\d+).*?::(.*)$").expect("valid pattern"));
    let mut found = Vec::new();
    let mut ran = false;
    for (dir, paths) in grouped(root, files, SCRIPT, &["biome.json", "biome.jsonc"]).into_iter().take(4) {
        let Some(program) = local(&dir, "biome") else { continue };
        ran = true;
        let mut args = ["lint", "--reporter=github", "--no-errors-on-unmatched", "--max-diagnostics=200"].map(String::from).to_vec();
        args.extend(paths);
        match run(&program, &dir, &args, None).await {
            Ok(out) => found.extend(out.lines().filter_map(|line| {
                let hit = LINE.captures(line.trim())?;
                let error = &hit[1] == "error";
                Some(Problem {
                    tool: "Biome",
                    file: relative(root, &dir, &hit[3]),
                    line: hit[4].parse().ok()?,
                    severity: if error { "medium" } else { "low" },
                    category: if hit[2].contains("security") { "security" } else if error { "bug" } else { "quality" },
                    title: hit[5].replace("%0A", " ").replace("%25", "%"),
                    rule: hit[2].to_string(),
                })
            })),
            Err(error) => return Some(Err(error)),
        }
    }
    ran.then_some(Ok(found))
}

async fn ruff(root: &Path, files: &[FileChange]) -> Option<Found> {
    let paths: Vec<_> = files.iter().filter(|file| extension(&file.path) == "py" && root.join(&file.path).is_file()).map(|file| format!("./{}", file.path)).collect();
    if paths.is_empty() {
        return None;
    }
    let program = [".venv/bin/ruff", "venv/bin/ruff"].iter().map(|path| root.join(path)).find(|path| path.is_file()).or_else(|| crate::cli_agents::find_binary("ruff"))?;
    let mut args = ["check", "--output-format", "json", "--no-fix"].map(String::from).to_vec();
    args.extend(paths);
    Some(run(&program, root, &args, None).await.and_then(|out| {
        let Ok(Value::Array(list)) = serde_json::from_str(&out) else { return Err("answered with something other than a report".into()) };
        Ok(list
            .iter()
            .map(|item| {
                let rule = item["code"].as_str().unwrap_or("syntax").to_string();
                let serious = rule.starts_with('F') || rule.starts_with("E9") || rule == "syntax";
                Problem {
                    tool: "Ruff",
                    file: relative(root, root, item["filename"].as_str().unwrap_or("")),
                    line: item["location"]["row"].as_u64().unwrap_or(1) as u32,
                    severity: if serious { "medium" } else { "low" },
                    category: if rule.starts_with('S') && rule[1..].starts_with(|c: char| c.is_ascii_digit()) { "security" } else if serious { "bug" } else { "quality" },
                    title: item["message"].as_str().unwrap_or("").to_string(),
                    rule,
                }
            })
            .collect())
    }))
}

/// Only with rules kept in the project: Semgrep's own would be downloaded.
async fn semgrep(root: &Path, files: &[FileChange]) -> Option<Found> {
    let rules = [".semgrep.yml", ".semgrep.yaml", ".semgrep"].iter().find(|name| root.join(name).exists())?;
    let program = crate::cli_agents::find_binary("semgrep")?;
    let mut args = ["scan", "--json", "--metrics=off", "--disable-version-check", "--config", rules].map(String::from).to_vec();
    args.extend(files.iter().filter(|file| root.join(&file.path).is_file()).map(|file| format!("./{}", file.path)));
    Some(run(&program, root, &args, None).await.and_then(|out| {
        let report: Value = serde_json::from_str(&out).map_err(|_| "answered with something other than a report".to_string())?;
        Ok(report["results"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| Problem {
                tool: "Semgrep",
                file: relative(root, root, item["path"].as_str().unwrap_or("")),
                line: item["start"]["line"].as_u64().unwrap_or(1) as u32,
                severity: match item["extra"]["severity"].as_str() {
                    Some("ERROR" | "HIGH" | "CRITICAL") => "high",
                    Some("INFO" | "LOW") => "low",
                    _ => "medium",
                },
                category: "security",
                title: item["extra"]["message"].as_str().unwrap_or("").to_string(),
                rule: item["check_id"].as_str().unwrap_or("").to_string(),
            })
            .collect())
    }))
}

/// Keys whose shape alone gives them away. Always looked for, with or without Gitleaks.
fn secrets(files: &[FileChange]) -> Vec<Problem> {
    static SHAPES: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
        [
            ("An AWS access key", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
            ("A GitHub token", r"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{60,})\b"),
            ("An Anthropic API key", r"\bsk-ant-[A-Za-z0-9_-]{30,}"),
            ("An OpenAI API key", r"\bsk-(?:proj-)?[A-Za-z0-9_-]{40,}"),
            ("A live Stripe key", r"\b[rs]k_live_[A-Za-z0-9]{20,}"),
            ("A Slack token", r"\bxox[abprs]-[A-Za-z0-9-]{20,}"),
            ("A Google API key", r"\bAIza[0-9A-Za-z_-]{35}\b"),
            ("A private key", r"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----"),
        ]
        .map(|(name, shape)| (name, Regex::new(shape).expect("valid pattern")))
        .into()
    });
    let mut found = Vec::new();
    for file in files {
        for (line, text) in &file.added {
            if let Some((name, _)) = SHAPES.iter().find(|(_, shape)| shape.is_match(text)) {
                // Never the key itself: this text is shown, saved and sent to a model.
                found.push(Problem { tool: "Secrets", file: file.path.clone(), line: *line, severity: "critical", category: "security", title: format!("{name} is written into the code"), rule: "secret".into() });
            }
        }
    }
    found
}

async fn gitleaks(root: &Path, files: &[FileChange]) -> Option<Found> {
    let program = crate::cli_agents::find_binary("gitleaks")?;
    // One added line per input line, so its answer leads back to a place.
    let places: Vec<(&str, u32, &str)> = files.iter().flat_map(|file| file.added.iter().map(|(line, text)| (file.path.as_str(), *line, text.as_str()))).collect();
    let input = places.iter().map(|(.., text)| *text).collect::<Vec<_>>().join("\n");
    let args = ["stdin", "--no-banner", "--redact", "--exit-code", "0", "--report-format", "json", "--report-path", "-"].map(String::from);
    Some(run(&program, root, &args, Some(input)).await.and_then(|out| {
        let Ok(Value::Array(list)) = serde_json::from_str(out.trim()) else { return Err("answered with something other than a report".into()) };
        Ok(list
            .iter()
            .filter_map(|item| {
                // Counted from 0 when it reads a stream.
                let (file, line, _) = places.get(item["StartLine"].as_u64()? as usize)?;
                Some(Problem {
                    tool: "Gitleaks",
                    file: file.to_string(),
                    line: *line,
                    severity: "critical",
                    category: "security",
                    title: format!("{} is written into the code", item["Description"].as_str().unwrap_or("A secret")),
                    rule: item["RuleID"].as_str().unwrap_or("").to_string(),
                })
            })
            .collect())
    }))
}

/// `on_disk`: the files are what the diff leads to (not so for a pull request or an older commit).
pub async fn all(root: &Path, files: &[FileChange], on_disk: bool) -> Checked {
    let mut checked = Checked { problems: secrets(files), ran: vec!["Secrets"], failed: Vec::new() };
    let mut take = |name: &'static str, result: Option<Found>| match result {
        Some(Ok(problems)) => {
            checked.ran.push(name);
            checked.problems.extend(problems);
        }
        Some(Err(error)) => checked.failed.push(format!("{name}: {error}")),
        None => {}
    };
    if on_disk {
        let (types, lint, biome, python, rules, leaks) = tokio::join!(tsc(root, files), eslint(root, files), biome(root, files), ruff(root, files), semgrep(root, files), gitleaks(root, files));
        take("TypeScript", types);
        take("ESLint", lint);
        take("Biome", biome);
        take("Ruff", python);
        take("Semgrep", rules);
        take("Gitleaks", leaks);
    } else {
        take("Gitleaks", gitleaks(root, files).await);
    }
    // Only what this change wrote, and each place once per rule.
    let touched: BTreeMap<&str, BTreeSet<u32>> = files.iter().map(|file| (file.path.as_str(), file.touched())).collect();
    let mut seen = BTreeSet::new();
    checked.problems.retain(|problem| {
        let kind = if problem.severity == "critical" { "secret" } else { problem.rule.as_str() };
        touched.get(problem.file.as_str()).is_some_and(|lines| lines.contains(&problem.line)) && seen.insert((problem.file.clone(), problem.line, kind.to_string()))
    });
    checked
}
