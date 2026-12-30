// Settings, Personalization: who you are, how replies should read, and what is
// remembered across chats. Shared with the web and your phone, and sent with
// every message in the words the other apps use.

use serde::{Deserialize, Serialize};

pub const MOST_MEMORY: usize = 500;
/// Most memories put in front of the model.
const IN_PROMPT: usize = 40;

/// The id, the name, and what it asks of the model.
pub const STYLES: [(&str, &str, &str); 5] = [
    ("default", "Default", ""),
    ("concise", "Concise", "Answer briefly and directly. Skip preamble, recaps and pleasantries; use short bullet points over paragraphs."),
    (
        "explanatory",
        "Explanatory",
        "Explain your reasoning and the trade-offs behind your choices, and point out how the pieces of code fit together, so the user understands the change, not just what changed.",
    ),
    (
        "learning",
        "Learning",
        "The user wants to learn. Explain concepts as you use them, and where it helps, leave a small, clearly marked piece of the work (a TODO) for the user to write themselves, with a hint.",
    ),
    ("formal", "Formal", "Write in a clear, professional, well-structured tone with complete sentences."),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    pub name: String,
    pub about: String,
    pub instructions: String,
    pub style: String,
}

impl Default for Personal {
    fn default() -> Self {
        Self { name: String::new(), about: String::new(), instructions: String::new(), style: "default".into() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Memory {
    #[serde(rename = "_id")]
    pub id: String,
    pub content: String,
    /// The Workspaces project it belongs to; None for every chat.
    pub scope: Option<String>,
    pub saved_by: Option<String>,
    pub manually_saved: bool,
}

impl Memory {
    /// Who added it, and where it counts.
    pub fn from(&self) -> String {
        let source = match self.saved_by.as_deref() {
            Some("kode") => "saved by Kode",
            Some("user") => "added by you",
            _ if self.manually_saved => "added by you",
            _ => "learned from chats",
        };
        match self.scope.as_deref().and_then(|folder| folder.rsplit(['/', '\\']).find(|part| !part.is_empty())) {
            Some(project) => format!("{source}, only in {project}"),
            None => source.into(),
        }
    }
}

/// One line, and not too long: what the server keeps.
pub fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MOST_MEMORY).collect()
}

/// What a chat's model is told, or "" when there is nothing to tell.
pub fn prompt(personal: &Personal, memories: &[Memory]) -> String {
    for_project(personal, memories, None)
}

/// The same for a thread that works in a project's folder.
pub fn for_project(personal: &Personal, memories: &[Memory], root: Option<&str>) -> String {
    let mut lines = Vec::new();
    for (label, value) in [("The user's name", &personal.name), ("About the user", &personal.about), ("How the user wants you to respond", &personal.instructions)] {
        if !value.trim().is_empty() {
            lines.push(format!("{label}: {}", value.trim()));
        }
    }
    if let Some((_, name, rule)) = STYLES.iter().find(|(id, _, rule)| *id == personal.style && !rule.is_empty()) {
        lines.push(format!("Response style ({name}): {rule}"));
    }
    let mut blocks = Vec::new();
    if !lines.is_empty() {
        blocks.push(format!("PERSONALIZATION\n{}", lines.join("\n")));
    }
    let remembered: Vec<_> = memories.iter().filter(|memory| memory.scope.is_none() || memory.scope.as_deref() == root).take(IN_PROMPT).map(|memory| format!("- {}{}", memory.content, if memory.scope.is_some() { " (this project)" } else { "" })).collect();
    if !remembered.is_empty() {
        blocks.push(format!("MEMORY: things the user wants kept in mind across chats. Follow them unless the user says otherwise now.\n{}", remembered.join("\n")));
    }
    blocks.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_set_says_nothing() {
        assert_eq!(prompt(&Personal::default(), &[]), "");
    }

    #[test]
    fn project_memories_stay_out_of_chat() {
        let memory = |content: &str, scope: Option<&str>| Memory { content: content.into(), scope: scope.map(Into::into), ..Memory::default() };
        let told = prompt(&Personal { name: " Sam ".into(), style: "concise".into(), ..Personal::default() }, &[memory("Likes tea", None), memory("Uses bun", Some("/code/app"))]);
        assert!(told.starts_with("PERSONALIZATION\nThe user's name: Sam\nResponse style (Concise): Answer briefly"));
        assert!(told.ends_with("\n- Likes tea"));
        assert_eq!(memory("", Some("/code/app/")).from(), "learned from chats, only in app");
    }

    #[test]
    fn memories_are_one_short_line() {
        assert_eq!(tidy(" a\n  b "), "a b");
        assert_eq!(tidy(&"é".repeat(600)).chars().count(), MOST_MEMORY);
    }
}
