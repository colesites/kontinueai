use super::verify::{check, Claim};
use super::*;

pub struct Repo(std::path::PathBuf);
impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl Repo {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("kontinue-review-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let repo = Repo(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.write("src/pay.ts", "export function charge(amount: number) {\n  return amount;\n}\n");
        repo.write("src/cart.ts", "import { charge } from \"./pay\";\nexport const total = charge(1);\nconst recharge = 1;\n");
        repo.write("src/pay.test.ts", "test(\"pays\", () => {});\n");
        repo.write("AGENTS.md", "Amounts are in cents.\n");
        repo.write("CLAUDE.md", "Amounts are in cents.\n");
        repo.git(&["add", "."]);
        repo.commit("one");
        repo
    }
    pub fn root(&self) -> &str {
        self.0.to_str().unwrap()
    }
    pub fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    fn git(&self, args: &[&str]) {
        git(self.root(), &[&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"], args].concat()).unwrap();
    }
    fn commit(&self, message: &str) {
        self.git(&["commit", "-q", "-m", message]);
    }
    fn paths(&self, scope: Scope) -> Vec<String> {
        diff::parse(&collect(self.root(), &scope).unwrap().0).into_iter().map(|file| file.path).collect()
    }
}

#[test]
fn reads_each_scope() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "-b", "side"]);
    repo.write("committed.ts", "1\n");
    repo.git(&["add", "."]);
    repo.commit("two");
    repo.write("staged.ts", "1\n");
    repo.git(&["add", "."]);
    repo.write("src/pay.ts", "changed\n");
    repo.write("new file.ts", "1\n");
    assert_eq!(repo.paths(Scope::Staged), ["staged.ts"]);
    assert_eq!(repo.paths(Scope::Unstaged), ["src/pay.ts", "new file.ts"]);
    assert_eq!(repo.paths(Scope::Uncommitted).len(), 3);
    assert_eq!(repo.paths(Scope::Branch { base: None }).len(), 4);
    assert_eq!(repo.paths(Scope::Commit { sha: "HEAD".into() }), ["committed.ts"]);
    assert_eq!(repo.paths(Scope::Commit { sha: "HEAD~1".into() }).len(), 5);
    assert_eq!(repo.paths(Scope::File { path: "new file.ts".into() }), ["new file.ts"]);
    assert!(collect(repo.root(), &Scope::Branch { base: Some("nope".into()) }).is_err());
    assert!(collect(repo.root(), &Scope::Commit { sha: "--output=x".into() }).is_err());
}

#[test]
fn tells_the_reviewer_who_uses_what_changed() {
    let repo = Repo::new();
    repo.write("src/pay.ts", "export function charge(amount: number) {\n  return amount * 100;\n}\n");
    let packet = prepare(repo.root(), &Scope::Uncommitted, None).unwrap();
    let notes = &packet.files[0].notes;
    assert!(notes.contains("Used in, `charge`") && notes.contains("src/cart.ts:2: export const total = charge(1);"), "{notes}");
    assert!(!notes.contains("recharge"), "{notes}");
    assert!(notes.contains("Tests: src/pay.test.ts"), "{notes}");
    // The same instructions under two names are sent once.
    assert_eq!(packet.project.matches("Amounts are in cents.").count(), 1);
}

const DIFF: &str = "diff --git a/src/a.ts b/src/a.ts\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1,4 +1,4 @@ function pay() {\n const first = 1;\n--- a/removed text\n+const total = items.length - 1;\n const last = 3;\n }\n";

fn claim(file: &str, line: u32, evidence: &str) -> Claim {
    Claim { file: file.into(), line: Some(line), evidence: evidence.into() }
}

#[test]
fn keeps_only_findings_the_code_supports() {
    let files = diff::parse(DIFF);
    assert_eq!(files[0].removed, ["-- a/removed text"]);
    // The right place is found even when the line is off or the spacing differs.
    let good = check(&claim("./a.ts", 40, "+  const total  = items.length - 1;"), &files);
    assert!(good.ok && good.line == Some(2) && good.file == "src/a.ts", "{good:?}");
    assert!(!check(&claim("src/a.ts", 2, "const total = items.size;"), &files).ok);
    assert!(!check(&claim("src/a.ts", 2, "const total = items.length - 1;\nsomething(invented);"), &files).ok);
    assert!(!check(&claim("src/a.ts", 2, "}"), &files).ok);
    assert!(!check(&claim("src/b.ts", 2, "const total = items.length - 1;"), &files).ok);
    let removed = check(&claim("src/a.ts", 2, "a/removed text"), &files);
    assert!(removed.ok, "{removed:?}");
}

#[test]
fn replaces_only_what_is_there_once() {
    assert_eq!(swap("a\nb\nc\n", "b\n", "x\ny").unwrap(), "a\nx\ny\nc\n");
    assert_eq!(swap("a\r\nb\r\nc\r\n", "a\nb", "z\nb").unwrap(), "z\r\nb\r\nc\r\n");
    assert!(swap("a\na\n", "a", "b").is_err());
    assert!(swap("a\n", "q", "b").is_err());
    assert!(swap("a\n", "\n", "b").is_err());
}

#[test]
fn finds_a_key_and_never_repeats_it() {
    let key = format!("AKIA{}", "ABCDEFGHIJKLMNOP");
    let text = format!("diff --git a/x.ts b/x.ts\n--- a/x.ts\n+++ b/x.ts\n@@ -1 +1,2 @@\n ok\n+const k = \"{key}\";\n");
    let checked = tauri::async_runtime::block_on(checks::all(Path::new("/nonexistent"), &diff::parse(&text), false));
    assert_eq!(checked.problems.iter().filter(|p| p.line == 2).count(), 1);
    assert!(!serde_json::to_string(&checked).unwrap().contains(&key));
}

#[test]
fn what_nobody_wants_reported_reaches_the_next_review() {
    let repo = Repo::new();
    let told = || context::project(repo.root(), &[], "");
    assert!(!told().contains("Not wanted here"));
    learn(repo.root(), "src/pay.ts", "`charge` has no\n return type").unwrap();
    learn(repo.root(), "src/pay.ts", "`charge` has no return type").unwrap();
    let words = told();
    assert_eq!(words.matches("- `charge` has no return type (in src/pay.ts)").count(), 1);
    // Beside git's own files: nothing new to commit.
    assert!(repo.paths(Scope::Uncommitted).is_empty());
}
