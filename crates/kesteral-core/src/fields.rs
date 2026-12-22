//! Rules for structured details: locations with coordinates, height, weight, birthdays and accounts.
//! Shared by the shell (to validate) and the UI (to show and preview).

use std::collections::BTreeMap;

use crate::kinds::PointKind;

pub const COUNTRY: &str = "country";
pub const STATE: &str = "state";
pub const CITY: &str = "city";
pub const COORDS: &str = "coords";
pub const FROM: &str = "from";
pub const TO: &str = "to";
pub const AMOUNT: &str = "amount";
pub const UNIT: &str = "unit";
pub const FEET: &str = "ft";
pub const INCHES: &str = "in";
pub const USER_ID: &str = "user_id";
pub const DISPLAY_NAME: &str = "display_name";
pub const URL: &str = "url";
pub const LOGIN: &str = "login";
pub const PASSWORD: &str = "password";
/// When an event happened: `2019`, `2019-05` or `2019-05-21`.
pub const DATE: &str = "date";

/// Every key a kind may keep in `extra`; anything else is dropped.
pub fn allowed_keys(kind: PointKind) -> &'static [&'static str] {
    match kind {
        PointKind::Location => &[COUNTRY, STATE, CITY, COORDS],
        PointKind::PastLocation => &[COUNTRY, STATE, CITY, COORDS, FROM, TO],
        PointKind::Height => &[AMOUNT, UNIT, FEET, INCHES],
        PointKind::Weight => &[AMOUNT, UNIT],
        PointKind::Account => &[USER_ID, DISPLAY_NAME, URL, LOGIN, PASSWORD],
        PointKind::Event => &[DATE],
        _ => &[],
    }
}

/// Parses `59.9139, 10.7522` (also with `;` or spaces). Latitude first.
pub fn parse_coords(s: &str) -> Option<(f64, f64)> {
    let parts: Vec<&str> = s
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .collect();
    let [lat, lon] = parts.as_slice() else { return None };
    let (lat, lon): (f64, f64) = (lat.parse().ok()?, lon.parse().ok()?);
    ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)).then_some((lat, lon))
}

pub fn format_coords((lat, lon): (f64, f64)) -> String {
    format!("{lat:.6}, {lon:.6}")
}

/// Map link for coordinates, opened in the browser.
pub fn map_link((lat, lon): (f64, f64)) -> String {
    format!("https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=14/{lat:.6}/{lon:.6}")
}

/// `City, State, Country`, skipping blanks.
pub fn place(extra: &BTreeMap<String, String>) -> String {
    [CITY, STATE, COUNTRY]
        .iter()
        .filter_map(|k| extra.get(*k))
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

fn number(s: Option<&String>) -> Option<f64> {
    let n: f64 = s?.trim().replace(',', ".").parse().ok()?;
    (n.is_finite() && n > 0.0).then_some(n)
}

fn trim_num(n: f64) -> String {
    let s = format!("{n:.1}");
    s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
}

/// Checks a detail and works out its display value from the structured parts.
/// Returns the cleaned value and extra fields, or a message to show.
pub fn normalize(
    kind: PointKind,
    value: &str,
    extra: &BTreeMap<String, String>,
) -> Result<(String, BTreeMap<String, String>), String> {
    let allowed = allowed_keys(kind);
    let mut extra: BTreeMap<String, String> = extra
        .iter()
        .filter(|(k, _)| allowed.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), if k == PASSWORD { v.clone() } else { v.trim().to_string() }))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    let value = value.trim().to_string();

    let value = match kind {
        PointKind::Location | PointKind::PastLocation => {
            if let Some(raw) = extra.get(COORDS).cloned() {
                let c = parse_coords(&raw).ok_or("Coordinates look like 59.913900, 10.752200 (latitude, longitude).")?;
                extra.insert(COORDS.into(), format_coords(c));
            }
            let place = place(&extra);
            match (place.is_empty(), extra.get(COORDS)) {
                (false, _) => place,
                (true, Some(c)) => c.clone(),
                (true, None) => return Err("Fill in a country, state, city or coordinates.".into()),
            }
        }
        PointKind::Weight => {
            let n = number(extra.get(AMOUNT)).ok_or("Enter a weight, e.g. 70.")?;
            let unit = if extra.get(UNIT).is_some_and(|u| u == "lb") { "lb" } else { "kg" };
            extra.insert(UNIT.into(), unit.into());
            extra.insert(AMOUNT.into(), trim_num(n));
            format!("{} {unit}", trim_num(n))
        }
        PointKind::Height => {
            if extra.get(UNIT).is_some_and(|u| u == "ft") {
                let ft = number(extra.get(FEET)).ok_or("Enter feet, e.g. 5.")?;
                let inches = extra.get(INCHES).and_then(|i| i.trim().parse::<f64>().ok()).unwrap_or(0.0);
                if !(0.0..12.0).contains(&inches) {
                    return Err("Inches go from 0 to 11.".into());
                }
                extra.remove(AMOUNT);
                format!("{}'{}\"", trim_num(ft), trim_num(inches))
            } else {
                let n = number(extra.get(AMOUNT)).ok_or("Enter a height, e.g. 180.")?;
                extra.insert(UNIT.into(), "cm".into());
                extra.remove(FEET);
                extra.remove(INCHES);
                format!("{} cm", trim_num(n))
            }
        }
        PointKind::Account => {
            let user = value.trim_start_matches('@').trim().to_string();
            match (user.is_empty(), extra.get(USER_ID)) {
                (false, _) => user,
                (true, Some(id)) => id.clone(),
                (true, None) => return Err("Fill in a username or ID.".into()),
            }
        }
        _ if value.is_empty() => return Err("Fill in a value first.".into()),
        _ => value,
    };
    Ok((value, extra))
}

/// Days until the next time this `YYYY-MM-DD` birthday comes around; 0 means today.
pub fn days_until(birthday: &str, today: (i32, u32, u32)) -> Option<i64> {
    let mut it = birthday.trim().splitn(3, '-').skip(1);
    let (m, d): (u32, u32) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let now = crate::time::days_from_civil(today.0, today.1, today.2);
    (today.0..=today.0 + 1).map(|y| crate::time::days_from_civil(y, m, d) - now).find(|n| *n >= 0)
}

/// Whole years between a `YYYY-MM-DD` birthday and today's `(year, month, day)`.
pub fn age(birthday: &str, today: (i32, u32, u32)) -> Option<u32> {
    let mut it = birthday.trim().splitn(3, '-');
    let y: i32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut years = today.0 - y;
    if (today.1, today.2) < (m, d) {
        years -= 1;
    }
    u32::try_from(years).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn coordinates_parse_and_validate() {
        assert_eq!(parse_coords("59.9139, 10.7522"), Some((59.9139, 10.7522)));
        assert_eq!(parse_coords("-33.86 151.21"), Some((-33.86, 151.21)));
        assert_eq!(parse_coords("95, 10"), None);
        assert_eq!(parse_coords("abc"), None);
        assert!(map_link((1.0, 2.0)).starts_with("https://www.openstreetmap.org/"));
    }

    #[test]
    fn location_value_is_city_state_country() {
        let (v, e) = normalize(
            PointKind::Location,
            "",
            &map(&[("country", " Norway "), ("city", "Oslo"), ("coords", "59.9139,10.7522"), ("junk", "x")]),
        )
        .unwrap();
        assert_eq!(v, "Oslo, Norway");
        assert_eq!(e.get("coords").unwrap(), "59.913900, 10.752200");
        assert!(!e.contains_key("junk"));
        let (v, _) = normalize(PointKind::Location, "", &map(&[("coords", "1, 2")])).unwrap();
        assert_eq!(v, "1.000000, 2.000000");
        assert!(normalize(PointKind::Location, "", &map(&[])).is_err());
        assert!(normalize(PointKind::PastLocation, "", &map(&[("coords", "nope")])).is_err());
    }

    #[test]
    fn height_and_weight() {
        let (v, _) = normalize(PointKind::Weight, "", &map(&[("amount", "70,5"), ("unit", "kg")])).unwrap();
        assert_eq!(v, "70.5 kg");
        let (v, _) = normalize(PointKind::Weight, "", &map(&[("amount", "150"), ("unit", "lb")])).unwrap();
        assert_eq!(v, "150 lb");
        let (v, _) = normalize(PointKind::Height, "", &map(&[("amount", "180"), ("unit", "cm")])).unwrap();
        assert_eq!(v, "180 cm");
        let (v, _) = normalize(PointKind::Height, "", &map(&[("ft", "5"), ("in", "11"), ("unit", "ft")])).unwrap();
        assert_eq!(v, "5'11\"");
        assert!(normalize(PointKind::Height, "", &map(&[("ft", "5"), ("in", "14"), ("unit", "ft")])).is_err());
        assert!(normalize(PointKind::Weight, "", &map(&[("amount", "-3")])).is_err());
    }

    #[test]
    fn accounts_need_a_username_or_id() {
        let (v, e) = normalize(PointKind::Account, " @mara ", &map(&[("password", " p w "), ("login", "")])).unwrap();
        assert_eq!(v, "mara");
        assert_eq!(e.get("password").unwrap(), " p w ", "passwords are kept exactly");
        assert!(!e.contains_key("login"));
        let (v, _) = normalize(PointKind::Account, "", &map(&[("user_id", "1234")])).unwrap();
        assert_eq!(v, "1234");
        assert!(normalize(PointKind::Account, "", &map(&[])).is_err());
    }

    #[test]
    fn plain_kinds_need_a_value_and_drop_extras() {
        assert!(normalize(PointKind::Email, " ", &map(&[])).is_err());
        let (v, e) = normalize(PointKind::Email, " a@b.c ", &map(&[("city", "x")])).unwrap();
        assert_eq!(v, "a@b.c");
        assert!(e.is_empty());
    }

    #[test]
    fn birthdays_come_around() {
        assert_eq!(days_until("1990-12-25", (2026, 12, 22)), Some(3));
        assert_eq!(days_until("1990-12-22", (2026, 12, 22)), Some(0));
        assert_eq!(days_until("1990-01-01", (2026, 12, 22)), Some(10));
        assert_eq!(days_until("1990", (2026, 12, 22)), None);
    }

    #[test]
    fn events_keep_their_date() {
        let (_, e) = normalize(PointKind::Event, "Moved", &map(&[("date", " 2019-05 "), ("city", "x")])).unwrap();
        assert_eq!(e, map(&[("date", "2019-05")]));
    }

    #[test]
    fn ages() {
        assert_eq!(age("2000-06-15", (2026, 6, 14)), Some(25));
        assert_eq!(age("2000-06-15", (2026, 6, 15)), Some(26));
        assert_eq!(age("someday", (2026, 1, 1)), None);
        assert_eq!(age("2030-01-01", (2026, 1, 1)), None);
    }
}
