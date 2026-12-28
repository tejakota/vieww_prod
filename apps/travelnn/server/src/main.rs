//! `travelnn-server`: HTTP in front of the API.
//!
//! ```sh
//! travelnn-server --qdrant http://127.0.0.1:6333 --site ../web/dist
//! ```
//!
//! | flag | env | |
//! |---|---|---|
//! | `--listen` | `TRAVELNN_LISTEN` | address to serve on (default `127.0.0.1:8787`) |
//! | `--qdrant` | `TRAVELNN_QDRANT` | Qdrant's REST address |
//! | `--qdrant-key` | `TRAVELNN_QDRANT_KEY` | its API key, if it has one |
//! | `--collection` | `TRAVELNN_COLLECTION` | the collection (default `travelnn`) |
//! | `--site` | `TRAVELNN_SITE` | a folder to serve the website from, beside the API |
//! | `--memory` | | keep everything in memory instead: for trying it out |
//! | | `TRAVELNN_SECRET` | 64 hex digits; random each start if unset |
//!
//! | `--cert`, `--key` | `TRAVELNN_CERT`, `TRAVELNN_KEY` | PEM files: answer https itself |
//!
//! Without a certificate this speaks plain HTTP, for a TLS-terminating
//! proxy in front: tokens and auth keys cross this connection, and although
//! neither is a password or opens a vault, neither should be read on the way.
//!
//! The same API runs as a Cloudflare Worker from `../worker`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tiny_http::{Header, Method, Response, Server};
use travelnn_server::api::{Api, Request};
use travelnn_server::store::{Memory, Qdrant, Store};

fn setting(args: &[String], flag: &str, env: &str) -> Option<String> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned()).or_else(|| std::env::var(env).ok())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("wasm") => "application/wasm",
        Some("ttf") => "font/ttf",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// A file of the site, if `path` names one inside `site`.
fn site_file(site: &Path, path: &str) -> Option<PathBuf> {
    let wanted = path.split('?').next().unwrap_or("").trim_start_matches('/');
    let wanted = if wanted.is_empty() { "index.html" } else { wanted };
    // Nothing that climbs out of the folder.
    if wanted.split('/').any(|part| part == ".." || part.starts_with('.')) {
        return None;
    }
    let file = site.join(wanted);
    file.is_file().then_some(file)
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap_or_else(|()| unreachable!())
}

/// Settings from a `.env` file beside where the server is started
/// (`NAME=value` lines; `#` starts a comment). What the environment already
/// says wins, so a deployment can override the file.
fn read_env_file() {
    let Ok(text) = std::fs::read_to_string(".env") else { return };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = line.split_once('=') {
            let (name, value) = (name.trim(), value.trim().trim_matches('"'));
            if std::env::var_os(name).is_none() {
                // Before any thread is started, so nothing else is reading.
                unsafe { std::env::set_var(name, value) };
            }
        }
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

fn main() {
    read_env_file();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let listen = setting(&args, "--listen", "TRAVELNN_LISTEN").unwrap_or_else(|| "127.0.0.1:8787".to_owned());
    let site = setting(&args, "--site", "TRAVELNN_SITE").map(PathBuf::from);
    let secret = std::env::var("TRAVELNN_SECRET")
        .ok()
        .and_then(|hex| (0..32).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect::<Option<Vec<u8>>>())
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
        .unwrap_or_else(travelnn_crypto::random);
    if args.iter().any(|a| a == "--memory") {
        eprintln!("keeping everything in memory: it is gone when this stops");
        serve(Api::new(Memory::default(), secret), &args, &listen, site);
    } else {
        let Some(base) = setting(&args, "--qdrant", "TRAVELNN_QDRANT") else {
            eprintln!("say where Qdrant is (--qdrant https://<cluster>.cloud.qdrant.io:6333 with TRAVELNN_QDRANT_KEY, or http://host:6333 for your own), or --memory to try it without");
            std::process::exit(2);
        };
        let collection = setting(&args, "--collection", "TRAVELNN_COLLECTION").unwrap_or_else(|| "travelnn".to_owned());
        let base = with_cloud_port(&base);
        match Qdrant::open(&base, &collection, setting(&args, "--qdrant-key", "TRAVELNN_QDRANT_KEY")) {
            Ok(store) => {
                eprintln!("keeping everything in Qdrant at {base}, collection {collection}");
                serve(Api::new(store, secret), &args, &listen, site);
            }
            Err(why) => {
                eprintln!("{why} (the key goes in --qdrant-key or TRAVELNN_QDRANT_KEY)");
                std::process::exit(1);
            }
        }
    }
}

/// Answer HTTP with `api` until stopped.
fn serve<S: Store + Send + Sync + 'static>(api: Api<S>, args: &[String], listen: &str, site: Option<PathBuf>) {
    let api = Arc::new(api);
    // With a certificate and its key (PEM files) the server answers https
    // itself; without, it answers http, for a proxy that does TLS in front.
    let cert = setting(args, "--cert", "TRAVELNN_CERT");
    let key = setting(args, "--key", "TRAVELNN_KEY");
    let opened = match (&cert, &key) {
        (Some(cert), Some(key)) => match (std::fs::read(cert), std::fs::read(key)) {
            (Ok(certificate), Ok(private_key)) => Server::https(listen, tiny_http::SslConfig { certificate, private_key }),
            (Err(why), _) | (_, Err(why)) => {
                eprintln!("could not read the certificate or its key: {why}");
                std::process::exit(2);
            }
        },
        (None, None) => Server::http(listen),
        _ => {
            eprintln!("--cert and --key go together");
            std::process::exit(2);
        }
    };
    let server = match opened {
        Ok(server) => Arc::new(server),
        Err(why) => {
            eprintln!("could not listen on {listen}: {why}");
            std::process::exit(1);
        }
    };
    eprintln!("travelnn-server on {}://{listen}", if cert.is_some() { "https" } else { "http" });

    let workers: Vec<_> = (0..8)
        .map(|_| {
            let (server, api, site) = (server.clone(), api.clone(), site.clone());
            std::thread::spawn(move || {
                for mut request in server.incoming_requests() {
                    let method = request.method().clone();
                    let url = request.url().to_owned();
                    // The API answers any origin: it is guarded by tokens, not cookies.
                    let cors = [
                        header("Access-Control-Allow-Origin", "*"),
                        header("Access-Control-Allow-Headers", "authorization, content-type"),
                        header("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS"),
                    ];
                    let Some(path) = url.strip_prefix("/v1") else {
                        // Not the API: the website, if there is one to serve.
                        let found = site.as_deref().and_then(|site| site_file(site, &url));
                        let _ = match found.and_then(|file| std::fs::read(&file).ok().map(|bytes| (file, bytes))) {
                            Some((file, bytes)) => request.respond(
                                Response::from_data(bytes)
                                    .with_header(header("Content-Type", content_type(&file)))
                                    .with_header(header("Cache-Control", "no-cache")),
                            ),
                            None => request.respond(Response::from_string("not found").with_status_code(404)),
                        };
                        continue;
                    };
                    if method == Method::Options {
                        let mut response = Response::empty(204);
                        for h in cors {
                            response.add_header(h);
                        }
                        let _ = request.respond(response);
                        continue;
                    }
                    let token = request
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("Authorization"))
                        .and_then(|h| h.value.as_str().strip_prefix("Bearer ").map(str::to_owned));
                    let mut body = String::new();
                    // A little more than the largest thing the API accepts.
                    let _ = request.as_reader().take(3 * 1024 * 1024).read_to_string(&mut body);
                    // The stores here never wait, so this runs straight through.
                    let answer = futures::executor::block_on(api.handle(&Request { method: method.as_str().to_owned(), path: path.to_owned(), token, body }));
                    let mut response = Response::from_string(answer.body)
                        .with_status_code(answer.status)
                        .with_header(header("Content-Type", "application/json"))
                        .with_header(header("Cache-Control", "no-store"));
                    for h in cors {
                        response.add_header(h);
                    }
                    let _ = request.respond(response);
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
}

#[cfg(test)]
mod tests {
    use super::with_cloud_port;

    #[test]
    fn a_cloud_address_gets_its_port() {
        assert_eq!(with_cloud_port("https://abc.us-east-1-1.aws.cloud.qdrant.io"), "https://abc.us-east-1-1.aws.cloud.qdrant.io:6333");
        assert_eq!(with_cloud_port("https://abc.eu.gcp.cloud.qdrant.io:6333/"), "https://abc.eu.gcp.cloud.qdrant.io:6333");
        assert_eq!(with_cloud_port("http://127.0.0.1:6333"), "http://127.0.0.1:6333");
        assert_eq!(with_cloud_port("http://qdrant.internal"), "http://qdrant.internal");
    }
}
