//! travelnn's API for a hand upload to Cloudflare Pages.
//!
//! Pages' drag and drop takes one `_worker.js` and no WebAssembly module
//! beside it, so `build.sh` translates this crate's WebAssembly to plain
//! JavaScript. The API is `travelnn-server`'s, unchanged, as in `../worker`;
//! `glue.js` is the little that has to be JavaScript: the request in, the
//! response out, and `fetch` to Qdrant.

use serde_json::Value;
use sha2::{Digest, Sha256};
use travelnn_server::api::{Api, Request};
use travelnn_server::store::{Failure, Qdrant, Transport};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// `glue.js`'s `send(method, url, key, body)`: a promise of `[status, text]`.
struct Fetching(js_sys::Function);

impl Transport for Fetching {
    async fn send(&self, method: &str, url: &str, api_key: Option<&str>, body: Option<&Value>) -> Result<(u16, String), Failure> {
        let said = |e: JsValue| String::from(js_sys::Object::from(e).to_string());
        let args = js_sys::Array::of4(
            &method.into(),
            &url.into(),
            &api_key.map_or(JsValue::UNDEFINED, JsValue::from),
            &body.map_or(JsValue::UNDEFINED, |b| b.to_string().into()),
        );
        let promise = js_sys::Promise::from(self.0.apply(&JsValue::NULL, &args).map_err(said)?);
        let answer = js_sys::Array::from(&JsFuture::from(promise).await.map_err(said)?);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let status = answer.get(0).as_f64().unwrap_or(0.0) as u16;
        Ok((status, answer.get(1).as_string().unwrap_or_default()))
    }
}

fn reply(status: u16, body: &str) -> js_sys::Array {
    js_sys::Array::of2(&JsValue::from_f64(f64::from(status)), &body.into())
}

fn hex32(hex: &str) -> Option<[u8; 32]> {
    let bytes: Option<Vec<u8>> = (0..32).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    bytes?.try_into().ok()
}

/// One request to the API (`path` without its `/v1`), as `[status, body]`.
/// `ready` says the collection and its indexes have been seen to already;
/// a 503 is the one answer that means they have not been.
///
/// `glue.js` makes a fresh instance of all this for every request, so
/// nothing here is shared between two of them and nothing outlives one.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub async fn handle(
    method: String,
    path: String,
    token: Option<String>,
    body: String,
    base: String,
    collection: String,
    key: String,
    secret: Option<String>,
    ready: bool,
    send: js_sys::Function,
) -> js_sys::Array {
    // Without a secret of its own, one made from the Qdrant key, which is as
    // secret and as constant. It keys the salts given out for usernames
    // that do not exist.
    let secret = secret
        .as_deref()
        .and_then(hex32)
        .unwrap_or_else(|| Sha256::new().chain_update(b"travelnn decoy salts\0").chain_update(&key).finalize().into());
    let stamp = Box::new(|| travelnn_crypto::bytes::encode(&travelnn_crypto::random::<12>()));
    let store = Qdrant::new(&base, &collection, Some(key), Fetching(send), stamp);
    if !ready {
        if let Err(why) = store.ensure().await {
            let said = if why.contains("API key") { "the database refused the key (QDRANT_KEY)" } else { "the database could not be reached; try again" };
            return reply(503, &serde_json::json!({ "error": said }).to_string());
        }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let api = Api::with_clock(store, secret, Box::new(|| (js_sys::Date::now() / 1000.0) as u64));
    let answer = api.handle(&Request { method, path, token, body }).await;
    reply(answer.status, &answer.body)
}
