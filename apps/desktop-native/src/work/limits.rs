// Spotting "you hit a usage limit" in a failed turn, and when it lifts.

use std::sync::LazyLock;

use chrono::{Datelike, Days, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use regex::Regex;

use crate::side::usage::Saved;

macro_rules! pattern {
    ($name:ident, $words:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($words).expect("a pattern"));
    };
}
pattern!(MARKER, r"\s*\[\[limit-reset:(\d+)\]\]");
pattern!(WORDS, r"(?i)usage limit|rate[ -]?limit|limit reached|reached your (?:usage |message )?limit|hit (?:your|the) (?:usage |message |weekly |daily )?limit|out of (?:extra )?usage|quota|too many requests|\b429\b|limit (?:will )?resets?|session limit|weekly limit|5-hour limit");
pattern!(EPOCH, r"\|(\d{10,13})\b");
pattern!(IN, r"(?i)\bin\s+((?:\d+(?:\.\d+)?\s*(?:days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)\b[\s,and]*)+)");
pattern!(SPAN, r"(?i)(\d+(?:\.\d+)?)\s*([dhms])");
pattern!(DATED, r"(?i)\b([A-Z][a-z]{2,8})\.? (\d{1,2})(?:st|nd|rd|th)?,? (\d{4}),? (\d{1,2}:\d{2})\s?([AP]M)");
pattern!(ISO, r"\b\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?");
pattern!(CLOCK, r"(?i)\b(?:resets?|reset at|try again at|available (?:again )?at|until)\s+(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?\b");
// "resets Jan 3, 9am", "resets Sat 9:00 PM": a day, then the time on it.
pattern!(DAY, r"(?i)\b(?:resets?|again|until|available)\s+(?:at |on )?([a-z]{3,9})\.?,?\s+(?:(\d{1,2})(?:st|nd|rd|th)?,?\s+)?(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)\b");
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// Without the note the server leaves for the app.
pub fn clean(said: &str) -> String {
    MARKER.replace(said, "").trim().to_string()
}

/// None when it isn't a limit; inside, when it lifts, if that is known.
pub fn hit(said: &str, known: Option<f64>, now: f64) -> Option<Option<f64>> {
    if let Some(found) = MARKER.captures(said) {
        return Some(found[1].parse().ok());
    }
    if known.is_some() {
        return Some(known);
    }
    WORDS.is_match(said).then(|| resets(said, now))
}

fn local(at: NaiveDateTime) -> Option<f64> {
    Local.from_local_datetime(&at).earliest().map(|at| at.timestamp_millis() as f64)
}

/// The hour on a 24-hour clock.
fn hour(said: u32, half: Option<&str>) -> u32 {
    match half.map(str::to_lowercase).as_deref() {
        Some("pm") if said < 12 => said + 12,
        Some("am") if said == 12 => 0,
        _ => said,
    }
}

/// A named day with a time on it, the next one from now.
fn on_a_day(said: &str, now: f64) -> Option<f64> {
    let found = DAY.captures(said)?;
    let name = found[1].to_lowercase();
    let time = NaiveTime::from_hms_opt(hour(found[3].parse().ok()?, found.get(5).map(|half| half.as_str())), found.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or_default(), 0)?;
    let utc = said.contains("(UTC)");
    let today = if utc { Utc.timestamp_millis_opt(now as i64).single()?.date_naive() } else { Local.timestamp_millis_opt(now as i64).single()?.date_naive() };
    let ms = |day: NaiveDate| if utc { Some(day.and_time(time).and_utc().timestamp_millis() as f64) } else { local(day.and_time(time)) };
    let next = |days: &mut dyn Iterator<Item = NaiveDate>| days.filter_map(ms).find(|at| *at > now);
    if let Some(month) = MONTHS.iter().position(|one| name.starts_with(one)) {
        let day: u32 = found.get(2)?.as_str().parse().ok()?;
        return next(&mut (0..2).filter_map(|years| NaiveDate::from_ymd_opt(today.year() + years, month as u32 + 1, day)));
    }
    let weekday = DAYS.iter().position(|one| name.starts_with(one)).filter(|_| found.get(2).is_none())?;
    next(&mut (0..8).filter_map(|ahead| today.checked_add_days(Days::new(ahead))).filter(|day| day.weekday().num_days_from_monday() as usize == weekday))
}

/// What the account says now, against what the agent said when it stopped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Now { Same, Lifts(f64), Lifted }

/// Agents often give the reset of another window than the one that is full, or
/// none, so what the account says counts, once it was asked after the limit.
pub fn check(said: Option<&Saved>, hit: f64, now: f64) -> Now {
    let Some(said) = said.filter(|one| one.at > hit && !one.limits.is_empty()) else { return Now::Same };
    let full = said.limits.iter().filter(|one| one.percent >= 99.5).filter_map(|one| one.resets_at).filter(|at| *at > now);
    // Every full window has to empty first.
    if let Some(at) = full.max_by(f64::total_cmp) {
        return Now::Lifts(at);
    }
    // A minute, so the account has counted the turn that hit it.
    let room = said.limits.iter().all(|one| crate::side::usage::now_used(one, now) < 90.0);
    if room && said.at > hit + 60_000.0 { Now::Lifted } else { Now::Same }
}

fn resets(said: &str, now: f64) -> Option<f64> {
    if let Some(found) = EPOCH.captures(said) {
        let at: f64 = found[1].parse().ok()?;
        return Some(if at < 1e12 { at * 1000.0 } else { at });
    }
    if let Some(found) = IN.captures(said) {
        let ms: f64 = SPAN.captures_iter(&found[1]).filter_map(|part| {
            let each = match part[2].to_lowercase().as_str() { "d" => 86_400_000.0, "h" => 3_600_000.0, "m" => 60_000.0, _ => 1000.0 };
            Some(part[1].parse::<f64>().ok()? * each)
        }).sum();
        if ms > 0.0 {
            return Some(now + ms);
        }
    }
    if let Some(found) = DATED.captures(said) {
        let date = format!("{} {} {} {} {}", &found[1][..3], &found[2], &found[3], &found[4], found[5].to_uppercase());
        if let Ok(at) = NaiveDateTime::parse_from_str(&date, "%b %d %Y %I:%M %p") {
            return local(at);
        }
    }
    if let Some(found) = ISO.find(said) {
        let at = chrono::DateTime::parse_from_rfc3339(found.as_str()).map(|at| at.timestamp_millis() as f64).ok();
        return at.or_else(|| NaiveDateTime::parse_from_str(found.as_str().get(..16)?, "%Y-%m-%dT%H:%M").ok().and_then(local));
    }
    if let Some(at) = on_a_day(said, now) {
        return Some(at);
    }
    let found = CLOCK.captures(said)?;
    let (minute, half): (Option<u32>, _) = (found.get(2).and_then(|m| m.as_str().parse().ok()), found.get(3).map(|half| half.as_str()));
    if minute.is_none() && half.is_none() {
        return None;
    }
    let time = NaiveTime::from_hms_opt(hour(found[1].parse().ok()?, half), minute.unwrap_or_default(), 0)?;
    if said.contains("(UTC)") {
        let today = Utc.timestamp_millis_opt(now as i64).single()?.date_naive();
        let at = today.and_time(time).and_utc().timestamp_millis() as f64;
        return Some(if at > now { at } else { at + 86_400_000.0 });
    }
    let today = Local.timestamp_millis_opt(now as i64).single()?.date_naive();
    let at = local(today.and_time(time))?;
    if at > now { Some(at) } else { local(today.succ_opt()?.and_time(time)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_told_from_other_errors() {
        assert_eq!(hit("Could not read the file", None, 0.0), None);
        assert_eq!(hit("No credits left [[limit-reset:1700]]", None, 0.0), Some(Some(1700.0)));
        assert_eq!(hit("Rate limit reached", None, 0.0), Some(None));
        assert_eq!(hit("Claude AI usage limit reached|1749924000", None, 0.0), Some(Some(1749924000000.0)));
        assert_eq!(hit("quota: try again in 2 hours and 13 minutes", None, 5.0), Some(Some(7_980_005.0)));
        assert_eq!(clean("Out of usage. [[limit-reset:9]]"), "Out of usage.");
    }

    #[test]
    fn a_time_of_day_is_the_next_one() {
        let noon = local(NaiveDateTime::parse_from_str("2026-11-09 12:00", "%Y-%m-%d %H:%M").unwrap()).unwrap();
        assert_eq!(hit("5-hour limit, resets 3pm", None, noon), Some(Some(noon + 3.0 * 3.6e6)));
        assert_eq!(hit("5-hour limit, resets at 11:30 AM", None, noon), Some(Some(noon + 23.5 * 3.6e6)));
        assert_eq!(hit("usage limit, try again at Nov 9th, 2026 3:05 PM", None, noon), Some(Some(noon + 3.0 * 3.6e6 + 3e5)));
        assert_eq!(hit("usage limit, resets 7", None, noon), Some(None));
        // The 9th was a Monday.
        assert_eq!(hit("You've hit your weekly limit, resets Nov 11, 9am (Africa/Lagos)", None, noon), Some(Some(noon + 45.0 * 3.6e6)));
        assert_eq!(hit("weekly limit, resets Sat 9:30 PM", None, noon), Some(Some(noon + (5.0 * 24.0 + 9.5) * 3.6e6)));
        assert_eq!(hit("weekly limit, resets Monday at 3pm", None, noon), Some(Some(noon + 3.0 * 3.6e6)));
    }

    #[test]
    fn the_account_knows_better_than_the_agent() {
        use crate::side::usage::Limit;
        let said = |at: f64, limits: &[(f64, f64)]| Saved { at, limits: limits.iter().map(|(percent, at)| Limit { label: String::new(), percent: *percent, resets_at: Some(*at) }).collect(), ..Saved::default() };
        assert_eq!(check(None, 0.0, 10.0), Now::Same);
        assert_eq!(check(Some(&said(5.0, &[(100.0, 90.0)])), 6.0, 10.0), Now::Same);
        assert_eq!(check(Some(&said(7.0, &[(100.0, 90.0), (100.0, 500.0), (80.0, 900.0)])), 6.0, 10.0), Now::Lifts(500.0));
        assert_eq!(check(Some(&said(7.0, &[(20.0, 90.0)])), 6.0, 10.0), Now::Same);
        assert_eq!(check(Some(&said(70_000.0, &[(20.0, 9e9), (40.0, 9e9)])), 6.0, 80_000.0), Now::Lifted);
        assert_eq!(check(Some(&said(70_000.0, &[(97.0, 9e9)])), 6.0, 80_000.0), Now::Same);
    }
}
