//! PDF, as far as the words on its pages.
//!
//! A PDF says where each run of letters goes, not what is a row or a word.
//! So: find the objects (by looking for them, which also reads files whose
//! index is broken), follow the pages, run each page's drawing commands to
//! learn where every run lands, and put runs back together by position. Runs
//! at one height are a row; a wide gap between them is a new cell.

use std::collections::BTreeMap;
use std::rc::Rc;

use vieww_image::codec::deflate::inflate;

use super::{Rows, Trouble};

#[derive(Debug, Clone, PartialEq)]
enum Obj {
    Null,
    Number(f64),
    Text(Vec<u8>),
    Name(String),
    List(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
    /// A drawing command, or any bare word.
    Word(String),
}

type Dict = BTreeMap<String, Obj>;

impl Obj {
    fn number(&self) -> Option<f64> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn index(&self) -> Option<usize> {
        self.number().filter(|n| (0.0..1e9).contains(n)).map(|n| n as usize)
    }
    fn name(&self) -> Option<&str> {
        if let Self::Name(n) = self { Some(n) } else { None }
    }
    fn list(&self) -> &[Obj] {
        if let Self::List(l) = self { l } else { &[] }
    }
}

fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_mark(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

/// Reads objects one after another.
struct Lexer<'a> {
    b: &'a [u8],
    at: usize,
}

impl Lexer<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn blank(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'%' {
                while self.peek().is_some_and(|c| c != b'\n' && c != b'\r') {
                    self.at += 1;
                }
            } else if is_space(c) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn word(&mut self) -> &[u8] {
        let from = self.at;
        while self.peek().is_some_and(|c| !is_space(c) && !is_mark(c)) {
            self.at += 1;
        }
        &self.b[from..self.at]
    }

    fn next(&mut self, depth: usize) -> Option<Obj> {
        if depth > 40 {
            return None;
        }
        self.blank();
        match self.peek()? {
            b'/' => {
                self.at += 1;
                let raw = self.word().to_vec();
                let (mut name, mut i) = (Vec::new(), 0);
                while i < raw.len() {
                    let code = (raw[i] == b'#').then(|| raw.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                    name.push(code.unwrap_or(raw[i]));
                    i += if code.is_some() { 3 } else { 1 };
                }
                Some(Obj::Name(String::from_utf8_lossy(&name).into_owned()))
            }
            b'(' => Some(Obj::Text(self.string())),
            b'<' if self.b.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut dict = Dict::new();
                loop {
                    self.blank();
                    if self.b.get(self.at..self.at + 2) == Some(b">>") {
                        self.at += 2;
                        break;
                    }
                    let Some(key) = self.next(depth + 1) else { break };
                    let Obj::Name(key) = key else { continue };
                    let Some(value) = self.value(depth + 1) else { break };
                    dict.insert(key, value);
                }
                Some(Obj::Dict(dict))
            }
            b'<' => {
                self.at += 1;
                let mut digits = Vec::new();
                while let Some(c) = self.peek() {
                    self.at += 1;
                    if c == b'>' {
                        break;
                    }
                    if let Some(d) = char::from(c).to_digit(16) {
                        digits.push(u8::try_from(d).unwrap_or(0));
                    }
                }
                Some(Obj::Text(digits.chunks(2).map(|p| p[0] << 4 | p.get(1).copied().unwrap_or(0)).collect()))
            }
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.blank();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.at += 1;
                            break;
                        }
                        Some(_) => match self.value(depth + 1) {
                            Some(value) => list.push(value),
                            None => break,
                        },
                    }
                }
                Some(Obj::List(list))
            }
            // A bracket with no beginning: stepped over.
            b')' | b'>' | b']' | b'{' | b'}' => {
                self.at += 1;
                Some(Obj::Null)
            }
            _ => {
                let word = String::from_utf8_lossy(self.word()).into_owned();
                if word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) {
                    // "--5" and "5-3" are seen in the wild; the start is kept.
                    let clean = word.trim_start_matches('+');
                    if let Ok(n) = clean.parse::<f64>() {
                        return Some(Obj::Number(if n.is_finite() { n } else { 0.0 }));
                    }
                    return Some(Obj::Number(0.0));
                }
                Some(if word == "null" { Obj::Null } else { Obj::Word(word) })
            }
        }
    }

    /// An object that may be a reference: `12 0 R`.
    fn value(&mut self, depth: usize) -> Option<Obj> {
        let first = self.next(depth)?;
        if let Some(number) = first.index() {
            let back = self.at;
            if self.next(depth).and_then(|o| o.index()).is_some() {
                self.blank();
                if self.word() == b"R" {
                    return Some(Obj::Ref(u32::try_from(number).unwrap_or(0)));
                }
            }
            self.at = back;
        }
        Some(first)
    }

    fn string(&mut self) -> Vec<u8> {
        self.at += 1;
        let (mut out, mut open) = (Vec::new(), 1);
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                b'(' => open += 1,
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(c) = self.peek() else { break };
                    self.at += 1;
                    match c {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' | b'f' => {}
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut code = u32::from(c - b'0');
                            for _ in 0..2 {
                                let Some(d @ b'0'..=b'7') = self.peek() else { break };
                                code = code * 8 + u32::from(d - b'0');
                                self.at += 1;
                            }
                            out.push((code & 0xFF) as u8);
                        }
                        other => out.push(other),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(c);
        }
        out
    }
}

fn find(b: &[u8], what: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| from + i)
}

/// Undo the filters that text comes in.
fn unpacked(data: &[u8], dict: &Dict) -> Option<Vec<u8>> {
    let filters: Vec<&str> = match dict.get("Filter").or_else(|| dict.get("F")) {
        Some(Obj::Name(n)) => vec![n],
        Some(Obj::List(l)) => l.iter().filter_map(Obj::name).collect(),
        _ => Vec::new(),
    };
    let mut data = data.to_vec();
    for filter in filters {
        data = match filter {
            // Two bytes of zlib header, then the stream. The checksum after
            // it is not looked at: a wrong one is common and harmless.
            "FlateDecode" | "Fl" => {
                let skip = data.iter().take_while(|b| is_space(**b)).count().min(2);
                inflate(data.get(2..)?).or_else(|_| inflate(data.get(2 + skip..).unwrap_or_default())).ok()?
            }
            "ASCIIHexDecode" | "AHx" => {
                let mut whole = vec![b'<'];
                whole.extend(data);
                match (Lexer { b: &whole, at: 0 }).next(0)? {
                    Obj::Text(t) => t,
                    _ => return None,
                }
            }
            "ASCII85Decode" | "A85" => ascii85(&data),
            _ => return None,
        };
    }
    Some(data)
}

fn ascii85(data: &[u8]) -> Vec<u8> {
    let (mut out, mut group) = (Vec::new(), Vec::new());
    let mut empty = |group: &mut Vec<u8>| {
        if group.len() > 1 {
            let n = group.len();
            group.resize(5, 84);
            let value = group.iter().fold(0u64, |v, d| v * 85 + u64::from(*d));
            out.extend_from_slice(&u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0).to_be_bytes()[..n - 1]);
        }
        group.clear();
    };
    for c in data {
        match c {
            b'~' => break,
            b'z' if group.is_empty() => {
                group.extend([0; 5]);
                empty(&mut group);
            }
            b'!'..=b'u' => {
                group.push(c - b'!');
                if group.len() == 5 {
                    empty(&mut group);
                }
            }
            _ => {}
        }
    }
    empty(&mut group);
    out
}

struct Stored {
    value: Obj,
    /// Where in the file its stream is, if it has one.
    data: Option<(usize, usize)>,
    /// Where it was: a later one with the same number replaces it.
    at: usize,
}

struct File<'a> {
    b: &'a [u8],
    objects: BTreeMap<u32, Stored>,
}

impl<'a> File<'a> {
    fn open(b: &'a [u8]) -> Result<Self, Trouble> {
        let mut objects: BTreeMap<u32, Stored> = BTreeMap::new();
        let mut at = 0;
        while let Some(found) = find(b, b"obj", at) {
            at = found + 3;
            // "12 0 obj", read backwards.
            let mut i = found;
            let mut number = |b: &[u8]| {
                while i > 0 && is_space(b[i - 1]) {
                    i -= 1;
                }
                let end = i;
                while i > 0 && b[i - 1].is_ascii_digit() {
                    i -= 1;
                }
                std::str::from_utf8(&b[i..end]).ok()?.parse::<u32>().ok()
            };
            let Some(id) = number(b).and_then(|_| number(b)) else { continue };
            let mut lexer = Lexer { b, at };
            let Some(value) = lexer.value(0) else { continue };
            at = lexer.at.max(at);
            lexer.blank();
            let mut data = None;
            if let (Obj::Dict(dict), Some(b"stream")) = (&value, b.get(lexer.at..lexer.at + 6)) {
                let mut from = lexer.at + 6;
                if b.get(from) == Some(&b'\r') {
                    from += 1;
                }
                if b.get(from) == Some(&b'\n') {
                    from += 1;
                }
                // The length it gives, if the end is where that says.
                let told = dict.get("Length").and_then(Obj::index).and_then(|n| from.checked_add(n)).filter(|end| {
                    let after = b.get(*end..(*end + 20).min(b.len())).unwrap_or_default();
                    after.windows(9).any(|w| w == b"endstream")
                });
                let end = told.or_else(|| find(b, b"endstream", from)).unwrap_or(b.len());
                data = Some((from, end));
                at = end;
            }
            objects.insert(id, Stored { value, data, at: found });
        }
        let mut file = Self { b, objects };
        if file.is_locked() {
            return Err(Trouble::Locked);
        }
        file.unpack();
        Ok(file)
    }

    /// Locked files name their lock in the trailer, or in the object that
    /// stands in for one.
    fn is_locked(&self) -> bool {
        let mut at = 0;
        while let Some(found) = find(self.b, b"trailer", at) {
            at = found + 7;
            if let Some(Obj::Dict(d)) = (Lexer { b: self.b, at }).next(0) {
                if d.get("Encrypt").is_some_and(|e| *e != Obj::Null) {
                    return true;
                }
            }
        }
        self.objects.values().any(|o| matches!(&o.value, Obj::Dict(d) if d.get("Type").and_then(Obj::name) == Some("XRef") && d.contains_key("Encrypt")))
    }

    /// Objects packed many to a stream, taken out of it.
    fn unpack(&mut self) {
        let mut more = Vec::new();
        for stored in self.objects.values() {
            let Obj::Dict(dict) = &stored.value else { continue };
            if dict.get("Type").and_then(Obj::name) != Some("ObjStm") {
                continue;
            }
            let (Some(plain), Some(count), Some(first)) = (self.stream(stored), dict.get("N").and_then(|n| self.see(n).index()), dict.get("First").and_then(|n| self.see(n).index())) else { continue };
            let mut index = Lexer { b: &plain, at: 0 };
            for _ in 0..count {
                let (Some(id), Some(offset)) = (index.next(0).and_then(|o| o.index()), index.next(0).and_then(|o| o.index())) else { break };
                if let Some(value) = (Lexer { b: &plain, at: first + offset }).value(0) {
                    more.push((u32::try_from(id).unwrap_or(0), Stored { value, data: None, at: stored.at }));
                }
            }
        }
        for (id, stored) in more {
            if self.objects.get(&id).is_none_or(|old| old.at <= stored.at) {
                self.objects.insert(id, stored);
            }
        }
    }

    fn stream(&self, stored: &Stored) -> Option<Vec<u8>> {
        let (from, end) = stored.data?;
        let Obj::Dict(dict) = &stored.value else { return None };
        let mut plain = Dict::new();
        if let Some(filter) = dict.get("Filter") {
            plain.insert("Filter".to_owned(), match self.see(filter) {
                Obj::List(l) => Obj::List(l.iter().map(|f| self.see(f).clone()).collect()),
                other => other.clone(),
            });
        }
        unpacked(self.b.get(from..end)?, &plain)
    }

    /// What a reference refers to; anything else is itself.
    fn see<'o>(&'o self, object: &'o Obj) -> &'o Obj {
        let mut now = object;
        for _ in 0..8 {
            let Obj::Ref(id) = now else { return now };
            now = self.objects.get(id).map_or(&Obj::Null, |s| &s.value);
        }
        &Obj::Null
    }

    fn get<'o>(&'o self, dict: &'o Dict, key: &str) -> &'o Obj {
        dict.get(key).map_or(&Obj::Null, |o| self.see(o))
    }

    fn dict<'o>(&'o self, dict: &'o Dict, key: &str) -> Option<&'o Dict> {
        if let Obj::Dict(d) = self.get(dict, key) { Some(d) } else { None }
    }

    /// The bytes of a stream that a key refers to.
    fn data(&self, object: &Obj) -> Option<Vec<u8>> {
        let Obj::Ref(id) = object else { return None };
        self.stream(self.objects.get(id)?)
    }

    /// Every page in order, with the resources and turn it inherits.
    fn pages(&self) -> Vec<(&Dict, Option<&Dict>, f64)> {
        let mut out = Vec::new();
        let root = self.objects.values().filter_map(|o| if let Obj::Dict(d) = &o.value { Some((o.at, d)) } else { None }).filter(|(_, d)| d.get("Type").and_then(Obj::name) == Some("Catalog")).max_by_key(|(at, _)| *at);
        if let Some(pages) = root.and_then(|(_, d)| self.dict(d, "Pages")) {
            self.walk(pages, None, 0.0, 0, &mut out);
        }
        if out.is_empty() {
            for stored in self.objects.values() {
                if let Obj::Dict(d) = &stored.value {
                    if d.get("Type").and_then(Obj::name) == Some("Page") {
                        out.push((d, self.dict(d, "Resources"), self.get(d, "Rotate").number().unwrap_or(0.0)));
                    }
                }
            }
        }
        out
    }

    fn walk<'o>(&'o self, node: &'o Dict, above: Option<&'o Dict>, turn: f64, depth: usize, out: &mut Vec<(&'o Dict, Option<&'o Dict>, f64)>) {
        if depth > 20 || out.len() >= 60 {
            return;
        }
        let resources = self.dict(node, "Resources").or(above);
        let turn = self.get(node, "Rotate").number().unwrap_or(turn);
        if let Obj::List(kids) = self.get(node, "Kids") {
            for kid in kids {
                if let Obj::Dict(kid) = self.see(kid) {
                    self.walk(kid, resources, turn, depth + 1, out);
                }
            }
        } else {
            out.push((node, resources, turn));
        }
    }
}

/// How a font's codes become letters, and how wide each is.
struct Font {
    /// Two bytes to a code.
    double: bool,
    letters: BTreeMap<u32, String>,
    widths: BTreeMap<u32, f64>,
    width: f64,
}

/// Windows' extra letters, 0x80 to 0x9F.
const WINDOWS: &str = "€\u{0}‚ƒ„…†‡ˆ‰Š‹Œ\u{0}Ž\u{0}\u{0}‘’“”•–—˜™š›œ\u{0}žŸ";

fn windows(code: u32) -> Option<char> {
    match code {
        0x80..=0x9F => WINDOWS.chars().nth(code as usize - 0x80).filter(|c| *c != '\0'),
        0x20..=0xFF => char::from_u32(code),
        _ => None,
    }
}

/// The letter a glyph is named for.
fn glyph(name: &str) -> Option<String> {
    if name.chars().count() == 1 {
        return Some(name.to_owned());
    }
    let digits = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    if let Some(d) = digits.iter().position(|d| *d == name) {
        return Some(d.to_string());
    }
    let plain = match name {
        "space" | "nbspace" => " ",
        "hyphen" | "minus" | "sfthyphen" => "-",
        "endash" => "–",
        "emdash" => "—",
        "period" => ".",
        "comma" => ",",
        "colon" => ":",
        "semicolon" => ";",
        "slash" => "/",
        "parenleft" => "(",
        "parenright" => ")",
        "ampersand" => "&",
        "quotesingle" => "'",
        "quoteright" => "’",
        "quoteleft" => "‘",
        "quotedblleft" => "“",
        "quotedblright" => "”",
        "asterisk" => "*",
        "plus" => "+",
        "numbersign" => "#",
        "underscore" => "_",
        "bar" => "|",
        "bullet" => "•",
        "fi" => "fi",
        "fl" => "fl",
        "ff" => "ff",
        "ffi" => "ffi",
        _ => {
            let hex = name.strip_prefix("uni").or_else(|| name.strip_prefix('u'))?;
            return u32::from_str_radix(hex.get(..4.max(hex.len().min(6)))?, 16).ok().and_then(char::from_u32).map(String::from);
        }
    };
    Some(plain.to_owned())
}

/// Helvetica's widths from the space on, for the fonts every reader has and
/// so no file describes.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667,
    556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722,
    500, 500, 500, 334, 260, 334, 584,
];

fn utf16(bytes: &[u8]) -> String {
    String::from_utf16_lossy(&bytes.chunks(2).map(|c| u16::from(c[0]) << 8 | u16::from(c.get(1).copied().unwrap_or(0))).collect::<Vec<_>>())
}

fn code(bytes: &[u8]) -> u32 {
    bytes.iter().take(4).fold(0, |n, b| n << 8 | u32::from(*b))
}

/// A `ToUnicode` map: the file's own word for what its codes say.
fn to_unicode(map: &[u8], letters: &mut BTreeMap<u32, String>) {
    let mut lexer = Lexer { b: map, at: 0 };
    let mut held: Vec<Obj> = Vec::new();
    while let Some(object) = lexer.next(0) {
        let Obj::Word(word) = &object else {
            held.push(object);
            continue;
        };
        match word.as_str() {
            "endbfchar" => {
                for pair in held.chunks_exact(2) {
                    if let [Obj::Text(from), Obj::Text(to)] = pair {
                        letters.insert(code(from), utf16(to));
                    }
                }
            }
            "endbfrange" => {
                for three in held.chunks_exact(3) {
                    let [Obj::Text(first), Obj::Text(last), to] = three else { continue };
                    let (first, last) = (code(first), code(last));
                    for (n, at) in (first..=last.min(first.saturating_add(0xFFFF))).enumerate() {
                        match to {
                            Obj::List(each) => {
                                if let Some(Obj::Text(t)) = each.get(n) {
                                    letters.insert(at, utf16(t));
                                }
                            }
                            // The last letter counts up along the range.
                            Obj::Text(t) => {
                                let mut t = t.clone();
                                let mut carry = n;
                                for b in t.iter_mut().rev() {
                                    let sum = usize::from(*b) + carry;
                                    *b = (sum & 0xFF) as u8;
                                    carry = sum >> 8;
                                }
                                letters.insert(at, utf16(&t));
                            }
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        held.clear();
    }
}

impl Font {
    fn read(file: &File<'_>, dict: &Dict) -> Self {
        let double = file.get(dict, "Subtype").name() == Some("Type0");
        let (mut letters, mut widths, mut width) = (BTreeMap::new(), BTreeMap::new(), 500.0);
        let base = file.get(dict, "BaseFont").name().unwrap_or_default().to_owned();
        if double {
            width = 1000.0;
            let below = file.get(dict, "DescendantFonts").list().first().map(|f| file.see(f));
            if let Some(Obj::Dict(below)) = below {
                width = file.get(below, "DW").number().unwrap_or(1000.0);
                // "first [w w w]" or "first last w", over and over.
                let list: Vec<&Obj> = file.get(below, "W").list().iter().map(|o| file.see(o)).collect();
                let mut i = 0;
                while let Some(first) = list.get(i).and_then(|o| o.index()) {
                    match (list.get(i + 1), list.get(i + 2)) {
                        (Some(Obj::List(each)), _) => {
                            for (n, w) in each.iter().enumerate() {
                                widths.insert(u32::try_from(first + n).unwrap_or(0), file.see(w).number().unwrap_or(width));
                            }
                            i += 2;
                        }
                        (Some(last), Some(w)) => {
                            for at in first..=last.index().unwrap_or(0).min(first + 0xFFFF) {
                                widths.insert(u32::try_from(at).unwrap_or(0), w.number().unwrap_or(width));
                            }
                            i += 3;
                        }
                        _ => break,
                    }
                }
            }
        } else {
            for at in 0x20..=0xFF_u32 {
                if let Some(c) = windows(at) {
                    letters.insert(at, c.to_string());
                }
            }
            let narrow = if base.contains("Courier") { None } else { Some(if base.contains("Times") { 0.9 } else { 1.0 }) };
            for (n, w) in HELVETICA.iter().enumerate() {
                widths.insert(u32::try_from(n).unwrap_or(0) + 32, narrow.map_or(600.0, |by| f64::from(*w) * by));
            }
            if let Obj::Dict(own) = file.get(dict, "Encoding") {
                let mut at = 0;
                for piece in file.get(own, "Differences").list() {
                    match piece {
                        Obj::Name(name) => {
                            if let Some(letter) = glyph(name) {
                                letters.insert(at, letter);
                            }
                            at += 1;
                        }
                        other => at = other.index().and_then(|i| u32::try_from(i).ok()).unwrap_or(at),
                    }
                }
            }
            let first = file.get(dict, "FirstChar").index().unwrap_or(0);
            // A drawn font (Type 3) measures in units of its own.
            let unit = file.get(dict, "FontMatrix").list().first().and_then(Obj::number).map_or(1.0, |m| m * 1000.0);
            for (n, w) in file.get(dict, "Widths").list().iter().enumerate() {
                if let Some(w) = file.see(w).number() {
                    widths.insert(u32::try_from(first + n).unwrap_or(0), w * unit);
                }
            }
        }
        if let Some(map) = dict.get("ToUnicode").and_then(|m| file.data(m)) {
            to_unicode(&map, &mut letters);
        }
        Self { double, letters, widths, width }
    }
}

type Matrix = [f64; 6];
const PLAIN: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn times(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// A run of letters and where it is: from `x` to `end`, on the line `y`.
#[derive(Debug, Clone)]
struct Run {
    x: f64,
    end: f64,
    y: f64,
    size: f64,
    text: String,
    clip: Option<[i32; 4]>,
    /// Which block of text on the page it was written in.
    block: usize,
}

#[derive(Clone)]
struct State {
    ctm: Matrix,
    /// The box drawing is held inside. A spreadsheet's printer gives every
    /// cell one, so it tells two cells apart when their words touch.
    clip: Option<[i32; 4]>,
    font: Option<Rc<Font>>,
    size: f64,
    between: f64,
    words: f64,
    stretch: f64,
    leading: f64,
    rise: f64,
}

struct Painter<'f, 'a> {
    file: &'f File<'a>,
    turn: f64,
    fonts: BTreeMap<usize, Rc<Font>>,
    runs: Vec<Run>,
    block: usize,
    /// Commands left before a page is given up on.
    left: usize,
}

impl Painter<'_, '_> {
    fn show(&mut self, s: &State, tm: &mut Matrix, bytes: &[u8]) {
        let Some(font) = &s.font else { return };
        let (mut text, mut along) = (String::new(), 0.0);
        for piece in bytes.chunks(if font.double { 2 } else { 1 }) {
            let at = code(piece);
            if let Some(letter) = font.letters.get(&at) {
                text.push_str(letter);
            }
            along += (font.widths.get(&at).copied().unwrap_or(font.width) / 1000.0 * s.size + s.between + if piece == [32] { s.words } else { 0.0 }) * s.stretch;
        }
        let start = times(times([1.0, 0.0, 0.0, 1.0, 0.0, s.rise], *tm), s.ctm);
        *tm = times([1.0, 0.0, 0.0, 1.0, along, 0.0], *tm);
        let end = times(times([1.0, 0.0, 0.0, 1.0, 0.0, s.rise], *tm), s.ctm);
        let size = s.size.abs() * start[2].hypot(start[3]);
        // Turned as the page is shown.
        let shown = |m: Matrix| match self.turn.rem_euclid(360.0) {
            t if (t - 90.0).abs() < 1.0 => (m[5], -m[4]),
            t if (t - 180.0).abs() < 1.0 => (-m[4], -m[5]),
            t if (t - 270.0).abs() < 1.0 => (-m[5], m[4]),
            _ => (m[4], m[5]),
        };
        let ((x, y), (end, last)) = (shown(start), shown(end));
        // Words up the side of the page are not part of its rows.
        let level = (last - y).abs() <= (end - x).abs();
        if level && size > 0.5 && [x, y, end, size].iter().all(|v| v.is_finite()) && !text.trim().is_empty() {
            self.runs.push(Run { x: x.min(end), end: end.max(x), y, size, text, clip: s.clip, block: self.block });
        }
    }

    fn run(&mut self, commands: &[u8], resources: Option<&Dict>, ctm: Matrix, depth: usize) {
        let file = self.file;
        let mut s = State { ctm, clip: None, font: None, size: 1.0, between: 0.0, words: 0.0, stretch: 1.0, leading: 0.0, rise: 0.0 };
        let mut kept: Vec<State> = Vec::new();
        let (mut tm, mut line) = (PLAIN, PLAIN);
        let (mut boxed, mut clipping) = (None, false);
        let mut held: Vec<Obj> = Vec::new();
        let mut lexer = Lexer { b: commands, at: 0 };
        while let Some(object) = lexer.next(0) {
            if self.left == 0 {
                return;
            }
            self.left -= 1;
            let Obj::Word(word) = &object else {
                if held.len() < 64 {
                    held.push(object);
                }
                continue;
            };
            let n = |i: usize| held.get(i).and_then(Obj::number).unwrap_or(0.0);
            let six = || [n(0), n(1), n(2), n(3), n(4), n(5)];
            let mut down = |s: &State, x: f64, y: f64, tm: &mut Matrix| {
                let _ = s;
                line = times([1.0, 0.0, 0.0, 1.0, x, y], line);
                *tm = line;
            };
            match word.as_str() {
                "q" if kept.len() < 200 => kept.push(s.clone()),
                "Q" => {
                    if let Some(before) = kept.pop() {
                        s = before;
                    }
                }
                "re" => {
                    let at = |x: f64, y: f64| times([1.0, 0.0, 0.0, 1.0, x, y], s.ctm);
                    let (a, b) = (at(n(0), n(1)), at(n(0) + n(2), n(1) + n(3)));
                    #[allow(clippy::cast_possible_truncation)]
                    let corners = [a[4], a[5], b[4], b[5]].map(|v| v.round() as i32);
                    boxed = Some(corners);
                }
                "W" | "W*" => clipping = true,
                "n" | "f" | "f*" | "S" | "s" | "B" | "b" => {
                    if clipping && boxed.is_some() {
                        s.clip = boxed;
                    }
                    (boxed, clipping) = (None, false);
                }
                "cm" => s.ctm = times(six(), s.ctm),
                "BT" => {
                    (tm, line) = (PLAIN, PLAIN);
                    self.block += 1;
                }
                "Tf" => {
                    s.size = n(1);
                    let font = held.first().and_then(Obj::name).and_then(|name| file.dict(file.dict(resources?, "Font")?, name));
                    s.font = font.map(|dict| self.fonts.entry(std::ptr::from_ref(dict) as usize).or_insert_with(|| Rc::new(Font::read(file, dict))).clone());
                }
                "Tc" => s.between = n(0),
                "Tw" => s.words = n(0),
                "Tz" => s.stretch = n(0) / 100.0,
                "TL" => s.leading = n(0),
                "Ts" => s.rise = n(0),
                "Td" => down(&s, n(0), n(1), &mut tm),
                "TD" => {
                    s.leading = -n(1);
                    down(&s, n(0), n(1), &mut tm);
                }
                "Tm" => {
                    tm = six();
                    line = tm;
                }
                "T*" => down(&s, 0.0, -s.leading, &mut tm),
                "Tj" | "'" | "\"" => {
                    if word != "Tj" {
                        if word == "\"" {
                            s.words = n(0);
                            s.between = n(1);
                        }
                        down(&s, 0.0, -s.leading, &mut tm);
                    }
                    if let Some(Obj::Text(text)) = held.last() {
                        self.show(&s, &mut tm, text);
                    }
                }
                "TJ" => {
                    for piece in held.first().map(Obj::list).unwrap_or_default() {
                        match piece {
                            Obj::Text(text) => self.show(&s, &mut tm, text),
                            Obj::Number(by) => tm = times([1.0, 0.0, 0.0, 1.0, -by / 1000.0 * s.size * s.stretch, 0.0], tm),
                            _ => {}
                        }
                    }
                }
                // A drawing within the drawing.
                "Do" if depth < 6 => {
                    let form = held.first().and_then(Obj::name).and_then(|name| file.dict(resources?, "XObject")?.get(name));
                    if let (Some(form), Some(Obj::Dict(dict))) = (form, form.map(|f| file.see(f))) {
                        if file.get(dict, "Subtype").name() == Some("Form") {
                            if let Some(inner) = file.data(form) {
                                let m = file.get(dict, "Matrix").list();
                                let own = if m.len() == 6 { std::array::from_fn(|i| file.see(&m[i]).number().unwrap_or(0.0)) } else { PLAIN };
                                self.run(&inner, file.dict(dict, "Resources").or(resources), times(own, s.ctm), depth + 1);
                            }
                        }
                    }
                }
                // A small picture in the middle of the commands: past it.
                "ID" => {
                    let mut at = lexer.at;
                    while let Some(end) = find(commands, b"EI", at) {
                        at = end + 2;
                        if is_space(commands[end - 1]) && commands.get(at).is_none_or(|c| is_space(*c)) {
                            break;
                        }
                    }
                    lexer.at = at.max(lexer.at + 1);
                }
                _ => {}
            }
            held.clear();
        }
    }
}

/// Runs, as rows of cells.
fn laid_out(mut runs: Vec<Run>) -> Rows {
    runs.sort_by(|a, b| b.y.total_cmp(&a.y));
    let mut lines: Vec<Vec<Run>> = Vec::new();
    for run in runs {
        match lines.last_mut() {
            Some(line) if (line[0].y - run.y).abs() <= 0.4 * run.size.min(line[0].size).max(2.0) => line.push(run),
            _ => lines.push(vec![run]),
        }
    }
    lines
        .into_iter()
        .map(|mut line| {
            line.sort_by(|a, b| a.x.total_cmp(&b.x));
            let (mut cells, mut last): (Vec<String>, Option<Run>) = (Vec::new(), None);
            for run in line {
                let gap = last.as_ref().map_or(f64::INFINITY, |l| (run.x - l.end) / run.size.max(l.size));
                if let Some(l) = &last {
                    // The same letters again a hair away: that is how some
                    // programs draw bold.
                    if l.text == run.text && (l.x - run.x).abs() < 0.2 * run.size {
                        continue;
                    }
                }
                match cells.last_mut() {
                    Some(cell) if gap < 0.9 && last.as_ref().is_none_or(|l| l.clip == run.clip || l.block == run.block) => {
                        if gap > 0.12 && !cell.ends_with(' ') && !run.text.starts_with(' ') {
                            cell.push(' ');
                        }
                        cell.push_str(&run.text);
                    }
                    _ => cells.push(run.text.clone()),
                }
                last = Some(run);
            }
            cells.iter().map(|c| c.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
        })
        .collect()
}

pub fn rows(bytes: &[u8]) -> Result<Rows, Trouble> {
    let file = File::open(bytes)?;
    let pages = file.pages();
    if pages.is_empty() {
        return Err(Trouble::Damaged);
    }
    let mut out = Vec::new();
    let mut painter = Painter { file: &file, turn: 0.0, fonts: BTreeMap::new(), runs: Vec::new(), block: 0, left: 3_000_000 };
    for (page, resources, turn) in pages {
        let commands = match page.get("Contents") {
            Some(Obj::List(parts)) => parts.iter().filter_map(|p| file.data(p)).collect::<Vec<_>>().join(&b'\n'),
            Some(one) => match file.see(one) {
                Obj::List(parts) => parts.iter().filter_map(|p| file.data(p)).collect::<Vec<_>>().join(&b'\n'),
                _ => file.data(one).unwrap_or_default(),
            },
            None => continue,
        };
        painter.turn = turn;
        painter.run(&commands, resources, PLAIN, 0);
        out.extend(laid_out(std::mem::take(&mut painter.runs)));
    }
    if out.is_empty() {
        return Err(Trouble::Picture);
    }
    Ok(out)
}
