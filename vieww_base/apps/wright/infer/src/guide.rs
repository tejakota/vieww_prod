//! Guided decoding: the built-in model cannot write a tool call that does
//! not fit.
//!
//! A 1.7B model asked for `{"name": ..., "arguments": {...}}` gets it right
//! most of the time and wrong often enough to matter: a tool name that is
//! not on offer, a field the schema does not have, a choice outside its
//! `enum`, JSON that does not close. Because Wright runs this model itself,
//! it can do better than check afterwards: once the model opens a
//! `<tool_call>`, every next token must keep the text a valid *prefix* of
//! a call the request's tools accept, or it is not a candidate.
//!
//! ```text
//!   ws { ws "name" ws : ws <one of the tool names>
//!        ws , ws "arguments" ws : ws <a value the tool's schema accepts> ws } ws </tool_call>
//! ```
//!
//! The schema subset is what tool schemas use: objects with known
//! properties (no others) and `required`, strings (with `enum`), numbers,
//! integers, booleans, arrays of one item schema, and anything else as any
//! JSON. Strings are checked against an `enum` as they are written, so a
//! half-written `"web_` dies on the `w` if no choice starts that way.

use wright_core::wire::json::{self, Value};

/// What a schema accepts.
#[derive(Debug, Clone, PartialEq)]
pub enum Schema {
    Object {
        props: Vec<(String, Schema)>,
        required: Vec<String>,
    },
    Str(Option<Vec<String>>),
    Number,
    Integer,
    Bool,
    Array(Box<Schema>),
    Any,
}

impl Schema {
    /// Read the subset of JSON Schema tool definitions use.
    pub fn from_json(v: &Value) -> Schema {
        let ty = v.str_of("type").unwrap_or("");
        match ty {
            "object" => {
                let props = match v.get("properties") {
                    Some(Value::Obj(fields)) => fields
                        .iter()
                        .map(|(k, s)| (k.clone(), Schema::from_json(s)))
                        .collect(),
                    _ => Vec::new(),
                };
                let required = match v.get("required") {
                    Some(Value::Arr(r)) => r
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                    _ => Vec::new(),
                };
                if props.is_empty() && v.get("properties").is_none() {
                    // An object with no declared shape ("args") takes any object.
                    Schema::Any
                } else {
                    Schema::Object { props, required }
                }
            }
            "string" => Schema::Str(match v.get("enum") {
                Some(Value::Arr(e)) => Some(
                    e.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                ),
                _ => None,
            }),
            "number" => Schema::Number,
            "integer" => Schema::Integer,
            "boolean" => Schema::Bool,
            "array" => Schema::Array(Box::new(
                v.get("items").map_or(Schema::Any, Schema::from_json),
            )),
            _ => Schema::Any,
        }
    }
}

/// The calls one request's tools accept.
#[derive(Debug, Clone)]
pub struct ToolGrammar {
    tools: Vec<(String, Schema)>,
}

/// How far a text gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// It goes wrong somewhere.
    Bad,
    /// So far so good; more must follow.
    Partial,
    /// A whole call, closed by `</tool_call>`.
    Complete,
}

const CLOSE: &str = "</tool_call>";

impl ToolGrammar {
    /// From `(name, JSON schema text)` pairs. None when there are none.
    pub fn new<'a>(tools: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<ToolGrammar> {
        let tools: Vec<(String, Schema)> = tools
            .into_iter()
            .map(|(n, s)| {
                (
                    n.to_string(),
                    json::parse(s).map_or(Schema::Any, |v| Schema::from_json(&v)),
                )
            })
            .collect();
        (!tools.is_empty()).then_some(ToolGrammar { tools })
    }

    /// How far `body` — the text after `<tool_call>` — fits.
    pub fn fit(&self, body: &str) -> Fit {
        let mut p = P {
            s: body.as_bytes(),
            i: 0,
        };
        match self.call(&mut p) {
            Err(Stop::Bad) => Fit::Bad,
            Err(Stop::Eof) => Fit::Partial,
            Ok(()) => {
                p.ws();
                let rest = &body[p.i..];
                if rest.len() >= CLOSE.len() {
                    if rest.starts_with(CLOSE) && rest[CLOSE.len()..].trim().is_empty() {
                        Fit::Complete
                    } else {
                        Fit::Bad
                    }
                } else if CLOSE.starts_with(rest) {
                    Fit::Partial
                } else {
                    Fit::Bad
                }
            }
        }
    }

    fn call(&self, p: &mut P) -> Result<(), Stop> {
        p.ws();
        p.lit(b"{")?;
        p.ws();
        p.lit(b"\"name\"")?;
        p.ws();
        p.lit(b":")?;
        p.ws();
        let names: Vec<String> = self.tools.iter().map(|(n, _)| n.clone()).collect();
        let name = p.string(Some(&names))?;
        let schema = &self
            .tools
            .iter()
            .find(|(n, _)| *n == name)
            .expect("checked by enum")
            .1;
        p.ws();
        p.lit(b",")?;
        p.ws();
        p.lit(b"\"arguments\"")?;
        p.ws();
        p.lit(b":")?;
        p.ws();
        p.value(schema)?;
        p.ws();
        p.lit(b"}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// Ran out of text where more was allowed.
    Eof,
    /// Something that cannot be.
    Bad,
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn peek(&self) -> Result<u8, Stop> {
        self.s.get(self.i).copied().ok_or(Stop::Eof)
    }

    fn ws(&mut self) {
        while matches!(self.s.get(self.i), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }

    fn lit(&mut self, want: &[u8]) -> Result<(), Stop> {
        for &c in want {
            match self.s.get(self.i) {
                None => return Err(Stop::Eof),
                Some(&x) if x == c => self.i += 1,
                Some(_) => return Err(Stop::Bad),
            }
        }
        Ok(())
    }

    /// A string; with `choices`, only one of them (checked as it is written).
    fn string(&mut self, choices: Option<&[String]>) -> Result<String, Stop> {
        self.lit(b"\"")?;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.i += 1;
            match c {
                b'"' => {
                    return match choices {
                        Some(cs) if !cs.contains(&out) => Err(Stop::Bad),
                        _ => Ok(out),
                    }
                }
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        b'b' | b'f' => {}
                        b'u' => {
                            for _ in 0..4 {
                                if !self.peek()?.is_ascii_hexdigit() {
                                    return Err(Stop::Bad);
                                }
                                self.i += 1;
                            }
                            out.push('?');
                        }
                        _ => return Err(Stop::Bad),
                    }
                }
                c if c < 0x20 => return Err(Stop::Bad),
                c => {
                    // Whole characters only; a split one waits for its rest.
                    let start = self.i - 1;
                    let len = match c {
                        0x00..=0x7f => 1,
                        0xc0..=0xdf => 2,
                        0xe0..=0xef => 3,
                        _ => 4,
                    };
                    if start + len > self.s.len() {
                        return Err(Stop::Eof);
                    }
                    let ch =
                        std::str::from_utf8(&self.s[start..start + len]).map_err(|_| Stop::Bad)?;
                    out.push_str(ch);
                    self.i = start + len;
                }
            }
            if let Some(cs) = choices {
                if !cs.iter().any(|x| x.starts_with(&out)) {
                    return Err(Stop::Bad);
                }
            }
        }
    }

    fn number(&mut self, integer: bool) -> Result<(), Stop> {
        let start = self.i;
        if self.peek()? == b'-' {
            self.i += 1;
        }
        let mut digits = 0;
        while let Some(c) = self.s.get(self.i) {
            match c {
                b'0'..=b'9' => digits += 1,
                b'.' | b'e' | b'E' | b'+' | b'-' if !integer && self.i > start => {}
                _ => break,
            }
            self.i += 1;
        }
        if self.i == self.s.len() {
            return Err(Stop::Eof);
        }
        if digits == 0 {
            return Err(Stop::Bad);
        }
        Ok(())
    }

    fn value(&mut self, schema: &Schema) -> Result<(), Stop> {
        match schema {
            Schema::Str(choices) => self.string(choices.as_deref()).map(|_| ()),
            Schema::Number => self.number(false),
            Schema::Integer => self.number(true),
            Schema::Bool => match self.peek()? {
                b't' => self.lit(b"true"),
                b'f' => self.lit(b"false"),
                _ => Err(Stop::Bad),
            },
            Schema::Array(item) => {
                self.lit(b"[")?;
                self.ws();
                if self.peek()? == b']' {
                    self.i += 1;
                    return Ok(());
                }
                loop {
                    self.value(item)?;
                    self.ws();
                    match self.peek()? {
                        b',' => {
                            self.i += 1;
                            self.ws();
                        }
                        b']' => {
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(Stop::Bad),
                    }
                }
            }
            Schema::Object { props, required } => {
                self.lit(b"{")?;
                self.ws();
                let mut seen: Vec<String> = Vec::new();
                if self.peek()? == b'}' {
                    return if required.is_empty() {
                        self.i += 1;
                        Ok(())
                    } else {
                        Err(Stop::Bad)
                    };
                }
                loop {
                    let free: Vec<String> = props
                        .iter()
                        .map(|(k, _)| k.clone())
                        .filter(|k| !seen.contains(k))
                        .collect();
                    if free.is_empty() {
                        return Err(Stop::Bad);
                    }
                    let key = self.string(Some(&free))?;
                    self.ws();
                    self.lit(b":")?;
                    self.ws();
                    let s = &props.iter().find(|(k, _)| *k == key).expect("checked").1;
                    self.value(s)?;
                    seen.push(key);
                    self.ws();
                    match self.peek()? {
                        b',' => {
                            self.i += 1;
                            self.ws();
                        }
                        b'}' => {
                            if required.iter().any(|r| !seen.contains(r)) {
                                return Err(Stop::Bad);
                            }
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(Stop::Bad),
                    }
                }
            }
            Schema::Any => self.any(),
        }
    }

    /// Any JSON value.
    fn any(&mut self) -> Result<(), Stop> {
        match self.peek()? {
            b'"' => self.string(None).map(|_| ()),
            b'{' => {
                self.i += 1;
                self.ws();
                if self.peek()? == b'}' {
                    self.i += 1;
                    return Ok(());
                }
                loop {
                    self.string(None)?;
                    self.ws();
                    self.lit(b":")?;
                    self.ws();
                    self.any()?;
                    self.ws();
                    match self.peek()? {
                        b',' => {
                            self.i += 1;
                            self.ws();
                        }
                        b'}' => {
                            self.i += 1;
                            return Ok(());
                        }
                        _ => return Err(Stop::Bad),
                    }
                }
            }
            b'[' => self.value(&Schema::Array(Box::new(Schema::Any))),
            b't' => self.lit(b"true"),
            b'f' => self.lit(b"false"),
            b'n' => self.lit(b"null"),
            b'-' | b'0'..=b'9' => self.number(false),
            _ => Err(Stop::Bad),
        }
    }
}

/// Pick a token for a call in progress: among the `logits`, the most
/// likely ones whose text keeps `body` a fitting prefix. Returns logits
/// with every other token at minus infinity (for the sampler), or None
/// when no token fits (the caller then ends the call as it is).
pub fn mask(
    grammar: &ToolGrammar,
    body: &str,
    logits: &[f32],
    token_text: &dyn Fn(u32) -> Option<String>,
    stops: &[u32],
) -> Option<Vec<f32>> {
    // The likely ones first; a wider net only when none of them fit.
    for width in [64usize, 4096, logits.len()] {
        let mut idx: Vec<u32> = (0..logits.len() as u32).collect();
        let k = width.min(idx.len());
        if k < idx.len() {
            idx.select_nth_unstable_by(k - 1, |a, b| {
                logits[*b as usize].total_cmp(&logits[*a as usize])
            });
            idx.truncate(k);
        }
        let mut out = vec![f32::NEG_INFINITY; logits.len()];
        let mut any = false;
        for &t in &idx {
            if stops.contains(&t) {
                continue;
            }
            let Some(text) = token_text(t) else { continue };
            if text.is_empty() {
                continue;
            }
            let mut next = String::with_capacity(body.len() + text.len());
            next.push_str(body);
            next.push_str(&text);
            if grammar.fit(&next) != Fit::Bad {
                out[t as usize] = logits[t as usize];
                any = true;
            }
        }
        if any {
            return Some(out);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g() -> ToolGrammar {
        ToolGrammar::new([
            (
                "add_agent",
                r#"{"type":"object","properties":{"name":{"type":"string"},"tools":{"type":"array","items":{"type":"string","enum":["http-read","files-read"]}},"tier":{"type":"string","enum":["cheap","quality"]}},"required":["name"]}"#,
            ),
            ("finish_plan", r#"{"type":"object","properties":{}}"#),
        ])
        .unwrap()
    }

    #[test]
    fn a_call_is_accepted_whole_and_at_every_prefix() {
        let call = "\n{\"name\": \"add_agent\", \"arguments\": {\"name\": \"Fetcher\", \"tools\": [\"http-read\"], \"tier\": \"cheap\"}}\n</tool_call>";
        assert_eq!(g().fit(call), Fit::Complete);
        for cut in 0..call.len() {
            if call.is_char_boundary(cut) {
                assert_ne!(g().fit(&call[..cut]), Fit::Bad, "prefix {:?}", &call[..cut]);
            }
        }
        assert_eq!(
            g().fit("{\"name\":\"finish_plan\",\"arguments\":{}}</tool_call>"),
            Fit::Complete
        );
    }

    #[test]
    fn inventions_die_where_they_start() {
        let bad = [
            "{\"name\": \"web",                                     // no such tool
            "{\"name\": \"add_agent\", \"arguments\": {\"colour\"", // no such field
            "{\"name\": \"add_agent\", \"arguments\": {\"name\": \"A\", \"tools\": [\"web", // no such choice
            "{\"name\": \"add_agent\", \"arguments\": {\"tier\": \"cheap\"}", // required field missing
            "{\"name\": \"add_agent\", \"arguments\": {\"name\": 3",          // wrong type
            "{\"name\": \"finish_plan\", \"arguments\": {}} trailing",        // junk after the call
            "{'name'",                                                        // not JSON
        ];
        for b in bad {
            assert_eq!(g().fit(b), Fit::Bad, "{b}");
        }
    }

    #[test]
    fn the_mask_keeps_only_fitting_tokens() {
        let vocab = ["\"web", "\"add", "\"finish", "}", "x"];
        let logits = [5.0, 4.0, 1.0, 3.0, 2.0];
        let text = |t: u32| vocab.get(t as usize).map(|s| s.to_string());
        let m = mask(&g(), "{\"name\": ", &logits, &text, &[]).unwrap();
        assert_eq!(m[0], f32::NEG_INFINITY, "the invented tool is gone");
        assert_eq!((m[1], m[2]), (4.0, 1.0));
        assert!(m[3].is_infinite() && m[4].is_infinite());
        assert!(mask(&g(), "{\"name\": ", &[1.0], &|_| Some("@".into()), &[]).is_none());
    }
}
