//! The newest published version of each agent, so Settings can offer an update
//! only when there is one. Asks npm, where all of these are released, whatever
//! way the agent was installed here.

use std::{collections::HashMap, time::Duration};

const PACKAGES: [(&str, &str); 6] = [
    ("claude", "@anthropic-ai/claude-code"),
    ("codex", "@openai/codex"),
    ("gemini", "@google/gemini-cli"),
    ("opencode", "opencode-ai"),
    ("copilot", "@github/copilot"),
    ("qwen", "@qwen-code/qwen-code"),
];

async fn latest(client: &reqwest::Client, package: &str) -> Option<String> {
    let url = format!("https://registry.npmjs.org/-/package/{}/dist-tags", package.replace('/', "%2f"));
    let tags: serde_json::Value = client.get(url).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
    tags["latest"].as_str().map(str::to_owned)
}

/// Agent (its kind, or its preset for ACP agents) to version. Agents it could
/// not ask about are left out.
#[tauri::command]
pub async fn agent_latest_versions() -> HashMap<String, String> {
    let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(12)).build() else {
        return HashMap::new();
    };
    let asked = PACKAGES.map(|(agent, package)| {
        let client = client.clone();
        tauri::async_runtime::spawn(async move { latest(&client, package).await.map(|version| (agent.to_owned(), version)) })
    });
    let mut found = HashMap::new();
    for answer in asked {
        if let Ok(Some((agent, version))) = answer.await {
            found.insert(agent, version);
        }
    }
    found
}
