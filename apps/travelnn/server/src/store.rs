//! Where everything is kept: documents by kind and key, findable by one tag.
//!
//! The API needs four things of a database and no more — get, put, delete,
//! and "every document of this kind tagged with this" (a person's mail, a
//! person's groups) — and one promise: a put can be made to happen only if
//! the document is still as it was read ([`When`]), so two servers (or two
//! Workers, anywhere in the world) cannot overwrite each other.
//!
//! [`Memory`] does them in a map, for tests and for trying the server out;
//! [`Qdrant`] does them in a Qdrant collection, over whatever can make an
//! HTTP request ([`Transport`]): `ureq` in the native server, `fetch` in a
//! Cloudflare Worker.
//!
//! Nothing stored is readable. Vaults, group documents and mail are
//! ciphertext made on a device; what the server can see is who has an
//! account, who is in a group with whom, and how big things are.
//!
//! The methods are `async` so a Worker can await the network; the native
//! server's stores never wait, and it runs them to completion on its own
//! threads.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// A failure to reach the database, as a sentence.
pub type Failure = String;

/// A document, and how many times it has been written: the number a writer
/// hands back to say "only if nobody has written since".
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub doc: Value,
    pub rev: u64,
}

/// The condition on a put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Whatever is there.
    Always,
    /// Only if nothing is there.
    Absent,
    /// Only if what is there is still at this revision.
    Rev(u64),
}

#[allow(async_fn_in_trait)]
pub trait Store {
    /// The document of `kind` at `key`.
    ///
    /// # Errors
    /// If the database could not be asked.
    async fn get(&self, kind: &str, key: &str) -> Result<Option<Kept>, Failure>;

    /// Keep `doc` at `key`, findable by each of `tags`, if `when` holds.
    /// `false` if it did not hold, and nothing was written.
    ///
    /// # Errors
    /// If the database could not be told.
    async fn put(&self, kind: &str, key: &str, tags: &[String], doc: &Value, when: When) -> Result<bool, Failure>;

    /// # Errors
    /// If the database could not be told.
    async fn delete(&self, kind: &str, key: &str) -> Result<(), Failure>;

    /// Every document of `kind` tagged `tag`, as `(key, document)`.
    ///
    /// # Errors
    /// If the database could not be asked.
    async fn tagged(&self, kind: &str, tag: &str) -> Result<Vec<(String, Value)>, Failure>;
}

/// A store somebody else also holds: a test that wants to look at what the
/// API has kept.
impl<S: Store + ?Sized> Store for std::sync::Arc<S> {
    async fn get(&self, kind: &str, key: &str) -> Result<Option<Kept>, Failure> {
        (**self).get(kind, key).await
    }
    async fn put(&self, kind: &str, key: &str, tags: &[String], doc: &Value, when: When) -> Result<bool, Failure> {
        (**self).put(kind, key, tags, doc, when).await
    }
    async fn delete(&self, kind: &str, key: &str) -> Result<(), Failure> {
        (**self).delete(kind, key).await
    }
    async fn tagged(&self, kind: &str, tag: &str) -> Result<Vec<(String, Value)>, Failure> {
        (**self).tagged(kind, tag).await
    }
}

/// Documents by kind and key, each with its tags and revision.
type Shelf = BTreeMap<(String, String), (Vec<String>, Kept)>;

/// Everything in a map, gone when the process is.
#[derive(Default)]
pub struct Memory {
    docs: Mutex<Shelf>,
}

impl Memory {
    /// Every stored document, serialised: what somebody who took the
    /// database would have.
    #[must_use]
    pub fn dump(&self) -> String {
        let docs = self.docs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        docs.iter().map(|((kind, key), (_, kept))| format!("{kind}/{key} {}\n", kept.doc)).collect()
    }
}

impl Store for Memory {
    async fn get(&self, kind: &str, key: &str) -> Result<Option<Kept>, Failure> {
        let docs = self.docs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(docs.get(&(kind.to_owned(), key.to_owned())).map(|(_, kept)| kept.clone()))
    }

    async fn put(&self, kind: &str, key: &str, tags: &[String], doc: &Value, when: When) -> Result<bool, Failure> {
        let mut docs = self.docs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = (kind.to_owned(), key.to_owned());
        let rev = docs.get(&at).map(|(_, kept)| kept.rev);
        let holds = match when {
            When::Always => true,
            When::Absent => rev.is_none(),
            When::Rev(expected) => rev == Some(expected),
        };
        if holds {
            docs.insert(at, (tags.to_vec(), Kept { doc: doc.clone(), rev: rev.unwrap_or(0) + 1 }));
        }
        Ok(holds)
    }

    async fn delete(&self, kind: &str, key: &str) -> Result<(), Failure> {
        let mut docs = self.docs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        docs.remove(&(kind.to_owned(), key.to_owned()));
        Ok(())
    }

    async fn tagged(&self, kind: &str, tag: &str) -> Result<Vec<(String, Value)>, Failure> {
        let docs = self.docs.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(docs
            .iter()
            .filter(|((k, _), (tags, _))| k == kind && tags.iter().any(|t| t == tag))
            .map(|((_, key), (_, kept))| (key.clone(), kept.doc.clone()))
            .collect())
    }
}

/// Something that can make an HTTP request with a JSON body: all Qdrant
/// needs of the world.
#[allow(async_fn_in_trait)]
pub trait Transport {
    /// Send it; the status and the body, whatever the status.
    ///
    /// # Errors
    /// If no answer came at all.
    async fn send(&self, method: &str, url: &str, api_key: Option<&str>, body: Option<&Value>) -> Result<(u16, String), Failure>;
}

/// How many writes back a document remembers the stamps of.
const STAMPS: usize = 12;

/// A Qdrant collection, over its REST API.
///
/// Qdrant is a vector database, and this uses none of that: each document
/// is one point whose payload is the document, with no vector at all (the
/// collection is made with none). What Qdrant gives here is a durable,
/// replicated payload store with indexed filtering and conditional writes,
/// which is all the operations need. Encrypted blobs cannot be searched by
/// meaning, by design: there is nothing in them a server can read.
pub struct Qdrant<T> {
    base: String,
    collection: String,
    key: Option<String>,
    transport: T,
    /// Something different for every write, so a writer can tell its own
    /// write from another's when it reads back.
    stamp: Box<dyn Fn() -> String + Send + Sync>,
}

impl<T: Transport> Qdrant<T> {
    /// A collection at `base` (`https://…:6333`). Nothing is asked of
    /// Qdrant until [`Qdrant::ensure`] or the first read or write.
    pub fn new(base: &str, collection: &str, key: Option<String>, transport: T, stamp: Box<dyn Fn() -> String + Send + Sync>) -> Self {
        Self { base: base.trim_end_matches('/').to_owned(), collection: collection.to_owned(), key, transport, stamp }
    }

    /// Make the collection and its indexes if they are not there.
    ///
    /// # Errors
    /// If Qdrant cannot be reached or refuses.
    pub async fn ensure(&self) -> Result<(), Failure> {
        let exists = match self.call("GET", "", None).await {
            Ok(_) => true,
            // Not there yet: made below. Anything else is said as it is,
            // and a refused key most plainly, since that is the usual one.
            Err(why) if why.contains("(404)") => false,
            Err(why) if why.contains("(401)") || why.contains("(403)") => {
                return Err(format!("qdrant refused the API key: {why}"));
            }
            Err(why) => return Err(why),
        };
        if !exists {
            // No vectors: these points are payload only. Somebody else
            // making it at the same moment is as good as making it.
            if let Err(why) = self.call("PUT", "", Some(json!({ "vectors": {} }))).await {
                if !(why.contains("(409)") || why.contains("already exists")) {
                    return Err(why);
                }
            }
        }
        for (field, schema) in [("kind", "keyword"), ("tags", "keyword"), ("rev", "integer")] {
            // Asking twice is harmless: an index that is there is left alone.
            self.call("PUT", "/index?wait=true", Some(json!({ "field_name": field, "field_schema": schema }))).await?;
        }
        Ok(())
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, Failure> {
        let url = format!("{}/collections/{}{path}", self.base, self.collection);
        let (status, text) = self
            .transport
            .send(method, &url, self.key.as_deref(), body.as_ref())
            .await
            .map_err(|why| format!("qdrant could not be reached: {why}"))?;
        if (200..300).contains(&status) {
            serde_json::from_str(&text).map_err(|e| format!("qdrant answered something unreadable: {e}"))
        } else {
            Err(format!("qdrant refused ({status}): {text}"))
        }
    }

    /// A point id for a document: Qdrant takes integers or UUIDs, so this is
    /// the first sixteen bytes of a hash of the kind and key, as a UUID.
    fn id(kind: &str, key: &str) -> String {
        let digest = Sha256::new().chain_update(kind).chain_update([0]).chain_update(key).finalize();
        let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
    }

    async fn point(&self, kind: &str, key: &str) -> Result<Option<Value>, Failure> {
        let found = self.call("POST", "/points", Some(json!({ "ids": [Self::id(kind, key)], "with_payload": true }))).await?;
        Ok(found["result"].get(0).map(|point| point["payload"].clone()))
    }
}

impl<T: Transport> Store for Qdrant<T> {
    async fn get(&self, kind: &str, key: &str) -> Result<Option<Kept>, Failure> {
        Ok(self.point(kind, key).await?.and_then(|payload| {
            // Written before revisions were kept: as good as the first.
            Some(Kept { doc: payload.get("doc")?.clone(), rev: payload["rev"].as_u64().unwrap_or(1) })
        }))
    }

    async fn put(&self, kind: &str, key: &str, tags: &[String], doc: &Value, when: When) -> Result<bool, Failure> {
        let stamp = (self.stamp)();
        // What is there: for its revision, and for the stamps of the last
        // few writes, which each write carries forward (see the end).
        let before = if when == When::Absent { None } else { self.point(kind, key).await? };
        let rev_before = before.as_ref().map(|payload| payload["rev"].as_u64().unwrap_or(1));
        let rev = match when {
            When::Rev(expected) if rev_before != Some(expected) => return Ok(false),
            When::Rev(expected) => expected + 1,
            When::Absent => 1,
            // Not exact when two write at once, and it need not be: these
            // are the documents nobody writes conditionally.
            When::Always => rev_before.map_or(1, |rev| rev + 1),
        };
        let mut stamps: Vec<Value> = before.as_ref().and_then(|payload| payload["stamps"].as_array().cloned()).unwrap_or_default();
        stamps.push(json!(stamp));
        let stamps = &stamps[stamps.len().saturating_sub(STAMPS)..];
        let point = json!({
            "id": Self::id(kind, key),
            "vector": {},
            "payload": { "kind": kind, "key": key, "tags": tags, "doc": doc, "rev": rev, "stamps": stamps },
        });
        // `wait`: a write that has been answered has happened.
        let mut ask = json!({ "points": [point] });
        match when {
            When::Always => {
                self.call("PUT", "/points?wait=true", Some(ask)).await?;
                return Ok(true);
            }
            // Qdrant's own conditions (1.16 and 1.17): the write is applied
            // only to a point that is not there, or that is still at the
            // revision that was read. It is Qdrant that decides, so writers
            // on different machines cannot both win.
            When::Absent => ask["update_mode"] = json!("insert_only"),
            When::Rev(expected) => {
                ask["update_mode"] = json!("update_only");
                ask["update_filter"] = json!({ "must": [{ "key": "rev", "match": { "value": expected } }] });
            }
        }
        if let Err(why) = self.call("PUT", "/points?wait=true", Some(ask.clone())).await {
            // A Qdrant from before conditional writes refuses the request's
            // shape. There the condition is checked here and the write made
            // plainly: right for one server, and no worse than it was.
            if !(why.contains("(400)") || why.contains("(422)")) {
                return Err(why);
            }
            let now = self.get(kind, key).await?.map(|kept| kept.rev);
            let holds = match when {
                When::Absent => now.is_none(),
                When::Rev(expected) => now == Some(expected),
                When::Always => true,
            };
            if !holds {
                return Ok(false);
            }
            if let Some(ask) = ask.as_object_mut() {
                ask.remove("update_mode");
                ask.remove("update_filter");
            }
            self.call("PUT", "/points?wait=true", Some(ask)).await?;
            return Ok(true);
        }
        // Qdrant does not say whether the condition held. What is there now
        // does: it carries this write's stamp if this write happened — as
        // the last one, or as one a later writer built on and so carried
        // forward — and does not if it did not.
        Ok(self.point(kind, key).await?.is_some_and(|payload| payload["stamps"].as_array().is_some_and(|all| all.iter().any(|s| *s == stamp))))
    }

    async fn delete(&self, kind: &str, key: &str) -> Result<(), Failure> {
        self.call("POST", "/points/delete?wait=true", Some(json!({ "points": [Self::id(kind, key)] }))).await.map(|_| ())
    }

    async fn tagged(&self, kind: &str, tag: &str) -> Result<Vec<(String, Value)>, Failure> {
        let mut out = Vec::new();
        let mut offset = Value::Null;
        loop {
            let mut ask = json!({
                "filter": { "must": [
                    { "key": "kind", "match": { "value": kind } },
                    { "key": "tags", "match": { "value": tag } },
                ] },
                "limit": 256,
                "with_payload": true,
            });
            if !offset.is_null() {
                ask["offset"] = offset;
            }
            let page = self.call("POST", "/points/scroll", Some(ask)).await?;
            for point in page["result"]["points"].as_array().into_iter().flatten() {
                if let (Some(key), Some(doc)) = (point["payload"]["key"].as_str(), point["payload"].get("doc")) {
                    out.push((key.to_owned(), doc.clone()));
                }
            }
            offset = page["result"]["next_page_offset"].clone();
            if offset.is_null() {
                return Ok(out);
            }
        }
    }
}

/// HTTP by `ureq`: the native server's way to Qdrant.
#[cfg(feature = "native")]
pub struct Ureq(ureq::Agent);

#[cfg(feature = "native")]
impl Default for Ureq {
    fn default() -> Self {
        Self(ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).build())
    }
}

#[cfg(feature = "native")]
impl Transport for Ureq {
    async fn send(&self, method: &str, url: &str, api_key: Option<&str>, body: Option<&Value>) -> Result<(u16, String), Failure> {
        let mut request = self.0.request(method, url);
        if let Some(key) = api_key {
            request = request.set("api-key", key);
        }
        let response = match body {
            Some(body) => request.send_json(body),
            None => request.call(),
        };
        match response {
            Ok(response) => Ok((response.status(), response.into_string().map_err(|e| e.to_string())?)),
            Err(ureq::Error::Status(code, response)) => Ok((code, response.into_string().unwrap_or_default())),
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(feature = "native")]
impl Qdrant<Ureq> {
    /// Connect, and make the collection and its indexes if they are not there.
    ///
    /// # Errors
    /// If Qdrant cannot be reached or refuses.
    pub fn open(base: &str, collection: &str, key: Option<String>) -> Result<Self, Failure> {
        let stamp = Box::new(|| travelnn_crypto::bytes::encode(&travelnn_crypto::random::<12>()));
        let store = Self::new(base, collection, key, Ureq::default(), stamp);
        futures::executor::block_on(store.ensure())?;
        Ok(store)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use futures::executor::block_on;

    /// What every store has to do, whichever it is.
    pub(crate) async fn behaves(store: &impl Store) {
        assert_eq!(store.get("vault", "teja").await.unwrap(), None);
        assert!(store.put("vault", "teja", &[], &json!({ "version": 1, "blob": "abc" }), When::Always).await.unwrap());
        assert!(store.put("vault", "asha", &[], &json!({ "version": 4, "blob": "xyz" }), When::Always).await.unwrap());
        assert_eq!(store.get("vault", "teja").await.unwrap().unwrap().doc["version"], 1);
        assert_eq!(store.get("account", "teja").await.unwrap(), None, "kinds are separate");
        assert!(store.put("vault", "teja", &[], &json!({ "version": 2, "blob": "def" }), When::Always).await.unwrap());
        assert_eq!(store.get("vault", "teja").await.unwrap().unwrap().doc["blob"], "def", "a put replaces");

        let tags = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        store.put("group", "g1", &tags(&["teja", "asha"]), &json!({ "n": 1 }), When::Always).await.unwrap();
        store.put("group", "g2", &tags(&["asha"]), &json!({ "n": 2 }), When::Always).await.unwrap();
        store.put("mail", "m1", &tags(&["asha"]), &json!({ "n": 3 }), When::Always).await.unwrap();
        let mut hers: Vec<String> = store.tagged("group", "asha").await.unwrap().into_iter().map(|(key, _)| key).collect();
        hers.sort();
        assert_eq!(hers, ["g1", "g2"]);
        assert_eq!(store.tagged("group", "teja").await.unwrap().len(), 1);
        assert_eq!(store.tagged("group", "ravi").await.unwrap().len(), 0);
        assert_eq!(store.tagged("mail", "asha").await.unwrap()[0].1["n"], 3);

        store.delete("group", "g1").await.unwrap();
        store.delete("group", "never-there").await.unwrap();
        assert_eq!(store.tagged("group", "asha").await.unwrap().len(), 1);
        assert_eq!(store.get("group", "g1").await.unwrap(), None);

        // Conditions: only the first to claim a name gets it…
        assert!(store.put("account", "ravi", &[], &json!({ "n": 1 }), When::Absent).await.unwrap());
        assert!(!store.put("account", "ravi", &[], &json!({ "n": 2 }), When::Absent).await.unwrap(), "taken");
        let ravi = store.get("account", "ravi").await.unwrap().unwrap();
        assert_eq!(ravi.doc["n"], 1, "the loser wrote nothing");
        // …and of two writers who read the same revision, only the first writes.
        assert!(store.put("account", "ravi", &[], &json!({ "n": 3 }), When::Rev(ravi.rev)).await.unwrap());
        assert!(!store.put("account", "ravi", &[], &json!({ "n": 4 }), When::Rev(ravi.rev)).await.unwrap(), "stale");
        let after = store.get("account", "ravi").await.unwrap().unwrap();
        assert_eq!((after.doc["n"].as_u64(), after.rev), (Some(3), ravi.rev + 1));
        assert!(!store.put("account", "nobody", &[], &json!({ "n": 5 }), When::Rev(1)).await.unwrap(), "nothing to update");
        assert_eq!(store.get("account", "nobody").await.unwrap(), None);
        // Tags follow a conditional write too.
        assert!(store.put("group", "g2", &tags(&["asha", "ravi"]), &json!({ "n": 6 }), When::Rev(1)).await.unwrap());
        assert_eq!(store.tagged("group", "ravi").await.unwrap().len(), 1);
    }

    #[test]
    fn memory_behaves() {
        block_on(behaves(&Memory::default()));
    }

    /// Against a real Qdrant, when one is named:
    /// `TRAVELNN_TEST_QDRANT=http://127.0.0.1:6333 cargo test`.
    #[cfg(feature = "native")]
    #[test]
    fn qdrant_behaves() {
        let Ok(base) = std::env::var("TRAVELNN_TEST_QDRANT") else {
            eprintln!("skipped: set TRAVELNN_TEST_QDRANT to run against a real Qdrant");
            return;
        };
        let collection = format!("travelnn_test_{}", std::process::id());
        // With a key, as Qdrant Cloud wants: TRAVELNN_TEST_QDRANT_KEY.
        let key = std::env::var("TRAVELNN_TEST_QDRANT_KEY").ok();
        if key.is_some() {
            let refused = Qdrant::open(&base, &collection, Some("not the key".to_owned())).err().expect("a wrong key is refused");
            assert!(refused.contains("API key"), "{refused}");
        }
        let store = Qdrant::open(&base, &collection, key.clone()).expect("qdrant opens");
        block_on(behaves(&store));
        // Opening again finds what is there.
        let again = Qdrant::open(&base, &collection, key.clone()).expect("qdrant reopens");
        assert_eq!(block_on(again.get("vault", "asha")).unwrap().unwrap().doc["version"], 4);

        // Many writers at once, as Workers are: each reads, then writes only
        // if nobody has since. Every write that says it happened, happened,
        // and none was lost.
        let store = std::sync::Arc::new(store);
        block_on(store.put("counter", "c", &[], &json!({ "n": 0 }), When::Absent)).unwrap();
        let writers: Vec<_> = (0..6)
            .map(|_| {
                let store = store.clone();
                std::thread::spawn(move || {
                    let mut won = 0u64;
                    for _ in 0..5 {
                        loop {
                            let now = block_on(store.get("counter", "c")).unwrap().unwrap();
                            let next = json!({ "n": now.doc["n"].as_u64().unwrap() + 1 });
                            if block_on(store.put("counter", "c", &[], &next, When::Rev(now.rev))).unwrap() {
                                won += 1;
                                break;
                            }
                        }
                    }
                    won
                })
            })
            .collect();
        let won: u64 = writers.into_iter().map(|w| w.join().unwrap()).sum();
        assert_eq!(won, 30);
        assert_eq!(block_on(store.get("counter", "c")).unwrap().unwrap().doc["n"], 30, "a write was lost");

        let _ = ureq::delete(&format!("{base}/collections/{collection}")).set("api-key", key.as_deref().unwrap_or("")).call();
    }

    #[test]
    fn ids_are_uuids_and_differ() {
        let id = Qdrant::<Never>::id("vault", "teja");
        assert_eq!(id.len(), 36);
        assert_ne!(id, Qdrant::<Never>::id("vault", "asha"));
        assert_ne!(Qdrant::<Never>::id("ab", "c"), Qdrant::<Never>::id("a", "bc"), "kind and key do not run together");
    }

    struct Never;
    impl Transport for Never {
        async fn send(&self, _: &str, _: &str, _: Option<&str>, _: Option<&Value>) -> Result<(u16, String), Failure> {
            Err("never".to_owned())
        }
    }
}
