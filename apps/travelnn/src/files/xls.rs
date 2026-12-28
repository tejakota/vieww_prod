//! Excel 97–2003 workbooks (`.xls`): records in a stream in a small file
//! system of its own (OLE compound file, BIFF8).

use std::collections::BTreeMap;

use super::xlsx::{is_day_format, number, shows_a_day};
use super::{Rows, Trouble};

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    Some(u16_at(b, at)? | u16_at(b, at + 2)? << 16)
}

/// The sectors of a chain, joined.
fn chain(file: &[u8], table: &[usize], from: usize, size: usize, start: usize) -> Vec<u8> {
    let (mut out, mut at, mut steps) = (Vec::new(), start, 0);
    while at < table.len() && steps <= table.len() {
        let begin = from + at * size;
        out.extend_from_slice(file.get(begin..(begin + size).min(file.len())).unwrap_or_default());
        at = table[at];
        steps += 1;
    }
    out
}

/// The workbook's stream, out of the compound file.
fn workbook(file: &[u8]) -> Option<Vec<u8>> {
    let size = 1usize.checked_shl(u32::try_from(u16_at(file, 30)?).ok()?)?;
    let small = 1usize.checked_shl(u32::try_from(u16_at(file, 32)?).ok()?)?;
    if !(512..=4096).contains(&size) || !(16..=512).contains(&small) {
        return None;
    }
    // Which sectors hold the allocation table: 109 in the header, the rest
    // in a chain of their own.
    let mut parts: Vec<usize> = (0..109).filter_map(|i| u32_at(file, 76 + i * 4)).filter(|s| *s < 0xFFFF_FFF0).collect();
    let mut more = u32_at(file, 68)?;
    for _ in 0..1024 {
        if more >= 0xFFFF_FFF0 {
            break;
        }
        let begin = size + more * size;
        parts.extend((0..size / 4 - 1).filter_map(|i| u32_at(file, begin + i * 4)).filter(|s| *s < 0xFFFF_FFF0));
        more = u32_at(file, begin + size - 4)?;
    }
    let table: Vec<usize> = parts.iter().flat_map(|s| (0..size / 4).map_while(move |i| u32_at(file, size + s * size + i * 4))).collect();
    let folder = chain(file, &table, size, size, u32_at(file, 48)?);
    let entry = |want: &dyn Fn(&str, u8) -> bool| {
        folder.chunks_exact(128).find_map(|e| {
            let length = u16_at(e, 64)?.min(64).saturating_sub(2) / 2;
            let name: String = (0..length).filter_map(|i| u16_at(e, i * 2)).filter_map(|c| char::from_u32(u32::try_from(c).ok()?)).collect();
            want(&name, e[66]).then(|| Some((u32_at(e, 116)?, u32_at(e, 120)?)))?
        })
    };
    let (start, length) = entry(&|name, _| name.eq_ignore_ascii_case("workbook"))?;
    let mut out = if length < u32_at(file, 56)? {
        // Small streams live in sixty-fourths inside one big one.
        let (root, _) = entry(&|_, kind| kind == 5)?;
        let within = chain(file, &table, size, size, root);
        let minor: Vec<usize> = chain(file, &table, size, size, u32_at(file, 60)?).chunks_exact(4).filter_map(|c| u32_at(c, 0)).collect();
        chain(&within, &minor, 0, small, start)
    } else {
        chain(file, &table, size, size, start)
    };
    out.truncate(length);
    Some(out)
}

/// Records as they come: what each is and what it holds.
fn records(stream: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (kind, length) = (u16_at(stream, at)?, u16_at(stream, at + 2)?);
        let body = stream.get(at + 4..at + 4 + length)?;
        at += 4 + length;
        Some((kind, body))
    })
}

/// Reads across a record and those that continue it.
struct Across<'a> {
    parts: Vec<&'a [u8]>,
    part: usize,
    at: usize,
}

impl Across<'_> {
    fn byte(&mut self) -> Option<u8> {
        while self.at >= self.parts.get(self.part)?.len() {
            self.part += 1;
            self.at = 0;
        }
        let b = self.parts[self.part][self.at];
        self.at += 1;
        Some(b)
    }
    fn two(&mut self) -> Option<usize> {
        Some(usize::from(self.byte()?) | usize::from(self.byte()?) << 8)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        for _ in 0..n {
            self.byte()?;
        }
        Some(())
    }
    /// A string of `n` characters, one byte or two each. One that runs on
    /// into the next record says there, again, which it is.
    fn string(&mut self, n: usize, mut wide: bool) -> Option<String> {
        let mut units = Vec::with_capacity(n);
        for _ in 0..n {
            if self.at >= self.parts.get(self.part)?.len() {
                self.part += 1;
                self.at = 0;
                wide = self.byte()? & 1 == 1;
            }
            let low = u16::from(self.byte()?);
            units.push(if wide { low | u16::from(self.byte()?) << 8 } else { low });
        }
        Some(String::from_utf16_lossy(&units))
    }
    /// A string with its header: flags, and how much decoration follows it.
    fn rich(&mut self) -> Option<String> {
        let n = self.two()?;
        let flags = self.byte()?;
        let runs = if flags & 8 != 0 { self.two()? } else { 0 };
        let extra = if flags & 4 != 0 { self.two()? | self.two()? << 16 } else { 0 };
        let text = self.string(n, flags & 1 == 1)?;
        self.skip(runs * 4 + extra)?;
        Some(text)
    }
}

/// Excel's short form of a number.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn short_number(raw: usize) -> f64 {
    let value = if raw & 2 != 0 { f64::from((raw as u32 as i32) >> 2) } else { f64::from_bits(((raw & 0xFFFF_FFFC) as u64) << 32) };
    if raw & 1 != 0 { value / 100.0 } else { value }
}

pub fn rows(bytes: &[u8]) -> Result<Rows, Trouble> {
    let stream = workbook(bytes).ok_or(Trouble::Unknown)?;
    let all: Vec<(usize, &[u8])> = records(&stream).collect();
    if all.iter().any(|(kind, _)| *kind == 0x2F) {
        return Err(Trouble::Locked);
    }
    let (mut strings, mut formats, mut styles, mut from_1904) = (Vec::new(), BTreeMap::new(), Vec::new(), false);
    // Sheet, row and column of each cell.
    let mut cells: BTreeMap<(usize, usize), BTreeMap<usize, String>> = BTreeMap::new();
    let (mut sheet, mut waiting) = (0, None);
    for (index, (kind, body)) in all.iter().enumerate() {
        let shown = |value: f64, style: usize| number(value, styles.get(style).copied().unwrap_or(false), from_1904);
        let place = || Some(((sheet, u16_at(body, 0)?), u16_at(body, 2)?, u16_at(body, 4)?));
        let real = |at: usize| Some(f64::from_le_bytes(body.get(at..at + 8)?.try_into().ok()?));
        let mut put = |row: (usize, usize), column: usize, text: String| {
            if column < 256 {
                cells.entry(row).or_default().insert(column, text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
        };
        match kind {
            0x809 => sheet += 1,
            0x22 => from_1904 = u16_at(body, 0) == Some(1),
            0x41E => {
                let mut read = Across { parts: vec![body], part: 0, at: 0 };
                if let (Some(id), Some(code)) = (read.two(), read.rich()) {
                    formats.insert(id, shows_a_day(&code));
                }
            }
            0xE0 => {
                let id = u16_at(body, 2).unwrap_or(0);
                styles.push(formats.get(&id).copied().unwrap_or_else(|| is_day_format(id)));
            }
            0xFC => {
                let mut parts = vec![*body];
                parts.extend(all[index + 1..].iter().take_while(|(kind, _)| *kind == 0x3C).map(|(_, body)| *body));
                let mut read = Across { parts, part: 0, at: 8 };
                while let Some(text) = read.rich() {
                    strings.push(text);
                }
            }
            0xFD => {
                if let (Some((row, column, _)), Some(text)) = (place(), u32_at(body, 6).and_then(|i| strings.get(i))) {
                    put(row, column, text.clone());
                }
            }
            0x203 => {
                if let (Some((row, column, style)), Some(value)) = (place(), real(6)) {
                    put(row, column, shown(value, style));
                }
            }
            0x27E => {
                if let (Some((row, column, style)), Some(raw)) = (place(), u32_at(body, 6)) {
                    put(row, column, shown(short_number(raw), style));
                }
            }
            0xBD => {
                if let Some((row, first, _)) = place() {
                    for i in 0..body.len().saturating_sub(6) / 6 {
                        if let (Some(style), Some(raw)) = (u16_at(body, 4 + i * 6), u32_at(body, 6 + i * 6)) {
                            put(row, first + i, shown(short_number(raw), style));
                        }
                    }
                }
            }
            0x204 => {
                let mut read = Across { parts: vec![body], part: 0, at: 6 };
                if let (Some((row, column, _)), Some(text)) = (place(), read.rich()) {
                    put(row, column, text);
                }
            }
            // A formula, with the answer it last had; one that is words has
            // them in the record after.
            0x06 => {
                if let Some((row, column, style)) = place() {
                    if u16_at(body, 12) == Some(0xFFFF) {
                        waiting = (body.get(6) == Some(&0)).then_some((row, column));
                    } else if let Some(value) = real(6) {
                        put(row, column, shown(value, style));
                    }
                }
            }
            0x207 => {
                let mut read = Across { parts: vec![body], part: 0, at: 0 };
                if let (Some((row, column)), Some(text)) = (waiting.take(), read.rich()) {
                    put(row, column, text);
                }
            }
            _ => {}
        }
    }
    Ok(cells
        .into_values()
        .map(|row| {
            let mut out = vec![String::new(); row.keys().next_back().map_or(0, |last| last + 1)];
            for (column, text) in row {
                out[column] = text;
            }
            out
        })
        .collect())
}
