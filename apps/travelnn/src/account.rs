//! The account: signing in, and keeping what the person has on the server
//! without the server being able to read it.
//!
//! Everything here follows one rule: **what leaves the device is sealed
//! first** (`travelnn-crypto`).
//!
//! * The password is stretched on the device into an auth key (shown to the
//!   server to sign in) and a vault key (never sent).
//! * The **vault** is everything the person has — calendar, trips, and the
//!   secret keys below — sealed under the vault key. A second device that
//!   signs in opens it and has it all.
//! * A **group** is a document sealed under a group secret. Adding somebody
//!   sends them the secret over a Signal-style session (X3DH to begin, the
//!   Double Ratchet after), so the server that carries it cannot read it.
//!   When somebody leaves, the secret is replaced for those who stay.
//!
//! The server is spoken to through [`Remote`], which is `fetch` in a
//! browser, a socket on a phone, and the server's own code in the tests.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use travelnn_crypto::account::{self as keys, Cost};
use travelnn_crypto::group::GroupKey;
use travelnn_crypto::ratchet::{Message, Session};
use travelnn_crypto::x3dh::{self, Bundle, Identity, IdentityPublic, Initial, PreKeys};
use travelnn_crypto::{bytes, wire};
use vieww::element::{Runtime, Signal};

use crate::leave::Friend;
use crate::plan::Trip;
use crate::share;

/// One request to the server.
#[derive(Debug, Clone)]
pub struct Call {
    pub method: &'static str,
    /// From `/v1`.
    pub path: String,
    pub token: Option<String>,
    pub body: String,
}

/// Its answer. A status of 0 is "could not be reached".
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

pub type Pending<T> = Pin<Box<dyn Future<Output = T>>>;

/// How the server is reached.
pub trait Remote {
    fn send(&self, call: Call) -> Pending<Reply>;
}

/// Where the account is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    SignedOut,
    /// Busy signing in or up; what it is doing.
    Working(String),
    SignedIn,
}

/// What a signed-in device keeps so that opening the app again does not ask
/// for the password: the session and the vault key. Cleared by signing out.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept {
    pub username: String,
    pub token: String,
    #[serde(with = "bytes::array")]
    vault_key: [u8; 32],
}

/// Everything in the vault, before it is sealed.
#[derive(Clone, Serialize, Deserialize)]
struct VaultDoc {
    /// The calendar and trips, as [`crate::store::Saved`] writes them.
    saved: String,
    identity: Identity,
    prekeys: PreKeys,
    /// A ratchet with each person keys have been exchanged with.
    #[serde(default)]
    sessions: BTreeMap<String, Session>,
    /// The identity first seen for each person: a change later is refused.
    #[serde(default)]
    peers: BTreeMap<String, IdentityPublic>,
    /// The secret of each group this account is in.
    #[serde(default)]
    groups: BTreeMap<String, GroupKey>,
}

/// A group's plans, before they are sealed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct GroupDoc {
    name: String,
    /// Who was in the group when this was written.
    #[serde(default)]
    roster: Vec<String>,
    /// Each member's free days, as a free-days code: when, not why.
    #[serde(default)]
    free: BTreeMap<String, String>,
    /// Trips put to the group: who by, and the trip as a code.
    #[serde(default)]
    trips: Vec<(String, String)>,
}

/// A message between two accounts, before it is base64.
#[derive(Serialize, Deserialize)]
struct Letter {
    /// Present on the first message of a conversation: which keys began it.
    initial: Option<Initial>,
    message: Message,
}

/// What a letter says, once opened.
#[derive(Serialize, Deserialize)]
enum Note {
    /// "Here is the secret of a group you are in."
    GroupKey { group: String, key: GroupKey },
}

/// A group, as the screens show it.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupView {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
    /// The other members' free days, where they have shared them.
    pub free: Vec<Friend>,
    /// Trips put to the group: who by, and the trip.
    pub trips: Vec<(String, Trip)>,
    /// Added to it, but its secret has not arrived yet.
    pub locked: bool,
}

struct Inner {
    username: String,
    token: String,
    vault_key: [u8; 32],
    vault_version: u64,
    doc: Option<VaultDoc>,
}

/// Told the session to keep, or that there is none to keep.
pub type Keeper = Box<dyn Fn(Option<&Kept>)>;

/// The hooks into the app: read what it holds, replace what it holds.
pub struct Hooks {
    /// The calendar and trips, as text.
    pub snapshot: Box<dyn Fn() -> String>,
    /// Replace them (from the vault, on sign-in or when another device wrote).
    pub load: Box<dyn Fn(&str)>,
    /// Remember (or forget) the session on this device.
    pub keep: Keeper,
    /// The person's own free days, as a code, for their groups.
    pub my_free: Box<dyn Fn() -> String>,
}

pub struct Account {
    remote: Rc<dyn Remote>,
    hooks: Hooks,
    cost: Cost,
    inner: RefCell<Option<Inner>>,
    pub status: Signal<Status>,
    /// The last thing it has to say: why sign-in failed, what changed.
    pub said: Signal<Option<String>>,
    pub groups: Signal<Vec<GroupView>>,
    /// A push is under way; another is wanted after it.
    pushing: Cell<bool>,
    /// The last write did not reach the account.
    unsaved: Cell<bool>,
    /// Told when the write under way is over.
    waiting: RefCell<Vec<futures::channel::oneshot::Sender<()>>>,
    /// Logging out was held back because of `unsaved`: asked for again, it
    /// goes ahead and what was not saved is lost.
    pub held: Signal<bool>,
    again: Cell<bool>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Account").field("status", &self.status.peek()).finish_non_exhaustive()
    }
}

fn json<T: for<'de> Deserialize<'de>>(reply: &Reply) -> Option<T> {
    serde_json::from_str(&reply.body).ok()
}

fn why(reply: &Reply) -> String {
    match reply.status {
        0 => "could not reach the server; check the connection".to_owned(),
        _ => json::<wire::Refusal>(reply).map_or_else(|| format!("the server said {}", reply.status), |r| r.error),
    }
}

fn vault_context(username: &str) -> Vec<u8> {
    format!("travelnn/vault/{username}").into_bytes()
}

impl Account {
    /// An account that reaches its server through `remote`.
    #[must_use]
    pub fn new(runtime: &Runtime, remote: Rc<dyn Remote>, hooks: Hooks, cost: Cost) -> Rc<Self> {
        Rc::new(Self {
            remote,
            hooks,
            cost,
            inner: RefCell::new(None),
            status: runtime.signal(Status::SignedOut),
            said: runtime.signal(None),
            groups: runtime.signal(Vec::new()),
            pushing: Cell::new(false),
            unsaved: Cell::new(false),
            waiting: RefCell::new(Vec::new()),
            held: runtime.signal(false),
            again: Cell::new(false),
        })
    }

    #[must_use]
    pub fn username(&self) -> Option<String> {
        self.inner.borrow().as_ref().map(|i| i.username.clone())
    }

    /// The code to read to somebody to check no server sits between you.
    #[must_use]
    pub fn fingerprint(&self) -> Option<String> {
        self.inner.borrow().as_ref().and_then(|i| i.doc.as_ref()).map(|d| d.identity.public().fingerprint())
    }

    fn say(&self, what: impl Into<String>) {
        self.said.set(Some(what.into()));
    }

    fn fail(&self, what: impl Into<String>) {
        self.say(what);
        if matches!(self.status.peek(), Status::Working(_)) {
            *self.inner.borrow_mut() = None;
            self.status.set(Status::SignedOut);
        }
    }

    async fn call(&self, method: &'static str, path: &str, body: Option<String>) -> Reply {
        let token = self.inner.borrow().as_ref().map(|i| i.token.clone()).filter(|t| !t.is_empty());
        self.remote.send(Call { method, path: path.to_owned(), token, body: body.unwrap_or_default() }).await
    }

    fn body(value: &impl Serialize) -> Option<String> {
        serde_json::to_string(value).ok()
    }

    // ---- signing up and in ----

    /// Make an account, and sign in to it.
    pub async fn sign_up(self: Rc<Self>, username: String, password: String) {
        let username = username.trim().to_lowercase();
        if !wire::valid_username(&username) {
            return self.say("a username is 3 to 24 letters, digits or _");
        }
        if password.chars().count() < 8 {
            return self.say("a password needs at least 8 characters: it is the only key to your data");
        }
        self.status.set(Status::Working("making your keys".to_owned()));
        let salt: [u8; 16] = travelnn_crypto::random();
        let Ok(made) = keys::derive(&username, &password, &salt, self.cost) else {
            return self.fail("could not make keys from that password");
        };
        let ask = wire::Register { username: username.clone(), salt: bytes::encode(&salt), cost: self.cost, auth: bytes::encode(&made.auth) };
        let reply = self.call("POST", "/accounts", Self::body(&ask)).await;
        if reply.status != 201 {
            return self.fail(why(&reply));
        }
        self.enter(username, made).await;
    }

    /// Sign in to an account that exists.
    pub async fn sign_in(self: Rc<Self>, username: String, password: String) {
        let username = username.trim().to_lowercase();
        if !wire::valid_username(&username) || password.is_empty() {
            return self.say("enter your username and password");
        }
        self.status.set(Status::Working("signing in".to_owned()));
        let reply = self.call("GET", &format!("/accounts/{username}/salt"), None).await;
        let Some(salt) = json::<wire::Salt>(&reply).filter(|_| reply.status == 200) else {
            return self.fail(why(&reply));
        };
        let derived = bytes::decode_array::<16>(&salt.salt).ok().and_then(|s| keys::derive(&username, &password, &s, salt.cost).ok());
        let Some(made) = derived else {
            return self.fail("the server sent a salt this cannot use");
        };
        self.enter(username, made).await;
    }

    /// With the keys in hand: get a session, then open (or begin) the vault.
    async fn enter(self: Rc<Self>, username: String, made: keys::Keys) {
        let ask = wire::Login { username: username.clone(), auth: bytes::encode(&made.auth) };
        let reply = self.call("POST", "/sessions", Self::body(&ask)).await;
        let Some(token) = json::<wire::Token>(&reply).filter(|_| reply.status == 200) else {
            return self.fail(why(&reply));
        };
        *self.inner.borrow_mut() = Some(Inner { username, token: token.token, vault_key: made.vault, vault_version: 0, doc: None });
        self.open_vault().await;
    }

    /// Carry on from a session this device kept.
    pub async fn resume(self: Rc<Self>, kept: Kept) {
        self.status.set(Status::Working("opening your vault".to_owned()));
        *self.inner.borrow_mut() = Some(Inner { username: kept.username, token: kept.token, vault_key: kept.vault_key, vault_version: 0, doc: None });
        self.open_vault().await;
    }

    async fn open_vault(self: Rc<Self>) {
        let reply = self.call("GET", "/vault", None).await;
        let (username, key) = match self.inner.borrow().as_ref() {
            Some(inner) => (inner.username.clone(), inner.vault_key),
            None => return,
        };
        let doc = match reply.status {
            200 => {
                let opened = json::<wire::Vault>(&reply).and_then(|vault| {
                    let sealed = bytes::decode(&vault.blob).ok()?;
                    let plain = keys::open(&key, &vault_context(&username), &sealed).ok()?;
                    Some((vault.version, serde_json::from_slice::<VaultDoc>(&plain).ok()?))
                });
                let Some((version, doc)) = opened else {
                    // The session is good and the vault will not open: the
                    // key is wrong, which a kept session cannot recover from.
                    (self.hooks.keep)(None);
                    return self.fail("your vault did not open with this password");
                };
                if let Some(inner) = self.inner.borrow_mut().as_mut() {
                    inner.vault_version = version;
                }
                (self.hooks.load)(&doc.saved);
                doc
            }
            // A new account: its keys are made here, and what the app holds
            // now is what it starts with.
            404 => {
                let identity = Identity::generate();
                let prekeys = PreKeys::generate(&identity, 20);
                VaultDoc { saved: (self.hooks.snapshot)(), identity, prekeys, sessions: BTreeMap::new(), peers: BTreeMap::new(), groups: BTreeMap::new() }
            }
            401 => {
                (self.hooks.keep)(None);
                return self.fail("signed out: sign in again");
            }
            _ => return self.fail(why(&reply)),
        };
        let fresh = reply.status == 404;
        let published = doc.prekeys.published(&doc.identity);
        if let Some(inner) = self.inner.borrow_mut().as_mut() {
            inner.doc = Some(doc);
        }
        if fresh {
            let sent = self.call("PUT", "/keys", Self::body(&published)).await;
            if sent.status != 204 {
                return self.fail(why(&sent));
            }
        }
        if let Some(inner) = self.inner.borrow().as_ref() {
            (self.hooks.keep)(Some(&Kept { username: inner.username.clone(), token: inner.token.clone(), vault_key: inner.vault_key }));
        }
        // Arriving from the sign-in screen clears what it said; arriving
        // because another device wrote keeps the line that says so.
        if matches!(self.status.peek(), Status::Working(_)) {
            self.said.set(None);
        }
        self.status.set(Status::SignedIn);
        if fresh {
            self.clone().push().await;
        }
        self.refresh().await;
    }

    /// Sign out: the session ends on the server, and this device forgets it.
    /// What has changed is saved first, since what is on the device goes
    /// with it; if that fails the first time, this says so and stays
    /// (`false`), and goes ahead the second.
    pub async fn sign_out(self: Rc<Self>) -> bool {
        if self.status.peek() == Status::SignedIn && !self.held.peek() {
            let under_way = self.pushing.get().then(|| {
                let (done, when_done) = futures::channel::oneshot::channel();
                self.waiting.borrow_mut().push(done);
                // Written once more, with whatever has changed since it began.
                self.again.set(true);
                when_done
            });
            match under_way {
                Some(when_done) => {
                    let _ = when_done.await;
                }
                None => self.clone().push().await,
            }
            if self.status.peek() == Status::SignedIn && self.unsaved.get() {
                self.held.set(true);
                self.say("your latest changes could not be saved, so you are still logged in. Log out again to leave without them");
                return false;
            }
        }
        self.held.set(false);
        let _ = self.call("DELETE", "/sessions", None).await;
        (self.hooks.keep)(None);
        *self.inner.borrow_mut() = None;
        self.groups.set(Vec::new());
        self.status.set(Status::SignedOut);
        self.say("logged out");
        true
    }

    /// The write under way is over.
    fn pushed(&self) {
        self.pushing.set(false);
        for waiting in self.waiting.borrow_mut().drain(..) {
            let _ = waiting.send(());
        }
    }

    // ---- the vault ----

    /// Write the vault: what the app holds now, and the keys. If another
    /// device wrote since this one last read, theirs is taken instead.
    pub async fn push(self: Rc<Self>) {
        if self.status.peek() != Status::SignedIn {
            return;
        }
        if self.pushing.replace(true) {
            // One at a time; the one under way is followed by another.
            self.again.set(true);
            return;
        }
        loop {
            self.again.set(false);
            let sealed = {
                let mut inner = self.inner.borrow_mut();
                let Some(inner) = inner.as_mut() else { break };
                let Some(doc) = inner.doc.as_mut() else { break };
                doc.saved = (self.hooks.snapshot)();
                let plain = serde_json::to_vec(doc).unwrap_or_default();
                wire::Vault { version: inner.vault_version, blob: bytes::encode(&keys::seal(&inner.vault_key, &vault_context(&inner.username), &plain)) }
            };
            let reply = self.call("PUT", "/vault", Self::body(&sealed)).await;
            match (reply.status, json::<wire::Version>(&reply)) {
                (200, Some(now)) => {
                    if let Some(inner) = self.inner.borrow_mut().as_mut() {
                        inner.vault_version = now.version;
                    }
                    self.unsaved.set(false);
                    if self.held.peek() {
                        self.held.set(false);
                    }
                }
                (409, _) => {
                    // Written elsewhere since: theirs wins, and this device shows it.
                    self.unsaved.set(false);
                    self.pushed();
                    self.say("updated from another device");
                    return Box::pin(self.open_vault()).await;
                }
                (401, _) => {
                    (self.hooks.keep)(None);
                    self.pushed();
                    return self.fail_signed_out();
                }
                _ => {
                    self.unsaved.set(true);
                    self.say(format!("not saved to your account yet: {}", why(&reply)));
                }
            }
            if !self.again.get() {
                break;
            }
        }
        self.pushed();
    }

    fn fail_signed_out(&self) {
        *self.inner.borrow_mut() = None;
        self.groups.set(Vec::new());
        self.status.set(Status::SignedOut);
        self.say("signed out: sign in again");
    }

    // ---- letters: one account to another, over a ratchet ----

    fn with_doc<R>(&self, f: impl FnOnce(&mut VaultDoc) -> R) -> Option<R> {
        self.inner.borrow_mut().as_mut().and_then(|i| i.doc.as_mut()).map(f)
    }

    /// Seal `note` for `to` and post it. Starts a session if there is none.
    async fn post(&self, to: &str, note: &Note) -> Result<(), String> {
        let plain = serde_json::to_vec(note).unwrap_or_default();
        // An existing session that can send, or a new one from their bundle.
        let existing = self.with_doc(|doc| doc.sessions.get_mut(to).and_then(|s| s.encrypt(&plain).ok())).flatten();
        let letter = if let Some(message) = existing {
            Letter { initial: None, message }
        } else {
            let reply = self.call("GET", &format!("/keys/{to}"), None).await;
            let Some(bundle) = json::<Bundle>(&reply).filter(|_| reply.status == 200) else {
                return Err(if reply.status == 404 { format!("{to} has not signed in yet, so has no keys to send to") } else { why(&reply) });
            };
            let made = self.with_doc(|doc| {
                // The identity first seen for somebody is the one they keep.
                if doc.peers.get(to).is_some_and(|known| *known != bundle.identity) {
                    return Err(format!("{to}'s keys have changed: not sending. Check with them before trusting the new ones"));
                }
                let (agreed, initial) = x3dh::initiate(&doc.identity, &bundle).map_err(|e| format!("{to}'s keys do not verify: {e}"))?;
                let mut session = Session::starting(agreed.secret, agreed.associated, bundle.signed);
                let message = session.encrypt(&plain).map_err(|e| e.to_string())?;
                doc.peers.insert(to.to_owned(), bundle.identity);
                doc.sessions.insert(to.to_owned(), session);
                Ok(Letter { initial: Some(initial), message })
            });
            made.ok_or_else(|| "signed out".to_owned())??
        };
        let body = wire::Post { body: bytes::encode(&serde_json::to_vec(&letter).unwrap_or_default()) };
        let reply = self.call("POST", &format!("/mail/{to}"), Self::body(&body)).await;
        if reply.status == 201 { Ok(()) } else { Err(why(&reply)) }
    }

    /// Open one letter. `Ok(true)` if it changed what this account holds.
    fn receive(&self, mail: &wire::Mail) -> Result<bool, String> {
        let letter: Letter = bytes::decode(&mail.body)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .ok_or_else(|| "not a letter".to_owned())?;
        let from = mail.from.clone();
        self.with_doc(|doc| {
            let plain = if let Some(initial) = &letter.initial {
                if doc.peers.get(&from).is_some_and(|known| *known != initial.identity) {
                    return Err(format!("{from}'s keys have changed: their message was not opened"));
                }
                let agreed = x3dh::respond(&doc.identity, &mut doc.prekeys, initial).map_err(|e| e.to_string())?;
                let mut session = Session::answering(agreed.secret, agreed.associated, &doc.prekeys.signed);
                let plain = session.decrypt(&letter.message).map_err(|e| e.to_string())?;
                doc.peers.insert(from.clone(), initial.identity);
                doc.sessions.insert(from.clone(), session);
                plain
            } else {
                doc.sessions.get_mut(&from).ok_or_else(|| "no session with them".to_owned())?.decrypt(&letter.message).map_err(|e| e.to_string())?
            };
            match serde_json::from_slice::<Note>(&plain).map_err(|_| "not a note".to_owned())? {
                Note::GroupKey { group, key } => {
                    // Only a newer secret replaces the one held.
                    if doc.groups.get(&group).is_none_or(|held| key.epoch >= held.epoch) {
                        doc.groups.insert(group, key);
                    }
                }
            }
            Ok(true)
        })
        .unwrap_or(Ok(false))
    }

    // ---- groups ----

    /// Read the mail and the groups, and bring the screens up to date.
    pub async fn refresh(self: Rc<Self>) {
        if self.status.peek() != Status::SignedIn {
            return;
        }
        let mut changed = false;
        let reply = self.call("GET", "/mail", None).await;
        if reply.status == 401 {
            (self.hooks.keep)(None);
            return self.fail_signed_out();
        }
        for mail in json::<Vec<wire::Mail>>(&reply).unwrap_or_default() {
            match self.receive(&mail) {
                Ok(did) => changed |= did,
                Err(error) => self.say(format!("a message from {} could not be read: {error}", mail.from)),
            }
            // Read or unreadable, it is done with: a ratchet does not open a
            // message twice, so keeping it would only fail again.
            let _ = self.call("DELETE", &format!("/mail/{}", mail.id), None).await;
        }
        // One-time prekeys run down as people start conversations: top up.
        let refill = self.with_doc(|doc| {
            let short = 20usize.saturating_sub(doc.prekeys.one_time.len());
            (short >= 10).then(|| {
                doc.prekeys.refill(u32::try_from(short).unwrap_or(10));
                doc.prekeys.published(&doc.identity)
            })
        });
        if let Some(Some(published)) = refill {
            let _ = self.call("PUT", "/keys", Self::body(&published)).await;
            changed = true;
        }

        let reply = self.call("GET", "/groups", None).await;
        let me = self.username().unwrap_or_default();
        let mine = (self.hooks.my_free)();
        let mut views = Vec::new();
        for group in json::<Vec<wire::Group>>(&reply).unwrap_or_default() {
            let key = self.with_doc(|doc| doc.groups.get(&group.id).cloned()).flatten();
            let opened = key.as_ref().and_then(|key| {
                let sealed = bytes::decode(&group.blob).ok()?;
                serde_json::from_slice::<GroupDoc>(&key.open(&group.id, &sealed).ok()?).ok()
            });
            let Some(doc) = opened else {
                // In it, but without its (current) secret: it arrives by mail.
                views.push(GroupView { id: group.id, name: "a group you were added to".to_owned(), members: group.members, free: Vec::new(), trips: Vec::new(), locked: true });
                continue;
            };
            // Somebody has left since it was written: whoever is first among
            // those who remain replaces the secret, so what is written from
            // now on the one who left cannot read.
            let left = doc.roster.iter().any(|m| !group.members.contains(m));
            let first = group.members.iter().min().is_some_and(|m| *m == me);
            if left && first {
                if let Err(error) = self.rekey(&group).await {
                    self.say(format!("could not replace the secret of {}: {error}", doc.name));
                }
                changed = true;
            } else if doc.free.get(&me) != Some(&mine) || doc.roster != group.members {
                // This member's free days have changed, or the roster has grown.
                let (mine, members, who) = (mine.clone(), group.members.clone(), me.clone());
                let _ = self
                    .write_group(&group.id, move |doc| {
                        doc.free.insert(who.clone(), mine.clone());
                        doc.roster.clone_from(&members);
                    })
                    .await;
            }
            views.push(Self::view(&me, &group, &doc));
        }
        self.groups.set(views);
        if changed {
            self.clone().push().await;
        }
    }

    fn view(me: &str, group: &wire::Group, doc: &GroupDoc) -> GroupView {
        GroupView {
            id: group.id.clone(),
            name: doc.name.clone(),
            members: group.members.clone(),
            free: doc
                .free
                .iter()
                .filter(|(name, _)| name.as_str() != me && group.members.contains(name))
                .filter_map(|(name, code)| share::read_free(code).ok().map(|mut friend| {
                    friend.name.clone_from(name);
                    friend
                }))
                .collect(),
            trips: doc.trips.iter().filter_map(|(by, code)| share::read_trip(code).ok().map(|trip| (by.clone(), trip))).collect(),
            locked: false,
        }
    }

    /// Read a group, change its document, and write it back; if somebody
    /// else wrote in between, read theirs and change that.
    async fn write_group(&self, id: &str, change: impl Fn(&mut GroupDoc)) -> Result<(), String> {
        for _ in 0..4 {
            let reply = self.call("GET", &format!("/groups/{id}"), None).await;
            let Some(group) = json::<wire::Group>(&reply).filter(|_| reply.status == 200) else {
                return Err(why(&reply));
            };
            let key = self.with_doc(|doc| doc.groups.get(id).cloned()).flatten().ok_or("this device does not have the group's secret yet")?;
            let mut doc: GroupDoc = if group.blob.is_empty() {
                GroupDoc::default()
            } else {
                let sealed = bytes::decode(&group.blob).map_err(|e| e.to_string())?;
                serde_json::from_slice(&key.open(id, &sealed).map_err(|e| e.to_string())?).map_err(|_| "the group's document is unreadable".to_owned())?
            };
            change(&mut doc);
            let write = wire::GroupWrite { version: group.version, blob: bytes::encode(&key.seal(id, &serde_json::to_vec(&doc).unwrap_or_default())) };
            let reply = self.call("PUT", &format!("/groups/{id}"), Self::body(&write)).await;
            match reply.status {
                200 => return Ok(()),
                409 => {}
                _ => return Err(why(&reply)),
            }
        }
        Err("the group kept changing; try again".to_owned())
    }

    /// Replace a group's secret and hand the new one to everybody in it.
    async fn rekey(&self, group: &wire::Group) -> Result<(), String> {
        let me = self.username().unwrap_or_default();
        let old = self.with_doc(|doc| doc.groups.get(&group.id).cloned()).flatten().ok_or("no secret to replace")?;
        let sealed = bytes::decode(&group.blob).map_err(|e| e.to_string())?;
        let mut doc: GroupDoc = serde_json::from_slice(&old.open(&group.id, &sealed).map_err(|e| e.to_string())?).map_err(|_| "unreadable".to_owned())?;
        let new = old.replaced();
        for member in group.members.iter().filter(|m| **m != me) {
            self.post(member, &Note::GroupKey { group: group.id.clone(), key: new.clone() }).await?;
        }
        // What those who left had shared goes with them.
        doc.free.retain(|name, _| group.members.contains(name));
        doc.roster.clone_from(&group.members);
        let write = wire::GroupWrite { version: group.version, blob: bytes::encode(&new.seal(&group.id, &serde_json::to_vec(&doc).unwrap_or_default())) };
        let reply = self.call("PUT", &format!("/groups/{}", group.id), Self::body(&write)).await;
        if reply.status != 200 {
            return Err(why(&reply));
        }
        self.with_doc(|vault| vault.groups.insert(group.id.clone(), new));
        Ok(())
    }

    /// Start a group.
    pub async fn create_group(self: Rc<Self>, name: String) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return self.say("give the group a name");
        }
        let Some(me) = self.username() else { return };
        // The server names the group; the document is sealed to that name.
        let reply = self.call("POST", "/groups", Self::body(&wire::GroupWrite { version: 0, blob: String::new() })).await;
        let Some(group) = json::<wire::Group>(&reply).filter(|_| reply.status == 201) else {
            return self.say(why(&reply));
        };
        self.with_doc(|doc| doc.groups.insert(group.id.clone(), GroupKey::generate()));
        let mine = (self.hooks.my_free)();
        let wrote = self
            .write_group(&group.id, |doc| {
                doc.name.clone_from(&name);
                doc.roster = vec![me.clone()];
                doc.free.insert(me.clone(), mine.clone());
            })
            .await;
        match wrote {
            Ok(()) => self.say(format!("made “{name}”: add people by their username")),
            Err(error) => self.say(error),
        }
        self.clone().push().await;
        self.refresh().await;
    }

    /// Add somebody to a group: they are sent its secret, then let in.
    pub async fn add_member(self: Rc<Self>, group: String, username: String) {
        let username = username.trim().to_lowercase();
        if !wire::valid_username(&username) {
            return self.say("enter their username");
        }
        let Some(key) = self.with_doc(|doc| doc.groups.get(&group).cloned()).flatten() else {
            return self.say("this device does not have the group's secret yet");
        };
        // The secret first: if it cannot be sent, they are not let in to a
        // group they could not read.
        if let Err(error) = self.post(&username, &Note::GroupKey { group: group.clone(), key }).await {
            return self.say(error);
        }
        let reply = self.call("POST", &format!("/groups/{group}/members"), Self::body(&wire::Member { username: username.clone() })).await;
        if reply.status == 200 {
            self.say(format!("{username} is in"));
        } else {
            self.say(why(&reply));
        }
        self.clone().push().await;
        self.refresh().await;
    }

    /// Take somebody out of a group (or leave it), and replace its secret
    /// for those who stay.
    pub async fn remove_member(self: Rc<Self>, group: String, username: String) {
        let me = self.username().unwrap_or_default();
        let reply = self.call("DELETE", &format!("/groups/{group}/members/{username}"), None).await;
        let Some(now) = json::<wire::Group>(&reply).filter(|_| reply.status == 200) else {
            return self.say(why(&reply));
        };
        if username == me {
            self.with_doc(|doc| doc.groups.remove(&group));
            self.say("you left the group");
        } else {
            match self.rekey(&now).await {
                Ok(()) => self.say(format!("{username} is out, and the group has a new secret")),
                Err(error) => self.say(format!("{username} is out, but the secret could not be replaced: {error}")),
            }
        }
        self.clone().push().await;
        self.refresh().await;
    }

    /// Put a trip to a group.
    pub async fn share_trip(self: Rc<Self>, group: String, trip: Trip) {
        let me = self.username().unwrap_or_default();
        let code = share::trip_code(&trip);
        let wrote = self
            .write_group(&group, |doc| {
                if !doc.trips.iter().any(|(_, c)| *c == code) {
                    doc.trips.push((me.clone(), code.clone()));
                }
            })
            .await;
        match wrote {
            Ok(()) => self.say(format!("“{}” is with the group", trip.name)),
            Err(error) => self.say(error),
        }
        self.refresh().await;
    }
}
