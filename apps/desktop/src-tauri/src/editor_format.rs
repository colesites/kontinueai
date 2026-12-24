// "Format document" with the project's own formatter when it has one, or the
// language's standard tool (rustfmt, gofmt, ruff, …) when it is installed.
// Returns None when there is neither, and the editor uses its built-in one.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

use crate::cli_agents::{base_command, find_binary};
use crate::safe_join;

#[derive(Debug, Serialize)]
pub struct Formatted {
    text: String,
    /// What formatted it, e.g. "Prettier".
    tool: &'static str,
}

const PRETTIER_EXTS: &[&str] = &[
    "js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "json", "jsonc", "json5", "css", "scss", "less", "html", "vue", "svelte", "astro", "md", "mdx", "yaml",
    "yml", "graphql", "gql",
];
const BIOME_EXTS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "json", "jsonc", "css", "graphql"];

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// `dir` and its parents, stopping at the project folder.
fn levels<'a>(root: &'a Path, dir: &'a Path) -> impl Iterator<Item = &'a Path> {
    dir.ancestors().take_while(move |level| level.starts_with(root))
}

fn local_tool(root: &Path, dir: &Path, name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.cmd") } else { name.to_string() };
    levels(root, dir).map(|level| level.join("node_modules/.bin").join(&file)).find(|path| path.is_file())
}

fn pick(root: &Path, target: &Path) -> Option<(PathBuf, Vec<String>, &'static str)> {
    let ext = target.extension()?.to_str()?.to_lowercase();
    let dir = target.parent()?;
    let file = target.to_string_lossy().to_string();
    if BIOME_EXTS.contains(&ext.as_str())
        && levels(root, dir).any(|level| level.join("biome.json").is_file() || level.join("biome.jsonc").is_file())
    {
        if let Some(bin) = local_tool(root, dir, "biome") {
            return Some((bin, vec!["format".into(), format!("--stdin-file-path={file}")], "Biome"));
        }
    }
    if PRETTIER_EXTS.contains(&ext.as_str()) {
        return local_tool(root, dir, "prettier").map(|bin| (bin, vec!["--stdin-filepath".into(), file], "Prettier"));
    }
    let candidates: Vec<(&str, Vec<String>, &'static str)> = match ext.as_str() {
        "rs" => vec![("rustfmt", args(&["--edition", "2021", "--emit", "stdout"]), "rustfmt")],
        "go" => vec![("gofmt", vec![], "gofmt")],
        "py" | "pyi" => vec![("ruff", vec!["format".into(), format!("--stdin-filename={file}"), "-".into()], "Ruff"), ("black", args(&["-q", "-"]), "Black")],
        "swift" => vec![("swift-format", vec!["format".into(), "--assume-filename".into(), file], "swift-format")],
        "c" | "h" | "cc" | "cpp" | "hpp" | "m" | "mm" | "proto" => vec![("clang-format", vec![format!("--assume-filename={file}")], "clang-format")],
        "sh" | "bash" | "zsh" => vec![("shfmt", vec!["-filename".into(), file], "shfmt")],
        "tf" | "tfvars" => vec![("terraform", args(&["fmt", "-"]), "Terraform")],
        "zig" => vec![("zig", args(&["fmt", "--stdin"]), "zig fmt")],
        "lua" => vec![("stylua", args(&["-"]), "StyLua")],
        "toml" => vec![("taplo", args(&["fmt", "-"]), "Taplo")],
        _ => vec![],
    };
    candidates.into_iter().find_map(|(name, args, tool)| find_binary(name).map(|bin| (bin, args, tool)))
}

#[tauri::command]
pub async fn editor_format(root: String, path: String, content: String) -> Result<Option<Formatted>, String> {
    let target = safe_join(&root, &path)?;
    let root = crate::system::real_path(&root).map_err(|error| error.to_string())?;
    // The first PATH lookup starts a login shell, so keep it off the runtime.
    let picked = {
        let (root, target) = (root.clone(), target.clone());
        tauri::async_runtime::spawn_blocking(move || pick(&root, &target)).await.map_err(|error| error.to_string())?
    };
    let Some((binary, args, tool)) = picked else { return Ok(None) };
    let mut child = base_command(&binary)
        .args(&args)
        .current_dir(target.parent().filter(|dir| dir.is_dir()).unwrap_or(&root))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Could not start {tool}: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        tokio::spawn(async move {
            let _ = stdin.write_all(content.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
    }
    let output = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .map_err(|_| format!("{tool} took too long."))?
        .map_err(|error| format!("{tool} failed: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("it could not read this file");
        return Err(format!("{tool}: {}", line.chars().take(240).collect::<String>()));
    }
    let text = String::from_utf8(output.stdout).map_err(|_| format!("{tool} returned something unreadable."))?;
    Ok(Some(Formatted { text, tool }))
}
