// Threads you are done with, and ones you don't want to see for a while. Both
// leave the list for a section of their own, and come back when there is news.

use serde::{Deserialize, Serialize};

use super::view::Mood;
use crate::backend::Chat;
use crate::when;

/// Nothing for this long: a thread settles by itself.
pub const QUIET: f64 = 3.0 * 86_400_000.0;
/// The server's clock and this one don't agree to the second.
const SLACK: f64 = 3_000.0;
const HOUR: f64 = 3_600_000.0;

/// What you said about a thread, and when.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rest {
    pub at: f64,
    /// Snoozed until then; 0 is until you bring it back.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<f64>,
    /// You brought it back: it stays listed, however old it is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

impl Rest {
    pub fn settled(now: f64) -> Self { Self { at: now, ..Self::default() } }
    pub fn snoozed(now: f64, until: f64) -> Self { Self { at: now, until: Some(until), open: false } }
    pub fn back(now: f64) -> Self { Self { at: now, until: None, open: true } }

    /// Its time came between these two moments.
    pub fn wakes(&self, before: f64, now: f64) -> bool { self.until.is_some_and(|until| until > before && until <= now) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stand { Listed, Snoozed, Settled }

pub fn stand(chat: &Chat, mood: Mood, rest: Option<&Rest>, front: bool, now: f64) -> Stand {
    if matches!(mood, Mood::Working | Mood::Needs) {
        return Stand::Listed;
    }
    let stirred = match rest {
        Some(Rest { until: Some(until), .. }) if *until <= 0.0 || now < *until => return Stand::Snoozed,
        Some(Rest { until: Some(until), .. }) => chat.updated_at.max(*until),
        Some(rest) if rest.open => chat.updated_at.max(rest.at),
        Some(rest) if chat.updated_at <= rest.at + SLACK => return Stand::Settled,
        _ => chat.updated_at,
    };
    if chat.pinned() || front || mood == Mood::Done || now - stirred <= QUIET { Stand::Listed } else { Stand::Settled }
}

/// How long to snooze: what it is called, and until when.
pub fn choices(now: f64) -> Vec<(&'static str, f64)> {
    let monday = 7 - when::weekday(now) as u64;
    vec![
        ("In 1 hour", now + HOUR),
        ("In 3 hours", now + 3.0 * HOUR),
        ("Tomorrow", when::tomorrow_at_nine(now)),
        ("Next week", when::at_time(when::day_start(now, monday), "09:00").unwrap_or(now + 168.0 * HOUR)),
    ]
}

/// "2h", "45m", "3 days", "17:30" or "5pm": the next time it is that.
pub fn typed(words: &str, now: f64) -> Option<f64> {
    let words = words.trim().to_lowercase();
    let digits = words.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(words.len());
    let (number, unit) = (&words[..digits], words[digits..].trim());
    let clock = |hour: f64, minute: f64| {
        let at = when::at_time(when::day_start(now, 0), &format!("{:02}:{:02}", hour as u32, minute as u32))?;
        if at > now { Some(at) } else { when::at_time(when::day_start(now, 1), &format!("{:02}:{:02}", hour as u32, minute as u32)) }
    };
    let number: f64 = number.parse().ok()?;
    let length = match unit {
        "m" | "min" | "mins" | "minute" | "minutes" => HOUR / 60.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => HOUR,
        "d" | "day" | "days" => 24.0 * HOUR,
        "w" | "week" | "weeks" => 168.0 * HOUR,
        "am" | "pm" if (1.0..=12.0).contains(&number) => return clock(number % 12.0 + if unit == "pm" { 12.0 } else { 0.0 }, 0.0),
        _ => {
            let minute: f64 = unit.strip_prefix(':')?.parse().ok()?;
            return (number < 24.0 && minute < 60.0).then(|| clock(number, minute))?;
        }
    };
    (number > 0.0 && number * length <= 366.0 * 24.0 * HOUR).then(|| now + number * length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_rests_until_there_is_news() {
        let now = when::now();
        let chat = |ago: f64| serde_json::from_value::<Chat>(serde_json::json!({ "_id": "a", "title": "a", "updatedAt": now - ago })).unwrap();
        let day = 24.0 * HOUR;
        let look = |ago: f64, rest: Option<Rest>, mood| stand(&chat(ago), mood, rest.as_ref(), false, now);
        assert_eq!((look(day, None, Mood::None), look(9.0 * day, None, Mood::None)), (Stand::Listed, Stand::Settled));
        // You settled it an hour ago; something was said since.
        assert_eq!(look(2.0 * HOUR, Some(Rest::settled(now - HOUR)), Mood::None), Stand::Settled);
        assert_eq!(look(0.0, Some(Rest::settled(now - HOUR)), Mood::None), Stand::Listed);
        assert_eq!(look(2.0 * HOUR, Some(Rest::settled(now - HOUR)), Mood::Working), Stand::Listed);
        assert_eq!(look(9.0 * day, Some(Rest::back(now)), Mood::None), Stand::Listed);
        // Snoozed ones stay away until their time, unless they need you.
        for until in [0.0, now + HOUR] {
            assert_eq!(look(0.0, Some(Rest::snoozed(now, until)), Mood::Done), Stand::Snoozed);
            assert_eq!(look(0.0, Some(Rest::snoozed(now, until)), Mood::Needs), Stand::Listed);
        }
        let woke = Rest::snoozed(now - day, now - 500.0);
        assert!(look(9.0 * day, Some(woke.clone()), Mood::None) == Stand::Listed && woke.wakes(now - 1000.0, now) && !woke.wakes(now, now + 1000.0));
    }

    #[test]
    fn a_time_can_be_typed() {
        let now = when::at_time(when::day_start(when::now(), 0), "12:00").unwrap();
        assert_eq!((typed("2h", now), typed("45 min", now), typed("3 days", now)), (Some(now + 2.0 * HOUR), Some(now + 0.75 * HOUR), Some(now + 72.0 * HOUR)));
        assert_eq!((typed("17:30", now), typed("5pm", now)), (Some(now + 5.5 * HOUR), Some(now + 5.0 * HOUR)));
        assert!(typed("9:00", now).is_some_and(|at| at > now + 19.0 * HOUR && at < now + 23.0 * HOUR));
        assert_eq!([typed("", now), typed("soon", now), typed("25:00", now), typed("0h", now)], [None; 4]);
        assert!(choices(now).iter().all(|(_, at)| *at > now));
    }
}
