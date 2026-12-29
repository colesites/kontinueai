// Times the way the app says them: "3h" in a list, "Yesterday, 4:05 PM" under
// a message, "Tomorrow, 9:00 AM" on a task.

use chrono::{DateTime, Datelike, Days, Local, NaiveTime, TimeZone, Timelike};

pub fn now() -> f64 {
    Local::now().timestamp_millis() as f64
}

fn local(ms: f64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms as i64).single().unwrap_or_default()
}

/// Compact age: now, 5m, 3h, 2d, 3w, 4mo, 2y.
pub fn age(ms: f64, now: f64) -> String {
    let minutes = ((now - ms) / 60_000.0) as i64;
    let (hour, day) = (60, 1_440);
    match minutes {
        m if m < 1 => "now".into(),
        m if m < hour => format!("{m}m"),
        m if m < day => format!("{}h", m / hour),
        m if m < 7 * day => format!("{}d", m / day),
        m if m < 30 * day => format!("{}w", m / (7 * day)),
        m if m < 365 * day => format!("{}mo", m / (30 * day)),
        m => format!("{}y", m / (365 * day)),
    }
}

fn clock(at: DateTime<Local>) -> String {
    at.format("%-I:%M %p").to_string()
}

/// "9:41 AM", in your own time.
pub fn clock_of(ms: f64) -> String {
    clock(local(ms))
}

fn days_between(from: DateTime<Local>, to: DateTime<Local>) -> i64 {
    (to.date_naive() - from.date_naive()).num_days()
}

/// Under a message.
pub fn stamp(ms: f64, now: f64) -> String {
    let at = local(ms);
    let day = match days_between(at, local(now)) {
        ..=0 => return clock(at),
        1 => "Yesterday".to_string(),
        2..=6 => at.format("%a").to_string(),
        _ => at.format("%b %-d").to_string(),
    };
    format!("{day}, {}", clock(at))
}

/// "3:05 PM", or "Tue 3:05 PM" on another day.
pub fn time_ahead(ms: f64, now: f64) -> String {
    let at = local(ms);
    if days_between(local(now), at) == 0 { clock(at) } else { format!("{} {}", at.format("%a"), clock(at)) }
}

/// "08:30" → "8:30 AM"
pub fn of_day(time: &str) -> String {
    NaiveTime::parse_from_str(time, "%H:%M").map_or_else(|_| time.into(), |at| at.format("%-I:%M %p").to_string())
}

/// "in 2h 13m", "in 45m", "in under a minute"
pub fn countdown(ms: f64, now: f64) -> String {
    let left = ms - now;
    if left <= 60_000.0 {
        return "in under a minute".into();
    }
    let minutes = (left / 60_000.0).round() as u64;
    match (minutes / 1440, minutes % 1440 / 60, minutes % 60) {
        (0, 0, m) => format!("in {m}m"),
        (0, h, 0) => format!("in {h}h"),
        (0, h, m) => format!("in {h}h {m}m"),
        (d, h, _) => format!("in {d}d {h}h"),
    }
}

/// "Resets 5:00 PM", "Resets Tue 5:00 PM", or the date when it is far off.
pub fn resets(ms: f64, now: f64) -> String {
    if ms - now > 6.0 * 86_400_000.0 { format!("Resets {}", local(ms).format("%b %-d")) } else { format!("Resets {}", time_ahead(ms, now)) }
}

/// "Resets Jan 1"
pub fn resets_on(ms: f64) -> String { format!("Resets {}", local(ms).format("%b %-d")) }

pub fn hour(ms: f64) -> u32 { local(ms).hour() }

/// Monday is 0.
pub fn weekday(ms: f64) -> usize { local(ms).weekday().num_days_from_monday() as usize }

/// "2026-05-20", `back` days ago.
pub fn plain_day(now: f64, back: u64) -> String { (local(now).date_naive() - Days::new(back)).to_string() }

/// Midnight on the first of next month.
pub fn next_month(now: f64) -> f64 {
    let at = local(now);
    let (year, month) = if at.month() == 12 { (at.year() + 1, 1) } else { (at.year(), at.month() + 1) };
    on(year, month, 1).unwrap_or(now)
}

/// Nine o'clock tomorrow morning.
pub fn tomorrow_at_nine(now: f64) -> f64 {
    let day = local(now).date_naive() + chrono::Days::new(1);
    let at = day.and_hms_opt(9, 0, 0).and_then(|at| at.and_local_timezone(chrono::Local).earliest());
    at.map_or(now + 86_400_000.0, |at| at.timestamp_millis() as f64)
}

/// A due date; one with no time of day is kept at local midnight.
pub fn due(ms: f64, now: f64) -> String {
    let (at, today) = (local(ms), local(now));
    let day = match days_between(today, at) {
        0 => "Today".to_string(),
        1 => "Tomorrow".to_string(),
        -1 => "Yesterday".to_string(),
        2..=6 => at.format("%a").to_string(),
        _ if at.year() == today.year() => at.format("%b %-d").to_string(),
        _ => at.format("%b %-d, %Y").to_string(),
    };
    if has_time(ms) { format!("{day}, {}", clock(at)) } else { day }
}

pub fn has_time(ms: f64) -> bool {
    let at = local(ms);
    at.hour() != 0 || at.minute() != 0
}

pub fn date(ms: f64) -> String {
    local(ms).format("%b %-d, %Y").to_string()
}

/// Local midnight, `ahead` days from today.
pub fn day_start(now: f64, ahead: u64) -> f64 {
    let day = local(now).date_naive() + Days::new(ahead);
    midnight(day)
}

/// "5 min ago", or the date once a week has passed.
pub fn ago(ms: f64, now: f64) -> String {
    let minutes = ((now - ms) / 60_000.0).max(0.0) as u64;
    match (minutes / 1440, minutes / 60, minutes) {
        (0, 0, 0) => "just now".into(),
        (0, 0, m) => format!("{m} min ago"),
        (0, h, _) => format!("{h} hr ago"),
        (d @ ..7, ..) => format!("{d} d ago"),
        _ => local(ms).format("%b %-d").to_string(),
    }
}

/// "17:30"
pub fn time_of(ms: f64) -> String { local(ms).format("%H:%M").to_string() }

/// "HH:MM" on the day that starts at `day`.
pub fn at_time(day: f64, time: &str) -> Option<f64> {
    let at = local(day).date_naive().and_time(NaiveTime::parse_from_str(time, "%H:%M").ok()?);
    Some(at.and_local_timezone(Local).earliest()?.timestamp_millis() as f64)
}

/// "Today", "Tomorrow", "Wed, Jan 7"
pub fn day_name(day: f64, now: f64) -> String {
    match days_between(local(now), local(day)) {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        _ => local(day).format("%a, %b %-d").to_string(),
    }
}

/// Local midnight of the day `ms` is in.
pub fn day_of(ms: f64) -> f64 {
    midnight(local(ms).date_naive())
}

fn midnight(day: chrono::NaiveDate) -> f64 {
    // Where clocks change at midnight there may be none: take the next hour.
    let start = day.and_time(NaiveTime::MIN);
    let at = start.and_local_timezone(Local).earliest().or_else(|| (start + chrono::Duration::hours(1)).and_local_timezone(Local).earliest());
    at.map(|at| at.timestamp_millis() as f64).unwrap_or_default()
}

pub fn on(year: i32, month: u32, day: u32) -> Option<f64> {
    chrono::NaiveDate::from_ymd_opt(year, month, day).map(midnight)
}

/// A month as its year and number.
pub fn month_of(ms: f64) -> (i32, u32) { (local(ms).year(), local(ms).month()) }

/// `by` months from it.
pub fn month_from((year, month): (i32, u32), by: i32) -> (i32, u32) {
    let at = year * 12 + month as i32 - 1 + by;
    (at.div_euclid(12), at.rem_euclid(12) as u32 + 1)
}

/// "December 2026"
pub fn month_name(year: i32, month: u32) -> String { on(year, month, 1).map(|at| local(at).format("%B %Y").to_string()).unwrap_or_default() }

/// The days of a month in weeks that start on Sunday; None before the first and after the last.
pub fn weeks(year: i32, month: u32) -> Vec<Option<u32>> {
    let Some(first) = chrono::NaiveDate::from_ymd_opt(year, month, 1) else { return Vec::new() };
    let mut days: Vec<_> = vec![None; first.weekday().num_days_from_sunday() as usize];
    days.extend((1..=31).take_while(|day| first.with_day(*day).is_some()).map(Some));
    days.resize(days.len().next_multiple_of(7), None);
    days
}

/// "Monday, December 28, 2026"
pub fn full_date(ms: f64) -> String { local(ms).format("%A, %B %-d, %Y").to_string() }

/// "29 December 2026, 14:05"
pub fn exact(ms: f64) -> String { local(ms).format("%-d %B %Y, %H:%M").to_string() }

/// "9:00am"
pub fn short_time(ms: f64) -> String { local(ms).format("%-I:%M%P").to_string() }

/// What the "Today", "Tomorrow" and "Next week" buttons mean: at the time it
/// has now or nine, and today never in the past.
pub fn soon(now: f64, current: Option<f64>) -> [f64; 3] {
    let time = current.map_or("09:00".to_string(), time_of);
    let at = |ahead: u64| at_time(day_start(now, ahead), &time).unwrap_or(now);
    let today = Some(at(0)).filter(|at| *at > now).or_else(|| at_time(day_start(now, 0), &format!("{:02}:00", (hour(now) + 1).min(23)))).unwrap_or(now);
    let weekday = local(now).weekday().num_days_from_sunday();
    [today, at(1), at(u64::from(match (8 - weekday) % 7 { 0 => 7, ahead => ahead }))]
}

/// A moment as services write it: "2026-12-28T13:05:00Z".
pub fn read(text: &str) -> Option<f64> { DateTime::parse_from_rfc3339(text).ok().map(|at| at.timestamp_millis() as f64) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_short() {
        let hour = 3_600_000.0;
        let day = 24.0 * hour;
        for (ago, said) in [(0.0, "now"), (5.0 * hour, "5h"), (2.0 * day, "2d"), (15.0 * day, "2w"), (100.0 * day, "3mo"), (800.0 * day, "2y")] {
            assert_eq!(age(1e12 - ago, 1e12), said);
        }
    }

    #[test]
    fn months_come_in_whole_weeks() {
        let days = weeks(2026, 12);
        assert_eq!((days.len(), days[1], days[2], days[32], days[33]), (35, None, Some(1), Some(31), None));
        assert_eq!(weeks(2026, 2).len(), 28);
        assert_eq!((month_from((2026, 12), 1), month_from((2026, 1), -1)), ((2027, 1), (2025, 12)));
    }

    #[test]
    fn soon_is_never_in_the_past() {
        // A Monday, at one in the afternoon.
        let now = at_time(on(2026, 12, 28).unwrap(), "13:20").unwrap();
        assert_eq!(soon(now, None).map(|at| due(at, now)), ["Today, 2:00 PM", "Tomorrow, 9:00 AM", "Jan 4, 2027, 9:00 AM"]);
        let evening = at_time(on(2026, 12, 28).unwrap(), "18:30");
        assert_eq!(due(soon(now, evening)[0], now), "Today, 6:30 PM");
    }

    #[test]
    fn dates_are_said_from_today() {
        let noon = on(2026, 7, 15).unwrap() + 12.0 * 3_600_000.0;
        assert_eq!(stamp(noon, noon), "12:00 PM");
        assert_eq!(stamp(on(2026, 7, 14).unwrap(), noon), "Yesterday, 12:00 AM");
        assert_eq!(due(day_start(noon, 0), noon), "Today");
        assert_eq!(due(day_start(noon, 1), noon), "Tomorrow");
        assert_eq!(due(noon - 24.0 * 3_600_000.0, noon), "Yesterday, 12:00 PM");
        assert_eq!(due(on(2027, 1, 2).unwrap(), noon), "Jan 2, 2027");
        assert!(on(2026, 2, 30).is_none());
    }
}
