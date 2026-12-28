//! Reading a holiday list out of the file it came in.
//!
//! HR sends a PDF or an Excel sheet. These readers turn either into rows of
//! cells, here on the device (nothing is uploaded anywhere), and
//! [`holidays`] finds the dates and the names in the rows. What is found is
//! shown to the person before any of it is used.

// `as_chunks` is newer than the toolchains vieww supports.
#![allow(clippy::chunks_exact_to_as_chunks, unknown_lints)]

mod pdf;
mod xls;
mod xlsx;
mod xml;
mod zip;

use crate::cal::Day;
use crate::leave::{date_in, is_weekday, without_weekdays};

/// A sheet or a page, as rows of cells.
pub type Rows = Vec<Vec<String>>;

/// The largest file read: a holiday list is a page or two.
pub const MOST: usize = 15 * 1024 * 1024;

/// Why a file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    TooBig,
    Locked,
    /// A PDF with no text in it: a scan or a photograph.
    Picture,
    Unknown,
    Damaged,
}

impl Trouble {
    #[must_use]
    pub fn says(self) -> &'static str {
        match self {
            Self::TooBig => "that file is over 15 MB: a holiday list should be much smaller",
            Self::Locked => "that file is locked with a password. Save a copy without one and try that",
            Self::Picture => "that PDF is a picture of a page, with no text in it to read. Try the Excel file, or paste the list",
            Self::Unknown => "that is not a PDF or an Excel file",
            Self::Damaged => "that file could not be read. It may be damaged",
        }
    }
}

/// The rows of a file, whichever kind it turns out to be. What it is called
/// does not matter: what it starts with does.
///
/// # Errors
/// If it is no kind known here, or is locked, damaged or a picture.
pub fn rows(bytes: &[u8]) -> Result<Rows, Trouble> {
    if bytes.len() > MOST {
        return Err(Trouble::TooBig);
    }
    let head = &bytes[..bytes.len().min(1024)];
    if head.windows(5).any(|w| w == b"%PDF-") {
        return pdf::rows(bytes);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return xlsx::rows(bytes);
    }
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return xls::rows(bytes);
    }
    // Text: a CSV, a calendar, or the web page some systems call ".xls".
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ if bytes.contains(&0) => return Err(Trouble::Unknown),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    if text.to_ascii_lowercase().contains("<table") {
        return Ok(xml::table(&text));
    }
    Ok(text.lines().map(cells).collect())
}

/// A line of a CSV, or of anything else, as cells.
fn cells(line: &str) -> Vec<String> {
    let by = if line.contains('\t') { '\t' } else if line.contains(';') { ';' } else { ',' };
    let (mut out, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c == by && !quoted => out.push(std::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_owned());
    out
}

/// The year a list is for: the one it mentions most.
fn year_of(rows: &Rows, otherwise: i32) -> i32 {
    let mut seen = std::collections::BTreeMap::new();
    for cell in rows.iter().flatten() {
        for word in cell.split(|c: char| !c.is_ascii_digit()) {
            if let Ok(year @ 2020..=2060) = word.parse::<i32>() {
                if word.len() == 4 {
                    *seen.entry(year).or_insert(0u32) += 1;
                }
            }
        }
    }
    seen.into_iter().max_by_key(|(_, n)| *n).map_or(otherwise, |(year, _)| year)
}

/// The date a cell is, if that is all it is (a weekday beside it is no
/// matter). A bare number is one if it is a day as Excel counts them.
fn as_date(cell: &str, year: i32) -> Option<Day> {
    if let Ok(number) = cell.parse::<f64>() {
        // 20270126, or a day as Excel counts them. Not 1.5, or a row's number.
        return cell.parse::<i32>().ok().and_then(|n| match n {
            43_831..=58_805 => Some(Day(n - 25_569)),
            _ if number > 20_000_000.0 => Day::parse(cell, year),
            _ => None,
        });
    }
    // "26 Jan 2027" and nothing else: "Republic Day, 26 Jan" is a name too.
    let only = |w: &str| crate::cal::month_named(w).is_some() || is_weekday(w) || matches!(w.to_ascii_lowercase().as_str(), "st" | "nd" | "rd" | "th" | "of" | "the");
    if cell.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).all(only) {
        if let Some(day) = Day::parse(cell, year) {
            return Some(day);
        }
    }
    date_in(cell, year).filter(|(_, rest)| rest.split_whitespace().all(is_weekday)).map(|(day, _)| day)
}

fn wordy(cell: &str) -> bool {
    cell.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !cell.split_whitespace().all(is_weekday)
}

/// Words that mark a date as being about the paper, not a holiday on it.
fn about_the_paper(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["issued", "dated", "effective", "updated", "revised", "circular", "version", "ref no", "page ", "generated", "printed", "w.e.f"].iter().any(|w| name.contains(w))
        || matches!(name.trim_matches(|c: char| !c.is_alphabetic()), "date" | "day" | "on")
}

/// The holidays in a file's rows, in order and one to a day.
#[must_use]
pub fn holidays(rows: &Rows, otherwise: i32) -> Vec<(Day, String)> {
    let year = year_of(rows, otherwise);
    // Which column has the names: the one headed so, or else the one that
    // says something different on every row. (The longest cell will not do:
    // "Mandatory" is longer than "Holi".)
    let dated: Vec<&Vec<String>> = rows.iter().filter(|row| row.iter().any(|c| as_date(c, year).is_some())).collect();
    let headed = rows.iter().take(40).filter(|row| !row.iter().any(|c| as_date(c, year).is_some())).find_map(|row| {
        if row.iter().filter(|c| !c.trim().is_empty()).count() < 2 {
            return None;
        }
        row.iter().position(|c| {
            let c = c.to_ascii_lowercase();
            c.len() < 40 && ["holiday", "occasion", "festival", "event", "description", "particular", "name"].iter().any(|w| c.contains(w)) && !["type", "date", "category"].iter().any(|w| c.contains(w))
        })
    });
    let width = dated.iter().map(|r| r.len()).max().unwrap_or(0);
    let telling = |at: usize| {
        let mut values: Vec<&str> = dated.iter().filter_map(|r| r.get(at)).map(|c| c.trim()).filter(|c| wordy(c) && as_date(c, year).is_none()).collect();
        values.sort_unstable();
        values.dedup();
        values.len()
    };
    let names_at = headed.filter(|at| telling(*at) * 2 >= dated.len()).or_else(|| (0..width).max_by_key(|at| (telling(*at), usize::MAX - at)));

    let mut found = std::collections::BTreeMap::new();
    for row in rows {
        let row: Vec<&str> = row.iter().map(|c| c.trim()).collect();
        let whole = row.iter().filter(|c| !c.is_empty()).copied().collect::<Vec<_>>();
        let day = row.iter().enumerate().find_map(|(at, c)| as_date(c, year).map(|d| (at, d)));
        let line = match day {
            Some((at, day)) => {
                let good = |c: &&str| wordy(c) && as_date(c, year).is_none();
                // On a page a row can have lost a cell, and then the column
                // is somebody else's: what every other row says too is not
                // this holiday's name.
                let often = |c: &str| dated.iter().filter(|r| r.iter().any(|other| other.trim() == c)).count();
                let least = row.iter().filter(|c| good(c)).map(|c| often(c)).min().unwrap_or(0);
                names_at
                    .filter(|n| *n != at)
                    .and_then(|n| row.get(n))
                    .filter(|c| good(c) && often(c) <= least.max(2))
                    .or_else(|| row.iter().filter(|c| good(c)).max_by_key(|c| (usize::MAX - often(c), c.len())))
                    .map(|name| (day, (*name).to_owned()))
            }
            // The date and the name in one cell, or the date over several.
            None => whole.iter().find_map(|c| date_in(c, year).filter(|(_, rest)| wordy(rest))).or_else(|| date_in(&whole.join(" "), year)),
        };
        let Some((day, name)) = line else { continue };
        let name = without_weekdays(&name.split_whitespace().collect::<Vec<_>>());
        let name = name.trim_matches(|c: char| !c.is_alphanumeric() && c != ')' && c != '(').to_owned();
        if wordy(&name) && name.len() <= 80 && !about_the_paper(&name) && (2020..=2060).contains(&day.year()) {
            found.entry(day).or_insert(name);
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests;
