// The specialist checklists a review can use, and which ones a change needs.
// Loading all of them every time costs tokens and spreads attention thin.

pub struct Skill {
    pub name: &'static str,
    pub text: &'static str,
}

macro_rules! skills {
    ($($name:literal),* $(,)?) => {
        pub const SKILLS: &[Skill] = &[$(Skill { name: $name, text: include_str!(concat!("skills/", $name, "/SKILL.md")) }),*];
    };
}
skills![
    "bug-detection",
    "security-audit",
    "database-review",
    "concurrency-review",
    "api-design",
    "performance-analysis",
    "accessibility-review",
    "test-coverage",
    "dependency-audit",
    "architecture-review",
    "code-quality",
    "documentation-review",
];
/// Beyond this a review stops being focused. The list above is in order of weight.
const MOST: usize = 6;

pub const ORCHESTRATOR: &str = include_str!("SKILL.md");

const LANGUAGES: &[(&[&str], &str)] = &[
    (&["ts", "tsx", "mts", "cts", "js", "jsx", "mjs"], "TypeScript and JavaScript: unhandled promises, `==` and truthiness on 0 and \"\", `as` and `any` hiding a mismatch, array methods that change in place, dates without a zone."),
    (&["tsx", "jsx"], "React: effect dependencies and cleanup, state set after unmount, keys made of indexes in lists that reorder, server and client components mixed up, hydration differences."),
    (&["rs"], "Rust: `unwrap` and slicing on data from outside, integer casts that cut off, locks held across `.await`, blocking calls in async code, soundness of every `unsafe` block."),
    (&["py"], "Python: mutable default arguments, bare `except`, blocking calls in async code, generators used twice."),
    (&["go"], "Go: ignored errors, goroutines that never end, nil maps, `defer` in loops, contexts not passed on."),
    (&["swift", "kt", "java"], "Mobile and JVM: work on the main thread, retain cycles and leaks, force unwraps and nullability."),
    (&["sql"], "SQL: locks taken by the statement, NULL in comparisons, indexes for new filters."),
    (&["sh", "bash", "zsh", "yml", "yaml"], "Scripts and CI: unquoted variables, failures that don't stop the script, secrets in logs, untrusted input in `run` steps."),
];

fn extension(path: &str) -> &str {
    path.rsplit('/').next().and_then(|name| name.rsplit_once('.')).map_or("", |(_, extension)| extension)
}

fn any(text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| text.contains(word))
}

fn is_doc(path: &str) -> bool {
    matches!(extension(path), "md" | "mdx" | "txt" | "rst")
}

/// `files`: each changed path with the lines it adds and removes.
pub fn choose(files: &[(String, String)]) -> Vec<&'static Skill> {
    let code: Vec<_> = files.iter().filter(|(path, _)| !is_doc(path)).collect();
    let paths = code.iter().map(|(path, _)| path.to_lowercase()).collect::<Vec<_>>().join("\n");
    let text = code.iter().map(|(_, text)| text.to_lowercase()).collect::<Vec<_>>().join("\n");
    let has = |extensions: &[&str]| code.iter().any(|(path, _)| extensions.contains(&extension(path)));
    let manifest = any(&paths, &["package.json", "cargo.toml", "requirements", "pyproject.toml", "go.mod", "gemfile"]);
    let only_tests = !code.is_empty() && code.iter().all(|(path, _)| super::context::is_test(path));
    let dirs: std::collections::BTreeSet<_> = code.iter().filter_map(|(path, _)| path.rsplit_once('/').map(|(dir, _)| dir)).collect();

    let wanted = |name: &str| match name {
        "bug-detection" | "code-quality" => !code.is_empty(),
        "security-audit" => {
            any(&paths, &["auth", "login", "session", "permission", "webhook", "billing", "payment", "crypto", "/api/", "middleware", ".env", ".github/workflows"])
                || any(&text, &["password", "secret", "token", "cookie", "innerhtml", "eval(", "exec(", "spawn(", "command::new", "child_process", "jwt", "authorization", "req.body", "request.json", "canonicalize", "unsafe "])
        }
        "database-review" => any(&paths, &["schema", "migration", "prisma", "drizzle", "convex/", ".sql", "models/"]) || any(&text, &["ctx.db", "select ", "insert into", ".transaction(", ".aggregate(", "findmany"]),
        "concurrency-review" => any(&text, &["mutex", "rwlock", "atomic", "thread", "tokio::spawn", "promise.all", "settimeout", "setinterval", "useref", "abortcontroller", "goroutine", "async_runtime", "asyncio", "lock("]),
        "api-design" => any(&paths, &["/api/", "route.", "controller", "http.", "openapi", ".proto", "graphql"]) || any(&text, &["#[tauri::command", "httpaction(", "export const post", "export async function post", "export async function get"]),
        "performance-analysis" => has(&["tsx", "jsx", "vue", "svelte", "sql"]) || any(&text, &[".collect()", "for (", "for await", "useeffect", "while ", ".map(", "cache"]),
        "accessibility-review" => has(&["tsx", "jsx", "vue", "svelte", "html"]) && any(&text, &["<button", "<input", "onclick", "<div", "role=", "aria-", "<dialog", "<img", "tabindex"]),
        "test-coverage" => !only_tests && code.iter().map(|(_, text)| text.lines().count()).sum::<usize>() > 25,
        "dependency-audit" => manifest,
        "architecture-review" => dirs.len() >= 6,
        "documentation-review" => files.iter().any(|(path, _)| is_doc(path)),
        _ => false,
    };
    SKILLS.iter().filter(|skill| wanted(skill.name)).take(MOST).collect()
}

/// The reviewer's instructions: how to work, the chosen checklists, and the
/// usual traps of the languages in the change.
pub fn instructions(chosen: &[&Skill], files: &[(String, String)]) -> String {
    let mut out = ORCHESTRATOR.trim().to_string();
    for skill in chosen {
        // Without the header: it is for choosing, not for the reviewer.
        let body = skill.text.splitn(3, "---").nth(2).unwrap_or(skill.text);
        out.push_str("\n\n");
        out.push_str(body.trim());
    }
    let notes: Vec<_> = LANGUAGES.iter().filter(|(extensions, _)| files.iter().any(|(path, _)| extensions.contains(&extension(path)))).map(|(_, note)| format!("- {note}")).collect();
    if !notes.is_empty() {
        out.push_str("\n\n# Usual traps in these languages\n\n");
        out.push_str(&notes.join("\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(path: &str, text: &str) -> Vec<&'static str> {
        choose(&[(path.into(), text.into())]).iter().map(|skill| skill.name).collect()
    }

    #[test]
    fn picks_what_the_change_needs() {
        let component = names("src/Card.tsx", "<button onClick={go}>\nuseEffect(() => {})");
        assert!(component.contains(&"accessibility-review") && component.contains(&"performance-analysis") && !component.contains(&"security-audit"));
        let auth = names("src/app/api/auth/route.ts", &"const token = await request.json();\n".repeat(30));
        for skill in ["bug-detection", "security-audit", "api-design", "test-coverage"] {
            assert!(auth.contains(&skill), "{skill}");
        }
        assert_eq!(names("README.md", "Run it"), ["documentation-review"]);
    }

    #[test]
    fn every_skill_has_its_parts() {
        for skill in SKILLS {
            assert!(skill.text.contains(&format!("name: {}\n", skill.name)));
            for part in ["description:", "## Checklist", "## Method", "## Findings"] {
                assert!(skill.text.contains(part), "{} lacks {part}", skill.name);
            }
        }
        let files = [("a.rs".to_string(), String::new())];
        let text = instructions(&choose(&files), &files);
        assert!(text.contains("Rust:") && !text.contains("name: bug-detection"));
    }
}
