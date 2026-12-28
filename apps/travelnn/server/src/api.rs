//! The API: accounts, sessions, vaults, keys, mail and groups.
//!
//! [`Api::handle`] is the whole of it as one function from a request to a
//! response, with no socket in sight: the HTTP loop in `main.rs` calls it,
//! and so do the tests — the server's own and the app's, which run the real
//! client against the real server in one process.
//!
//! # What the server is trusted with
//!
//! Availability, and not much else. It checks who is asking (a session
//! token), keeps people out of each other's vaults, groups and mail, and
//! keeps writers from overwriting each other (versions). It cannot read a
//! vault, a group's plans or a message: those are ciphertext before they
//! arrive. It never sees a password.
//!
//! What it does see: usernames, who is in which group, when people write,
//! and how much.

use hmac::{Hmac, Mac};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use travelnn_crypto::account::Cost;
use travelnn_crypto::x3dh::{Bundle, Published};
use travelnn_crypto::{bytes, wire};

use crate::store::{Kept, Store, When};

/// A request, as much as the API cares about.
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    /// The path, from `/v1`.
    pub path: String,
    /// The bearer token, if one was sent.
    pub token: Option<String>,
    pub body: String,
}

impl Request {
    #[must_use]
    pub fn new(method: &str, path: &str, token: Option<&str>, body: &str) -> Self {
        Self { method: method.to_owned(), path: path.to_owned(), token: token.map(str::to_owned), body: body.to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// JSON, or empty.
    pub body: String,
}

impl Response {
    fn ok(body: &impl serde::Serialize) -> Self {
        Self { status: 200, body: serde_json::to_string(body).unwrap_or_default() }
    }

    fn done(status: u16) -> Self {
        Self { status, body: String::new() }
    }

    fn refuse(status: u16, why: &str) -> Self {
        Self { status, body: json!({ "error": why }).to_string() }
    }
}

/// The largest vault or group document, as base64.
pub const MAX_BLOB: usize = 2 * 1024 * 1024;
/// The largest message between accounts.
pub const MAX_MAIL: usize = 64 * 1024;
/// Messages an account's mailbox holds before it refuses more.
pub const MAX_MAILBOX: usize = 200;
pub const MAX_MEMBERS: usize = 20;
/// How long a session lasts, in seconds: thirty days.
pub const SESSION_SECONDS: u64 = 30 * 24 * 3600;
/// Wrong passwords for one username before it must wait.
pub const MAX_ATTEMPTS: u32 = 8;
/// How long it waits, in seconds.
pub const ATTEMPT_WINDOW: u64 = 300;

type Refused = Response;

/// Times a read-check-write is tried again when somebody else wrote first.
const TRIES: usize = 6;

/// The API over a store. It keeps nothing itself between requests — no
/// lock, no counter — so any number of copies can answer at once: threads
/// of one server, or Workers in many places. What must not be overwritten
/// is written conditionally ([`When`]), and the database decides.
pub struct Api<S> {
    store: S,
    /// Keys the salts handed out for usernames that do not exist.
    secret: [u8; 32],
    now: Box<dyn Fn() -> u64 + Send + Sync>,
}

fn sha256(bytes: &[u8]) -> String {
    bytes::encode(&Sha256::digest(bytes))
}

/// Equal, in time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn parse<T: DeserializeOwned>(body: &str) -> Result<T, Refused> {
    serde_json::from_str(body).map_err(|_| Response::refuse(400, "that is not the JSON this expects"))
}

fn failed(why: String) -> Refused {
    eprintln!("store: {why}");
    Response::refuse(503, "the database could not be reached; try again")
}

impl<S: Store> Api<S> {
    #[must_use]
    pub fn new(store: S, secret: [u8; 32]) -> Self {
        Self::with_clock(
            store,
            secret,
            Box::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())),
        )
    }

    #[must_use]
    pub fn with_clock(store: S, secret: [u8; 32], now: Box<dyn Fn() -> u64 + Send + Sync>) -> Self {
        Self { store, secret, now }
    }

    async fn kept(&self, kind: &str, key: &str) -> Result<Option<Kept>, Refused> {
        self.store.get(kind, key).await.map_err(failed)
    }

    async fn get(&self, kind: &str, key: &str) -> Result<Option<Value>, Refused> {
        Ok(self.kept(kind, key).await?.map(|kept| kept.doc))
    }

    async fn put(&self, kind: &str, key: &str, tags: &[String], doc: &Value) -> Result<(), Refused> {
        self.store.put(kind, key, tags, doc, When::Always).await.map(|_| ()).map_err(failed)
    }

    /// Write only if the document is as it was read; `false` if not.
    async fn put_when(&self, kind: &str, key: &str, tags: &[String], doc: &Value, when: When) -> Result<bool, Refused> {
        self.store.put(kind, key, tags, doc, when).await.map_err(failed)
    }

    /// Who a token belongs to.
    async fn who(&self, request: &Request) -> Result<String, Refused> {
        let denied = || Response::refuse(401, "sign in first");
        let token = request.token.as_deref().ok_or_else(denied)?;
        let session = self.get("session", &sha256(token.as_bytes())).await?.ok_or_else(denied)?;
        if session["expires"].as_u64().unwrap_or(0) <= (self.now)() {
            return Err(Response::refuse(401, "that session has ended; sign in again"));
        }
        session["username"].as_str().map(str::to_owned).ok_or_else(denied)
    }

    /// The salt for a username that has no account: the same every time it
    /// is asked, and indistinguishable from a real one, so asking does not
    /// say which usernames exist.
    fn decoy_salt(&self, username: &str) -> String {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&self.secret).unwrap_or_else(|_| unreachable!());
        mac.update(username.as_bytes());
        bytes::encode(&mac.finalize().into_bytes()[..16])
    }

    /// The whole API.
    #[must_use]
    pub async fn handle(&self, request: &Request) -> Response {
        self.route(request).await.unwrap_or_else(|refused| refused)
    }

    #[allow(clippy::too_many_lines)]
    async fn route(&self, request: &Request) -> Result<Response, Refused> {
        let path = request.path.split('?').next().unwrap_or("").trim_matches('/');
        let parts: Vec<&str> = path.split('/').collect();
        match (request.method.as_str(), parts.as_slice()) {
            ("GET", ["health"]) => Ok(Response::ok(&json!({ "ok": true }))),

            // ---- accounts and sessions ----
            ("POST", ["accounts"]) => {
                let ask: wire::Register = parse(&request.body)?;
                if !wire::valid_username(&ask.username) {
                    return Err(Response::refuse(400, "a username is 3 to 24 of a-z, 0-9 and _"));
                }
                let salt_ok = bytes::decode(&ask.salt).is_ok_and(|s| s.len() == 16);
                let auth_ok = bytes::decode(&ask.auth).is_ok_and(|a| a.len() == 32);
                // A cost so low it is no cost, or so high it is an attack.
                let cost_ok = (8 * 1024..=256 * 1024).contains(&ask.cost.memory_kib) && (1..=8).contains(&ask.cost.passes);
                if !(salt_ok && auth_ok && cost_ok) {
                    return Err(Response::refuse(400, "the salt, key or cost is not the right shape"));
                }
                let account = json!({
                    "salt": ask.salt,
                    "cost": ask.cost,
                    // A hash of the auth key: the database never holds what signs in.
                    "auth": sha256(&bytes::decode(&ask.auth).unwrap_or_default()),
                    "created": (self.now)(),
                });
                // Whoever is first has the name: the database says which.
                if !self.put_when("account", &ask.username, &[], &account, When::Absent).await? {
                    return Err(Response::refuse(409, "that username is taken"));
                }
                Ok(Response::done(201))
            }
            ("GET", ["accounts", username, "salt"]) => {
                let reply = match self.get("account", username).await? {
                    Some(account) => wire::Salt {
                        salt: account["salt"].as_str().unwrap_or_default().to_owned(),
                        cost: serde_json::from_value(account["cost"].clone()).unwrap_or_default(),
                    },
                    None => wire::Salt { salt: self.decoy_salt(username), cost: Cost::default() },
                };
                Ok(Response::ok(&reply))
            }
            ("POST", ["sessions"]) => {
                let ask: wire::Login = parse(&request.body)?;
                let now = (self.now)();
                // Wrong passwords lately, kept in the database so that every
                // copy of the server counts the same ones.
                let attempts = self
                    .get("attempts", &ask.username)
                    .await?
                    .map(|a| (a["count"].as_u64().unwrap_or(0), a["since"].as_u64().unwrap_or(0)))
                    .filter(|(_, since)| now < since + ATTEMPT_WINDOW);
                if attempts.is_some_and(|(count, _)| count >= u64::from(MAX_ATTEMPTS)) {
                    return Err(Response::refuse(429, "too many wrong passwords; wait a few minutes"));
                }
                let presented = sha256(&bytes::decode(&ask.auth).unwrap_or_default());
                // Compared against something even when there is no account,
                // so a wrong username takes as long as a wrong password.
                let stored = self.get("account", &ask.username).await?.and_then(|a| a["auth"].as_str().map(str::to_owned));
                let matches = same(&presented, stored.as_deref().unwrap_or(&sha256(b"nobody")));
                if !(matches && stored.is_some()) {
                    // Counted for names that have accounts and names that
                    // look like they could: nothing is kept for junk.
                    if wire::valid_username(&ask.username) {
                        let (count, since) = attempts.unwrap_or((0, now));
                        self.put("attempts", &ask.username, &[], &json!({ "count": count + 1, "since": since })).await?;
                    }
                    return Err(Response::refuse(401, "wrong username or password"));
                }
                if attempts.is_some() {
                    self.store.delete("attempts", &ask.username).await.map_err(failed)?;
                }
                let token = bytes::encode(&travelnn_crypto::random::<32>());
                // Kept hashed: a copy of the database signs nobody in.
                self.put("session", &sha256(token.as_bytes()), std::slice::from_ref(&ask.username), &json!({ "username": ask.username, "expires": now + SESSION_SECONDS })).await?;
                Ok(Response::ok(&wire::Token { token }))
            }
            ("DELETE", ["sessions"]) => {
                self.who(request).await?;
                let token = request.token.as_deref().unwrap_or_default();
                self.store.delete("session", &sha256(token.as_bytes())).await.map_err(failed)?;
                Ok(Response::done(204))
            }

            // ---- the vault: one person's everything, sealed ----
            ("GET", ["vault"]) => {
                let me = self.who(request).await?;
                match self.get("vault", &me).await? {
                    Some(vault) => Ok(Response { status: 200, body: vault.to_string() }),
                    None => Err(Response::refuse(404, "nothing kept yet")),
                }
            }
            ("PUT", ["vault"]) => {
                let me = self.who(request).await?;
                let ask: wire::Vault = parse(&request.body)?;
                if ask.blob.len() > MAX_BLOB {
                    return Err(Response::refuse(413, "too much to keep"));
                }
                let kept = self.kept("vault", &me).await?;
                let current = kept.as_ref().and_then(|k| k.doc["version"].as_u64()).unwrap_or(0);
                let changed = |version: u64| Response { status: 409, body: json!({ "error": "changed elsewhere since you last read it", "version": version }).to_string() };
                if ask.version != current {
                    return Err(changed(current));
                }
                // Two devices writing at once: one of them is told to read again.
                let when = kept.map_or(When::Absent, |k| When::Rev(k.rev));
                if !self.put_when("vault", &me, &[], &json!({ "version": current + 1, "blob": ask.blob }), when).await? {
                    let now = self.get("vault", &me).await?.and_then(|v| v["version"].as_u64()).unwrap_or(0);
                    return Err(changed(now));
                }
                Ok(Response::ok(&wire::Version { version: current + 1 }))
            }

            // ---- keys: what others need to start talking to an account ----
            ("PUT", ["keys"]) => {
                let me = self.who(request).await?;
                let published: Published = parse(&request.body)?;
                if published.one_time.len() > 200 {
                    return Err(Response::refuse(413, "too many prekeys"));
                }
                self.put("keys", &me, &[], &serde_json::to_value(&published).unwrap_or_default()).await?;
                Ok(Response::done(204))
            }
            ("GET", ["keys", username]) => {
                self.who(request).await?;
                // One one-time prekey, handed out once: taken off the list
                // only if nobody else took one meanwhile, and tried again
                // if they did.
                let mut tries = 0;
                let (published, one_time) = loop {
                    let stored = self.kept("keys", username).await?.ok_or_else(|| Response::refuse(404, "nobody by that name has keys here"))?;
                    let mut published: Published = serde_json::from_value(stored.doc).map_err(|_| Response::refuse(500, "stored keys are unreadable"))?;
                    if published.one_time.is_empty() {
                        break (published, None);
                    }
                    let one_time = published.one_time.remove(0);
                    if self.put_when("keys", username, &[], &serde_json::to_value(&published).unwrap_or_default(), When::Rev(stored.rev)).await? {
                        break (published, Some(one_time));
                    }
                    tries += 1;
                    if tries >= TRIES {
                        // Busy: the signed prekey alone is a full handshake.
                        break (published, None);
                    }
                };
                Ok(Response::ok(&Bundle {
                    identity: published.identity,
                    signed_id: published.signed_id,
                    signed: published.signed,
                    signature: published.signature,
                    one_time,
                }))
            }

            // ---- mail: sealed messages between accounts ----
            ("POST", ["mail", to]) => {
                let me = self.who(request).await?;
                let ask: wire::Post = parse(&request.body)?;
                if ask.body.len() > MAX_MAIL {
                    return Err(Response::refuse(413, "too long a message"));
                }
                if self.get("account", to).await?.is_none() {
                    return Err(Response::refuse(404, "nobody by that name"));
                }
                if self.store.tagged("mail", to).await.map_err(failed)?.len() >= MAX_MAILBOX {
                    return Err(Response::refuse(429, "their mailbox is full"));
                }
                // Ids sort by arrival: the time, then something random.
                let id = format!("{:012}-{}", (self.now)(), bytes::encode(&travelnn_crypto::random::<9>()));
                self.put("mail", &id, &[(*to).to_owned()], &json!({ "from": me, "body": ask.body })).await?;
                Ok(Response::done(201))
            }
            ("GET", ["mail"]) => {
                let me = self.who(request).await?;
                let mut mail: Vec<wire::Mail> = self
                    .store
                    .tagged("mail", &me)
                    .await
                    .map_err(failed)?
                    .into_iter()
                    .map(|(id, doc)| wire::Mail {
                        id,
                        from: doc["from"].as_str().unwrap_or_default().to_owned(),
                        body: doc["body"].as_str().unwrap_or_default().to_owned(),
                    })
                    .collect();
                mail.sort_by(|a, b| a.id.cmp(&b.id));
                Ok(Response::ok(&mail))
            }
            ("DELETE", ["mail", id]) => {
                let me = self.who(request).await?;
                // Only what is addressed to the one asking.
                if self.store.tagged("mail", &me).await.map_err(failed)?.iter().any(|(key, _)| key == id) {
                    self.store.delete("mail", id).await.map_err(failed)?;
                }
                Ok(Response::done(204))
            }

            // ---- groups: who may read a document nobody here can ----
            ("GET", ["groups"]) => {
                let me = self.who(request).await?;
                let mut groups: Vec<wire::Group> =
                    self.store.tagged("group", &me).await.map_err(failed)?.into_iter().map(|(id, doc)| group_of(id, &doc)).collect();
                groups.sort_by(|a, b| a.id.cmp(&b.id));
                Ok(Response::ok(&groups))
            }
            ("POST", ["groups"]) => {
                let me = self.who(request).await?;
                let ask: wire::GroupWrite = parse(&request.body)?;
                if ask.blob.len() > MAX_BLOB {
                    return Err(Response::refuse(413, "too much to keep"));
                }
                let id = bytes::encode(&travelnn_crypto::random::<12>());
                let doc = json!({ "version": 1, "members": [me], "blob": ask.blob });
                self.put("group", &id, std::slice::from_ref(&me), &doc).await?;
                Ok(Response { status: 201, body: serde_json::to_string(&group_of(id, &doc)).unwrap_or_default() })
            }
            (method, ["groups", id, rest @ ..]) => {
                let me = self.who(request).await?;
                // A group somebody is not in does not exist, as far as they can tell.
                let missing = || Response::refuse(404, "no such group");
                // Read, change, and write only if nobody else has written
                // since; when they have, the change to members is made again
                // on what is there now, and a change to the document is the
                // writer's to make again.
                for _ in 0..TRIES {
                    let kept = self.kept("group", id).await?.ok_or_else(missing)?;
                    let mut group = group_of((*id).to_owned(), &kept.doc);
                    if !group.members.contains(&me) {
                        return Err(missing());
                    }
                    let answer = match (method, rest) {
                        ("GET", []) => return Ok(Response::ok(&group)),
                        ("PUT", []) => {
                            let ask: wire::GroupWrite = parse(&request.body)?;
                            if ask.blob.len() > MAX_BLOB {
                                return Err(Response::refuse(413, "too much to keep"));
                            }
                            if ask.version != group.version {
                                return Err(Response { status: 409, body: json!({ "error": "changed by somebody else since you last read it", "version": group.version }).to_string() });
                            }
                            group.version += 1;
                            group.blob = ask.blob;
                            Response::ok(&wire::Version { version: group.version })
                        }
                        ("POST", ["members"]) => {
                            let ask: wire::Member = parse(&request.body)?;
                            if self.get("account", &ask.username).await?.is_none() {
                                return Err(Response::refuse(404, "nobody by that name"));
                            }
                            if group.members.contains(&ask.username) {
                                return Ok(Response::ok(&group));
                            }
                            if group.members.len() >= MAX_MEMBERS {
                                return Err(Response::refuse(413, "a group holds twenty"));
                            }
                            group.members.push(ask.username);
                            Response::ok(&group)
                        }
                        ("DELETE", ["members", who]) => {
                            group.members.retain(|m| m != who);
                            Response::ok(&group)
                        }
                        _ => return Err(Response::refuse(404, "no such thing")),
                    };
                    if group.members.is_empty() {
                        self.store.delete("group", &group.id).await.map_err(failed)?;
                        return Ok(answer);
                    }
                    let doc = json!({ "version": group.version, "members": group.members, "blob": group.blob });
                    if self.put_when("group", &group.id, &group.members, &doc, When::Rev(kept.rev)).await? {
                        return Ok(answer);
                    }
                }
                Err(Response::refuse(503, "the group is being changed by others; try again"))
            }
            _ => Err(Response::refuse(404, "no such thing")),
        }
    }
}

fn group_of(id: String, doc: &Value) -> wire::Group {
    wire::Group {
        id,
        version: doc["version"].as_u64().unwrap_or(0),
        members: doc["members"].as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_owned)).collect(),
        blob: doc["blob"].as_str().unwrap_or_default().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Memory;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    struct Rig {
        api: Api<Memory>,
        clock: Arc<AtomicU64>,
    }

    fn rig() -> Rig {
        let clock = Arc::new(AtomicU64::new(1_800_000_000));
        let tick = clock.clone();
        Rig { api: Api::with_clock(Memory::default(), [5u8; 32], Box::new(move || tick.load(Ordering::SeqCst))), clock }
    }

    impl Rig {
        fn call(&self, method: &str, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
            let body = if body.is_null() { String::new() } else { body.to_string() };
            let response = futures::executor::block_on(self.api.handle(&Request::new(method, path, token, &body)));
            (response.status, serde_json::from_str(&response.body).unwrap_or(Value::Null))
        }

        /// An account, signed in: its token.
        fn account(&self, username: &str) -> String {
            let auth = bytes::encode(&Sha256::digest(username.as_bytes()));
            let (status, _) = self.call("POST", "/accounts", None, json!({ "username": username, "salt": bytes::encode(&[1u8; 16]), "cost": Cost::default(), "auth": auth }));
            assert_eq!(status, 201, "{username}");
            let (status, token) = self.call("POST", "/sessions", None, json!({ "username": username, "auth": auth }));
            assert_eq!(status, 200);
            token["token"].as_str().unwrap().to_owned()
        }
    }

    #[test]
    fn an_account_is_made_once_and_signed_in_to_with_its_key_only() {
        let rig = rig();
        let token = rig.account("teja");
        assert!(token.len() > 40);
        let auth = bytes::encode(&Sha256::digest(b"teja"));
        let again = json!({ "username": "teja", "salt": bytes::encode(&[2u8; 16]), "cost": Cost::default(), "auth": auth });
        assert_eq!(rig.call("POST", "/accounts", None, again).0, 409, "taken");
        for bad in [
            json!({ "username": "Te Ja", "salt": bytes::encode(&[1u8; 16]), "cost": Cost::default(), "auth": auth }),
            json!({ "username": "asha", "salt": "short", "cost": Cost::default(), "auth": auth }),
            json!({ "username": "asha", "salt": bytes::encode(&[1u8; 16]), "cost": { "memory_kib": 8, "passes": 1 }, "auth": auth }),
            json!({ "username": "asha" }),
        ] {
            assert_eq!(rig.call("POST", "/accounts", None, bad).0, 400);
        }
        let wrong = bytes::encode(&[9u8; 32]);
        let (status, said) = rig.call("POST", "/sessions", None, json!({ "username": "teja", "auth": wrong }));
        let (nobody, said_nobody) = rig.call("POST", "/sessions", None, json!({ "username": "nobody", "auth": wrong }));
        assert_eq!((status, nobody), (401, 401));
        assert_eq!(said, said_nobody, "a wrong name and a wrong password read the same");
    }

    #[test]
    fn asking_for_a_salt_does_not_say_who_exists() {
        let rig = rig();
        rig.account("teja");
        let (status, real) = rig.call("GET", "/accounts/teja/salt", None, Value::Null);
        let (ghost_status, ghost) = rig.call("GET", "/accounts/ghost/salt", None, Value::Null);
        assert_eq!((status, ghost_status), (200, 200));
        assert_eq!(real["salt"], bytes::encode(&[1u8; 16]));
        assert_eq!(bytes::decode(ghost["salt"].as_str().unwrap()).unwrap().len(), 16);
        assert_eq!(ghost, rig.call("GET", "/accounts/ghost/salt", None, Value::Null).1, "and the same every time");
        assert_ne!(ghost["salt"], rig.call("GET", "/accounts/other/salt", None, Value::Null).1["salt"]);
    }

    #[test]
    fn wrong_passwords_run_out_and_come_back() {
        let rig = rig();
        rig.account("teja");
        let wrong = json!({ "username": "teja", "auth": bytes::encode(&[9u8; 32]) });
        for _ in 0..MAX_ATTEMPTS {
            assert_eq!(rig.call("POST", "/sessions", None, wrong.clone()).0, 401);
        }
        let right = json!({ "username": "teja", "auth": bytes::encode(&Sha256::digest(b"teja")) });
        assert_eq!(rig.call("POST", "/sessions", None, right.clone()).0, 429, "even the right one waits");
        rig.clock.fetch_add(ATTEMPT_WINDOW + 1, Ordering::SeqCst);
        assert_eq!(rig.call("POST", "/sessions", None, right).0, 200);
    }

    #[test]
    fn a_vault_is_its_owners_and_is_not_overwritten_blind() {
        let rig = rig();
        let (teja, asha) = (rig.account("teja"), rig.account("asha"));
        assert_eq!(rig.call("GET", "/vault", None, Value::Null).0, 401);
        assert_eq!(rig.call("GET", "/vault", Some("made-up"), Value::Null).0, 401);
        assert_eq!(rig.call("GET", "/vault", Some(&teja), Value::Null).0, 404);
        assert_eq!(rig.call("PUT", "/vault", Some(&teja), json!({ "version": 0, "blob": "one" })).1["version"], 1);
        assert_eq!(rig.call("PUT", "/vault", Some(&teja), json!({ "version": 1, "blob": "two" })).1["version"], 2);
        // A second device that still has version 1 is told, and nothing changes.
        let (status, said) = rig.call("PUT", "/vault", Some(&teja), json!({ "version": 1, "blob": "stale" }));
        assert_eq!((status, said["version"].as_u64()), (409, Some(2)));
        assert_eq!(rig.call("GET", "/vault", Some(&teja), Value::Null).1, json!({ "version": 2, "blob": "two" }));
        assert_eq!(rig.call("GET", "/vault", Some(&asha), Value::Null).0, 404, "hers is hers");
        let big = "x".repeat(MAX_BLOB + 1);
        assert_eq!(rig.call("PUT", "/vault", Some(&asha), json!({ "version": 0, "blob": big })).0, 413);
    }

    #[test]
    fn a_session_ends_when_signed_out_or_after_a_month() {
        let rig = rig();
        let token = rig.account("teja");
        assert_eq!(rig.call("GET", "/mail", Some(&token), Value::Null).0, 200);
        rig.clock.fetch_add(SESSION_SECONDS + 1, Ordering::SeqCst);
        assert_eq!(rig.call("GET", "/mail", Some(&token), Value::Null).0, 401);
        let auth = bytes::encode(&Sha256::digest(b"teja"));
        let fresh = rig.call("POST", "/sessions", None, json!({ "username": "teja", "auth": auth })).1["token"].as_str().unwrap().to_owned();
        assert_eq!(rig.call("DELETE", "/sessions", Some(&fresh), Value::Null).0, 204);
        assert_eq!(rig.call("GET", "/mail", Some(&fresh), Value::Null).0, 401);
    }

    #[test]
    fn prekeys_are_handed_out_one_at_a_time() {
        use travelnn_crypto::x3dh::{Identity, PreKeys};
        let rig = rig();
        let (teja, asha) = (rig.account("teja"), rig.account("asha"));
        let identity = Identity::generate();
        let published = PreKeys::generate(&identity, 2).published(&identity);
        assert_eq!(rig.call("PUT", "/keys", Some(&teja), serde_json::to_value(&published).unwrap()).0, 204);
        assert_eq!(rig.call("GET", "/keys/teja", None, Value::Null).0, 401);
        let ids: Vec<Value> = (0..3).map(|_| rig.call("GET", "/keys/teja", Some(&asha), Value::Null).1["one_time"]["id"].clone()).collect();
        assert_eq!(ids, [json!(2), json!(3), Value::Null], "two, then none left");
        let (_, bundle) = rig.call("GET", "/keys/teja", Some(&asha), Value::Null);
        assert_eq!(bundle["identity"], serde_json::to_value(identity.public()).unwrap());
        assert_eq!(rig.call("GET", "/keys/ghost", Some(&asha), Value::Null).0, 404);
    }

    #[test]
    fn mail_reaches_the_one_it_is_for_in_order_and_only_them() {
        let rig = rig();
        let (teja, asha, ravi) = (rig.account("teja"), rig.account("asha"), rig.account("ravi"));
        assert_eq!(rig.call("POST", "/mail/asha", Some(&teja), json!({ "body": "first" })).0, 201);
        rig.clock.fetch_add(1, Ordering::SeqCst);
        assert_eq!(rig.call("POST", "/mail/asha", Some(&ravi), json!({ "body": "second" })).0, 201);
        assert_eq!(rig.call("POST", "/mail/ghost", Some(&teja), json!({ "body": "x" })).0, 404);
        let (_, mail) = rig.call("GET", "/mail", Some(&asha), Value::Null);
        let got: Vec<(&str, &str)> = mail.as_array().unwrap().iter().map(|m| (m["from"].as_str().unwrap(), m["body"].as_str().unwrap())).collect();
        assert_eq!(got, [("teja", "first"), ("ravi", "second")]);
        assert_eq!(rig.call("GET", "/mail", Some(&teja), Value::Null).1, json!([]));
        // Ravi cannot delete what is Asha's; Asha can.
        let id = mail[0]["id"].as_str().unwrap();
        rig.call("DELETE", &format!("/mail/{id}"), Some(&ravi), Value::Null);
        assert_eq!(rig.call("GET", "/mail", Some(&asha), Value::Null).1.as_array().unwrap().len(), 2);
        rig.call("DELETE", &format!("/mail/{id}"), Some(&asha), Value::Null);
        assert_eq!(rig.call("GET", "/mail", Some(&asha), Value::Null).1.as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_group_is_its_members_and_nobody_elses() {
        let rig = rig();
        let (teja, asha, ravi) = (rig.account("teja"), rig.account("asha"), rig.account("ravi"));
        let (status, group) = rig.call("POST", "/groups", Some(&teja), json!({ "blob": "sealed-1" }));
        assert_eq!((status, &group["members"], &group["version"]), (201, &json!(["teja"]), &json!(1)));
        let id = group["id"].as_str().unwrap().to_owned();
        let path = format!("/groups/{id}");
        // To Asha it does not exist until she is added.
        assert_eq!(rig.call("GET", &path, Some(&asha), Value::Null).0, 404);
        assert_eq!(rig.call("PUT", &path, Some(&asha), json!({ "version": 1, "blob": "hers" })).0, 404);
        assert_eq!(rig.call("POST", &format!("{path}/members"), Some(&asha), json!({ "username": "asha" })).0, 404, "nor can she add herself");
        assert_eq!(rig.call("POST", &format!("{path}/members"), Some(&teja), json!({ "username": "ghost" })).0, 404);
        assert_eq!(rig.call("POST", &format!("{path}/members"), Some(&teja), json!({ "username": "asha" })).1["members"], json!(["teja", "asha"]));
        assert_eq!(rig.call("GET", "/groups", Some(&asha), Value::Null).1[0]["id"], json!(id));
        assert_eq!(rig.call("GET", "/groups", Some(&ravi), Value::Null).1, json!([]));
        // Writes are versioned, as a vault's.
        assert_eq!(rig.call("PUT", &path, Some(&asha), json!({ "version": 1, "blob": "sealed-2" })).1["version"], 2);
        assert_eq!(rig.call("PUT", &path, Some(&teja), json!({ "version": 1, "blob": "stale" })).0, 409);
        assert_eq!(rig.call("GET", &path, Some(&teja), Value::Null).1["blob"], "sealed-2");
        // Leaving: gone for her, still there for him; the last one out closes it.
        assert_eq!(rig.call("DELETE", &format!("{path}/members/asha"), Some(&asha), Value::Null).1["members"], json!(["teja"]));
        assert_eq!(rig.call("GET", &path, Some(&asha), Value::Null).0, 404);
        rig.call("DELETE", &format!("{path}/members/teja"), Some(&teja), Value::Null);
        assert_eq!(rig.call("GET", &path, Some(&teja), Value::Null).0, 404);
        assert_eq!(rig.call("GET", "/nonsense", Some(&teja), Value::Null).0, 404);
    }
}
