// What Kontinue and the agents, terminals and servers it started are using
// right now (the status bar's activity popover). Read with `ps`, only while
// that popover is open.

use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUse {
    pid: u32,
    name: String,
    /// Percent of one core, with everything it started.
    cpu: f64,
    /// Bytes, with everything it started.
    memory: u64,
    /// How many processes that is.
    count: usize,
}

struct Proc {
    pid: u32,
    parent: u32,
    cpu: f64,
    memory: u64,
    name: String,
}

/// `ps -axo pid=,ppid=,pcpu=,rss=,comm=`
fn parse(out: &str) -> Vec<Proc> {
    out.lines()
        .filter_map(|line| {
            let mut rest = line.trim_start();
            let mut next = || {
                let end = rest.find(char::is_whitespace)?;
                let word = &rest[..end];
                rest = rest[end..].trim_start();
                Some(word.to_string())
            };
            let pid = next()?.parse().ok()?;
            let parent = next()?.parse().ok()?;
            // Some locales print 1,5.
            let cpu = next()?.replace(',', ".").parse().ok()?;
            let kilobytes: u64 = next()?.parse().ok()?;
            let name = rest.trim().rsplit('/').next()?.trim_start_matches('-').to_string();
            Some(Proc { pid, parent, cpu, memory: kilobytes * 1024, name })
        })
        .collect()
}

/// The app itself, then each thing it started with that thing's own children.
fn group(processes: &[Proc], me: u32) -> Vec<ProcessUse> {
    let mut children: HashMap<u32, Vec<&Proc>> = HashMap::new();
    for process in processes {
        children.entry(process.parent).or_default().push(process);
    }
    let Some(app) = processes.iter().find(|p| p.pid == me) else { return Vec::new() };
    let mut rows = vec![ProcessUse { pid: me, name: "Kontinue".into(), cpu: app.cpu, memory: app.memory, count: 1 }];
    let mut started: Vec<ProcessUse> = children
        .get(&me)
        .into_iter()
        .flatten()
        .filter(|child| child.name != "ps")
        .map(|child| {
            let mut total = ProcessUse { pid: child.pid, name: child.name.clone(), cpu: 0.0, memory: 0, count: 0 };
            let mut queue = vec![*child];
            while let Some(process) = queue.pop() {
                total.cpu += process.cpu;
                total.memory += process.memory;
                total.count += 1;
                queue.extend(children.get(&process.pid).into_iter().flatten().filter(|p| p.pid != process.pid));
            }
            total
        })
        .collect();
    started.sort_by_key(|row| std::cmp::Reverse(row.memory));
    rows.extend(started);
    rows
}

#[tauri::command(async)]
pub fn app_activity() -> Vec<ProcessUse> {
    #[cfg(unix)]
    {
        let out = crate::system::command("/bin/ps")
            .args(["-axo", "pid=,ppid=,pcpu=,rss=,comm="])
            .stdin(std::process::Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        group(&parse(&out), std::process::id())
    }
    #[cfg(not(unix))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_what_the_app_started() {
        let out = "  1     0   0.0   100 /sbin/launchd\n\
                   \x20 10    1   2,5  2048 /Applications/Kontinue AI.app/Contents/MacOS/kontinue\n\
                   \x20 20   10   5.0  1000 /opt/homebrew/bin/claude\n\
                   \x20 21   20   1.0    24 /bin/zsh\n\
                   \x20 30   10   0.0  9000 -zsh\n\
                   \x20 40   10   0.0    10 /bin/ps\n\
                   \x20 50    1  90.0 90000 /usr/bin/other\n";
        let rows = group(&parse(out), 10);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Kontinue", "zsh", "claude"]);
        assert_eq!(rows[0].cpu, 2.5);
        assert_eq!((rows[2].cpu, rows[2].memory, rows[2].count), (6.0, 1024 * 1024, 2));
        assert!(group(&parse(out), 999).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn finds_itself() {
        assert_eq!(app_activity().first().map(|row| row.pid), Some(std::process::id()));
    }
}
