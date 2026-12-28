//! Excel workbooks (`.xlsx`, `.xlsm`): a ZIP of XML sheets.

use super::xml::{attribute, plain, Piece, Reader};
use super::zip::Zip;
use super::{Rows, Trouble};
use crate::cal::Day;

/// The formats Excel numbers itself that show a day.
pub fn is_day_format(id: usize) -> bool {
    matches!(id, 14..=17 | 22 | 27..=36 | 45..=58)
}

/// Whether a format somebody wrote shows a day: it has a `d` or a `y` that is
/// not inside quotes, brackets or behind a backslash.
pub fn shows_a_day(format: &str) -> bool {
    let (mut quoted, mut bracket, mut skip) = (false, false, false);
    for c in format.chars() {
        if skip {
            skip = false;
            continue;
        }
        match c {
            '\\' | '_' | '*' => skip = true,
            '"' => quoted = !quoted,
            '[' if !quoted => bracket = true,
            ']' => bracket = false,
            'd' | 'D' | 'y' | 'Y' if !quoted && !bracket => return true,
            _ => {}
        }
    }
    false
}

/// A number as a cell shows it: a day if its format says so.
#[allow(clippy::cast_possible_truncation)]
pub fn number(value: f64, day: bool, from_1904: bool) -> String {
    if day && (1.0..200_000.0).contains(&value) {
        // Days since 1899-12-30, which allows for Excel's 29 February 1900.
        let day = Day(value.floor() as i32 - 25_569 + if from_1904 { 1_462 } else { 0 });
        return day.iso();
    }
    if value.fract() == 0.0 && value.abs() < 1e15 { format!("{value:.0}") } else { value.to_string() }
}

/// "B7" is column 1.
fn column(cell: &str) -> Option<usize> {
    let letters = cell.bytes().take_while(u8::is_ascii_alphabetic);
    let n = letters.take(3).fold(0, |n, b| n * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1);
    n.checked_sub(1)
}

/// The text of every `<si>` in the shared strings.
fn shared(xml: &str) -> Vec<String> {
    let (mut out, mut now, mut reading, mut aside) = (Vec::new(), String::new(), false, false);
    for piece in Reader::new(xml) {
        match piece {
            Piece::Open("si", _, true) => out.push(String::new()),
            Piece::Open("t", _, false) => reading = true,
            Piece::Close("t") => reading = false,
            // How a Japanese name is said, beside it: not part of it.
            Piece::Open("rPh", _, closed) => aside = !closed,
            Piece::Close("rPh") => aside = false,
            Piece::Text(text) if reading && !aside => now.push_str(&plain(text)),
            Piece::Close("si") => out.push(std::mem::take(&mut now)),
            _ => {}
        }
    }
    out
}

/// For each cell style, whether it shows a day.
fn styles(xml: &str) -> Vec<bool> {
    let (mut own, mut out, mut inside) = (std::collections::BTreeMap::new(), Vec::new(), false);
    for piece in Reader::new(xml) {
        match piece {
            Piece::Open("numFmt", a, _) => {
                if let (Some(id), Some(code)) = (attribute(a, "numFmtId").and_then(|i| i.parse::<usize>().ok()), attribute(a, "formatCode")) {
                    own.insert(id, shows_a_day(&code));
                }
            }
            Piece::Open("cellXfs", ..) => inside = true,
            Piece::Close("cellXfs") => inside = false,
            Piece::Open("xf", a, _) if inside => {
                let id = attribute(a, "numFmtId").and_then(|i| i.parse().ok()).unwrap_or(0);
                out.push(own.get(&id).copied().unwrap_or_else(|| is_day_format(id)));
            }
            _ => {}
        }
    }
    out
}

fn sheet(xml: &str, strings: &[String], days: &[bool], from_1904: bool, rows: &mut Rows) {
    let mut row: Vec<String> = Vec::new();
    let (mut at, mut kind, mut day, mut value, mut reading) = (0, String::new(), false, String::new(), false);
    for piece in Reader::new(xml) {
        match piece {
            Piece::Open("row", ..) => row.clear(),
            Piece::Open("c", a, closed) => {
                at = attribute(a, "r").and_then(|r| column(&r)).unwrap_or(row.len());
                kind = attribute(a, "t").unwrap_or_default();
                day = attribute(a, "s").and_then(|s| s.parse::<usize>().ok()).and_then(|s| days.get(s).copied()).unwrap_or(false);
                value.clear();
                if closed {
                    at = usize::MAX;
                }
            }
            Piece::Open("v" | "t", _, false) => reading = true,
            Piece::Close("v" | "t") => reading = false,
            Piece::Text(text) if reading => value.push_str(&plain(text)),
            Piece::Close("c") if at < 256 => {
                let shown = match kind.as_str() {
                    "s" => value.trim().parse::<usize>().ok().and_then(|i| strings.get(i).cloned()).unwrap_or_default(),
                    // A day written out: "2027-01-26T00:00:00".
                    "d" => value.split('T').next().unwrap_or_default().to_owned(),
                    "" | "n" => value.trim().parse().map_or_else(|_| value.clone(), |n| number(n, day, from_1904)),
                    _ => value.clone(),
                };
                if row.len() <= at {
                    row.resize(at + 1, String::new());
                }
                row[at] = shown.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            Piece::Close("row") if row.iter().any(|c| !c.is_empty()) => rows.push(std::mem::take(&mut row)),
            _ => {}
        }
    }
}

pub fn rows(bytes: &[u8]) -> Result<Rows, Trouble> {
    let zip = Zip::open(bytes)?;
    if !zip.has("xl/workbook.xml") {
        // Some other ZIP: a Word file, a folder of things, a binary workbook.
        return Err(Trouble::Unknown);
    }
    let book = zip.text("xl/workbook.xml").ok_or(Trouble::Damaged)?;
    let links = zip.text("xl/_rels/workbook.xml.rels").unwrap_or_default();
    let mut targets = std::collections::BTreeMap::new();
    for piece in Reader::new(&links) {
        if let Piece::Open("Relationship", a, _) = piece {
            if let (Some(id), Some(target)) = (attribute(a, "Id"), attribute(a, "Target")) {
                targets.insert(id, target.strip_prefix('/').map_or_else(|| format!("xl/{target}"), str::to_owned));
            }
        }
    }
    let strings = zip.text("xl/sharedStrings.xml").map(|x| shared(&x)).unwrap_or_default();
    let days = zip.text("xl/styles.xml").map(|x| styles(&x)).unwrap_or_default();
    let (mut from_1904, mut sheets) = (false, Vec::new());
    for piece in Reader::new(&book) {
        match piece {
            Piece::Open("workbookPr", a, _) => from_1904 = matches!(attribute(a, "date1904").as_deref(), Some("1" | "true")),
            Piece::Open("sheet", a, _) if attribute(a, "state").is_none_or(|s| s == "visible") => {
                // The relationship's `r:id`, not the sheet's own `sheetId`.
                sheets.extend(attribute(a, "id").and_then(|id| targets.get(&id).cloned()));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for name in sheets {
        if let Some(xml) = zip.text(&name) {
            sheet(&xml, &strings, &days, from_1904, &mut out);
        }
    }
    Ok(out)
}
