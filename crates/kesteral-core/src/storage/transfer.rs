//! Import and export: JSON with everything Kesteral knows, and CSV for spreadsheets.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::connections::{self, Row};
use crate::db::atomic;
use crate::fields;
use crate::models::{ImportResult, PersonInput, PointInput, PointKind};
use crate::{notes, people, points, sites, Error, Result};

const FORMAT: &str = "kesteral-people";
const TAGS: &str = "tags";

#[derive(Serialize, Deserialize)]
struct Export {
    format: String,
    version: u32,
    people: Vec<PersonOut>,
    connections: Vec<Row>,
}

#[derive(Serialize, Deserialize)]
struct PersonOut {
    id: i64,
    name: String,
    #[serde(default)]
    aka: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    details: Vec<PointInput>,
    #[serde(default)]
    notes: Vec<String>,
}

/// Everyone, or just `ids`, as JSON. Saved account passwords are left out unless asked for.
pub fn to_json(conn: &Connection, ids: &[i64], passwords: bool) -> Result<String> {
    let wanted = |id: i64| ids.is_empty() || ids.contains(&id);
    let mut out = Export { format: FORMAT.into(), version: 1, people: Vec::new(), connections: Vec::new() };
    for p in people::list(conn)?.into_iter().filter(|p| wanted(p.id)) {
        let mut details: Vec<PointInput> = points::list(conn, p.id)?.into_iter().map(Into::into).collect();
        if !passwords {
            details.iter_mut().for_each(|d| drop(d.extra.remove(fields::PASSWORD)));
        }
        out.connections.extend(connections::rows(conn, p.id)?.into_iter().filter(|r| r.from == p.id && wanted(r.to)));
        out.people.push(PersonOut {
            id: p.id,
            aka: p.aka,
            summary: people::get(conn, p.id)?.summary,
            tags: p.tags,
            details,
            notes: notes::list(conn, p.id)?.into_iter().map(|n| n.body).collect(),
            name: p.name,
        });
    }
    Ok(serde_json::to_string_pretty(&out)?)
}

/// A spreadsheet starting a cell with one of these runs it as a formula, so quote it.
fn cell(s: &str) -> String {
    if s.starts_with(['=', '@', '\t', '\r']) || (s.starts_with(['+', '-']) && s.contains(|c: char| c.is_alphabetic() || c == '(' )) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

/// One row per person and one column per kind of detail. Several of a kind are joined with ` | `.
pub fn to_csv(conn: &Connection, ids: &[i64]) -> Result<String> {
    let kinds: Vec<PointKind> = PointKind::ALL.to_vec();
    let mut w = csv::Writer::from_writer(Vec::new());
    let fixed = ["Name", "Also known as", "Summary", "Tags"];
    w.write_record(fixed.iter().copied().chain(kinds.iter().map(|k| k.label())))?;
    for p in people::list(conn)?.into_iter().filter(|p| ids.is_empty() || ids.contains(&p.id)) {
        let mut by_kind: HashMap<PointKind, Vec<String>> = HashMap::new();
        for d in points::list(conn, p.id)? {
            let text = if d.kind.named_by_label() { format!("{}: {}", d.title(), d.value) } else { d.value };
            by_kind.entry(d.kind).or_default().push(text);
        }
        let summary = people::get(conn, p.id)?.summary;
        let mut row = vec![cell(&p.name), cell(&p.aka.unwrap_or_default()), cell(&summary), cell(&p.tags.join(", "))];
        row.extend(kinds.iter().map(|k| cell(&by_kind.remove(k).unwrap_or_default().join(" | "))));
        w.write_record(row)?;
    }
    let bytes = w.into_inner().map_err(|e| Error::invalid(e.to_string()))?;
    // The mark at the start makes Excel read accents correctly.
    Ok(format!("\u{feff}{}", String::from_utf8_lossy(&bytes)))
}

fn import_json(conn: &Connection, text: &str) -> Result<ImportResult> {
    let data: Export = serde_json::from_str(text).map_err(|_| Error::invalid("This JSON file isn't a Kesteral export."))?;
    if data.format != FORMAT {
        return Err(Error::invalid("This JSON file isn't a Kesteral export."));
    }
    let mut done = ImportResult::default();
    let mut new_ids: HashMap<i64, i64> = HashMap::new();
    for p in &data.people {
        let input = PersonInput { name: p.name.clone(), aka: p.aka.clone(), summary: p.summary.clone() };
        let Ok(person) = people::create(conn, &input) else {
            done.skipped += 1;
            continue;
        };
        new_ids.insert(p.id, person.id);
        people::link_tags(conn, person.id, &p.tags)?;
        for d in &p.details {
            if points::write(conn, person.id, None, d).is_ok() { done.details += 1 } else { done.skipped += 1 }
        }
        done.people += 1;
    }
    for p in &data.people {
        let Some(&id) = new_ids.get(&p.id) else { continue };
        for body in &p.notes {
            notes::create(conn, id, &relink(body, &new_ids))?;
            done.notes += 1;
        }
    }
    for r in data.connections {
        let (Some(&from), Some(&to)) = (new_ids.get(&r.from), new_ids.get(&r.to)) else { continue };
        if from != to && connections::insert_row(conn, &Row { from, to, strength: r.strength.clamp(1, 5), ..r })?.is_some() {
            done.connections += 1;
        }
    }
    Ok(done)
}

/// Points `@` links at the imported people. Done in one pass, so new numbers can't be mistaken for old ones.
fn relink(body: &str, ids: &HashMap<i64, i64>) -> String {
    let start = format!("({}", crate::markdown::PERSON_LINK);
    let mut parts = body.split(start.as_str());
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        let end = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
        let new = part[..end].parse::<i64>().ok().and_then(|id| ids.get(&id));
        out.push_str(&start);
        match new {
            Some(id) => out.push_str(&id.to_string()),
            None => out.push_str(&part[..end]),
        }
        out.push_str(&part[end..]);
    }
    out
}

enum Column {
    Name,
    First,
    Last,
    Aka,
    Summary,
    Tags,
    Detail(PointKind),
    Site(&'static str),
    /// A heading Kesteral doesn't know becomes a custom field with that name.
    Custom(String),
}

fn column(heading: &str) -> Column {
    let h = heading.trim().trim_start_matches('\u{feff}').to_lowercase().replace('_', " ");
    match h.as_str() {
        "name" | "full name" | "person" => return Column::Name,
        "first name" | "given name" => return Column::First,
        "last name" | "family name" | "surname" => return Column::Last,
        "also known as" | "aka" | "nickname" | "alias" => return Column::Aka,
        "summary" | "notes" | "about" | "description" => return Column::Summary,
        TAGS | "labels" | "groups" => return Column::Tags,
        _ => {}
    }
    if let Some(k) = PointKind::ALL.iter().find(|k| k.label().to_lowercase() == h || k.words().contains(&h.as_str())) {
        return Column::Detail(*k);
    }
    match sites::SITES.iter().find(|s| s.name.to_lowercase() == h) {
        Some(s) => Column::Site(s.name),
        None => Column::Custom(heading.trim().to_string()),
    }
}

fn detail(kind: PointKind, text: &str) -> PointInput {
    let mut p = PointInput::new(kind, text);
    let (label, value) = text.split_once(": ").map_or((None, text), |(l, v)| (Some(l), v));
    match kind {
        _ if kind.named_by_label() => {
            p.label = label.map(Into::into);
            p.value = value.into();
        }
        PointKind::Location | PointKind::PastLocation => {
            let key = if fields::parse_coords(text).is_some() { fields::COORDS } else { fields::CITY };
            p.extra.insert(key.into(), text.into());
        }
        PointKind::Height | PointKind::Weight => {
            let (n, unit) = text.split_once(' ').unwrap_or((text, ""));
            p.extra.insert(fields::AMOUNT.into(), n.into());
            p.extra.insert(fields::UNIT.into(), unit.into());
        }
        _ => {}
    }
    p
}

fn import_csv(conn: &Connection, text: &str) -> Result<ImportResult> {
    let first = text.lines().next().unwrap_or("");
    let delimiter = b",;\t".iter().copied().max_by_key(|d| first.bytes().filter(|b| b == d).count()).unwrap_or(b',');
    let mut r = csv::ReaderBuilder::new().delimiter(delimiter).flexible(true).from_reader(text.as_bytes());
    let columns: Vec<Column> = r.headers()?.iter().map(column).collect();
    if !columns.iter().any(|c| matches!(c, Column::Name | Column::First | Column::Last)) {
        return Err(Error::invalid("The first row needs a Name column."));
    }
    let mut done = ImportResult::default();
    for record in r.records() {
        let record = record?;
        let (mut input, mut first, mut last) = (PersonInput::default(), "", "");
        let (mut tags, mut details) = (Vec::new(), Vec::new());
        for (c, v) in columns.iter().zip(record.iter()) {
            let v = v.trim();
            let v = v.strip_prefix('\'').unwrap_or(v);
            if v.is_empty() {
                continue;
            }
            match c {
                Column::Name => input.name = v.into(),
                Column::First => first = v,
                Column::Last => last = v,
                Column::Aka => input.aka = Some(v.into()),
                Column::Summary => input.summary = v.into(),
                Column::Tags => tags.extend(v.split([',', ';']).map(|t| t.trim().to_string())),
                Column::Detail(k) => details.extend(v.split(" | ").map(|t| detail(*k, t.trim()))),
                Column::Site(s) => details.push(PointInput { label: Some(s.to_string()), ..PointInput::new(PointKind::Account, v) }),
                Column::Custom(name) => details.push(PointInput { label: Some(name.clone()), ..PointInput::new(PointKind::Custom, v) }),
            }
        }
        if input.name.is_empty() {
            input.name = format!("{first} {last}");
        }
        let Ok(person) = people::create(conn, &input) else {
            done.skipped += 1;
            continue;
        };
        people::link_tags(conn, person.id, &tags)?;
        for d in &details {
            if points::write(conn, person.id, None, d).is_ok() { done.details += 1 } else { done.skipped += 1 }
        }
        done.people += 1;
    }
    Ok(done)
}

/// Adds everyone from a JSON export or a CSV file as new people. Nobody already here is changed.
pub fn import(conn: &Connection, path: &Path) -> Result<ImportResult> {
    let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let json = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let text = text.trim_start_matches('\u{feff}');
    atomic(conn, |c| if json { import_json(c, text) } else { import_csv(c, text) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ConnectionInput;
    use crate::{db, markdown};

    fn write(name: &str, text: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        std::fs::write(&path, text).unwrap();
        (tmp, path)
    }

    #[test]
    fn json_roundtrips_into_new_people() {
        let conn = db::open_in_memory().unwrap();
        let (a, b) = (people::sample(&conn, "Ana"), people::sample(&conn, "Bo"));
        let mut acc = PointInput { label: Some("Discord".into()), ..PointInput::new(PointKind::Account, "ana_l") };
        acc.extra.insert(fields::PASSWORD.into(), "secret".into());
        points::add(&conn, a, &[acc]).unwrap();
        notes::create(&conn, a, &format!("knows {} and {}", markdown::mention("Bo", b), markdown::mention("Ana", a))).unwrap();
        connections::add(&conn, a, &ConnectionInput { other_id: Some(b), relation: "Friend".into(), ..Default::default() }).unwrap();
        let json = to_json(&conn, &[], false).unwrap();
        assert!(!json.contains("secret"));
        assert!(to_json(&conn, &[], true).unwrap().contains("secret"));

        let (_t, path) = write("x.json", &json);
        let r = import(&conn, &path).unwrap();
        assert_eq!((r.people, r.details, r.notes, r.connections), (2, 1, 1, 1));
        let ids: Vec<i64> = people::list(&conn).unwrap().into_iter().map(|p| p.id).filter(|i| *i > b).collect();
        let new_ana = ids[0];
        assert_eq!(connections::list(&conn, new_ana).unwrap()[0].other_id, ids[1]);
        assert_eq!(markdown::mentioned_ids(&notes::list(&conn, new_ana).unwrap()[0].body), [ids[1], new_ana]);
        let (_t, bad) = write("y.json", "{}");
        assert!(import(&conn, &bad).is_err());
    }

    #[test]
    fn csv_from_elsewhere_and_back() {
        let conn = db::open_in_memory().unwrap();
        let csv = "First Name;Last Name;E-mail;Discord;School;Labels;Weight\nAna;López;a@b.c;ana_l;Oslo High;work, oslo;70 kg\n;;x@y.z;;;;\n";
        let (_t, path) = write("contacts.csv", csv);
        let r = import(&conn, &path).unwrap();
        assert_eq!((r.people, r.details, r.skipped), (1, 4, 1));
        let p = &people::list(&conn).unwrap()[0];
        assert_eq!((p.name.as_str(), p.tags.len()), ("Ana López", 2));

        let out = to_csv(&conn, &[]).unwrap();
        let other = db::open_in_memory().unwrap();
        let (_t, path) = write("back.csv", &out);
        import(&other, &path).unwrap();
        let mine = |c: &Connection| points::list(c, people::list(c).unwrap()[0].id).unwrap().into_iter().map(|d| (d.kind.as_db(), d.label, d.value)).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(mine(&conn), mine(&other));
        let (_t, bad) = write("n.csv", "Colour,Size\nred,3\n");
        assert!(import(&conn, &bad).is_err());
    }

    #[test]
    fn spreadsheet_formulas_are_defused() {
        assert_eq!(cell("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(cell("+47 22 33"), "+47 22 33");
        assert_eq!(cell("-cmd()"), "'-cmd()");
    }
}
