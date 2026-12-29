// Skills for the agent: guides in SKILL.md folders, in the project or the home
// folder. The model sees one line for each and loads the full text when needed.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use tauri::AppHandle;

const PROJECT_DIRS: [&str; 3] = [".agents/skills", ".claude/skills", ".kode/skills"];

#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
    body: String,
    dir: String,
    pub in_project: bool,
}

#[cfg(feature = "native")]
pub fn read(text: &str) -> Option<(String, String, String)> {
    parse(text, "", false).map(|skill| (skill.name, skill.description, skill.body))
}

/// `name`, `description` and the text of a SKILL.md, or None if it isn't valid.
/// Reads the small part of YAML skills use, like packages/ai's skill schema.
fn parse(raw: &str, dir: &str, in_project: bool) -> Option<Skill> {
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)^---\r?\n(.*?)\r?\n---\r?\n?(.*)$").expect("valid pattern"));
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9-]*$").expect("valid pattern"));
    let found = FILE.captures(raw)?;
    let front = &found[1];
    let (name, description, body) = (field(front, "name")?, field(front, "description")?, found[2].trim());
    (NAME.is_match(&name) && !body.is_empty()).then(|| Skill {
        name,
        description,
        body: body.to_string(),
        dir: dir.to_string(),
        in_project,
    })
}

fn field(front: &str, key: &str) -> Option<String> {
    let mut lines = front.lines();
    let inline = lines.find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?.trim();
    let value = if matches!(inline, "" | "|" | ">") {
        // Written on the indented lines below the key.
        lines
            .take_while(|line| line.trim().is_empty() || line.starts_with(char::is_whitespace))
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"^["']|["']$"#).expect("valid pattern"));
        QUOTED.replace_all(inline, "").trim().to_string()
    };
    (!value.is_empty()).then_some(value)
}

/// Everything the agent may load. A project's skill wins over yours.
pub fn load(app: Option<&AppHandle>, root: Option<&str>, disabled: &[String]) -> Vec<Skill> {
    let mut skills = BTreeMap::new();
    let mine = app.and_then(|app| crate::kode_discover_user_skills(app.clone()).ok()).unwrap_or_default();
    for entry in mine {
        if let Some(skill) = parse(&entry.skill_md, &entry.dir, false) {
            skills.insert(skill.name.clone(), skill);
        }
    }
    for folder in root.map_or(&[][..], |_| &PROJECT_DIRS[..]) {
        let root = root.unwrap_or_default();
        let entries = crate::kode_list_dir(root.into(), folder.to_string(), None).unwrap_or_default();
        for entry in entries.into_iter().filter(|entry| entry.is_dir) {
            let raw = crate::kode_read_file(root.into(), format!("{}/SKILL.md", entry.path), None);
            if let Some(skill) = raw.ok().and_then(|raw| parse(&raw, &entry.path, true)) {
                skills.insert(skill.name.clone(), skill);
            }
        }
    }
    skills.into_values().filter(|skill| !disabled.contains(&skill.name)).collect()
}

pub fn find<'a>(skills: &'a [Skill], name: &str) -> Option<&'a Skill> {
    skills.iter().find(|skill| skill.name.eq_ignore_ascii_case(name.trim()))
}

impl Skill {
    pub fn render(&self) -> String {
        format!("# Skill: {}\n\n{}", self.name, self.body)
    }

    /// Paths of the files that come with it.
    pub fn files(&self, app: Option<&AppHandle>, root: Option<&str>) -> Vec<String> {
        if self.in_project {
            let mut out = Vec::new();
            walk(root.unwrap_or_default(), &self.dir, "", 0, &mut out);
            return out;
        }
        let files = app.and_then(|app| crate::kode_list_user_skill_files(app.clone(), self.dir.clone()).ok());
        files.unwrap_or_default().into_iter().filter(|file| !file.is_dir).map(|file| file.path).collect()
    }

    pub fn read(&self, app: Option<&AppHandle>, root: Option<&str>, path: &str) -> Result<String, String> {
        match (self.in_project, app, root) {
            (true, _, Some(root)) => {
                // Only this skill's own files.
                if path.split(['/', '\\']).any(|part| part == "..") {
                    return Err("Invalid relative path".into());
                }
                crate::kode_read_file(root.into(), format!("{}/{path}", self.dir), None)
            }
            (false, Some(app), _) => crate::kode_read_user_skill_file(app.clone(), self.dir.clone(), path.into()),
            _ => Err("No project root is open".into()),
        }
    }
}

fn walk(root: &str, dir: &str, rel: &str, depth: usize, out: &mut Vec<String>) {
    if depth > 4 || out.len() > 512 {
        return;
    }
    let target = if rel.is_empty() { dir.to_string() } else { format!("{dir}/{rel}") };
    for entry in crate::kode_list_dir(root.into(), target, None).unwrap_or_default() {
        if entry.name == "SKILL.md" {
            continue;
        }
        let path = if rel.is_empty() { entry.name } else { format!("{rel}/{}", entry.name) };
        if entry.is_dir {
            walk(root, dir, &path, depth + 1, out);
        } else {
            out.push(path);
        }
    }
}

/// What the project is built with, and one line for each skill.
pub fn context(root: Option<&str>, skills: &[Skill]) -> String {
    let mut out = String::new();
    if let Some(repo) = root.and_then(|root| crate::kode_repo_profile(root.into()).ok()) {
        let mut parts = Vec::new();
        parts.extend(repo.framework.map(|name| format!("framework: {name}")));
        parts.extend(repo.package_manager.map(|name| format!("package manager: {name}")));
        if !repo.tags.is_empty() {
            parts.push(format!("tech: {}", repo.tags.join(", ")));
        }
        if !parts.is_empty() {
            out = format!("\n\nPROJECT CONTEXT — {}. Prefer these conventions and the project's existing package manager.", parts.join("; "));
        }
    }
    if !skills.is_empty() {
        out.push_str("\n\nSKILLS — expert guides you can load with load_skill(name). Load the ones that fit the task before you start; skip the rest. Follow a loaded skill over generic advice.");
        for skill in skills {
            let scope = if skill.in_project { "project" } else { "user" };
            out.push_str(&format!("\n- {} ({scope}): {}", skill.name, skill.description));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_ways_skills_are_written() {
        let skill = parse("---\nname: web-design\ndescription: \"Good pages\"\nlicense: MIT\n---\n\n# Do it\n", "d", true).unwrap();
        assert_eq!((skill.name.as_str(), skill.description.as_str(), skill.body.as_str()), ("web-design", "Good pages", "# Do it"));
        let block = parse("---\r\nname: a\r\ndescription: >\r\n  One\r\n  two\r\nversion: 1\r\n---\r\nBody", "d", true).unwrap();
        assert_eq!(block.description, "One\ntwo");
        assert!(parse("---\nname: Not Kebab\ndescription: x\n---\nBody", "d", true).is_none());
        assert!(parse("---\nname: a\n---\nBody", "d", true).is_none());
        assert!(parse("no frontmatter", "d", true).is_none());
    }

    #[test]
    fn a_projects_skills_are_found_and_kept_to_their_folder() {
        let root = std::env::temp_dir().join(format!("kode-skills-{}", std::process::id()));
        let dir = root.join(".agents/skills/demo/references");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(root.join(".agents/skills/demo/SKILL.md"), "---\nname: demo\ndescription: A demo\n---\nBody").unwrap();
        std::fs::write(dir.join("a.md"), "ref").unwrap();
        std::fs::write(root.join("secret.txt"), "x").unwrap();
        let path = root.to_str();
        let skills = load(None, path, &[]);
        let skill = find(&skills, " DEMO ").unwrap();
        assert_eq!(skill.files(None, path), ["references/a.md"]);
        assert_eq!(skill.read(None, path, "references/a.md").unwrap(), "ref");
        assert!(skill.read(None, path, "../../../secret.txt").is_err());
        assert!(context(None, &skills).contains("- demo (project): A demo"));
        assert!(load(None, path, &["demo".into()]).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
