//! Time helpers. Timestamps are Unix milliseconds everywhere.

/// Short, friendly "how long ago" text, e.g. `just now`, `5 min ago`, `3 days ago`.
pub fn relative(now_ms: i64, then_ms: i64) -> String {
    let secs = (now_ms - then_ms).max(0) / 1000;
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    match () {
        _ if secs < 45 => "just now".into(),
        _ if mins < 60 => format!("{} min ago", mins.max(1)),
        _ if hours < 24 => plural(hours, "hour"),
        _ if days < 7 => plural(days, "day"),
        _ if days < 35 => plural(days / 7, "week"),
        _ if days < 365 => plural(days / 30, "month"),
        _ => plural(days / 365, "year"),
    }
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

#[cfg(test)]
mod tests {
    use super::relative;

    const MIN: i64 = 60_000;
    const HOUR: i64 = 60 * MIN;
    const DAY: i64 = 24 * HOUR;

    #[test]
    fn relative_ranges() {
        let now = 1_000 * DAY;
        assert_eq!(relative(now, now), "just now");
        assert_eq!(relative(now, now + 5_000), "just now");
        assert_eq!(relative(now, now - 50_000), "1 min ago");
        assert_eq!(relative(now, now - 5 * MIN), "5 min ago");
        assert_eq!(relative(now, now - HOUR), "1 hour ago");
        assert_eq!(relative(now, now - 3 * HOUR), "3 hours ago");
        assert_eq!(relative(now, now - 2 * DAY), "2 days ago");
        assert_eq!(relative(now, now - 14 * DAY), "2 weeks ago");
        assert_eq!(relative(now, now - 90 * DAY), "3 months ago");
        assert_eq!(relative(now, now - 800 * DAY), "2 years ago");
    }
}
