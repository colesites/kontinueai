// The Tasks screen: your own tasks as a list, board and month, their details,
// quick-add line and due-date picker.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use engine::device::settings;
use kontinue_ui::{DayCell, DueDay, TaskColumn, TaskDetail, TaskFields, TaskRow, Tasks};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::menus::{List, chosen, plain};
use super::{App, MainWindow, kept, model};
use crate::core::{Command, TaskWork};
use crate::tasks::{self, GROUPS, PRIORITIES, REMINDERS, REPEATS, Task};
use crate::when;

const STATUSES: [&str; 3] = ["todo", "in_progress", "done"];
const DAY_SHOWN: usize = 3;

thread_local! {
    static OPEN: RefCell<Todo> = RefCell::new(Todo::default());
    static SEND: RefCell<Option<Rc<dyn Fn(Command)>>> = const { RefCell::new(None) };
}

struct Todo {
    /// None until they are known.
    all: Option<Vec<Task>>,
    words: String,
    folded: HashSet<usize>,
    open: String,
    cursor: String,
    view: i32,
    month: (i32, u32),
    /// The task being written in the quick-add line.
    new: Task,
    new_busy: bool,
    new_problem: String,
    task_problem: String,
    problem: String,
    /// The one just deleted, to bring it back.
    deleted: Option<Task>,
    /// Which task the due-date picker is editing: "new" or "open".
    due_owner: String,
    due_month: (i32, u32),
}

impl Default for Todo {
    fn default() -> Self {
        let now = when::month_of(when::now());
        Self {
            all: None,
            words: String::new(),
            folded: HashSet::new(),
            open: String::new(),
            cursor: String::new(),
            view: 0,
            month: now,
            new: blank(),
            new_busy: false,
            new_problem: String::new(),
            task_problem: String::new(),
            problem: String::new(),
            deleted: None,
            due_owner: String::new(),
            due_month: now,
        }
    }
}

fn blank() -> Task {
    Task { priority: "medium".into(), status: "todo".into(), ..Task::default() }
}

fn name(list: &[(&'static str, &'static str)], id: &str) -> &'static str {
    list.iter().find(|(known, _)| *known == id).map_or("", |(_, label)| label)
}

fn priority_code(priority: &str) -> i32 {
    match priority {
        "low" => 1,
        "high" => 2,
        "urgent" => 3,
        _ => 0,
    }
}

fn status_code(status: &str) -> i32 {
    STATUSES.iter().position(|known| *known == status).unwrap_or(0) as i32
}

fn computer() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    }
}

fn undo_keys() -> Vec<slint::SharedString> {
    if cfg!(target_os = "macos") {
        vec!["⌘".into(), "Z".into()]
    } else {
        vec!["Ctrl".into(), "Z".into()]
    }
}

fn fields_of(task: &Task, now: f64) -> TaskFields {
    let repeat = if task.recurring { task.repeat() } else { "" };
    let has_repeat = task.recurring && task.recurrence_rule.as_deref().is_some_and(|rule| !rule.is_empty());
    let has_reminder = task.due_date.is_some() && task.reminder_minutes_before.is_some();
    TaskFields {
        due: task.due_date.map(|due| when::due(due, now)).unwrap_or_default().into(),
        has_due: task.due_date.is_some(),
        late: task.due_date.is_some_and(|due| !task.done() && due < when::day_start(now, 0)),
        reminder: if has_reminder { task.reminder() } else { String::new() }.into(),
        has_reminder,
        repeat: if has_repeat { repeat } else { "" }.into(),
        has_repeat,
        priority: priority_code(&task.priority),
        priority_name: name(&PRIORITIES, &task.priority).into(),
    }
}

fn row_of(task: &Task, now: f64) -> TaskRow {
    let late = task.due_date.is_some_and(|due| !task.done() && due < when::day_start(now, 0));
    let time = task.due_date.filter(|due| when::has_time(*due)).map(when::short_time).unwrap_or_default();
    let repeat = if task.recurring && task.recurrence_rule.as_deref().is_some_and(|rule| !rule.is_empty()) { task.repeat() } else { "" };
    let reminder = if task.due_date.is_some() && task.reminder_minutes_before.is_some() { task.reminder() } else { String::new() };
    TaskRow {
        heading: "".into(),
        group: task.group(now) as i32,
        count: 0,
        folded: false,
        first: false,
        id: task.id.as_str().into(),
        title: task.title.as_str().into(),
        done: task.done(),
        started: task.status == "in_progress",
        due: task.due_date.map(|due| when::due(due, now)).unwrap_or_default().into(),
        late,
        priority: priority_code(&task.priority),
        priority_name: name(&PRIORITIES, &task.priority).into(),
        reminder: reminder.into(),
        repeat: repeat.into(),
        agent: task.is_agent_task,
        time: time.into(),
    }
}

fn detail(task: &Task) -> TaskDetail {
    let mut stamp = format!("Created {}", when::date(task.created_at));
    if let Some(at) = task.completed_at {
        stamp.push_str(&format!(", completed {}", when::date(at)));
    }
    TaskDetail {
        id: task.id.as_str().into(),
        title: task.title.as_str().into(),
        notes: task.description.as_deref().unwrap_or_default().into(),
        status: status_code(&task.status),
        done: task.done(),
        agent: task.is_agent_task,
        instruction: task.ai_instruction.as_deref().unwrap_or_default().into(),
        stamp: stamp.into(),
    }
}

fn parse_day_key(text: &str) -> Option<f64> {
    let mut parts = text.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    when::on(year, month, day)
}

fn day_key(ms: f64) -> String {
    let (y, m) = when::month_of(ms);
    let d = day_number(ms);
    format!("{y:04}-{m:02}-{d:02}")
}

fn day_number(ms: f64) -> u32 {
    use chrono::Datelike;
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|utc| utc.with_timezone(&chrono::Local).day())
        .unwrap_or(1)
}

fn parse_time(text: &str) -> Option<String> {
    let trimmed = text.trim().to_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let (rest, ampm) = if let Some(s) = trimmed.strip_suffix("am") {
        (s.trim(), Some(false))
    } else if let Some(s) = trimmed.strip_suffix("pm") {
        (s.trim(), Some(true))
    } else {
        (trimmed.as_str(), None)
    };
    let (h_str, m_str) = match rest.split_once(':') {
        Some((h, m)) => (h.trim(), m.trim()),
        None => (rest, "0"),
    };
    let mut h: u32 = h_str.parse().ok()?;
    let m: u32 = m_str.parse().ok()?;
    if m > 59 {
        return None;
    }
    match ampm {
        Some(false) => {
            if h == 0 || h > 12 { return None; }
            if h == 12 { h = 0; }
        }
        Some(true) => {
            if h == 0 || h > 12 { return None; }
            if h != 12 { h += 12; }
        }
        None => {
            if h > 23 { return None; }
        }
    }
    Some(format!("{h:02}:{m:02}"))
}

fn send(command: Command) {
    SEND.with_borrow(|tx| {
        if let Some(tx) = tx {
            tx(command);
        }
    });
}

impl Todo {
    fn get(&self, id: &str) -> Option<&Task> {
        self.all.iter().flatten().find(|task| task.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.all.iter_mut().flatten().find(|task| task.id == id)
    }

    fn filtered(&self, now: f64) -> Vec<Task> {
        let mut shown: Vec<Task> = self.all.iter().flatten().filter(|task| task.matches(&self.words)).cloned().collect();
        tasks::sort(&mut shown, now);
        shown
    }

    fn new_dirty(&self) -> bool {
        !self.new.title.trim().is_empty()
            || self.new.due_date.is_some()
            || self.new.priority != "medium"
            || self.new.reminder_minutes_before.is_some()
            || self.new.recurring
            || self.new.is_agent_task
            || self.new.ai_instruction.as_deref().is_some_and(|s| !s.is_empty())
    }

    fn show(&mut self, window: &MainWindow) {
        let now = when::now();
        let app = window.global::<App>();
        let tasks = window.global::<Tasks>();

        let (late, due_today) = self.all.iter().flatten().fold((0, 0), |(late, today), task| {
            match task.group(now) {
                0 => (late + 1, today),
                1 => (late, today + 1),
                _ => (late, today),
            }
        });
        app.set_tasks_due(late + due_today);
        app.set_tasks_late(late > 0);

        let waiting = self.all.is_none();
        let all_count = self.all.as_ref().map_or(0, Vec::len);
        let shown = self.filtered(now);
        let none = !waiting && all_count == 0;
        let no_match = !waiting && all_count > 0 && shown.is_empty();

        tasks.set_waiting(waiting);
        tasks.set_none(none);
        tasks.set_no_match(no_match);
        tasks.set_reminders(settings::read().flag("taskReminders"));
        tasks.set_computer(computer().into());
        tasks.set_undo_keys(model(undo_keys()));
        tasks.set_problem(self.problem.as_str().into());
        tasks.set_deleted(self.deleted.as_ref().map(|t| t.title.as_str()).unwrap_or("").into());

        let open_count = self.all.iter().flatten().filter(|t| !t.done()).count();
        let summary = if waiting {
            String::new()
        } else if late > 0 {
            format!("{open_count} open, {late} overdue")
        } else if due_today > 0 {
            format!("{open_count} open, {due_today} due today")
        } else if open_count > 0 {
            format!("{open_count} open")
        } else {
            "All caught up".into()
        };
        tasks.set_summary(summary.into());
        tasks.set_open_count(open_count as i32);

        let all_done = !waiting && !no_match && open_count == 0 && all_count > 0;
        tasks.set_all_done(all_done);

        // List rows
        let mut rows = Vec::new();
        let mut visible_ids = Vec::new();
        let mut first_heading = true;
        for (group, heading) in GROUPS.iter().enumerate() {
            let group_tasks: Vec<&Task> = shown.iter().filter(|t| t.group(now) == group).collect();
            if group_tasks.is_empty() {
                continue;
            }
            let folded = self.folded.contains(&group);
            rows.push(TaskRow {
                heading: (*heading).into(),
                group: group as i32,
                count: group_tasks.len() as i32,
                folded,
                first: first_heading,
                ..TaskRow::default()
            });
            first_heading = false;
            if !folded {
                for task in group_tasks {
                    visible_ids.push(task.id.clone());
                    rows.push(row_of(task, now));
                }
            }
        }
        if !visible_ids.iter().any(|id| id == &self.cursor) {
            self.cursor = visible_ids.first().cloned().unwrap_or_default();
        }
        tasks.set_list(kept(tasks.get_list(), rows));
        tasks.set_cursor(self.cursor.as_str().into());

        // Board columns
        let columns: Vec<TaskColumn> = [("To do", "todo"), ("In progress", "in_progress"), ("Done", "done")]
            .into_iter()
            .map(|(label, status)| TaskColumn {
                label: label.into(),
                tasks: model(shown.iter().filter(|t| t.status == status).map(|t| row_of(t, now)).collect::<Vec<_>>()),
            })
            .collect();
        tasks.set_columns(model(columns));

        // Calendar month
        let (year, month) = self.month;
        let today_start = when::day_start(now, 0);
        let undated = shown.iter().filter(|t| t.due_date.is_none() && !t.done()).count();
        tasks.set_month(when::month_name(year, month).into());
        tasks.set_undated(if undated > 0 { format!("{undated} without a date") } else { String::new() }.into());
        let mut day_most = 0i32;
        let mut day_more = false;
        let days: Vec<DayCell> = when::weeks(year, month)
            .into_iter()
            .map(|slot| match slot {
                None => DayCell::default(),
                Some(day) => {
                    let Some(at_ms) = when::on(year, month, day) else { return DayCell::default() };
                    let mut day_tasks: Vec<TaskRow> = shown
                        .iter()
                        .filter(|t| t.due_date.is_some_and(|due| when::day_of(due) == at_ms))
                        .map(|t| row_of(t, now))
                        .collect();
                    let total = day_tasks.len();
                    let more = if total > DAY_SHOWN {
                        day_more = true;
                        day_tasks.truncate(DAY_SHOWN);
                        format!("+{} more", total - DAY_SHOWN)
                    } else {
                        String::new()
                    };
                    day_most = day_most.max(day_tasks.len() as i32);
                    DayCell {
                        day: day as i32,
                        at: format!("{year:04}-{month:02}-{day:02}").into(),
                        name: when::full_date(at_ms).into(),
                        today: at_ms == today_start,
                        tasks: model(day_tasks),
                        more: more.into(),
                    }
                }
            })
            .collect();
        tasks.set_day_most(day_most);
        tasks.set_day_more(day_more);
        tasks.set_days(model(days));

        // Composer ("new")
        tasks.set_new(fields_of(&self.new, now));
        tasks.set_new_agent(self.new.is_agent_task);
        tasks.set_new_dirty(self.new_dirty());
        tasks.set_new_busy(self.new_busy);
        tasks.set_new_problem(self.new_problem.as_str().into());

        // Inspector ("open")
        let (detail_value, fields_value, exists) = match self.get(&self.open) {
            Some(selected) => (detail(selected), fields_of(selected, now), true),
            None => (TaskDetail::default(), TaskFields::default(), false),
        };
        if !exists {
            self.open.clear();
        }
        tasks.set_selected(self.open.as_str().into());
        tasks.set_task(detail_value);
        tasks.set_fields(fields_value);
        tasks.set_task_problem(self.task_problem.as_str().into());

        // Due-date picker
        self.show_due(&tasks, now);
    }

    fn show_due(&self, tasks: &Tasks<'_>, now: f64) {
        let (year, month) = self.due_month;
        let current = if self.due_owner == "new" {
            self.new.due_date
        } else {
            self.get(&self.open).and_then(|t| t.due_date)
        };
        let current_day = current.map(when::day_of);
        let today = when::day_start(now, 0);
        let presets = when::soon(now, current);
        let hints: Vec<slint::SharedString> = presets.iter().map(|ms| when::full_date(*ms).into()).collect();
        let days: Vec<DueDay> = when::weeks(year, month)
            .into_iter()
            .map(|slot| match slot {
                None => DueDay::default(),
                Some(day) => {
                    let ms = when::on(year, month, day).unwrap_or(today);
                    DueDay {
                        day: day as i32,
                        name: when::full_date(ms).into(),
                        on: current_day == Some(ms),
                        today: ms == today,
                    }
                }
            })
            .collect();
        tasks.set_due_month(when::month_name(year, month).into());
        tasks.set_due_days(model(days));
        tasks.set_due_hints(model(hints));
        tasks.set_due_has(current.is_some());
        tasks.set_due_time(current.map(when::time_of).unwrap_or_else(|| "09:00".into()).into());
    }

    fn apply_due(&mut self, owner: &str, due: Option<f64>) -> Option<Command> {
        if owner == "new" {
            self.new.due_date = due;
            if due.is_none() {
                self.new.reminder_minutes_before = None;
                self.new.is_agent_task = false;
            }
            return None;
        }
        let open = self.open.clone();
        let task = self.get_mut(&open)?;
        task.due_date = due;
        if due.is_none() {
            task.reminder_minutes_before = None;
            task.is_agent_task = false;
            return Some(Command::ChangeTask {
                id: task.id.clone(),
                changes: json!({ "dueDate": null, "reminderMinutesBefore": null, "isAgentTask": false }),
            });
        }
        Some(Command::ChangeTask { id: task.id.clone(), changes: json!({ "dueDate": due }) })
    }
}

/// What typing in the details changes, or None when it is as it was.
fn typed(task: &Task, field: &str, value: &str) -> Result<Option<Value>, &'static str> {
    let value = value.trim();
    Ok(match field {
        "title" => (!value.is_empty() && value != task.title).then(|| json!({ "title": value })),
        "notes" => (value != task.description.as_deref().unwrap_or("")).then(|| json!({ "description": value })),
        "instruction" => (value != task.ai_instruction.as_deref().unwrap_or("")).then(|| json!({ "aiInstruction": if value.is_empty() { Value::Null } else { value.into() } })),
        "status" => (value != task.status).then(|| json!({ "status": value })),
        "agent" if !value.is_empty() && task.due_date.is_none() => return Err("Set a due date first: K-AI runs the task at that time."),
        "agent" => Some(json!({ "isAgentTask": !value.is_empty() })),
        _ => None,
    })
}

pub fn heard(window: &MainWindow, tasks: Option<Vec<Task>>) {
    OPEN.with_borrow_mut(|todo| {
        todo.all = tasks;
        todo.show(window);
    });
}

pub fn done(window: &MainWindow, work: TaskWork, problem: Option<String>) {
    OPEN.with_borrow_mut(|todo| {
        match work {
            TaskWork::Add => {
                todo.new_busy = false;
                if let Some(why) = problem {
                    todo.new_problem = why;
                } else {
                    todo.new_problem.clear();
                    todo.new = blank();
                    let tasks = window.global::<Tasks>();
                    tasks.set_new_title("".into());
                    tasks.set_new_instruction("".into());
                }
            }
            TaskWork::Change => todo.task_problem = problem.unwrap_or_default(),
            TaskWork::Restore | TaskWork::Toggle | TaskWork::Delete => {
                if let Some(why) = problem {
                    todo.problem = why;
                }
            }
        }
        todo.show(window);
    });
}

pub fn list(name: &str, subject: &str) -> Option<List> {
    if name != "task" {
        return None;
    }
    let (owner, field) = subject.split_once(':')?;
    let items = OPEN.with_borrow(|todo| {
        let task = if owner == "new" { &todo.new } else { todo.get(owner).or_else(|| todo.get(&todo.open))? };
        let items = match field {
            "priority" => PRIORITIES
                .iter()
                .map(|(id, label)| chosen(slint_item(id, label), task.priority == *id))
                .collect(),
            "reminder" => REMINDERS
                .iter()
                .map(|(minutes, label)| {
                    let on = if *minutes < 0 {
                        task.reminder_minutes_before.is_none()
                    } else {
                        task.reminder_minutes_before == Some(f64::from(*minutes))
                    };
                    chosen(slint_item(&minutes.to_string(), label), on)
                })
                .collect(),
            "repeat" => {
                let current = if task.recurring { task.recurrence_rule.as_deref().unwrap_or("") } else { "" };
                REPEATS
                    .iter()
                    .map(|(rule, label)| chosen(slint_item(rule, label), current == *rule))
                    .collect()
            }
            _ => return None,
        };
        Some(items)
    })?;
    Some(List { items, wide: 196.0, ..List::default() })
}

fn slint_item(id: &str, label: &str) -> super::MenuLineItem {
    super::MenuLineItem { id: id.into(), label: label.into(), ..plain() }
}

pub fn pick(window: &MainWindow, menu: &str, subject: &str, id: &str) -> bool {
    if menu != "task" {
        return false;
    }
    let Some((owner, field)) = subject.split_once(':') else { return false };
    let command = OPEN.with_borrow_mut(|todo| {
        let command = if owner == "new" {
            match field {
                "priority" => todo.new.priority = id.into(),
                "reminder" => todo.new.reminder_minutes_before = id.parse::<i32>().ok().filter(|m| *m >= 0).map(f64::from),
                "repeat" => {
                    todo.new.recurring = !id.is_empty();
                    todo.new.recurrence_rule = (!id.is_empty()).then(|| id.into());
                }
                _ => return None,
            }
            None
        } else {
            let open = todo.open.clone();
            let task = todo.get_mut(&open)?;
            let changes = match field {
                "priority" => {
                    task.priority = id.into();
                    json!({ "priority": id })
                }
                "reminder" => {
                    let minutes = id.parse::<i32>().ok().filter(|m| *m >= 0).map(f64::from);
                    task.reminder_minutes_before = minutes;
                    json!({ "reminderMinutesBefore": minutes })
                }
                "repeat" => {
                    let recurring = !id.is_empty();
                    task.recurring = recurring;
                    task.recurrence_rule = recurring.then(|| id.into());
                    json!({ "recurring": recurring, "recurrenceRule": if recurring { Value::from(id) } else { Value::Null } })
                }
                _ => return None,
            };
            Some(Command::ChangeTask { id: task.id.clone(), changes })
        };
        todo.show(window);
        command
    });
    if let Some(command) = command {
        send(command);
    }
    true
}

/// Keeps something from elsewhere as a task.
pub fn keep(title: String, notes: String) { send(Command::AddTask { task: Box::new(Task { title, description: Some(notes), ..blank() }), again: false }); }

pub fn wire(window: &MainWindow, tx: impl Fn(Command) + Clone + 'static) {
    SEND.set(Some(Rc::new(tx)));
    let tasks = window.global::<Tasks>();
    macro_rules! on {
        ($callback:ident, |$window:ident, $todo:ident $(, $given:ident)*| $body:block) => {{
            let weak = window.as_weak();
            tasks.$callback(move |$($given),*| {
                let Some($window) = weak.upgrade() else { return };
                OPEN.with_borrow_mut(|$todo| {
                    $body
                    $todo.show(&$window);
                });
            });
        }};
    }

    on!(on_viewed, |_w, todo, at| {
        todo.view = at.clamp(0, 2);
    });
    on!(on_search, |window, todo| {
        todo.words = window.global::<Tasks>().get_query().into();
    });
    on!(on_remind, |_w, _todo, on| {
        settings::settings_update([("taskReminders".to_string(), json!(on))].into_iter().collect());
        super::remind::check();
    });
    on!(on_select, |_w, todo, id| {
        todo.task_problem.clear();
        todo.open = if id.is_empty() || todo.open == id.as_str() { String::new() } else { id.into() };
        if !todo.open.is_empty() {
            todo.cursor = todo.open.clone();
        }
    });
    on!(on_toggle, |_w, todo, id| {
        if let Some(task) = todo.get_mut(&id) {
            (task.status, task.completed_at) = if task.done() { ("todo".into(), None) } else { ("done".into(), Some(when::now())) };
            send(Command::ToggleTask(id.into()));
        }
    });
    on!(on_remove, |_w, todo, id| {
        if let Some(task) = todo.get(&id).cloned() {
            todo.all.iter_mut().for_each(|all| all.retain(|one| one.id != task.id));
            if todo.open == task.id {
                todo.open.clear();
            }
            todo.deleted = Some(task);
            send(Command::DeleteTask(id.into()));
        }
    });
    on!(on_undo, |_w, todo| {
        if let Some(task) = todo.deleted.take() {
            send(Command::AddTask { task: Box::new(task), again: true });
        }
    });
    on!(on_work_on, |window, todo, id| {
        let Some(task) = todo.get(&id) else { return };
        let parts = [Some(task.title.trim()), task.description.as_deref().map(str::trim), task.ai_instruction.as_deref().map(str::trim)];
        let text = parts.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
        if task.status == "todo" { send(Command::ChangeTask { id: id.to_string(), changes: json!({ "status": "in_progress" }) }); }
        super::github::begin(&window, text);
    });
    on!(on_dismiss, |_w, todo| {
        todo.problem.clear();
    });
    on!(on_fold, |_w, todo, group| {
        let group = group as usize;
        if !todo.folded.remove(&group) {
            todo.folded.insert(group);
        }
    });
    on!(on_step, |_w, todo, by| {
        let now = when::now();
        let shown = todo.filtered(now);
        let ids: Vec<String> = (0..GROUPS.len())
            .filter(|group| !todo.folded.contains(group))
            .flat_map(|group| shown.iter().filter(move |t| t.group(now) == group).map(|t| t.id.clone()))
            .collect();
        if ids.is_empty() {
            return;
        }
        let next = match ids.iter().position(|id| id == &todo.cursor) {
            Some(at) if by > 0 => (at + 1).min(ids.len() - 1),
            Some(at) if by < 0 => at.saturating_sub(1),
            Some(at) => at,
            None => 0,
        };
        todo.cursor = ids[next].clone();
    });
    on!(on_turn, |_w, todo, by| {
        todo.month = if by == 0 { when::month_of(when::now()) } else { when::month_from(todo.month, by) };
    });
    on!(on_more, |_w, todo, at| {
        if let Some(day) = parse_day_key(&at) {
            todo.words = String::new();
            todo.folded.clear();
            todo.view = 0;
            let tasks_ui = _w.global::<Tasks>();
            tasks_ui.set_query("".into());
            tasks_ui.set_view(0);
            if let Some(first) = todo.all.iter().flatten().find(|t| t.due_date.is_some_and(|d| when::day_of(d) == day)) {
                todo.cursor = first.id.clone();
            }
        }
    });
    on!(on_add_on, |window, todo, at| {
        if let Some(day) = parse_day_key(&at) {
            todo.new.due_date = Some(day);
            let tasks_ui = window.global::<Tasks>();
            tasks_ui.set_new_focus(tasks_ui.get_new_focus() + 1);
        }
    });
    on!(on_move, |_w, todo, id, status| {
        let Some(&next) = STATUSES.get(status.clamp(0, 2) as usize) else { return };
        if let Some(task) = todo.get_mut(&id) {
            if task.status != next {
                task.status = next.into();
                task.completed_at = (next == "done").then(when::now);
                send(Command::ChangeTask { id: id.into(), changes: json!({ "status": next }) });
            }
        }
    });
    on!(on_reschedule, |_w, todo, id, at| {
        let Some(day) = parse_day_key(&at) else { return };
        if let Some(task) = todo.get_mut(&id) {
            let offset = task.due_date.map_or(0.0, |old| old - when::day_of(old));
            let due = day + offset;
            task.due_date = Some(due);
            send(Command::ChangeTask { id: id.into(), changes: json!({ "dueDate": due }) });
        }
    });

    // Quick-add line
    on!(on_new_typed, |window, todo| {
        let tasks = window.global::<Tasks>();
        todo.new.title = tasks.get_new_title().into();
        let instruction = tasks.get_new_instruction();
        todo.new.ai_instruction = (!instruction.trim().is_empty()).then(|| instruction.trim().into());
    });
    on!(on_new_agent_flip, |_w, todo| {
        todo.new.is_agent_task = !todo.new.is_agent_task;
        if todo.new.is_agent_task && todo.new.due_date.is_none() {
            todo.new.due_date = Some(when::tomorrow_at_nine(when::now()));
        }
    });
    on!(on_add, |window, todo| {
        let tasks = window.global::<Tasks>();
        let title = tasks.get_new_title().trim().to_string();
        if title.is_empty() || todo.new_busy {
            return;
        }
        if todo.new.is_agent_task && todo.new.due_date.is_none() {
            todo.new_problem = "Set a due date first: K-AI runs the task at that time.".into();
            return;
        }
        let instruction = tasks.get_new_instruction().trim().to_string();
        let task = Task {
            title,
            ai_instruction: (!instruction.is_empty()).then_some(instruction),
            ..todo.new.clone()
        };
        todo.new_busy = true;
        todo.new_problem.clear();
        send(Command::AddTask { task: Box::new(task), again: false });
    });
    on!(on_clear_due, |_w, todo, owner| {
        if let Some(command) = todo.apply_due(&owner, None) {
            send(command);
        }
    });

    // Inspector changes
    on!(on_change, |_w, todo, id, field, value| {
        let target = if id.is_empty() { todo.open.clone() } else { id.into() };
        if let Some(task) = todo.get(&target) {
            match typed(task, &field, &value) {
                Ok(Some(changes)) => {
                    todo.task_problem.clear();
                    if let Some(task) = todo.get_mut(&target) {
                        match field.as_str() {
                            "title" => task.title = value.trim().into(),
                            "notes" => task.description = Some(value.trim().into()),
                            "instruction" => task.ai_instruction = (!value.trim().is_empty()).then(|| value.trim().into()),
                            "status" => {
                                task.status = value.trim().into();
                                task.completed_at = (task.status == "done").then(when::now);
                            }
                            "agent" => task.is_agent_task = !value.trim().is_empty(),
                            _ => {}
                        }
                    }
                    send(Command::ChangeTask { id: target, changes });
                }
                Ok(None) => {}
                Err(why) => todo.task_problem = why.into(),
            }
        }
    });

    // Due-date picker
    on!(on_ask_due, |_w, todo, owner| {
        let owner = owner.to_string();
        todo.due_owner = owner.clone();
        let current = if owner == "new" {
            todo.new.due_date
        } else {
            todo.get(&todo.open).and_then(|t| t.due_date)
        };
        todo.due_month = when::month_of(current.unwrap_or_else(when::now));
    });
    on!(on_due_preset, |_w, todo, at| {
        let now = when::now();
        let current = if todo.due_owner == "new" {
            todo.new.due_date
        } else {
            todo.get(&todo.open).and_then(|t| t.due_date)
        };
        let presets = when::soon(now, current);
        if let Some(&due) = presets.get(at as usize) {
            let owner = todo.due_owner.clone();
            if let Some(command) = todo.apply_due(&owner, Some(due)) {
                send(command);
            }
        }
    });
    on!(on_due_turn, |_w, todo, by| {
        todo.due_month = when::month_from(todo.due_month, by);
    });
    on!(on_due_pick, |_w, todo, day| {
        if day <= 0 {
            return;
        }
        let (year, month) = todo.due_month;
        let Some(picked_day) = when::on(year, month, day as u32) else { return };
        let current = if todo.due_owner == "new" {
            todo.new.due_date
        } else {
            todo.get(&todo.open).and_then(|t| t.due_date)
        };
        let offset = current.map_or(0.0, |old| old - when::day_of(old));
        let owner = todo.due_owner.clone();
        if let Some(command) = todo.apply_due(&owner, Some(picked_day + offset)) {
            send(command);
        }
    });
    let weak = window.as_weak();
    tasks.on_due_at(move |time| {
        let Some(hhmm) = parse_time(&time) else { return false };
        let Some(window) = weak.upgrade() else { return false };
        let command = OPEN.with_borrow_mut(|todo| {
            let owner = todo.due_owner.clone();
            let current = if owner == "new" {
                todo.new.due_date
            } else {
                todo.get(&todo.open).and_then(|t| t.due_date)
            };
            let Some(current) = current else { return None };
            let next = when::at_time(when::day_of(current), &hhmm)?;
            let command = todo.apply_due(&owner, Some(next));
            todo.show(&window);
            command
        });
        if let Some(command) = command {
            send(command);
        }
        true
    });

    // Keep unused helper quiet on targets where day_key isn't called directly yet.
    let _ = day_key;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(task: Task) -> Todo {
        Todo { open: task.id.clone(), all: Some(vec![task]), ..Todo::default() }
    }

    #[test]
    fn a_new_day_keeps_the_time() {
        let hour = 3_600_000.0;
        let day = when::on(2026, 7, 15).unwrap();
        let mut todo = with(Task { id: "t".into(), due_date: Some(day + 9.0 * hour), ..blank() });
        let next = when::on(2026, 7, 20).unwrap();
        let Some(Command::ChangeTask { changes, .. }) = todo.apply_due("open", Some(next + 9.0 * hour)) else { panic!() };
        assert_eq!(changes, json!({ "dueDate": next + 9.0 * hour }));
        let Some(Command::ChangeTask { changes, .. }) = todo.apply_due("open", None) else { panic!() };
        assert_eq!(changes, json!({ "dueDate": null, "reminderMinutesBefore": null, "isAgentTask": false }));
    }

    #[test]
    fn only_real_changes_are_sent() {
        let task = Task { id: "t".into(), title: "T".into(), ..blank() };
        assert_eq!(typed(&task, "title", " "), Ok(None));
        assert_eq!(typed(&task, "title", "T "), Ok(None));
        assert_eq!(typed(&task, "notes", "n"), Ok(Some(json!({ "description": "n" }))));
        assert!(typed(&task, "agent", "on").is_err());
    }

    #[test]
    fn parses_time_strings() {
        assert_eq!(parse_time("9:30am").as_deref(), Some("09:30"));
        assert_eq!(parse_time("12am").as_deref(), Some("00:00"));
        assert_eq!(parse_time("12:15 pm").as_deref(), Some("12:15"));
        assert_eq!(parse_time("17:45").as_deref(), Some("17:45"));
        assert_eq!(parse_time("25:00"), None);
    }
}
