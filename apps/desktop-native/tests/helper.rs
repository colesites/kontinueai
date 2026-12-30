//! Agents start the app again as `kontinue-desktop --kode-mcp` to reach
//! Kontinue. It has to answer at once and go when they do: when it opened the
//! whole app instead, every turn began with a second window and a long wait.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn as_an_agents_helper_it_answers_and_leaves() {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_kontinue-desktop"))
        .arg("--kode-mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut say = helper.stdin.take().unwrap();
    writeln!(say, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18"}}}}"#).unwrap();
    writeln!(say, r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list"}}"#).unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    let answers = BufReader::new(helper.stdout.take().unwrap());
    std::thread::spawn(move || for line in answers.lines().map_while(Result::ok) { let _ = tell.send(line); });
    let hear = || told.recv_timeout(Duration::from_secs(20)).ok();
    let (first, second) = (hear(), hear());

    // It leaves with whoever started it.
    drop(say);
    let until = Instant::now() + Duration::from_secs(10);
    let left = loop {
        if let Some(status) = helper.try_wait().unwrap() { break Some(status) }
        if Instant::now() > until { break None }
        std::thread::sleep(Duration::from_millis(50));
    };
    if left.is_none() { let _ = helper.kill(); }

    let first = first.expect("an answer to initialize");
    assert!(first.contains(r#""serverInfo""#), "{first}");
    assert!(second.expect("its tools").contains(r#""tools""#));
    assert!(left.expect("gone once nobody listens").success());
}
