//! Times in words. The computer's time zone is not known here, so the last
//! days are told by their distance and only older ones by the calendar.
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(super) fn text(when: SystemTime, now: SystemTime) -> String {
    // A clock that was set back must not make a save from the future.
    let ago = now.duration_since(when).unwrap_or_default().as_secs();
    let count = |n: u64, what: &str| {
        let s = if n == 1 { "" } else { "s" };
        format!("{n} {what}{s} ago")
    };
    match ago {
        0..60 => "Just now".into(),
        60..3600 => count(ago / 60, "minute"),
        3600..DAY => count(ago / 3600, "hour"),
        _ if ago < 7 * DAY => count(ago / DAY, "day"),
        _ => day(when),
    }
}

/// "14 March 2026"
fn day(when: SystemTime) -> String {
    let secs = when.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (y, m, d) = calendar(secs.as_secs() / DAY);
    format!("{d} {} {y}", MONTHS[m])
}
/// Year, month from zero and day of a number of days since 1970.
fn calendar(mut days: u64) -> (u64, usize, u64) {
    let leap = |y: u64| y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400);
    let mut year = 1970;
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 0;
    loop {
        let long = match month {
            1 => 28 + u64::from(leap(year)),
            3 | 5 | 8 | 10 => 30,
            _ => 31,
        };
        if days < long || month == 11 {
            return (year, month, days + 1);
        }
        days -= long;
        month += 1;
    }
}

/// Playing time in hours and minutes.
pub(in crate::gate) fn span(secs: u64) -> Option<String> {
    match (secs / 3600, secs / 60 % 60) {
        _ if secs == 0 => None,
        (0, 0) => Some("less than a minute".into()),
        (0, m) => Some(format!("{m} min")),
        (h, m) => Some(format!("{h} h {m} min")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn times_are_told_in_words() {
        let at = |s: u64| UNIX_EPOCH + Duration::from_secs(s);
        // 14 March 2026, noon.
        let now = at(1_773_489_600);
        let ago = |s: u64| text(now - Duration::from_secs(s), now);
        assert_eq!(ago(5), "Just now");
        assert_eq!(ago(61), "1 minute ago");
        assert_eq!(ago(2 * 3600 + 5), "2 hours ago");
        assert_eq!(ago(6 * DAY), "6 days ago");
        assert_eq!(ago(14 * DAY), "28 February 2026");
        assert_eq!(text(now + Duration::from_secs(99), now), "Just now");
        assert_eq!(day(at(951_782_400)), "29 February 2000");
        assert_eq!(day(at(0)), "1 January 1970");
        assert_eq!(span(0), None);
        assert_eq!(span(59).unwrap(), "less than a minute");
        assert_eq!(span(12_340).unwrap(), "3 h 25 min");
    }
}
