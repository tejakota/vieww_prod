//! travelnn's API as a Cloudflare Worker.
//!
//! The API is `travelnn-server`'s, unchanged: [`Api::handle`], a function
//! from a request to a response over a store. Here the store is Qdrant
//! reached by `fetch`, and the request comes from the Workers runtime. The
//! website is served by the same Worker as static assets (see
//! `wrangler.toml`), so the site and its API share an address and `/v1` is
//! all the site needs to know.
//!
//! Workers keep nothing between requests and run in many places at once.
//! The API is written for that: it holds no lock and no counter, and what
//! must not be overwritten is written conditionally, with Qdrant deciding.
//!
//! Settings (see `wrangler.toml` and `.dev.vars.example`):
//!
//! | name | kind | |
//! |---|---|---|
//! | `QDRANT_URL` | secret | `https://<cluster>.cloud.qdrant.io:6333` |
//! | `QDRANT_COLLECTION` | secret | the collection's name, such as `travelnn` |
//! | `QDRANT_KEY` | secret | the cluster's API key |
//! | `SERVER_SECRET` | secret | 64 hex digits; see `decoy` below |

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use sha2::{Digest, Sha256};
use travelnn_server::api::{Api, Request as Ask};
use travelnn_server::store::{Failure, Qdrant, Transport};
use wasm_bindgen::JsValue;
use worker::{event, Context, Date, Env, Fetch, Headers, Method, Request, RequestInit, Response, Result};

/// A little more than the largest thing the API accepts.
const MAX_BODY: usize = 3 * 1024 * 1024;

/// The collection and its indexes have been seen to by this isolate.
static READY: AtomicBool = AtomicBool::new(false);

/// HTTP by the runtime's `fetch`.
struct Fetching;

impl Transport for Fetching {
    async fn send(&self, method: &str, url: &str, api_key: Option<&str>, body: Option<&Value>) -> std::result::Result<(u16, String), Failure> {
        let said = |e: worker::Error| e.to_string();
        let headers = Headers::new();
        headers.set("Content-Type", "application/json").map_err(said)?;
        if let Some(key) = api_key {
            headers.set("api-key", key).map_err(said)?;
        }
        let mut init = RequestInit::new();
        init.with_method(Method::from(method.to_owned())).with_headers(headers);
        if let Some(body) = body {
            init.with_body(Some(JsValue::from_str(&body.to_string())));
        }
        let request = Request::new_with_init(url, &init).map_err(said)?;
        let mut response = Fetch::Request(request).send().await.map_err(said)?;
        Ok((response.status_code(), response.text().await.map_err(said)?))
    }
}

/// Qdrant Cloud answers its REST API on port 6333: an address for it given
/// without a port (as the console shows it) gets that one.
fn with_cloud_port(base: &str) -> String {
    let base = base.trim().trim_end_matches('/');
    let host = base.split_once("://").map_or(base, |(_, rest)| rest);
    if host.ends_with(".cloud.qdrant.io") && !host.contains(':') {
        format!("{base}:6333")
    } else {
        base.to_owned()
    }
}

/// The key for the salts given out for usernames that do not exist, so
/// asking does not say who has an account. `SERVER_SECRET` if it is set;
/// otherwise made from the Qdrant key, which is as secret and as constant.
fn decoy(env: &Env, qdrant_key: Option<&str>) -> [u8; 32] {
    let given = env.secret("SERVER_SECRET").ok().map(|s| s.to_string()).and_then(|hex| {
        let bytes: Option<Vec<u8>> = (0..32).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
        <[u8; 32]>::try_from(bytes?).ok()
    });
    given.unwrap_or_else(|| Sha256::new().chain_update(b"travelnn decoy salts\0").chain_update(qdrant_key.unwrap_or_default()).finalize().into())
}

/// The API answers any origin: it is guarded by tokens, not cookies.
fn answer(status: u16, body: String) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Content-Type", "application/json")?;
    headers.set("Cache-Control", "no-store")?;
    headers.set("Access-Control-Allow-Origin", "*")?;
    headers.set("Access-Control-Allow-Headers", "authorization, content-type")?;
    headers.set("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS")?;
    // 204 and its like carry no body, and the runtime insists on it.
    let response = if body.is_empty() { Response::empty()? } else { Response::ok(body)? };
    Ok(response.with_status(status).with_headers(headers))
}

fn refuse(status: u16, why: &str) -> Result<Response> {
    answer(status, serde_json::json!({ "error": why }).to_string())
}

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let path = req.path();
    // Everything else is the website's files, which are served before this
    // is ever asked; what reaches here is a page that does not exist.
    let Some(path) = path.strip_prefix("/v1").filter(|rest| rest.is_empty() || rest.starts_with('/')) else {
        return Response::error("not found", 404);
    };
    if req.method() == Method::Options {
        return answer(204, String::new());
    }

    let Ok(base) = env.secret("QDRANT_URL").map(|v| with_cloud_port(&v.to_string())) else {
        return refuse(503, "set QDRANT_URL to say where the database is");
    };
    let Ok(collection) = env.secret("QDRANT_COLLECTION").map(|v| v.to_string()) else {
        return refuse(503, "set QDRANT_COLLECTION to say which collection to keep things in");
    };
    let key = env.secret("QDRANT_KEY").ok().map(|s| s.to_string()).filter(|k| !k.is_empty());
    let secret = decoy(&env, key.as_deref());
    let stamp = Box::new(|| travelnn_crypto::bytes::encode(&travelnn_crypto::random::<12>()));
    let store = Qdrant::new(&base, &collection, key, Fetching, stamp);

    // The first request an isolate sees makes sure the collection is there.
    if !READY.load(Ordering::Relaxed) {
        if let Err(why) = store.ensure().await {
            worker::console_error!("qdrant: {why}");
            return refuse(503, "the database could not be reached; try again");
        }
        READY.store(true, Ordering::Relaxed);
    }

    let token = req.headers().get("Authorization")?.and_then(|value| value.strip_prefix("Bearer ").map(str::to_owned));
    let body = req.text().await.unwrap_or_default();
    if body.len() > MAX_BODY {
        return refuse(413, "too much to keep");
    }
    let api = Api::with_clock(store, secret, Box::new(|| Date::now().as_millis() / 1000));
    let reply = api.handle(&Ask { method: req.method().to_string(), path: path.to_owned(), token, body }).await;
    answer(reply.status, reply.body)
}
