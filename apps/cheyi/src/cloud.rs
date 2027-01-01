//! The only code in cheyi that can send anything anywhere.
//!
//! Two services, both the person's own and both off until switched on:
//!
//! * **Qdrant** keeps a copy of the vault. It is handed ciphertext: each
//!   record is sealed on the phone (AES-256-GCM, `apps/sealed`) under a key
//!   derived from the phone's, padded so its size says little, and filed
//!   under an id that is a hash. No vector is made: an embedding of what
//!   somebody wrote says a good deal about what they wrote.
//! * **A language model** answers what the phone cannot. It **cannot** be
//!   handed ciphertext, because it has to read a question to answer it. So
//!   what identifies people is swapped for placeholders here ([`mask`]), the
//!   person is shown the exact text, and it goes only if they send it.
//!
//! Both are reached over TLS, and plain `http://` is refused except to this
//! machine itself.

use std::time::Duration;

use sealed::Key;
use serde_json::{json, Value};
use vieww::network::{HttpRequest, HttpResponse, Method, NetError, Url};

use crate::vault::{Record, Sent};

/// Something that can make a request: the network, or a test.
pub trait Wire: Send + Sync {
    /// # Errors
    /// No answer came.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, NetError>;
}

/// The network.
#[derive(Debug, Clone, Copy)]
pub struct Direct;

impl Wire for Direct {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, NetError> {
        // No redirects: a key in a header goes where the person said, only.
        vieww::network::tcp::fetch_trusting(request, Duration::from_secs(40), 0, &vieww::network::tcp::Trust::web())
    }
}

const COLLECTION: &str = "cheyi";
/// Sealed records are padded to a multiple of this.
const PAD: usize = 256;

fn address(base: &str, path: &str) -> Result<(Url, String), String> {
    let base = base.trim().trim_end_matches('/');
    let host = base.split_once("://").map_or(base, |(_, rest)| rest).split('/').next().unwrap_or_default();
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let here = matches!(name, "127.0.0.1" | "localhost");
    if !base.starts_with("https://") && !(here && base.starts_with("http://")) {
        return Err("The address has to start with https://".into());
    }
    let url = Url::parse(&format!("{base}{path}")).map_err(|_| "That address doesn't look right.".to_owned())?;
    Ok((url, host.to_owned()))
}

/// What goes wrong, as a sentence.
fn why(status: u16) -> String {
    match status {
        401 | 403 => "It refused the API key.".into(),
        404 => "Nothing answers at that address.".into(),
        429 => "It says to slow down. Try again in a minute.".into(),
        _ => format!("It answered with an error ({status})."),
    }
}

fn unreachable(_: NetError) -> String {
    "Couldn't reach it. Is the phone online?".into()
}

// ---- the sealed copy --------------------------------------------------------

/// The key the copy is sealed under: another phone with the recovery code
/// derives the same one.
fn copy_key(key: &Key) -> Key {
    key.derive("cheyi/copy/1")
}

/// Where a record is filed: a UUID nobody can turn back into its id.
fn point_id(key: &Key, id: &str) -> String {
    let h = key.derive(&format!("cheyi/point/{id}")).owner();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

fn seal(key: &Key, record: &Record) -> (String, String) {
    use base64::Engine;
    let point = point_id(key, &record.id);
    let mut plain = serde_json::to_vec(record).unwrap_or_default();
    // JSON ends where it ends: the spaces after it are nothing.
    plain.resize(plain.len().div_ceil(PAD) * PAD, b' ');
    let sealed = copy_key(key).seal(&format!("cheyi/{point}"), &plain);
    (point, base64::engine::general_purpose::STANDARD.encode(sealed))
}

fn open(key: &Key, point: &str, sealed: &str) -> Option<Record> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(sealed).ok()?;
    let plain = copy_key(key).open(&format!("cheyi/{point}"), &bytes).ok()?;
    let record: Record = serde_json::from_slice(&plain).ok()?;
    (point_id(key, &record.id) == point).then_some(record)
}

struct Qdrant<'a> {
    wire: &'a dyn Wire,
    base: &'a str,
    api_key: &'a str,
    at: u64,
    sent: Vec<Sent>,
}

impl Qdrant<'_> {
    fn call(&mut self, method: Method, path: &str, body: Option<&Value>, what: &str) -> Result<(u16, Value), String> {
        let (url, host) = address(self.base, &format!("/collections/{COLLECTION}{path}"))?;
        let bytes = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
        let size = bytes.len();
        let request = HttpRequest::post(url, bytes)
            .method(method)
            .header("Content-Type", "application/json")
            .header("api-key", self.api_key.trim());
        let answer = self.wire.send(&request);
        self.sent.push(Sent { at: self.at, to: host, what: what.to_owned(), bytes: size });
        let answer = answer.map_err(unreachable)?;
        Ok((answer.status, serde_json::from_slice(&answer.body).unwrap_or(Value::Null)))
    }

    fn must(&mut self, method: Method, path: &str, body: Option<&Value>, what: &str) -> Result<Value, String> {
        match self.call(method, path, body, what)? {
            (200..=299, value) => Ok(value),
            (status, _) => Err(why(status)),
        }
    }

    fn sync(&mut self, key: &Key, mine: &[Record]) -> Result<Vec<Record>, String> {
        match self.call(Method::Get, "", None, "Looked for the copy")? {
            (200..=299, _) => {}
            (404, _) => {
                self.must(Method::Put, "", Some(&json!({ "vectors": {} })), "Made an empty collection")?;
            }
            (status, _) => return Err(why(status)),
        }
        // Asked for every time: making it twice does nothing, and a first
        // time cut off half way is put right.
        self.must(Method::Put, "/index?wait=true", Some(&json!({ "field_name": "owner", "field_schema": "keyword" })), "Made its index")?;
        let owner = copy_key(key).owner();
        let mut theirs = Vec::new();
        let mut next = Value::Null;
        loop {
            let mut ask = json!({
                "filter": { "must": [{ "key": "owner", "match": { "value": owner } }] },
                "limit": 256, "with_payload": true, "with_vector": false,
            });
            if !next.is_null() {
                ask["offset"] = next;
            }
            let page = self.must(Method::Post, "/points/scroll", Some(&ask), "Fetched the copy")?;
            for point in page["result"]["points"].as_array().into_iter().flatten() {
                if let (Some(id), Some(sealed)) = (point["id"].as_str(), point["payload"]["sealed"].as_str()) {
                    // One that does not open was not made by this key: left alone.
                    theirs.extend(open(key, id, sealed));
                }
            }
            next = page["result"]["next_page_offset"].clone();
            if next.is_null() {
                break;
            }
        }
        let newer: Vec<_> = mine
            .iter()
            .filter(|m| theirs.iter().find(|t| t.id == m.id).is_none_or(|t| t.updated < m.updated))
            .map(|m| {
                let (id, sealed) = seal(key, m);
                json!({ "id": id, "vector": {}, "payload": { "owner": owner, "sealed": sealed } })
            })
            .collect();
        for some in newer.chunks(100) {
            self.must(Method::Put, "/points?wait=true", Some(&json!({ "points": some })), &format!("{}, sealed", crate::count(some.len(), "record")))?;
        }
        Ok(theirs)
    }
}

/// Bring the phone and the sealed copy level: what the copy had, and
/// everything that was sent finding out, which happened even if it failed.
pub fn sync(wire: &dyn Wire, base: &str, api_key: &str, key: &Key, mine: &[Record], at: u64) -> (Result<Vec<Record>, String>, Vec<Sent>) {
    let mut qdrant = Qdrant { wire, base, api_key, at, sent: Vec::new() };
    let result = qdrant.sync(key, mine);
    (result, qdrant.sent)
}

// ---- asking a language model ------------------------------------------------

/// A question with the people taken out, and how to put them back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Masked {
    pub text: String,
    swaps: Vec<(String, String)>,
}

impl Masked {
    /// How many things were taken out.
    #[must_use]
    pub fn hidden(&self) -> usize {
        self.swaps.len()
    }

    /// An answer, with what was taken out put back.
    #[must_use]
    pub fn restore(&self, answer: &str) -> String {
        self.swaps.iter().fold(answer.to_owned(), |text, (token, was)| text.replace(token, was))
    }
}

/// Words that begin sentences and are nobody's name. A capital on anything
/// else is taken for a name: hiding a word too many costs a little sense,
/// hiding one too few costs a secret.
const PLAIN: &str = "a about after all also am an and any are as at be because been before best but by can could did do does \
    explain find for from get give good had has have he hello help her here hey hi his how i i'd i'll i'm i've if in is it it's \
    its just let list make many may me might more my need no not now of on one or our please should show she so some suggest \
    tell than thanks that the their them then there these they this those to translate us was we were what what's when where \
    which who whose why will with would write yes you your";

/// Take names, numbers, addresses and links out of `text`. `names` are the
/// people cheyi knows, found however they are capitalised.
///
/// It is a filter, not a guarantee: a name it has never met, written in
/// lower case, goes through. That is why the person reads the result first.
#[must_use]
pub fn mask(text: &str, names: &[String]) -> Masked {
    let mut out = Masked::default();
    let known: Vec<String> = names.iter().flat_map(|n| n.split_whitespace()).filter(|n| n.chars().count() > 1).map(str::to_lowercase).collect();
    for (i, word) in text.replace('\u{2019}', "'").split_whitespace().enumerate() {
        if i > 0 {
            out.text.push(' ');
        }
        let core = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '@');
        let core = core.strip_suffix("'s").unwrap_or(core);
        let low = core.to_lowercase();
        let kind = if core.contains('@') {
            "email"
        } else if low.contains("://") || low.starts_with("www.") {
            "link"
        } else if core.chars().any(char::is_numeric) {
            "number"
        } else if !core.is_empty()
            && (known.contains(&low) || (core.starts_with(char::is_uppercase) && !PLAIN.split_whitespace().any(|p| p == low)))
        {
            "name"
        } else {
            out.text.push_str(word);
            continue;
        };
        let token = match out.swaps.iter().find(|(_, was)| was.to_lowercase() == low) {
            Some((token, _)) => token.clone(),
            None => {
                let token = format!("[{kind}-{}]", out.swaps.len() + 1);
                out.swaps.push((token.clone(), core.to_owned()));
                token
            }
        };
        out.text.push_str(&word.replacen(core, &token, 1));
    }
    out
}

const RULES: &str = "Answer in at most three short, plain sentences. Text in square brackets such as [name-1] stands for \
    something private: keep each one exactly as written, and never ask what it is.";

/// Everything that would be sent to answer `question`, as it would be sent.
#[must_use]
pub fn letter(model: &str, question: &Masked) -> Value {
    json!({
        "model": model.trim(),
        "messages": [{ "role": "system", "content": RULES }, { "role": "user", "content": question.text }],
    })
}

/// Send [`letter`] to an OpenAI-compatible service at `base`: the answer, or
/// a sentence saying what went wrong. What was sent is told either way.
pub fn ask(wire: &dyn Wire, base: &str, api_key: &str, model: &str, question: &Masked, at: u64) -> (Result<String, String>, Vec<Sent>) {
    let (url, host) = match address(base, "/chat/completions") {
        Ok(found) => found,
        Err(why) => return (Err(why), Vec::new()),
    };
    let body = letter(model, question).to_string().into_bytes();
    let sent = vec![Sent { at, to: host, what: "A masked question".into(), bytes: body.len() }];
    let request = HttpRequest::post(url, body)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {}", api_key.trim()));
    let answer = wire.send(&request).map_err(unreachable).and_then(|answer| {
        if !(200..300).contains(&answer.status) {
            return Err(why(answer.status));
        }
        let value: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
        value["choices"][0]["message"]["content"]
            .as_str()
            .map(|text| question.restore(text.trim()))
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "It answered with nothing I can read.".to_owned())
    });
    (answer, sent)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use super::*;
    use crate::vault::{Body, Todo, Vault};
    use crate::when::{Now, Repeat};

    /// Enough of Qdrant's REST API for what is asked of it, with two points a
    /// page, and a record of every byte it was given.
    #[derive(Default)]
    struct FakeQdrant {
        made: Mutex<bool>,
        points: Mutex<BTreeMap<String, Value>>,
        heard: Mutex<String>,
    }

    impl Wire for FakeQdrant {
        fn send(&self, r: &HttpRequest) -> Result<HttpResponse, NetError> {
            let body = String::from_utf8_lossy(&r.body).into_owned();
            let url = r.url.to_string_full();
            self.heard.lock().unwrap().push_str(&format!("{url} {body}\n"));
            if r.header_value("api-key") != Some("k") {
                return Ok(HttpResponse::status(403, "no"));
            }
            let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let path = url.split("/collections/cheyi").nth(1).unwrap();
            let mut made = self.made.lock().unwrap();
            let mut points = self.points.lock().unwrap();
            Ok(match (r.method, path) {
                (Method::Get, "") => HttpResponse::status(if *made { 200 } else { 404 }, "{}"),
                (Method::Put, "") => {
                    *made = true;
                    HttpResponse::ok("{}")
                }
                (Method::Put, "/index?wait=true") => HttpResponse::ok("{}"),
                (Method::Put, "/points?wait=true") => {
                    for p in body["points"].as_array().unwrap() {
                        points.insert(p["id"].as_str().unwrap().into(), p["payload"].clone());
                    }
                    HttpResponse::ok("{}")
                }
                (Method::Post, "/points/scroll") => {
                    let owner = &body["filter"]["must"][0]["match"]["value"];
                    let from = body["offset"].as_str().unwrap_or("");
                    let mine: Vec<_> = points.iter().filter(|(id, p)| p["owner"] == *owner && id.as_str() >= from).collect();
                    let page: Vec<_> = mine.iter().take(2).map(|(id, p)| json!({ "id": id, "payload": p })).collect();
                    let next = mine.get(2).map(|(id, _)| id);
                    HttpResponse::ok(json!({ "result": { "points": page, "next_page_offset": next } }).to_string())
                }
                other => panic!("Qdrant was asked {other:?}"),
            })
        }
    }

    const BASE: &str = "https://x.cloud.qdrant.io:6333";

    fn level(q: &FakeQdrant, v: &mut Vault, now: Now) {
        let (theirs, sent) = sync(q, BASE, "k", v.key(), v.records(), now.ms);
        v.merge(theirs.unwrap());
        v.note_sent(sent);
    }

    fn todo(what: &str, day: i64) -> Body {
        Body::Todo(Todo { what: what.into(), day, minute: None, repeat: Repeat::Never, done: None })
    }

    #[test]
    fn two_phones_agree_and_qdrant_can_read_none_of_it() {
        let q = FakeQdrant::default();
        let now = Now::at(2026, 12, 31, 9, 0);
        let later = Now::at(2026, 12, 31, 10, 0);
        let (mut a, mut b) = (Vault::default(), Vault::default());
        b.adopt(&a.key().recovery_code()).unwrap();
        for what in ["see the oncologist", "buy a bracelet", "call Amma", "pay rent", "go swimming"] {
            a.add(todo(what, now.day), now);
        }
        level(&q, &mut a, now);
        level(&q, &mut b, now);
        assert_eq!(b.open_on(now.day, now.day).len(), 5, "across pages");
        // One finishes, the other forgets; both hear of both.
        let ids: Vec<_> = b.open_on(now.day, now.day).into_iter().map(|t| t.0).collect();
        b.finish(&ids[0], later);
        b.forget(&ids[1], later);
        level(&q, &mut b, later);
        level(&q, &mut a, later);
        assert_eq!(a.open_on(now.day, now.day).len(), 3);
        let heard = q.heard.lock().unwrap();
        for secret in ["oncologist", "bracelet", "Amma ", "rent", "swimming", "Todo", "updated", ids[0].as_str(), a.key().recovery_code().as_str()] {
            assert!(!heard.contains(secret), "Qdrant saw {secret:?}");
        }
        assert!(a.total_sent() > 0 && a.ledger().iter().all(|s| s.to.contains("qdrant")));
    }

    #[test]
    fn sizes_are_rounded_and_records_cannot_be_swapped() {
        let key = Key::generate();
        let record = |what: &str| Record { id: what.into(), updated: 1, body: Body::Note(what.into()) };
        let (short, long) = (seal(&key, &record("a")), seal(&key, &record("a rather longer thing to remember")));
        assert_eq!(short.1.len(), long.1.len());
        assert_eq!(open(&key, &short.0, &short.1), Some(record("a")));
        assert_eq!(open(&key, &long.0, &short.1), None, "one record in another's place");
        assert_eq!(open(&Key::generate(), &short.0, &short.1), None);
    }

    #[test]
    fn a_wrong_key_is_said_and_plain_http_is_refused() {
        let q = FakeQdrant::default();
        let v = Vault::default();
        assert_eq!(sync(&q, BASE, "wrong", v.key(), &[], 0).0, Err("It refused the API key.".into()));
        for bad in ["http://x.qdrant.io", "x.qdrant.io", "", "http://127.0.0.1.evil.com", "http://localhost.evil.com:1", "http://localhost@evil.com"] {
            let (result, sent) = sync(&q, bad, "k", v.key(), &[], 0);
            assert!(result.is_err() && sent.is_empty(), "{bad}");
        }
    }

    #[test]
    fn a_question_leaves_without_the_people_in_it() {
        let names = ["Amma".to_owned(), "Ravi Kumar".to_owned()];
        let m = mask("What should I get for ravi's birthday? Priya (98480 22338, p@x.in) says Amma wants a saree from Nalli.", &names);
        for secret in ["ravi", "Priya", "98480", "22338", "p@x.in", "Amma", "Nalli"] {
            assert!(!m.text.to_lowercase().contains(&secret.to_lowercase()), "{secret} in {}", m.text);
        }
        assert!(m.text.starts_with("What should I get for [name-1]'s birthday? [name-2] ([number-3]"), "{}", m.text);
        assert!(m.text.contains("saree"), "the question survives");
        assert_eq!(m.restore("A saree for [name-1]."), "A saree for ravi.");
        assert_eq!(mask("Amma and amma", &names).hidden(), 1, "one person, one placeholder");
    }

    #[test]
    fn more_than_nine_come_back_right() {
        let text: Vec<_> = (10..25).map(|n| format!("x{n}")).collect();
        let m = mask(&text.join(" "), &[]);
        assert_eq!(m.restore(&m.text), text.join(" "));
    }

    #[test]
    fn what_is_shown_is_what_is_sent() {
        struct Model(Mutex<Vec<u8>>);
        impl Wire for Model {
            fn send(&self, r: &HttpRequest) -> Result<HttpResponse, NetError> {
                self.0.lock().unwrap().clone_from(&r.body);
                Ok(HttpResponse::ok(json!({ "choices": [{ "message": { "content": "Ask [name-1]." } }] }).to_string()))
            }
        }
        let wire = Model(Mutex::default());
        let m = mask("Who should Priya ask?", &[]);
        let (answer, sent) = ask(&wire, "https://llm.example/v1", "k", "m", &m, 0);
        assert_eq!(answer.unwrap(), "Ask Priya.");
        let body = wire.0.lock().unwrap();
        assert_eq!(*body, letter("m", &m).to_string().into_bytes());
        assert_eq!(sent[0].bytes, body.len());
    }
}
