// Your tasks: the same ones as on the web and your phone.

use serde::{Deserialize, Serialize};

use crate::when;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Task {
    #[serde(rename = "_id", skip_serializing)]
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<f64>,
    pub priority: String,
    pub status: String,
    pub recurring: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recurrence_rule: Option<String>,
    pub is_agent_task: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ai_instruction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reminder_minutes_before: Option<f64>,
    #[serde(skip_serializing)]
    pub created_at: f64,
    #[serde(skip_serializing)]
    pub updated_at: f64,
    #[serde(skip_serializing)]
    pub completed_at: Option<f64>,
}

pub const PRIORITIES: [(&str, &str); 4] = [("urgent", "Urgent"), ("high", "High"), ("medium", "Medium"), ("low", "Low")];
pub const REPEATS: [(&str, &str); 5] = [("", "Does not repeat"), ("FREQ=DAILY", "Daily"), ("FREQ=WEEKLY", "Weekly"), ("FREQ=MONTHLY", "Monthly"), ("FREQ=YEARLY", "Yearly")];
/// Minutes before the due time; below zero is none.
pub const REMINDERS: [(i32, &str); 6] =
    [(-1, "No reminder"), (0, "At due time"), (5, "5 minutes before"), (15, "15 minutes before"), (60, "1 hour before"), (1440, "1 day before")];
pub const GROUPS: [&str; 5] = ["Overdue", "Today", "Upcoming", "No date", "Completed"];

impl Task {
    pub fn done(&self) -> bool {
        self.status == "done"
    }

    /// Which of `GROUPS` it belongs to.
    pub fn group(&self, now: f64) -> usize {
        match self.due_date {
            _ if self.done() => 4,
            None => 3,
            Some(due) if due < when::day_start(now, 0) => 0,
            Some(due) if due < when::day_start(now, 1) => 1,
            Some(_) => 2,
        }
    }

    pub fn matches(&self, words: &str) -> bool {
        let text = format!("{} {} {}", self.title, self.description.as_deref().unwrap_or(""), self.ai_instruction.as_deref().unwrap_or(""));
        text.to_lowercase().contains(&words.trim().to_lowercase())
    }

    /// When you are reminded of it. A time without a reminder reminds at that
    /// time, as the emails of your account do; a day alone doesn't.
    fn reminds_at(&self) -> Option<f64> {
        // Kontinue does its own tasks, and tells how they went.
        if self.done() || self.is_agent_task { return None }
        let due = self.due_date?;
        let before = self.reminder_minutes_before.or_else(|| when::has_time(due).then_some(0.0))?;
        Some(due - before * 60_000.0)
    }

    /// What a reminder says under the title.
    pub fn reminded(&self) -> String {
        let about = self.description.as_deref().map(str::trim).filter(|text| !text.is_empty());
        let Some(due) = self.due_date else { return about.unwrap_or_default().into() };
        let due = format!("Due {}", when::due(due, when::now()).replace("Today", "today").replace("Tomorrow", "tomorrow").replace("Yesterday", "yesterday"));
        about.map_or(due.clone(), |about| format!("{due}. {about}"))
    }

    pub fn reminder(&self) -> String {
        match self.reminder_minutes_before {
            None => REMINDERS[0].1.to_string(),
            Some(minutes) => match REMINDERS.iter().find(|(known, _)| f64::from(*known) == minutes) {
                Some((_, label)) => label.to_string(),
                None if minutes % 1440.0 == 0.0 => format!("{} days before", minutes / 1440.0),
                None if minutes % 60.0 == 0.0 => format!("{} hours before", minutes / 60.0),
                None => format!("{minutes} minutes before"),
            },
        }
    }

    pub fn repeat(&self) -> &'static str {
        let rule = self.recurrence_rule.as_deref().filter(|_| self.recurring).unwrap_or("");
        REPEATS.iter().find(|(known, _)| *known == rule).map_or("Custom", |(_, label)| label)
    }
}

/// A reminder that came due while the app was closed still shows this long.
const GRACE: f64 = 3_600_000.0;

/// The tasks to remind of now, each with the name it is remembered by, and when
/// the next one is due. A task that moved reminds again.
pub fn to_remind<'a>(tasks: &'a [Task], now: f64, sent: &std::collections::HashMap<String, f64>) -> (Vec<(String, &'a Task)>, Option<f64>) {
    let (mut due, mut next) = (Vec::new(), None::<f64>);
    for task in tasks {
        let Some(at) = task.reminds_at() else { continue };
        let name = format!("{}:{at}", task.id);
        if at > now { next = Some(next.map_or(at, |next| next.min(at))) } else if now - at <= GRACE && !sent.contains_key(&name) { due.push((name, task)) }
    }
    (due, next)
}

/// Soonest due first, undated last, newest first among those; done by completion.
pub fn sort(tasks: &mut [Task], now: f64) {
    tasks.sort_by(|a, b| {
        a.group(now).cmp(&b.group(now)).then_with(|| match a.done() {
            true => b.completed_at.unwrap_or(b.updated_at).total_cmp(&a.completed_at.unwrap_or(a.updated_at)),
            false => a.due_date.unwrap_or(f64::MAX).total_cmp(&b.due_date.unwrap_or(f64::MAX)).then(b.created_at.total_cmp(&a.created_at)),
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_group_by_when_they_are_due() {
        let now = when::on(2026, 7, 15).unwrap() + 1.0;
        let task = |title: &str, due: Option<f64>, status: &str| Task { title: title.into(), due_date: due, status: status.into(), ..Task::default() };
        let mut list = vec![task("none", None, "todo"), task("done", Some(now), "done"), task("later", Some(when::day_start(now, 3)), "todo"), task("late", Some(when::day_start(now, 0) - 1.0), "todo"), task("now", Some(now), "in_progress")];
        sort(&mut list, now);
        assert_eq!(list.iter().map(|one| one.title.as_str()).collect::<Vec<_>>(), ["late", "now", "later", "none", "done"]);
        assert_eq!(list.iter().map(|one| one.group(now)).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    }

    #[test]
    fn a_task_goes_back_as_it_was() {
        let task: Task = serde_json::from_value(serde_json::json!({ "_id": "t", "title": "T", "priority": "low", "status": "todo", "recurring": false, "createdAt": 1.0, "updatedAt": 1.0, "dueDate": 5.0 })).unwrap();
        let sent = serde_json::to_value(&task).unwrap();
        assert_eq!(sent, serde_json::json!({ "title": "T", "priority": "low", "status": "todo", "recurring": false, "isAgentTask": false, "dueDate": 5.0 }));
    }

    #[test]
    fn a_task_reminds_once_at_its_time() {
        let nine = when::on(2026, 7, 15).unwrap() + 9.0 * 3_600_000.0;
        let task = |id: &str, due: f64, before: Option<f64>| Task { id: id.into(), title: id.into(), status: "todo".into(), due_date: Some(due), reminder_minutes_before: before, ..Task::default() };
        let day = when::day_start(nine, 0);
        let mut list = vec![task("time", nine, None), task("early", nine + 900_000.0, Some(15.0)), task("day", day, None), task("long ago", nine - 7_200_000.0, None), task("later", nine + 60_000.0, None)];
        list.push(Task { is_agent_task: true, ..task("its own", nine, None) });
        list.push(Task { status: "done".into(), ..task("done", nine, None) });
        let mut sent = std::collections::HashMap::new();
        let (due, next) = to_remind(&list, nine, &sent);
        assert_eq!((due.iter().map(|(_, task)| task.title.as_str()).collect::<Vec<_>>(), next), (vec!["time", "early"], Some(nine + 60_000.0)));
        sent.extend(due.into_iter().map(|(name, _)| (name, nine)));
        assert!(to_remind(&list, nine + 1_000.0, &sent).0.is_empty());
        // Moved: it is news again.
        list[0].due_date = Some(nine + 120_000.0);
        assert_eq!(to_remind(&list, nine + 120_000.0, &sent).0.len(), 2);
    }
}
