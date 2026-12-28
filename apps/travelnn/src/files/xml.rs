//! A small forward reader for the XML inside an Excel file, and for the
//! HTML tables some systems hand out as one.

#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// A tag's name without its prefix, its attributes, and whether it
    /// closes itself.
    Open(&'a str, &'a str, bool),
    Close(&'a str),
    Text(&'a str),
}

pub struct Reader<'a> {
    rest: &'a str,
}

fn bare(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

impl<'a> Reader<'a> {
    pub fn new(text: &'a str) -> Self {
        Self { rest: text }
    }
}

impl<'a> Iterator for Reader<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let Some(after) = self.rest.strip_prefix('<') else {
                let end = self.rest.find('<').unwrap_or(self.rest.len());
                let (text, rest) = self.rest.split_at(end);
                self.rest = rest;
                return Some(Piece::Text(text));
            };
            if let Some(comment) = after.strip_prefix("!--") {
                self.rest = comment.find("-->").map_or("", |i| &comment[i + 3..]);
                continue;
            }
            if let Some(plain) = after.strip_prefix("![CDATA[") {
                let end = plain.find("]]>").unwrap_or(plain.len());
                self.rest = plain.get(end + 3..).unwrap_or("");
                return Some(Piece::Text(&plain[..end]));
            }
            // To the closing bracket, stepping over quoted attributes.
            let mut quote = None;
            let end = after.char_indices().find(|(_, c)| match quote {
                Some(q) => {
                    if *c == q {
                        quote = None;
                    }
                    false
                }
                None if *c == '"' || *c == '\'' => {
                    quote = Some(*c);
                    false
                }
                None => *c == '>',
            });
            let end = end.map_or(after.len(), |(i, _)| i);
            let tag = &after[..end];
            self.rest = after.get(end + 1..).unwrap_or("");
            if tag.starts_with(['?', '!']) {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Piece::Close(bare(name.trim())));
            }
            let closed = tag.ends_with('/');
            let tag = tag.strip_suffix('/').unwrap_or(tag);
            let (name, attributes) = tag.split_once(char::is_whitespace).unwrap_or((tag, ""));
            return Some(Piece::Open(bare(name), attributes, closed));
        }
    }
}

/// An attribute's value, by its name without a prefix.
pub fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;
    loop {
        let (key, after) = rest.split_once('=')?;
        let after = after.trim_start();
        let quote = after.chars().next()?;
        let value = after.get(1..)?;
        let end = value.find(quote)?;
        if bare(key.trim()) == name {
            return Some(plain(&value[..end]));
        }
        rest = value.get(end + 1..)?;
    }
}

/// Text with its entities as characters.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            continue;
        };
        let name = &rest[..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name.strip_prefix('#').and_then(|n| n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())).and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

/// The rows of every table in a web page.
pub fn table(html: &str) -> super::Rows {
    let (mut rows, mut row, mut cell) = (Vec::new(), Vec::new(), None::<String>);
    let end_cell = |row: &mut Vec<String>, cell: &mut Option<String>| {
        if let Some(cell) = cell.take() {
            row.push(cell.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    };
    for piece in Reader::new(html) {
        match piece {
            Piece::Open(name, _, _) => match name.to_ascii_lowercase().as_str() {
                "td" | "th" => {
                    end_cell(&mut row, &mut cell);
                    cell = Some(String::new());
                }
                "tr" => {
                    end_cell(&mut row, &mut cell);
                    rows.push(std::mem::take(&mut row));
                }
                "br" => {
                    if let Some(cell) = &mut cell {
                        cell.push(' ');
                    }
                }
                _ => {}
            },
            Piece::Text(text) => {
                if let Some(cell) = &mut cell {
                    cell.push_str(&plain(text));
                }
            }
            Piece::Close(name) if name.eq_ignore_ascii_case("td") || name.eq_ignore_ascii_case("th") => end_cell(&mut row, &mut cell),
            Piece::Close(_) => {}
        }
    }
    end_cell(&mut row, &mut cell);
    rows.push(row);
    rows.retain(|r| !r.is_empty());
    rows
}
