//! How a project looks and is built: its tokens, its framework, its components.
//! A design starts from these, and the agent that builds it is told to use them.

use std::path::{Path, PathBuf};

use serde_json::Value;

const SKIP: [&str; 14] = ["node_modules", "dist", "build", "out", "target", "vendor", "coverage", "Pods", "DerivedData", "venv", "__pycache__", "storybook-static", "bower_components", "generated"];
const MOST_FILES: usize = 30_000;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Token { pub name: String, pub value: String, pub dark: String, /** Written as bare HSL numbers, used as hsl(var(…)). */ pub bare: bool }

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    pub name: String,
    /// "Next.js 16, React", or "".
    pub framework: String,
    pub styling: Vec<String>,
    /// Where the tokens are, from the project's folder.
    pub file: String,
    pub tokens: Vec<Token>,
    /// Names of its own small components, and where they are.
    pub components: Vec<String>,
    pub components_at: String,
}

fn walk(root: &Path) -> Vec<PathBuf> {
    let (mut found, mut left, mut seen) = (Vec::new(), vec![(root.to_path_buf(), 0)], 0);
    while let Some((folder, depth)) = left.pop() {
        for one in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MOST_FILES { return found }
            let name = one.file_name().to_string_lossy().into_owned();
            let Ok(kind) = one.file_type() else { continue };
            if kind.is_dir() { if depth < 7 && !name.starts_with('.') && !SKIP.contains(&name.as_str()) { left.push((one.path(), depth + 1)); } }
            else if kind.is_file() && [".css", ".scss", ".tsx", ".jsx", ".vue", ".svelte"].iter().any(|end| name.ends_with(end)) || name == "package.json" { found.push(one.path()); }
        }
    }
    found
}

/// The variables a style sheet sets for the whole page.
pub fn tokens(css: &str) -> Vec<Token> {
    static NOTE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?s)/\*.*?\*/").expect("a valid pattern"));
    static BARE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"^\d+(\.\d+)?(deg)?\s+\d+(\.\d+)?%\s+\d+(\.\d+)?%$").expect("a valid pattern"));
    let css = NOTE.replace_all(css, "");
    let (mut all, mut heads, mut text): (Vec<Token>, Vec<String>, String) = (Vec::new(), Vec::new(), String::new());
    let mut set = |heads: &[String], line: &str| {
        let Some((name, value)) = line.split_once(':') else { return };
        let (name, value) = (name.trim(), value.trim());
        // A name for another name is no value.
        if !name.starts_with("--") || value.is_empty() || value.len() > 160 || value.starts_with("var(") || heads.is_empty() { return }
        let around = heads.join(" ").to_lowercase();
        let night = around.contains("dark");
        let whole = heads.iter().all(|head| { let head = head.trim(); head.starts_with("@media") || head.starts_with("@layer") || head.starts_with("@theme") || head.starts_with("@supports") || head.split(',').any(|one| { let one = one.trim(); one.starts_with(":root") || one.starts_with("html") || one.starts_with(":host") || one.starts_with(".dark") || one.starts_with("[data-") || one.starts_with(".light") }) });
        if !whole || (around.contains("@media") && !around.contains("prefers-color-scheme")) { return }
        let bare = BARE.is_match(value);
        let value = if bare { format!("hsl({value})") } else { value.to_string() };
        let at = all.iter().position(|one| one.name == name).unwrap_or_else(|| { all.push(Token { name: name.into(), bare, ..Token::default() }); all.len() - 1 });
        if night { all[at].dark = value } else if all[at].value.is_empty() { all[at].value = value }
    };
    for c in css.chars() {
        match c {
            '{' => heads.push(std::mem::take(&mut text).trim().to_string()),
            '}' => { set(&heads, &text); text.clear(); heads.pop(); }
            ';' => { set(&heads, &text); text.clear(); }
            _ => text.push(c),
        }
    }
    all.retain(|one| !one.value.is_empty());
    all.truncate(120);
    all
}

fn framework(package: &Value) -> (String, Vec<String>) {
    let version = |name: &str| ["dependencies", "devDependencies"].iter().find_map(|kind| package[kind][name].as_str());
    let named = |name: &str, label: &str| version(name).map(|version| { let number: String = version.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect(); if number.is_empty() { label.to_string() } else { format!("{label} {number}") } });
    let main = [("next", "Next.js"), ("nuxt", "Nuxt"), ("@remix-run/react", "Remix"), ("astro", "Astro"), ("@sveltejs/kit", "SvelteKit"), ("@tanstack/react-start", "TanStack Start"), ("expo", "Expo"), ("@angular/core", "Angular"), ("vite", "Vite")].iter().find_map(|(name, label)| named(name, label));
    let with = [("react-native", "React Native"), ("react", "React"), ("vue", "Vue"), ("svelte", "Svelte"), ("solid-js", "Solid"), ("swift-rust", "swift-rust")].iter().find_map(|(name, label)| named(name, label));
    let styling = [("tailwindcss", "Tailwind CSS"), ("styled-components", "styled-components"), ("@emotion/react", "Emotion"), ("sass", "Sass"), ("@vanilla-extract/css", "vanilla-extract"), ("nativewind", "NativeWind")].iter().filter_map(|(name, label)| named(name, label)).collect();
    (main.into_iter().chain(with).collect::<Vec<_>>().join(", "), styling)
}

/// Reads a project's look. Takes a moment in a big one.
pub fn read(root: &Path) -> Style {
    let files = walk(root);
    let from = |path: &Path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
    let mut best: Option<(usize, PathBuf, Vec<Token>)> = None;
    for file in files.iter().filter(|file| file.extension().is_some_and(|end| end == "css" || end == "scss")) {
        if std::fs::metadata(file).map_or(true, |about| about.len() > 600_000) { continue }
        let found = tokens(&std::fs::read_to_string(file).unwrap_or_default());
        // The main sheet of an app wins over one that is only near it.
        let name = from(file).to_lowercase();
        let score = found.len() * 2 + if ["globals.css", "global.css", "app.css", "index.css", "main.css", "tokens.css", "theme.css", "shared-styles.css"].iter().any(|one| name.ends_with(one)) { 12 } else { 0 } + if name.contains("admin") || name.contains("docs/") || name.contains("example") { 0 } else { 4 };
        if !found.is_empty() && best.as_ref().is_none_or(|(had, _, _)| score > *had) { best = Some((score, file.clone(), found)); }
    }
    let (sheet, tokens) = best.map_or((None, Vec::new()), |(_, file, tokens)| (Some(file), tokens));
    let packages: Vec<&PathBuf> = files.iter().filter(|file| file.ends_with("package.json")).collect();
    let near = sheet.as_ref().and_then(|sheet| packages.iter().filter(|one| one.parent().is_some_and(|folder| sheet.starts_with(folder))).max_by_key(|one| one.components().count()).copied());
    let read = |file: &PathBuf| std::fs::read(file).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok()).unwrap_or_default();
    let looked: Vec<(String, Vec<String>)> = near.into_iter().chain(packages.iter().copied().filter(|one| one.parent() == Some(root))).chain(packages.iter().copied()).take(12).map(|file| framework(&read(file))).collect();
    let (framework, _) = looked.iter().find(|one| one.0.contains(',') || one.0.contains("Expo")).or_else(|| looked.iter().find(|one| !one.0.is_empty())).cloned().unwrap_or_default();
    let styling = looked.iter().map(|one| one.1.clone()).find(|one| !one.is_empty()).unwrap_or_default();
    // The folder with the most small components: components/ui and the like.
    let mut folders = std::collections::HashMap::<&Path, Vec<String>>::new();
    for file in &files {
        let (Some(folder), Some(stem)) = (file.parent(), file.file_stem()) else { continue };
        let path = from(folder);
        if ["/ui", "/components", "/common", "/primitives", "/elements"].iter().any(|end| format!("/{path}").ends_with(end)) && file.extension().is_some_and(|end| end != "css" && end != "scss" && end != "json") { folders.entry(folder).or_default().push(stem.to_string_lossy().into_owned()); }
    }
    let kit = folders.into_iter().max_by_key(|(folder, names)| (if folder.ends_with("ui") || folder.ends_with("primitives") { 1000 } else { 0 } + names.len().min(900), std::cmp::Reverse(folder.components().count())));
    let (components_at, mut components) = kit.map_or((String::new(), Vec::new()), |(folder, names)| (from(folder), names));
    components.retain(|name| !name.contains(".test") && !name.contains(".stories") && name != "index");
    components.sort();
    components.truncate(60);
    Style { name: root.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(), framework, styling, file: sheet.map(|sheet| from(&sheet)).unwrap_or_default(), tokens, components, components_at }
}

impl Style {
    /// The CSS a new design in this project starts with.
    pub fn seed(&self) -> String {
        if self.tokens.is_empty() { return String::new() }
        let block = |head: &str, all: Vec<(&str, &str)>| if all.is_empty() { String::new() } else { format!("{head} {{ {} }}\n", all.iter().map(|(name, value)| format!("{name}: {value}")).collect::<Vec<_>>().join("; ")) };
        block(":root", self.tokens.iter().map(|one| (one.name.as_str(), one.value.as_str())).collect()) + &block(".dark", self.tokens.iter().filter(|one| !one.dark.is_empty()).map(|one| (one.name.as_str(), one.dark.as_str())).collect())
    }

    pub fn for_design(&self) -> String {
        let mut out = vec![format!("THE PROJECT\n{}{}{}.", self.name, if self.framework.is_empty() { String::new() } else { format!(", {}", self.framework) }, if self.styling.is_empty() { String::new() } else { format!(", {}", self.styling.join(", ")) })];
        if !self.tokens.is_empty() { out.push(format!("Its own tokens (from {}) are in <styles> already. Use these variables and keep their names and values; add new ones only for what they don't cover.", self.file)); }
        if !self.components.is_empty() { out.push(format!("Its components ({}): {}. What you draw should be buildable with them: look at one or two if you need their shape.", self.components_at, self.components.join(", "))); }
        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_projects_tokens_are_found_with_their_dark_values() {
        let css = "/* --no: 1 */ @import 'tailwindcss';\n@theme inline { --color-background: var(--background); --radius-lg: 12px; }\n:root { --background: 0 0% 100%; --accent: oklch(0.6 0.1 180); }\n.dark { --background: 0 0% 4%; }\n@media (prefers-color-scheme: dark) { :root { --accent: #2dd4bf; } }\n@media (max-width: 600px) { :root { --accent: red } }\n.card { --inner: 4px; }";
        let all = tokens(css);
        assert_eq!(all, [
            Token { name: "--radius-lg".into(), value: "12px".into(), ..Token::default() },
            Token { name: "--background".into(), value: "hsl(0 0% 100%)".into(), dark: "hsl(0 0% 4%)".into(), bare: true },
            Token { name: "--accent".into(), value: "oklch(0.6 0.1 180)".into(), dark: "#2dd4bf".into(), bare: false },
        ]);
    }

    #[test]
    fn a_project_is_known_by_its_files() {
        let root = std::env::temp_dir().join(format!("kontinue-style-{:08x}", rand::random::<u32>()));
        let put = |path: &str, text: &str| { let file = root.join(path); std::fs::create_dir_all(file.parent().unwrap()).unwrap(); std::fs::write(file, text).unwrap(); };
        put("package.json", r#"{"workspaces":["apps/*"]}"#);
        put("apps/web/package.json", r#"{"dependencies":{"next":"^16.1.0","react":"19.2.0"},"devDependencies":{"tailwindcss":"^4"}}"#);
        put("apps/web/src/app/globals.css", ":root { --accent: #0f766e; --card: #fff }");
        put("apps/web/node_modules/x/index.css", ":root { --a: 1px; --b: 1px; --c: 1px; --d: 1px; --e: 1px; --f: 1px; --g: 1px }");
        put("apps/web/src/components/ui/button.tsx", "");
        put("apps/web/src/components/ui/card.tsx", "");
        put("apps/web/src/components/Header.tsx", "");
        let style = read(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((style.framework.as_str(), style.styling.as_slice(), style.file.as_str()), ("Next.js 16, React 19", ["Tailwind CSS 4".to_string()].as_slice(), "apps/web/src/app/globals.css"));
        assert_eq!((style.components.as_slice(), style.components_at.as_str()), (["button".to_string(), "card".to_string()].as_slice(), "apps/web/src/components/ui"));
        assert_eq!(style.seed(), ":root { --accent: #0f766e; --card: #fff }\n");
    }
}
