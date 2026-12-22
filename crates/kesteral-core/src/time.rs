//! Time helpers. Timestamps are Unix milliseconds everywhere.

/// Short, friendly "how long ago" text, e.g. `just now`, `5 min ago`, `3 days ago`.
pub fn relative(now_ms: i64, then_ms: i64) -> String {
    let secs = (now_ms - then_ms).max(0) / 1000;
    let (mins, hours, days) = (secs / 60, secs / 3600, secs / 86_400);
    let ago = |n: i64, unit: &str| format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" });
    match () {
        _ if secs < 45 => "just now".into(),
        _ if mins < 60 => format!("{} min ago", mins.max(1)),
        _ if hours < 24 => ago(hours, "hour"),
        _ if days < 7 => ago(days, "day"),
        _ if days < 35 => ago(days / 7, "week"),
        _ if days < 365 => ago(days / 30, "month"),
        _ => ago(days / 365, "year"),
    }
}

/// Days since 1970-01-01 for a calendar date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((i64::from(m) + 9) % 12) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The calendar date for a day count from [`days_from_civil`].
pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m, d)
}

/// `2026-12-22 14.05`, in UTC. Safe in file names.
pub fn file_stamp(ms: i64) -> String {
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    let mins = ms.rem_euclid(86_400_000) / 60_000;
    format!("{y:04}-{m:02}-{d:02} {:02}.{:02}", mins / 60, mins % 60)
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// `2019`, `2019-05` and `2019-05-21` as `2019`, `May 2019` and `21 May 2019`. Anything else stays as it is.
pub fn friendly_date(date: &str) -> String {
    let date = date.trim();
    let mut parts = date.splitn(3, '-');
    let year = parts.next().filter(|y| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit()));
    let month = parts.next().and_then(|m| m.parse::<usize>().ok()).and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    let day = parts.next().and_then(|d| d.get(..2).unwrap_or(d).trim().parse::<u32>().ok());
    match (year, month, day) {
        (Some(y), Some(m), Some(d)) => format!("{d} {m} {y}"),
        (Some(y), Some(m), None) if date.len() == 7 => format!("{m} {y}"),
        _ => date.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_ranges() {
        const MIN: i64 = 60_000;
        const DAY: i64 = 24 * 60 * MIN;
        let now = 1_000 * DAY;
        for (ago, text) in [
            (0, "just now"), (-5_000, "just now"), (50_000, "1 min ago"), (5 * MIN, "5 min ago"),
            (60 * MIN, "1 hour ago"), (2 * DAY, "2 days ago"), (14 * DAY, "2 weeks ago"),
            (90 * DAY, "3 months ago"), (800 * DAY, "2 years ago"),
        ] {
            assert_eq!(relative(now, now - ago), text);
        }
    }

    #[test]
    fn calendar_roundtrips() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        for d in (-200_000..200_000).step_by(97) {
            let (y, m, day) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, day), d);
        }
        assert_eq!(file_stamp(0), "1970-01-01 00.00");
    }

    #[test]
    fn dates_read_naturally() {
        assert_eq!(friendly_date("2019"), "2019");
        assert_eq!(friendly_date("2019-05"), "May 2019");
        assert_eq!(friendly_date("2019-05-21"), "21 May 2019");
        assert_eq!(friendly_date("2023-05-01 14:03"), "1 May 2023");
        assert_eq!(friendly_date("last summer"), "last summer");
        assert_eq!(friendly_date("2019-55-01"), "2019-55-01");
    }
}
