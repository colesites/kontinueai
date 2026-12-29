// Plugins and skills other people share: what a GitHub repository holds, what
// skills.sh finds, and putting one on this computer.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use engine::plugins;
use futures_util::{StreamExt, stream};
use serde_json::Value;

/// Marketplaces that are always offered. Checked 2026-11-11.
pub const MARKETS: [(&str, &str); 6] = [
    ("anthropics/claude-plugins-official", "Claude official"),
    ("anthropics/knowledge-work-plugins", "Knowledge work"),
    ("anthropics/financial-services", "Financial services"),
    ("anthropics/claude-for-legal", "Legal"),
    ("anthropics/life-sciences", "Life sciences"),
    ("obra/superpowers-marketplace", "Superpowers"),
];
pub const REPOS: [&str; 8] = ["vercel-labs/agent-skills", "anthropics/skills", "supabase/agent-skills", "prisma/skills", "microsoft/azure-skills", "remotion-dev/skills", "expo/skills", "mattpocock/skills"];

/// The most skills read from one repository.
const MOST: usize = 60;
const AT_ONCE: usize = 8;
const PICTURES: [&str; 17] = ["png", "jpg", "jpeg", "gif", "ico", "webp", "woff", "woff2", "ttf", "otf", "mp3", "mp4", "zip", "gz", "pdf", "icns", "wasm"];
const SCRIPTS: [&str; 12] = ["sh", "bash", "zsh", "py", "js", "mjs", "cjs", "ts", "rb", "go", "ps1", "bat"];

fn text(value: &Value, key: &str) -> String { value[key].as_str().unwrap_or_default().to_string() }

// ── Plugins ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plugin { pub name: String, pub about: String, /** Its folder in the source, or none when it lives in another one. */ pub inside: Option<String>, pub remote: Option<String>, pub remote_path: Option<String> }

/// A source that was fetched, and the plugins in it.
#[derive(Clone, Debug, Default)]
pub struct Listing { pub source: String, pub staging: String, pub market: Option<String>, pub plugins: Vec<Plugin> }

/// One plugin of the catalogue: what it is, who makes it and how many have it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry { pub plugin: Plugin, pub title: String, pub maker: String, /** The GitHub account whose picture it wears. */ pub owner: String, pub group: &'static str, pub home: String, /** The marketplace it is in. */ pub market: String, pub installs: u64 }

impl Entry {
    pub fn key(&self) -> String { format!("{}|{}", self.market, self.plugin.name) }

    /// Where it is looked at: its own repository, or its marketplace's.
    pub fn repository(&self) -> String {
        let place = self.plugin.remote.as_deref().unwrap_or(&self.market);
        let base = if place.contains("://") { place.trim_end_matches(".git").to_string() } else { format!("https://github.com/{place}") };
        match self.plugin.remote_path.as_deref().or(self.plugin.inside.as_deref()).filter(|path| !path.is_empty()) {
            Some(path) if base.starts_with("https://github.com/") => format!("{base}/tree/HEAD/{path}"),
            _ => base,
        }
    }
}

/// What the catalogue is sorted into: id and name.
pub const GROUPS: [(&str, &str); 13] = [
    ("development", "Development"), ("productivity", "Productivity"), ("design", "Design"), ("database", "Databases"), ("deployment", "Deployment"), ("monitoring", "Monitoring"),
    ("security", "Security"), ("languages", "Languages"), ("automation", "Automation"), ("finance", "Finance"), ("legal", "Legal"), ("science", "Science"), ("more", "More"),
];

/// Plugins Anthropic keeps in its own repositories for other makers and languages.
const MADE_FOR: [(&str, &str); 27] = [
    ("apollo", "apolloio"), ("asana", "Asana"), ("clangd-lsp", "llvm"), ("cocounsel-legal", "thomsonreuters"), ("context7", "upstash"), ("csharp-lsp", "dotnet"), ("discord", "discord"),
    ("firebase", "firebase"), ("github", "github"), ("gitlab", "gitlabhq"), ("gopls-lsp", "golang"), ("jdtls-lsp", "openjdk"), ("kotlin-lsp", "Kotlin"), ("laravel-boost", "laravel"),
    ("linear", "linear"), ("lua-lsp", "LuaLS"), ("php-lsp", "php"), ("playwright", "microsoft"), ("pyright-lsp", "python"), ("ruby-lsp", "ruby"), ("rust-analyzer-lsp", "rust-lang"),
    ("slack-by-salesforce", "slackhq"), ("swift-lsp", "swiftlang"), ("telegram", "telegramdesktop"), ("terraform", "hashicorp"), ("typescript-lsp", "microsoft"), ("zoom-plugin", "zoom"),
];

/// The GitHub account in "owner/repo", a GitHub address or a "…#path=" reference.
fn owner_of(source: &str) -> &str {
    let base = source.split('#').next().unwrap_or_default().trim();
    let path = base.split_once("github.com").map_or(base, |(_, path)| path.trim_start_matches([':', '/']));
    let owner = path.split('/').next().unwrap_or_default();
    if path.contains('/') && !owner.contains([':', '.', '~', '\\']) { owner } else { "" }
}

/// Whose picture a plugin wears: its maker's, from where it is published.
pub fn wears(name: &str, source: &str) -> String {
    let owner = owner_of(source);
    if !owner.eq_ignore_ascii_case("anthropics") { return owner.into() }
    MADE_FOR.iter().find(|one| one.0 == name).map_or(owner, |one| one.1).into()
}

fn group_of(said: &str, name: &str, market: &str) -> &'static str {
    if name.ends_with("-lsp") { return "languages" }
    match market { "anthropics/financial-services" => return "finance", "anthropics/claude-for-legal" => return "legal", "anthropics/life-sciences" => return "science", _ => {} }
    let said = match said.to_lowercase().as_str() {
        "testing" | "migration" | "development" => "development",
        "" if market == "anthropics/knowledge-work-plugins" => "productivity",
        "" if market == "obra/superpowers-marketplace" => "development",
        other => return GROUPS.iter().find(|one| one.0 == other).map_or("more", |one| one.0),
    };
    said
}

/// "code-review" as "Code review", "github-mcp" as "GitHub MCP".
fn spoken(name: &str) -> String {
    const WHOLE: [&str; 18] = ["MCP", "API", "LSP", "AI", "SDK", "PR", "PRs", "UI", "UX", "CLI", "SQL", "AWS", "CRM", "SEO", "CI", "GitHub", "GitLab", "PostHog"];
    let words = name.split(['-', '_', ' ']).filter(|word| !word.is_empty()).enumerate().map(|(at, word)| {
        if let Some(known) = WHOLE.iter().find(|one| one.eq_ignore_ascii_case(word)) { return (*known).to_string() }
        let mut letters = word.chars();
        if at > 0 { word.to_string() } else { letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default() }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A marketplace's own list.
fn entries(market: &str, list: &Value) -> Vec<Entry> {
    let house = text(&list["owner"], "name");
    list["plugins"].as_array().into_iter().flatten().filter_map(|one| {
        let name = one["name"].as_str().filter(|name| !name.is_empty())?.to_string();
        let source = &one["source"];
        let (inside, remote) = match source {
            Value::String(path) => (Some(path.trim_start_matches("./").trim_end_matches('/').to_string()), None),
            _ => (None, Some(source["repo"].as_str().or(source["url"].as_str())?.to_string())),
        };
        let theirs = remote.as_deref().map(owner_of).filter(|owner| !owner.is_empty());
        let maker = one["author"]["name"].as_str().or(one["author"].as_str()).or(theirs).unwrap_or(&house).to_string();
        Some(Entry {
            title: one["displayName"].as_str().map_or_else(|| spoken(&name), str::to_string),
            owner: wears(&name, remote.as_deref().unwrap_or(market)),
            group: group_of(one["category"].as_str().unwrap_or_default(), &name, market),
            home: one["homepage"].as_str().filter(|home| home.starts_with("https://")).unwrap_or_default().into(),
            market: market.into(),
            installs: 0,
            maker,
            plugin: Plugin { about: text(one, "description"), inside, remote, remote_path: source["path"].as_str().map(str::to_string), name },
        })
    }).collect()
}

/// How long a list is good for.
const FRESH: std::time::Duration = std::time::Duration::from_secs(6 * 60 * 60);
const INSTALLS: &str = "https://raw.githubusercontent.com/anthropics/claude-plugins-official/refs/heads/stats/stats/plugin-installs.json";

/// A JSON file from the web, kept for some hours; an old one is better than none.
async fn kept(name: &str, url: &str, again: bool) -> Option<Value> {
    use tauri::Manager;
    let file = tauri::AppHandle::default().path().app_cache_dir().ok()?.join("markets").join(format!("{}.json", folder_name(name)));
    let saved = || std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let fresh = std::fs::metadata(&file).and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|old| old < FRESH));
    if fresh && !again && let Some(saved) = saved() { return Some(saved) }
    let came = crate::ui::pictures::bytes(url, 12_000_000).await.and_then(|bytes| Some((serde_json::from_slice::<Value>(&bytes).ok()?, bytes)));
    let Some((value, bytes)) = came else { return saved() };
    if let Some(folder) = file.parent() { let _ = std::fs::create_dir_all(folder); }
    let _ = std::fs::write(&file, bytes);
    Some(value)
}

/// What all marketplaces offer, read from their lists alone. Names those that
/// couldn't be reached. `again` asks even when the kept copy is fresh.
pub async fn catalogue(markets: Vec<String>, again: bool) -> (Vec<Entry>, Vec<String>) {
    let reading = stream::iter(markets).map(|market| async move {
        let list = match repo(&market) {
            Some(repo) => kept(&market, &format!("https://raw.githubusercontent.com/{repo}/HEAD/.claude-plugin/marketplace.json"), again).await,
            None => None,
        };
        let found = list.map(|list| entries(&market, &list)).unwrap_or_default();
        (market, found)
    }).buffered(AT_ONCE).collect::<Vec<_>>();
    let (lists, counts) = tokio::join!(reading, kept("installs", INSTALLS, again));
    let counts: HashMap<String, u64> = counts.iter().flat_map(|all| all["plugins"].as_array().into_iter().flatten()).filter_map(|one| Some((one["plugin"].as_str()?.to_string(), one["unique_installs"].as_u64()?))).collect();
    let (mut all, mut missing): (Vec<Entry>, Vec<String>) = Default::default();
    for (market, found) in lists {
        if found.is_empty() { missing.push(market); continue }
        for mut one in found {
            // The same plugin is often in two marketplaces: the first one keeps it.
            if all.iter().any(|two| two.plugin.name == one.plugin.name) { continue }
            one.installs = counts.get(&format!("{}@{}", one.plugin.name, one.market.rsplit('/').next().unwrap_or_default())).copied().unwrap_or_default();
            all.push(one);
        }
    }
    (all, missing)
}

/// The plugins at an address you typed: a marketplace's list when it has one,
/// else what its folder holds.
pub async fn typed(source: String) -> Result<Vec<Entry>, String> {
    if repo(&source).is_some() {
        let (found, _) = catalogue(vec![source.clone()], true).await;
        if !found.is_empty() { return Ok(found) }
    }
    let listing = open(source.clone()).await?;
    let made = listing.plugins.iter().map(|one| Entry {
        title: spoken(&one.name), maker: owner_of(&source).into(), owner: wears(&one.name, one.remote.as_deref().unwrap_or(&source)), group: "more", market: source.clone(), plugin: one.clone(), ..Entry::default()
    }).collect();
    forget(&listing);
    Ok(made)
}

/// "1.3M", "12.4k", "830"
pub fn many(count: u64) -> String {
    match count {
        1_000_000.. => format!("{:.1}M", count as f64 / 1e6).replace(".0M", "M"),
        1_000.. => format!("{:.1}k", count as f64 / 1e3).replace(".0k", "k"),
        _ => count.to_string(),
    }
}

/// A plugin that was fetched, not installed yet. Its copy goes with it.
#[derive(Debug)]
pub struct Looked { staging: String, inside: String, source: String, /** What it holds, as an installed one says it. */ pub holds: Value }

impl Drop for Looked {
    fn drop(&mut self) { let _ = plugins::plugin_discard_staging(std::mem::take(&mut self.staging)); }
}

pub async fn look_at(one: Entry) -> Result<Looked, String> {
    let (plugin, market) = (&one.plugin, one.market.as_str());
    let from = plugin.remote.as_deref().unwrap_or(market);
    let there = look_in(from, plugin.remote_path.clone()).await?;
    let mut looked = Looked { staging: there.staging.clone(), inside: String::new(), source: String::new(), holds: Value::Null };
    let named = there.plugins.iter().find(|two| two.name == plugin.name && two.inside.is_some()).or_else(|| there.plugins.iter().find(|two| two.inside.is_some()));
    (looked.inside, looked.source) = match (&plugin.inside, &plugin.remote_path) {
        (Some(inside), _) => (inside.clone(), format!("{market}#plugin={}", plugin.name)),
        (None, path) => (named.and_then(|two| two.inside.clone()).ok_or("There is no plugin at the place this one points to.")?, path.as_ref().map_or(from.to_string(), |path| format!("{from}#path={path}"))),
    };
    looked.holds = serde_json::to_value(plugins::plugin_peek(&looked.staging, &looked.inside)?).map_err(|error| error.to_string())?;
    Ok(looked)
}

/// Puts a plugin that was looked at on this computer.
pub fn put_looked(one: &Looked) -> Result<(), String> { plugins::plugin_install(one.staging.clone(), one.inside.clone(), one.source.clone()).map(drop) }

async fn look_in(source: &str, folder: Option<String>) -> Result<Listing, String> {
    let found = serde_json::to_value(plugins::plugin_inspect_source(source.into(), folder).await?).map_err(|error| error.to_string())?;
    let maybe = |one: &Value, key: &str| one[key].as_str().map(str::to_string);
    let all = found["plugins"].as_array().into_iter().flatten();
    Ok(Listing {
        source: source.into(),
        staging: text(&found, "stagingDir"),
        market: maybe(&found, "marketplace"),
        plugins: all.map(|one| Plugin { name: text(one, "name"), about: text(one, "description"), inside: maybe(one, "relPath"), remote: maybe(one, "remote"), remote_path: maybe(one, "remotePath") }).collect(),
    })
}

pub async fn open(source: String) -> Result<Listing, String> { look_in(source.trim(), None).await }

pub fn forget(listing: &Listing) { if !listing.staging.is_empty() { let _ = plugins::plugin_discard_staging(listing.staging.clone()); } }

/// Copies of marketplaces that were still being looked at when the app closed.
/// A day old, so that nothing another window is using goes.
pub fn tidy() {
    let Ok(folder) = plugins::plugins_dir().map(|folder| folder.join(".staging")) else { return };
    let old = crate::when::now() - 86_400_000.0;
    for one in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // Each is named after the moment it was made.
        if one.file_name().to_str().and_then(|name| name.parse::<f64>().ok()).is_some_and(|made| made < old) { let _ = std::fs::remove_dir_all(one.path()); }
    }
}

/// Puts one plugin of a source on this computer. `as_source` is what is
/// remembered, so that it can be updated from the same place.
async fn put(listing: &Listing, one: &Plugin, as_source: Option<String>) -> Result<(), String> {
    if let Some(inside) = &one.inside {
        let source = as_source.unwrap_or_else(|| if listing.market.is_some() { format!("{}#plugin={}", listing.source, one.name) } else { listing.source.clone() });
        return plugins::plugin_install(listing.staging.clone(), inside.clone(), source).map(drop);
    }
    let remote = one.remote.as_deref().ok_or("This plugin doesn't say where it lives.")?;
    let there = look_in(remote, one.remote_path.clone()).await?;
    let source = as_source.unwrap_or_else(|| one.remote_path.as_ref().map_or(remote.to_string(), |path| format!("{remote}#path={path}")));
    let done = match there.plugins.iter().find(|one| one.inside.is_some()) {
        Some(found) => plugins::plugin_install(there.staging.clone(), found.inside.clone().unwrap_or_default(), source).map(drop),
        None => Err("There is no plugin at the place this one points to.".into()),
    };
    forget(&there);
    done
}

/// "owner/repo#plugin=name" or "owner/repo#path=folder" in its parts.
fn place(source: &str) -> (&str, Option<&str>, Option<&str>) {
    let (base, rest) = source.split_once('#').unwrap_or((source, ""));
    (base, rest.strip_prefix("plugin="), rest.strip_prefix("path="))
}

/// Fetches an installed plugin again. It stays on or off as it was.
pub async fn update(name: String, source: String, on: bool, hooks: bool) -> Result<(), String> {
    let (base, named, folder) = place(&source);
    let listing = look_in(base, folder.map(str::to_string)).await?;
    let one = named.and_then(|named| listing.plugins.iter().find(|one| one.name == named)).or_else(|| listing.plugins.iter().find(|one| one.name == name)).or_else(|| listing.plugins.iter().find(|one| one.inside.is_some()));
    let done = match one {
        Some(one) => put(&listing, one, Some(source.clone())).await,
        None => Err("Its source no longer has this plugin.".into()),
    };
    forget(&listing);
    done?;
    if !on { plugins::plugin_set_enabled(name.clone(), false)?; }
    if hooks { plugins::plugin_install_deps(name.clone()).await?; plugins::plugin_set_hooks_allowed(name, true)?; }
    Ok(())
}

/// Each command a plugin's hooks would run: "PreToolUse  node check.js".
pub fn hooks(plugin: &Value) -> Vec<String> {
    let events = plugin["hooks"].as_object().into_iter().flatten();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    events.flat_map(|(event, groups)| list(groups).iter().flat_map(|group| list(&group["hooks"])).filter_map(|hook| Some(format!("{event}  {}", hook["command"].as_str()?))).collect::<Vec<_>>()).collect()
}

// ── Skills ──────────────────────────────────────────────────────────────────

/// A skill you can get. `key` is "owner/repo|folder", or "owner/repo?name" when
/// its folder isn't known yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer { pub key: String, pub name: String, pub about: String, pub from: String, pub detail: String }

#[derive(Clone, Debug, Default)]
pub struct Bundle { pub name: String, pub source: String, pub kind: &'static str, pub files: Vec<(String, String)> }

impl Bundle {
    /// Files in it that can be run.
    pub fn scripts(&self) -> Vec<&str> {
        self.files.iter().map(|one| one.0.as_str()).filter(|path| path.starts_with("scripts/") || path.rsplit_once('.').is_some_and(|(_, end)| SCRIPTS.contains(&end.to_lowercase().as_str()))).collect()
    }

    fn named(files: Vec<(String, String)>, otherwise: &str, source: String, kind: &'static str) -> Self {
        let name = files.iter().find(|one| one.0 == "SKILL.md").and_then(|one| engine::api::skill(&one.1)).map_or_else(|| otherwise.to_string(), |one| one.0);
        Self { name, source, kind, files }
    }
}

/// "owner/repo" from that, a longer path, or a GitHub address.
pub fn repo(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("github.com/");
    let mut parts = typed.split('/').filter(|part| !part.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?.trim_end_matches(".git"));
    let fine = |part: &str| !part.is_empty() && !part.starts_with('.') && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    // "example.com/thing" is a web site, not an owner.
    (fine(owner) && fine(name) && !owner.contains('.')).then(|| format!("{owner}/{name}"))
}

type Tree = Arc<(String, Vec<String>)>;
/// The branch and the files of repositories looked at since the app opened.
static TREES: LazyLock<Mutex<HashMap<String, Tree>>> = LazyLock::new(Default::default);

async fn json(address: String) -> Result<Value, String> { serde_json::from_str(&engine::api::fetch_text(address).await?).map_err(|error| error.to_string()) }

/// What GitHub's own words for "too often" and "not there" mean here.
fn plainly(error: String, repo: &str) -> String {
    if error.contains("403") || error.contains("429") { return "GitHub lets this computer ask 60 times an hour, and that is used up. Try again later.".into() }
    if error.contains("404") { return format!("There is no public repository {repo}.") }
    format!("Couldn't reach GitHub. {error}")
}

async fn tree(repo: &str) -> Result<Tree, String> {
    let key = repo.to_lowercase();
    if let Some(known) = TREES.lock().unwrap().get(&key).cloned() { return Ok(known) }
    let about = json(format!("https://api.github.com/repos/{repo}")).await.map_err(|error| plainly(error, repo))?;
    let branch = about["default_branch"].as_str().unwrap_or("main").to_string();
    let all = json(format!("https://api.github.com/repos/{repo}/git/trees/{branch}?recursive=1")).await.map_err(|error| plainly(error, repo))?;
    let files = all["tree"].as_array().into_iter().flatten().filter(|one| one["type"] == "blob").filter_map(|one| one["path"].as_str().map(str::to_string)).collect();
    let found = Arc::new((branch, files));
    TREES.lock().unwrap().insert(key, found.clone());
    Ok(found)
}

pub fn look_again() { TREES.lock().unwrap().clear(); }

/// Folders with a SKILL.md; "" is the repository itself.
fn folders(files: &[String]) -> Vec<String> { files.iter().filter_map(|path| if path == "SKILL.md" { Some(String::new()) } else { path.strip_suffix("/SKILL.md").map(str::to_string) }).collect() }

fn last(folder: &str) -> &str { folder.rsplit('/').next().unwrap_or(folder) }

fn raw(repo: &str, branch: &str, folder: &str, file: &str) -> String {
    let path = if folder.is_empty() { file.to_string() } else { format!("{folder}/{file}") };
    let path = path.replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('?', "%3F");
    format!("https://raw.githubusercontent.com/{repo}/{branch}/{path}")
}

pub async fn listed(repo: String) -> Result<Vec<Offer>, String> {
    let tree = tree(&repo).await?;
    let read = folders(&tree.1).into_iter().take(MOST).map(|folder| {
        let (repo, address) = (repo.clone(), raw(&repo, &tree.0, &folder, "SKILL.md"));
        async move {
            let known = engine::api::fetch_text(address).await.ok().and_then(|text| engine::api::skill(&text));
            let (name, about) = known.map_or_else(|| (if folder.is_empty() { last(&repo) } else { last(&folder) }.to_string(), String::new()), |one| (one.0, one.1));
            Offer { key: format!("{repo}|{folder}"), name, about, from: repo, detail: String::new() }
        }
    });
    Ok(stream::iter(read).buffered(AT_ONCE).collect().await)
}

/// What skills.sh finds, only what is on GitHub.
pub async fn search(words: String) -> Result<Vec<Offer>, String> {
    let address = url::Url::parse_with_params("https://skills.sh/api/search", [("q", words.as_str()), ("limit", "40")]).map_err(|error| error.to_string())?;
    let found = json(address.into()).await.map_err(|error| format!("Couldn't search skills.sh. {error}"))?;
    Ok(results(&found))
}

fn results(found: &Value) -> Vec<Offer> {
    found["skills"].as_array().into_iter().flatten().filter_map(|one| {
        let (from, id) = (repo(one["source"].as_str()?)?, one["skillId"].as_str().filter(|id| !id.is_empty())?);
        let installs = one["installs"].as_u64().unwrap_or_default();
        let detail = match installs { 0 => String::new(), 1 => "1 install".into(), 1000.. => format!("{:.1}k installs", installs as f64 / 1000.0), many => format!("{many} installs") };
        Some(Offer { key: format!("{from}?{id}"), name: one["name"].as_str().unwrap_or(id).into(), about: String::new(), from, detail })
    }).collect()
}

/// The folder of a skill known by its name: the one called that, else the one
/// whose SKILL.md says so.
async fn folder_of(repo: &str, tree: &Tree, id: &str) -> Result<String, String> {
    let mut all = folders(&tree.1);
    if let Some(found) = all.iter().find(|folder| last(folder) == id) { return Ok(found.clone()) }
    if all.len() == 1 { return Ok(all.remove(0)) }
    let lower = id.to_lowercase();
    let words: Vec<&str> = lower.split(['-', '_']).collect();
    all.sort_by_key(|folder| { let name = last(folder).to_lowercase(); std::cmp::Reverse(words.iter().filter(|word| name.contains(**word)).count()) });
    let mut names = stream::iter(all.into_iter().map(|folder| {
        let address = raw(repo, &tree.0, &folder, "SKILL.md");
        async move { (engine::api::fetch_text(address).await.ok().and_then(|text| engine::api::skill(&text)).map(|one| one.0), folder) }
    })).buffered(AT_ONCE);
    while let Some((name, folder)) = names.next().await { if name.as_deref() == Some(id) { return Ok(folder) } }
    Err(format!("Couldn't find the {id} skill in {repo}."))
}

/// Gets every text file of a skill, without installing it.
pub async fn fetch(key: String) -> Result<Bundle, String> {
    let (repo, folder) = match (key.split_once('|'), key.split_once('?')) {
        (Some((repo, folder)), _) => (repo.to_string(), folder.to_string()),
        (None, Some((repo, id))) => { let found = tree(repo).await?; (repo.to_string(), folder_of(repo, &found, id).await?) }
        _ => return Err("That isn't a skill.".into()),
    };
    let tree = tree(&repo).await?;
    let start = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let wanted: Vec<String> = tree.1.iter().filter_map(|path| path.strip_prefix(&start)).filter(|path| !path.is_empty() && !path.rsplit_once('.').is_some_and(|(_, end)| PICTURES.contains(&end.to_lowercase().as_str()))).map(str::to_string).collect();
    if wanted.len() > 512 { return Err(format!("This skill has {} files, which is more than one should have.", wanted.len())) }
    let (branch, repo_name) = (tree.0.clone(), repo.clone());
    let read = wanted.into_iter().map(|path| { let address = raw(&repo_name, &branch, &folder, &path); async move { engine::api::fetch_text(address).await.map(|text| (path, text)) } });
    // Half a skill is worse than none.
    let files = stream::iter(read).buffered(AT_ONCE).collect::<Vec<_>>().await.into_iter().collect::<Result<Vec<_>, _>>().map_err(|error| plainly(error, &repo))?;
    Ok(Bundle::named(files, if folder.is_empty() { last(&repo) } else { last(&folder) }, repo.clone(), "github"))
}

/// A skill in a folder or a ZIP file on this computer.
pub fn from_disk(path: &std::path::Path) -> Result<Bundle, String> {
    let files = engine::api::skill_files(path.to_string_lossy().into_owned())?;
    let kind = if path.is_file() { "zip" } else { "local" };
    let name = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Bundle::named(files, &name, path.to_string_lossy().into_owned(), kind))
}

/// A folder's name from what was typed: "Release notes" is "release-notes".
pub fn folder_name(typed: &str) -> String {
    let mapped: String = typed.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    mapped.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_repository_from_what_you_type() {
        for typed in ["vercel-labs/agent-skills", " https://github.com/vercel-labs/agent-skills ", "github.com/vercel-labs/agent-skills.git", "vercel-labs/agent-skills/skills/react"] {
            assert_eq!(repo(typed).as_deref(), Some("vercel-labs/agent-skills"), "{typed}");
        }
        for typed in ["", "react", "example.com/skills", "../secrets", "a b/c"] { assert_eq!(repo(typed), None, "{typed}"); }
    }

    #[test]
    fn a_marketplace_is_read_from_its_list() {
        let list = json!({ "owner": { "name": "Anthropic" }, "plugins": [
            { "name": "stripe", "displayName": "Stripe", "description": "Payments", "category": "development", "author": { "name": "Stripe" }, "homepage": "https://stripe.com", "source": { "source": "git-subdir", "url": "https://github.com/stripe/ai.git", "path": "plugins/stripe" } },
            { "name": "pyright-lsp", "source": "./plugins/pyright-lsp" }, { "name": "lost", "source": {} }, { "source": "./x" },
        ] });
        let all = entries("anthropics/claude-plugins-official", &list);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].title.as_str(), all[0].owner.as_str(), all[0].group, all[0].repository().as_str()), ("Stripe", "stripe", "development", "https://github.com/stripe/ai/tree/HEAD/plugins/stripe"));
        assert_eq!((all[1].title.as_str(), all[1].owner.as_str(), all[1].group, all[1].maker.as_str()), ("Pyright LSP", "python", "languages", "Anthropic"));
        assert_eq!(all[1].repository(), "https://github.com/anthropics/claude-plugins-official/tree/HEAD/plugins/pyright-lsp");
        assert_eq!([many(830), many(12_400), many(1_324_406)], ["830", "12.4k", "1.3M"]);
        assert_eq!([owner_of("git@github.com:a/b.git"), owner_of("a/b#path=c"), owner_of("~/tools/x"), owner_of("https://gitlab.com/a/b")], ["a", "a", "", ""]);
    }

    #[test]
    fn where_a_plugin_came_from() {
        assert_eq!(place("a/b"), ("a/b", None, None));
        assert_eq!(place("a/b#plugin=lint"), ("a/b", Some("lint"), None));
        assert_eq!(place("a/b#path=tools/lint"), ("a/b", None, Some("tools/lint")));
    }

    #[test]
    fn hooks_say_what_they_run() {
        let plugin = json!({ "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "node check.js" }, { "type": "prompt" }] }] } });
        assert_eq!(hooks(&plugin), ["PreToolUse  node check.js"]);
        assert!(hooks(&json!({ "hooks": null })).is_empty());
    }

    #[test]
    fn finds_skills_and_what_can_run_in_them() {
        assert_eq!(folders(&["README.md".into(), "SKILL.md".into(), "skills/pdf/SKILL.md".into(), "skills/pdf/a.py".into()]), ["", "skills/pdf"]);
        let bundle = Bundle::named(vec![("SKILL.md".into(), "---\nname: pdf\ndescription: Reads PDFs\n---\nDo it.".into()), ("tools/a.PY".into(), String::new()), ("notes.md".into(), String::new())], "folder", String::new(), "local");
        assert_eq!((bundle.name.as_str(), bundle.scripts()), ("pdf", vec!["tools/a.PY"]));
        assert_eq!(folder_name("  Release notes, v2! "), "release-notes-v2");
        assert_eq!(raw("a/b", "main", "my skill", "x#1.md"), "https://raw.githubusercontent.com/a/b/main/my%20skill/x%231.md");
    }

    #[test]
    fn search_keeps_what_can_be_installed() {
        let found = json!({ "skills": [{ "source": "a/b", "skillId": "pdf", "name": "PDF", "installs": 12400 }, { "source": "site.com/x", "skillId": "no" }, { "source": "a/b", "skillId": "" }] });
        let all = results(&found);
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].key.as_str(), all[0].detail.as_str()), ("a/b?pdf", "12.4k installs"));
    }
}
