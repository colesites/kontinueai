// What an agent waits for before it goes on: your yes, or your answer.

use serde_json::Value;
use tokio::sync::oneshot;

use super::steps::Step;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice { pub label: String, pub note: String, value: String, pub chosen: bool }

/// How a question looks while it waits.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Card {
    pub id: String,
    pub title: String,
    /// The first line of what it wants to do.
    pub line: String,
    /// All of it: the whole command, or the lines an edit takes out and puts in.
    pub detail: String,
    pub choices: Vec<Choice>,
    pub many: bool,
    /// Takes typed words too; what the empty field says.
    pub hint: String,
    pub approve: bool,
    /// The start of commands "Always allow" would let through.
    pub always: String,
    /// An edit: every one in this thread can be allowed at once.
    pub edit: bool,
}

enum Reply {
    Yes(oneshot::Sender<bool>),
    /// One answer for each question asked so far, and the questions left.
    Words { answer: oneshot::Sender<Vec<String>>, said: Vec<String>, left: Vec<Value> },
}

pub struct Asked { pub step: Step, pub card: Card, reply: Reply }

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or_default().trim()
}

fn question(id: &str, asked: &Value, fallback: &str) -> Card {
    let kind = text(asked, "kind");
    let mut choices: Vec<Choice> = asked["options"].as_array().into_iter().flatten().filter_map(|option| {
        let label = [text(option, "label"), text(option, "value")].into_iter().find(|text| !text.is_empty())?;
        let value = option["value"].as_str().unwrap_or(label);
        Some(Choice { label: label.into(), note: text(option, "description").into(), value: value.into(), chosen: false })
    }).collect();
    if kind == "confirm" {
        choices = [("Yes", "yes"), ("No", "no")].map(|(label, value)| Choice { label: label.into(), value: value.into(), ..Choice::default() }).into();
    }
    let hint = match text(asked, "placeholder") {
        "" if kind == "confirm" => "",
        "" if choices.is_empty() || kind == "text" => "Type your answer",
        "" => "Something else",
        said => said,
    };
    if kind == "text" {
        choices.clear();
    }
    let title = Some(text(asked, "question")).filter(|text| !text.is_empty()).unwrap_or(fallback);
    Card { id: id.into(), title: title.into(), choices, many: asked["multiple"] == true || kind == "multi", hint: hint.into(), ..Card::default() }
}

impl Asked {
    pub fn approval(step: Step, reply: oneshot::Sender<bool>) -> Self {
        let arg = |key: &str| step.args.get(key).and_then(Value::as_str).unwrap_or_default();
        let (command, path) = (step.command().unwrap_or_default(), arg("path"));
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let edit = matches!(step.name.as_str(), "edit_file" | "write_file");
        let title = match step.name.as_str() {
            _ if !command.is_empty() => "Run this command?".into(),
            "edit_file" => format!("Edit {file}?"),
            "write_file" => format!("Create {file}?"),
            _ => "Allow this?".into(),
        };
        let signed = |sign: &str, text: &str| text.lines().take(200).map(|line| format!("{sign} {line}")).collect::<Vec<_>>().join("\n");
        let detail = if !command.is_empty() {
            if command.contains('\n') || command.chars().count() > 60 { command.into() } else { String::new() }
        } else if arg("old_string").is_empty() {
            signed("+", arg("content"))
        } else {
            format!("{}\n{}", signed("-", arg("old_string")), signed("+", arg("new_string")))
        };
        let line = if command.is_empty() { if path.is_empty() { &step.description } else { path } } else { command.lines().next().unwrap_or_default() };
        let card = Card { id: step.id.clone(), title, line: line.into(), detail, approve: true, always: step.remember.clone().unwrap_or_default(), edit, ..Card::default() };
        Self { step, card, reply: Reply::Yes(reply) }
    }

    pub fn questions(step: Step, answer: oneshot::Sender<Vec<String>>) -> Self {
        let args = Value::Object(step.args.clone());
        let mut left: Vec<Value> = args["questions"].as_array().cloned().unwrap_or_default();
        if left.len() < 2 {
            left = vec![args];
        }
        let card = question(&step.id, &left.remove(0), &step.description);
        Self { step, card, reply: Reply::Words { answer, said: Vec::new(), left } }
    }

    /// Said outside its thread.
    pub fn outside(&self, chat: &str) -> super::Needs {
        let said = if self.card.approve { &self.step.description } else { &self.card.title };
        let words = if said.is_empty() { format!("{} {}", self.card.title, self.card.line) } else { said.clone() };
        let choices: Vec<String> = self.card.choices.iter().map(|one| one.label.clone()).collect();
        let several = matches!(&self.reply, Reply::Words { left, .. } if !left.is_empty());
        super::Needs { chat: chat.into(), logo: String::new(), ask: self.card.id.clone(), words: words.trim().into(), long: !self.card.approve && (self.card.many || several || choices.is_empty() || choices.len() > 3), choices }
    }

    /// Whether an answer is still being waited for; the turn may be over.
    pub fn open(&self) -> bool {
        match &self.reply {
            Reply::Yes(reply) => !reply.is_closed(),
            Reply::Words { answer, .. } => !answer.is_closed(),
        }
    }

    /// Your yes or no. Gives back a question it isn't an answer to.
    pub fn decide(self, yes: bool) -> Option<Self> {
        match self.reply {
            Reply::Yes(reply) => {
                let _ = reply.send(yes);
                None
            }
            // "No" to a question leaves it without an answer.
            Reply::Words { answer, .. } if !yes => {
                let _ = answer.send(Vec::new());
                None
            }
            reply => Some(Self { reply, ..self }),
        }
    }

    /// All answers at once, as your phone gives them.
    pub fn give(self, values: Vec<String>) -> Option<Self> {
        match self.reply {
            Reply::Words { answer, .. } => {
                let _ = answer.send(values);
                None
            }
            reply => Some(Self { reply, ..self }),
        }
    }

    /// One of the choices. Gives back what is still to be answered.
    pub fn choose(mut self, at: usize) -> Option<Self> {
        let Some(choice) = self.card.choices.get_mut(at) else { return Some(self) };
        choice.chosen = !choice.chosen;
        if self.card.many { Some(self) } else { self.say("") }
    }

    /// Sends what is chosen and `words`, and goes on to the next question.
    pub fn say(self, words: &str) -> Option<Self> {
        let Reply::Words { answer, mut said, mut left } = self.reply else { return Some(self) };
        let mut given: Vec<String> = self.card.choices.iter().filter(|choice| choice.chosen).map(|choice| choice.value.clone()).collect();
        given.extend((!words.trim().is_empty()).then(|| words.trim().to_string()));
        if given.is_empty() {
            return Some(Self { reply: Reply::Words { answer, said, left }, ..self });
        }
        // One question takes all its answers; of several, each gets one line.
        if said.is_empty() && left.is_empty() { said = given } else { said.push(given.join(", ")) }
        if left.is_empty() {
            let _ = answer.send(said);
            return None;
        }
        let card = question(&self.step.id, &left.remove(0), &self.step.description);
        Some(Self { step: self.step, card, reply: Reply::Words { answer, said, left } })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(name: &str, args: Value) -> Step {
        serde_json::from_value(json!({ "id": "1", "name": name, "description": "Do it", "args": args, "state": "pending" })).unwrap()
    }

    #[tokio::test]
    async fn one_choice_answers_at_once_and_several_wait_for_you() {
        let options = json!([{ "label": "A", "value": "a" }, { "label": "B" }]);
        let (reply, answer) = oneshot::channel();
        let asked = Asked::questions(step("ask_options", json!({ "question": "Which?", "options": options })), reply);
        assert_eq!((asked.card.title.as_str(), asked.card.hint.as_str()), ("Which?", "Something else"));
        assert!(asked.choose(0).is_none());
        assert_eq!(answer.await.unwrap(), ["a"]);

        let (reply, answer) = oneshot::channel();
        let asked = Asked::questions(step("ask_options", json!({ "question": "Which?", "options": options, "multiple": true })), reply);
        let asked = asked.choose(0).unwrap().choose(1).unwrap();
        assert!(asked.say("also c").is_none());
        assert_eq!(answer.await.unwrap(), ["a", "B", "also c"]);
    }

    #[tokio::test]
    async fn several_questions_come_one_after_another() {
        let (reply, answer) = oneshot::channel();
        let asked = Asked::questions(step("ask_options", json!({ "questions": [{ "question": "Name?" }, { "question": "Sure?", "kind": "confirm" }] })), reply);
        let next = asked.say(" Sam ").unwrap();
        assert_eq!((next.card.title.as_str(), next.card.choices.len()), ("Sure?", 2));
        assert!(next.choose(1).is_none());
        assert_eq!(answer.await.unwrap(), ["Sam", "no"]);
    }

    #[tokio::test]
    async fn an_edit_shows_what_it_changes() {
        let (reply, answer) = oneshot::channel();
        let asked = Asked::approval(step("edit_file", json!({ "path": "src/a.ts", "old_string": "x", "new_string": "y" })), reply);
        assert_eq!((asked.card.title.as_str(), asked.card.detail.as_str(), asked.card.edit), ("Edit a.ts?", "- x\n+ y", true));
        assert!(asked.decide(false).is_none());
        assert!(!answer.await.unwrap());
        let command = Asked::approval(step("run_command", json!({ "command": "ls" })), oneshot::channel().0);
        assert_eq!((command.card.title.as_str(), command.card.line.as_str(), command.card.detail.as_str()), ("Run this command?", "ls", ""));
    }
}
