// The browser in Kontinue's window, for agents: they open the page they build,
// read it, use it and see it. And the check of a built page against its design.
// The window does the work; every agent gets the same two tools, the CLI ones
// through Kontinue's MCP server.

use serde_json::{json, Value};

use crate::agent::Args;
use crate::desk;
use crate::threads::{Tool, Who};

pub const BROWSER: &str = "browser";
pub const CHECK: &str = "design_check";
pub const PHONE: &str = "phone";
pub const TOOLS: [&str; 3] = [BROWSER, CHECK, PHONE];
/// A page may take a while to load and be measured.
pub const PATIENCE: u64 = 110;

/// Whether this project makes an app for phones, looked at in its first folders.
fn for_phones(root: &std::path::Path) -> bool {
    let has = |folder: &std::path::Path| {
        std::fs::read_dir(folder).into_iter().flatten().flatten().any(|one| {
            let name = one.file_name().to_string_lossy().into_owned();
            name.ends_with(".xcodeproj") || name.ends_with(".xcworkspace") || matches!(name.as_str(), "app.json" | "app.config.js" | "app.config.ts" | "pubspec.yaml" | "Podfile" | "capacitor.config.ts" | "capacitor.config.json" | "settings.gradle" | "settings.gradle.kts")
        })
    };
    let folders = |of: &std::path::Path| -> Vec<std::path::PathBuf> {
        std::fs::read_dir(of).into_iter().flatten().flatten().filter(|one| one.file_type().is_ok_and(|kind| kind.is_dir())).map(|one| one.path())
            .filter(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(|name| !name.starts_with('.') && !matches!(name, "node_modules" | "target" | "dist" | "build" | "vendor"))).take(60).collect()
    };
    has(root) || folders(root).iter().any(|one| has(one)) || ["apps", "packages"].iter().flat_map(|name| folders(&root.join(name))).any(|one| has(&one))
}

/// `root` is the project: the check is only there when a design was handed over.
pub fn tools(root: Option<&str>) -> Vec<Tool> {
    let s = |about: &str| json!({ "type": "string", "description": about });
    let mut all = vec![Tool {
        name: BROWSER,
        about: "Use the browser inside Kontinue, which the user sees: check the page you built, find what is wrong with it, or use a site. Each answer is the page as text, with a number for everything that can be clicked or filled in, like [e3]. Start with open.",
        fields: json!({
            "action": { "type": "string", "enum": ["open", "read", "click", "type", "select", "press", "scroll", "screenshot", "console", "back", "reload"], "description": "screenshot saves a picture and gives its path. console gives errors and logs." },
            "url": s("For open: localhost:3000/login or a site."),
            "on": s("For click, type and select: its number (e3), its words, or a CSS selector."),
            "text": s("What to type or select, or the key for press, like Enter."),
            "enter": { "type": "boolean", "description": "Press Enter after typing." },
            "by": { "type": "number", "description": "For scroll: how far down, in pixels." },
            "width": { "type": "number", "description": "For open: the page's width, like 390 for a phone. 0 is the width of the panel." },
            "all": { "type": "boolean", "description": "Read the whole page, not only what is on screen." },
        }),
        required: &["action"],
    }];
    if root.is_some_and(|root| for_phones(std::path::Path::new(root))) {
        all.push(Tool {
            name: PHONE,
            about: "Use an iPhone simulator, an Android emulator or a connected Android phone inside Kontinue, which the user sees: run the app you built, look at it, tap through it and find what is wrong. Each answer ends with the path of a picture of its screen. Build the app yourself, then open it here by the path of its .app or .apk.",
            fields: json!({
                "action": { "type": "string", "enum": ["list", "start", "look", "tap", "swipe", "type", "press", "open", "dark", "light"], "description": "list names the phones there are. start turns one on." },
                "phone": s("Its name, like iPhone 17. Left out, the one that is on."),
                "x": { "type": "number", "description": "For tap and swipe: pixels in the last picture." },
                "y": { "type": "number" },
                "to_x": { "type": "number", "description": "Where a swipe ends." },
                "to_y": { "type": "number" },
                "seconds": { "type": "number", "description": "How long a tap is held." },
                "text": s("What to type; the link, .app or .apk to open; or for press: home, lock, back, enter, backspace, escape, tab, up, down, left, right."),
                "enter": { "type": "boolean", "description": "Press Enter after typing." },
            }),
            required: &["action"],
        });
    }
    if root.is_some_and(|root| std::path::Path::new(root).join(".kode").join("designs").is_dir()) {
        all.push(Tool {
            name: CHECK,
            about: "Compare a page you built with its design from .kode/designs: opens it at the design's size, measures every element and compares the picture. Gives a score out of 100 and exactly what differs. Run it for each screen, fix what it names, and run it again until it says that it matches.",
            fields: json!({
                "design": s("The design's name or its folder in .kode/designs."),
                "screen": s("The screen's name."),
                "url": s("Where the built page runs, like localhost:3000/login."),
                "width": { "type": "number", "description": "Another width the design was drawn at. Left out, its own." },
                "dark": { "type": "boolean", "description": "Check it in the dark." },
            }),
            required: &["design", "screen", "url"],
        });
    }
    all
}

/// The same tools for Kode's own agent.
pub fn definitions(root: Option<&str>) -> Vec<Value> {
    tools(root).into_iter().map(|tool| json!({ "type": "function", "function": { "name": tool.name, "description": tool.about, "parameters": { "type": "object", "properties": tool.fields, "required": tool.required } } })).collect()
}

/// Changes nothing, so nobody has to be asked.
pub fn only_looks(name: &str, args: &Args) -> bool {
    if name == PHONE {
        return matches!(args.get("action").and_then(Value::as_str), Some("list" | "look"));
    }
    name == CHECK || matches!(args.get("action").and_then(Value::as_str), Some("read" | "screenshot" | "console" | "scroll" | "back" | "reload"))
}

pub fn describe(name: &str, args: &Args) -> String {
    let said = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().trim();
    let bare = |url: &str| url.trim_start_matches("https://").trim_start_matches("http://").chars().take(60).collect::<String>();
    if name == CHECK {
        return format!("Checked {} against the design", said("screen"));
    }
    if name == PHONE {
        return match said("action") {
            "list" => "Looked for phones".into(),
            "start" => format!("Started {}", if said("phone").is_empty() { "a phone" } else { said("phone") }),
            "look" => "Looked at the phone".into(),
            "tap" => "Tapped on the phone".into(),
            "swipe" => "Swiped on the phone".into(),
            "type" => "Typed on the phone".into(),
            "press" => format!("Pressed {} on the phone", said("text")),
            "open" => format!("Opened {} on the phone", said("text").rsplit('/').next().unwrap_or_default().chars().take(60).collect::<String>()),
            "dark" | "light" => format!("Made the phone {}", said("action")),
            _ => "Used the phone".into(),
        };
    }
    match said("action") {
        "open" => format!("Opened {}", bare(said("url"))),
        "read" => "Read the page".into(),
        "click" => format!("Clicked {}", said("on")),
        "type" => format!("Typed into {}", said("on")),
        "select" => format!("Chose {}", said("text")),
        "press" => format!("Pressed {}", said("text")),
        "scroll" => "Scrolled the page".into(),
        "screenshot" => "Looked at the page".into(),
        "console" => "Read the page's console".into(),
        "back" => "Went back a page".into(),
        "reload" => "Reloaded the page".into(),
        _ => "Used the browser".into(),
    }
}

pub async fn call(name: &str, args: &Args, who: &Who) -> Result<String, String> {
    let kind = match name {
        CHECK => "designCheck",
        PHONE => "phone",
        _ => "browser",
    };
    let done = desk::ask(kind, json!({ "args": args, "chatId": who.chat, "projectPath": who.root })).await?;
    let text = done["text"].as_str().unwrap_or_default().to_string();
    // The path costs next to nothing; whoever wants to look opens it.
    Ok(match done["picture"].as_str() {
        Some(file) => format!("{text}\n\nPicture: {file}{}", if name == CHECK { " (red is where it differs)" } else { ". Open it to look." }),
        None => text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_is_there_when_a_design_was_handed_over() {
        let root = std::env::temp_dir().join(format!("kontinue-pages-{:08x}", rand::random::<u32>()));
        std::fs::create_dir_all(&root).unwrap();
        let names = || tools(root.to_str()).iter().map(|one| one.name).collect::<Vec<_>>();
        assert_eq!(names(), [BROWSER]);
        std::fs::create_dir_all(root.join(".kode/designs/shop")).unwrap();
        assert_eq!(names(), [BROWSER, CHECK]);
        std::fs::create_dir_all(root.join("apps/mobile")).unwrap();
        std::fs::write(root.join("apps/mobile/app.json"), "{}").unwrap();
        assert_eq!(names(), [BROWSER, PHONE, CHECK]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_step_says_what_it_did_and_looking_needs_no_yes() {
        let args = |value: Value| value.as_object().unwrap().clone();
        let open = args(json!({ "action": "open", "url": "http://localhost:3000/login" }));
        assert_eq!(describe(BROWSER, &open), "Opened localhost:3000/login");
        assert!(!only_looks(BROWSER, &open) && !only_looks(BROWSER, &args(json!({ "action": "click", "on": "e1" }))));
        assert!(only_looks(BROWSER, &args(json!({ "action": "read" }))) && only_looks(CHECK, &args(json!({}))));
    }
}
