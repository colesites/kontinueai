// Reading a reply aloud with the computer's own voice.

use std::io::Write as _;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};

use regex::Regex;

/// The words of a reply without what only the eye needs.
pub fn plain(content: &str) -> String {
    static RULES: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| [
        (r"(?s)```.*?```", " "),
        (r"`([^`]+)`", "$1"),
        (r"\[(.*?)\]\((.*?)\)", "$1"),
        (r"(?m)^#+\s", ""),
        (r"\*\*|__", ""),
        (r"\s{2,}", " "),
    ].map(|(rule, with)| (Regex::new(rule).expect("a fixed rule"), with)));
    RULES.iter().fold(content.to_string(), |text, (rule, with)| rule.replace_all(&text, *with).into_owned()).trim().into()
}

/// The words go in on their own, never as part of a command.
fn voice() -> Command {
    #[cfg(target_os = "macos")]
    let command = { let mut say = Command::new("/usr/bin/say"); say.args(["-f", "-"]); say };
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt as _;
        let mut shell = Command::new("powershell.exe");
        shell.args(["-NoProfile", "-NonInteractive", "-Command", "[Console]::InputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; (New-Object System.Speech.Synthesis.SpeechSynthesizer).Speak([Console]::In.ReadToEnd())"]);
        shell.creation_flags(0x0800_0000);
        shell
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let command = { let mut say = engine::system::command("spd-say"); say.args(["--wait", "--pipe-mode"]); say };
    command
}

/// Reads until it is dropped.
pub struct Reading(Arc<Mutex<Child>>);

impl Reading {
    /// `done` is called when it has read everything or was stopped.
    pub fn start(text: &str, done: impl FnOnce() + Send + 'static) -> Result<Self, String> {
        let mut child = voice().stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| "This computer has no voice to read with.".to_string())?;
        let (text, input) = (text.to_string(), child.stdin.take());
        let child = Arc::new(Mutex::new(child));
        let watched = child.clone();
        std::thread::spawn(move || {
            if let Some(mut input) = input { let _ = input.write_all(text.as_bytes()); }
            while matches!(watched.lock().unwrap().try_wait(), Ok(None)) { std::thread::sleep(std::time::Duration::from_millis(100)); }
            done();
        });
        Ok(Self(child))
    }
}

impl Drop for Reading {
    fn drop(&mut self) { let _ = self.0.lock().unwrap().kill(); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn code_and_links_are_not_read_out() {
        assert_eq!(super::plain("# Done\n\nI fixed `cart.ts`, see [the PR](https://x.y/1).\n\n```ts\nlet a = 1;\n```\n**Ship** it."), "Done I fixed cart.ts, see the PR. Ship it.");
    }
}
