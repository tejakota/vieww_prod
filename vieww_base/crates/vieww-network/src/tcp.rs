//! Real transports on `std::net` — no runtime, no external crate.
//!
//! * [`fetch`] speaks HTTP/1.1 over a `TcpStream`: request line, headers
//!   (`Host`, `Content-Length`, `Connection: close` added), body; the
//!   response's status line, headers and body by `Content-Length`,
//!   `Transfer-Encoding: chunked`, or read-to-close; redirects (301/302/
//!   303/307/308) followed up to a limit. [`TcpClient`] wraps it as an
//!   [`HttpClient`] whose [`Task`] runs on a worker thread.
//! * [`WebSocket`] is RFC 6455: the opening handshake (a random key, the
//!   `Sec-WebSocket-Accept` check by SHA-1 + base64 — both implemented
//!   here), masked client frames, 7/16/64-bit lengths, text/binary/ping/
//!   pong/close opcodes, fragmented messages reassembled, pings answered.
//!   [`WebSocket::accept`] is the server side, so two vieww programs can
//!   talk to each other (and the tests run without a third party).
//!
//! **TLS** is the `tls` feature: with it, `https` and `wss` URLs are
//! carried over rustls (TLS 1.2 and 1.3), the server's certificate checked
//! against its name and against [`Trust`] — Mozilla's roots by default, a
//! private authority's by [`Trust::with_pem`]. Without the feature an
//! `https`/`wss` URL is refused by name ([`NetError::Connection`] saying
//! which feature to turn on), so a build never falls back to plain text.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww_foundation::task::{FrameWaker, NoWaker, Task, Threads};

use crate::{HttpClient, HttpRequest, HttpResponse, Method, NetError, Scheme, Url};

fn conn_err(e: impl std::fmt::Display) -> NetError {
    NetError::Connection(e.to_string())
}

/// Whose certificates an `https`/`wss` connection accepts.
///
/// Cheap to clone and share. Without the `tls` feature it is an empty
/// token, so signatures are the same either way.
#[derive(Clone)]
pub struct Trust {
    #[cfg(feature = "tls")]
    config: Arc<rustls::ClientConfig>,
}

impl std::fmt::Debug for Trust {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Trust").finish_non_exhaustive()
    }
}

impl Default for Trust {
    fn default() -> Self {
        Self::web()
    }
}

impl Trust {
    /// The public web: Mozilla's root certificates, as browsers use.
    /// Built once and shared.
    #[must_use]
    pub fn web() -> Self {
        #[cfg(feature = "tls")]
        {
            static WEB: std::sync::OnceLock<Trust> = std::sync::OnceLock::new();
            WEB.get_or_init(|| Self::from_roots(web_roots())).clone()
        }
        #[cfg(not(feature = "tls"))]
        Self {}
    }

    /// The public web, and also the certificate authorities in `pem` (one
    /// or more `-----BEGIN CERTIFICATE-----` blocks): for a server whose
    /// certificate comes from a private authority.
    ///
    /// # Errors
    /// `pem` holds no certificate, or one that cannot be read; or the
    /// `tls` feature is off.
    pub fn with_pem(pem: &[u8]) -> Result<Self, NetError> {
        Self::adding(pem, true)
    }

    /// Only the certificate authorities in `pem`, and not the public web:
    /// for an app that talks to one server and wants nobody else's
    /// certificate to pass for it.
    ///
    /// # Errors
    /// As [`Trust::with_pem`].
    pub fn only_pem(pem: &[u8]) -> Result<Self, NetError> {
        Self::adding(pem, false)
    }

    #[cfg(feature = "tls")]
    fn adding(pem: &[u8], web: bool) -> Result<Self, NetError> {
        use rustls::pki_types::{pem::PemObject, CertificateDer};
        let mut roots = if web {
            web_roots()
        } else {
            rustls::RootCertStore::empty()
        };
        let mut added = 0;
        for cert in CertificateDer::pem_slice_iter(pem) {
            roots
                .add(cert.map_err(conn_err)?)
                .map_err(|e| NetError::Connection(format!("not a certificate authority: {e}")))?;
            added += 1;
        }
        if added == 0 {
            return Err(NetError::Connection("no certificate in the PEM".into()));
        }
        Ok(Self::from_roots(roots))
    }

    #[cfg(not(feature = "tls"))]
    fn adding(_: &[u8], _: bool) -> Result<Self, NetError> {
        Err(no_tls())
    }

    #[cfg(feature = "tls")]
    fn from_roots(roots: rustls::RootCertStore) -> Self {
        // The provider is named here, not taken from a process-wide default,
        // so this works whatever else in the program uses rustls.
        // `ring`, because it builds for Android and iOS with nothing but a C
        // compiler; rustls marks it deprecated only for lacking post-quantum
        // key exchange.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap_or_else(|_| unreachable!("ring supports rustls's default TLS versions"))
            .with_root_certificates(roots)
            .with_no_client_auth();
        Self {
            config: Arc::new(config),
        }
    }
}

#[cfg(feature = "tls")]
fn web_roots() -> rustls::RootCertStore {
    rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    }
}

#[cfg(not(feature = "tls"))]
fn no_tls() -> NetError {
    NetError::Connection(
        "TLS is not built in: turn on vieww's `tls` feature for https and wss".into(),
    )
}

/// A connection: plain, or under TLS.
enum Stream {
    Plain(TcpStream),
    #[cfg(feature = "tls")]
    Tls(Box<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>),
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Plain(_) => "Stream::Plain",
            #[cfg(feature = "tls")]
            Self::Tls(_) => "Stream::Tls",
        })
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            #[cfg(feature = "tls")]
            Self::Tls(s) => match s.read(buf) {
                // A server that hangs up without TLS's goodbye. With a
                // length or chunks the body is already known to be whole;
                // read-to-close responses are cut short here at worst, as
                // they are over plain TCP.
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(0),
                other => other,
            },
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            #[cfg(feature = "tls")]
            Self::Tls(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            #[cfg(feature = "tls")]
            Self::Tls(s) => s.flush(),
        }
    }
}

fn connect(url: &Url, timeout: Duration, trust: &Trust) -> Result<Stream, NetError> {
    #[cfg(not(feature = "tls"))]
    if url.scheme() == Scheme::Https {
        let _ = trust;
        return Err(no_tls());
    }
    let s = dial(url, timeout)?;
    #[cfg(feature = "tls")]
    if url.scheme() == Scheme::Https {
        let name = rustls::pki_types::ServerName::try_from(url.host().clone())
            .map_err(|_| NetError::Connection(format!("{} is not a server name", url.host())))?;
        let session =
            rustls::ClientConnection::new(trust.config.clone(), name).map_err(conn_err)?;
        let mut tls = rustls::StreamOwned::new(session, s);
        // Shake hands now, so a certificate that does not pass is reported
        // as that, here, and not as a failed write later.
        while tls.conn.is_handshaking() {
            tls.conn
                .complete_io(&mut tls.sock)
                .map_err(|e| NetError::Connection(format!("TLS with {}: {e}", url.host())))?;
        }
        return Ok(Stream::Tls(Box::new(tls)));
    }
    let _ = trust;
    Ok(Stream::Plain(s))
}

fn dial(url: &Url, timeout: Duration) -> Result<TcpStream, NetError> {
    let addresses = (url.host().as_str(), url.port())
        .to_socket_addrs()
        .map_err(conn_err)?;
    dial_any(url.host(), addresses, timeout)
}

fn dial_any(
    host: &str,
    addresses: impl Iterator<Item = SocketAddr>,
    timeout: Duration,
) -> Result<TcpStream, NetError> {
    // Every address the name has, in the resolver's order, until one answers.
    // `localhost` is often `::1` and then `127.0.0.1`, and a public name often
    // has an IPv6 address this network cannot reach; the first alone is not
    // enough. `timeout` covers all of them together.
    let deadline = Instant::now() + timeout;
    let mut refused = None;
    for addr in addresses {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match TcpStream::connect_timeout(&addr, left) {
            Ok(s) => {
                s.set_read_timeout(Some(timeout)).map_err(conn_err)?;
                s.set_write_timeout(Some(timeout)).map_err(conn_err)?;
                return Ok(s);
            }
            Err(e) => refused = Some(e),
        }
    }
    Err(refused.map_or_else(
        || NetError::Connection(format!("{host} did not resolve")),
        conn_err,
    ))
}

/// The largest response body or WebSocket message that is read, in bytes.
///
/// The sizes a server states are its own words. Without a limit, one that
/// names a huge length makes the program allocate it and abort.
pub const MAX_BODY: usize = 512 * 1024 * 1024;

/// The most bytes read for a response's status line and headers together.
const MAX_HEAD: u64 = 256 * 1024;

/// Read exactly `n` bytes onto the end of `into`, which may not pass
/// [`MAX_BODY`]. Memory grows with what arrives, not with what was promised.
fn read_sized(r: &mut impl Read, n: u64, into: &mut Vec<u8>) -> Result<(), NetError> {
    if n > (MAX_BODY - into.len().min(MAX_BODY)) as u64 {
        return Err(too_big());
    }
    let got = r.take(n).read_to_end(into).map_err(conn_err)?;
    if got as u64 == n {
        Ok(())
    } else {
        Err(NetError::Connection(format!(
            "the connection closed after {got} of {n} bytes"
        )))
    }
}

fn too_big() -> NetError {
    NetError::Connection(format!(
        "the message is larger than the {} MiB that is read",
        MAX_BODY / (1024 * 1024)
    ))
}

/// Refuse a request whose parts could end a header line early and write
/// headers, or a second request, of their own.
fn check_request(req: &HttpRequest) -> Result<(), NetError> {
    let breaks = |s: &str| s.contains(['\r', '\n', '\0']);
    check_target(&req.url)?;
    for (k, v) in &req.headers {
        if k.is_empty() || breaks(v) || k.contains(|c: char| c == ':' || c <= ' ' || c == '\x7f') {
            return Err(NetError::Connection(format!(
                "the header {k:?} is not one that can be sent"
            )));
        }
    }
    Ok(())
}

fn check_target(url: &Url) -> Result<(), NetError> {
    if url.host().contains(|c: char| c <= ' ' || c == '\x7f')
        || target(url).contains(|c: char| c <= ' ' || c == '\x7f')
    {
        return Err(NetError::NotAUrl(
            "it has a space or a control character in it (percent-encode it)".into(),
        ));
    }
    Ok(())
}

/// Where a redirect from `from` to `location` leads.
fn redirected(from: &Url, location: &str) -> Result<Url, NetError> {
    // What follows `#` is the reader's own and is never sent.
    let location = location.split('#').next().unwrap_or("");
    let origin = format!(
        "{}://{}:{}",
        from.scheme().as_str(),
        from.host(),
        from.port()
    );
    let next = if location.starts_with("http://") || location.starts_with("https://") {
        Url::parse(location)?
    } else if location.starts_with("//") {
        Url::parse(&format!("{}:{location}", from.scheme().as_str()))?
    } else if location.starts_with('/') {
        Url::parse(&format!("{origin}{location}"))?
    } else if location.is_empty() {
        from.clone()
    } else if location.starts_with('?') {
        Url::parse(&format!("{origin}{}{location}", from.path()))?
    } else {
        // Beside the page that sent us: its path up to the last `/`.
        let folder = from.path().rsplit_once('/').map_or("", |(f, _)| f);
        Url::parse(&format!("{origin}{folder}/{location}"))?
    };
    if from.scheme() == Scheme::Https && next.scheme() == Scheme::Http {
        return Err(NetError::Connection(format!(
            "{} redirected from https to http, which is not followed",
            from.host()
        )));
    }
    Ok(next)
}

/// Whether two URLs are one origin: scheme, host and port.
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port() == b.port()
}

fn target(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().clone(),
    }
}

fn read_headers(r: &mut impl BufRead) -> Result<(String, Vec<(String, String)>), NetError> {
    let r = &mut r.take(MAX_HEAD);
    let mut status = String::new();
    r.read_line(&mut status).map_err(conn_err)?;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).map_err(conn_err)? == 0 {
            if r.limit() == 0 {
                return Err(NetError::Connection(
                    "the response's headers do not end".into(),
                ));
            }
            break;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    Ok((status.trim_end().to_owned(), headers))
}

fn header<'a>(h: &'a [(String, String)], name: &str) -> Option<&'a str> {
    h.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// Send `req` and read the whole response (blocking), following up to
/// `redirects` redirects.
///
/// A redirect to another origin is followed without the request's
/// `Authorization`, `Cookie` and `Proxy-Authorization` headers, which were
/// meant for the first one; a redirect from `https` to `http` is refused.
///
/// # Errors
/// A connection failure, `https` without the `tls` feature, a certificate
/// the public web does not vouch for, a header or URL with a line break in
/// it, a malformed response, or one larger than [`MAX_BODY`].
pub fn fetch(
    req: &HttpRequest,
    timeout: Duration,
    redirects: u32,
) -> Result<HttpResponse, NetError> {
    fetch_trusting(req, timeout, redirects, &Trust::web())
}

/// [`fetch`], accepting the certificates `trust` vouches for.
///
/// # Errors
/// As [`fetch`].
pub fn fetch_trusting(
    req: &HttpRequest,
    timeout: Duration,
    redirects: u32,
    trust: &Trust,
) -> Result<HttpResponse, NetError> {
    let mut req = req.clone();
    for _ in 0..=redirects {
        check_request(&req)?;
        let mut w = connect(&req.url, timeout, trust)?;
        let host = if req.url.port() == req.url.scheme().default_port() {
            req.url.host().clone()
        } else {
            format!("{}:{}", req.url.host(), req.url.port())
        };
        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {host}\r\n",
            req.method,
            target(&req.url)
        );
        for (k, v) in &req.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        if !req.body.is_empty() || matches!(req.method, Method::Post | Method::Put | Method::Patch)
        {
            head.push_str(&format!("Content-Length: {}\r\n", req.body.len()));
        }
        head.push_str("Connection: close\r\n");
        // The app's own name where it gave one (some servers ask for it).
        if !req
            .headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        {
            head.push_str("User-Agent: vieww\r\n");
        }
        head.push_str("\r\n");
        w.write_all(head.as_bytes()).map_err(conn_err)?;
        w.write_all(&req.body).map_err(conn_err)?;
        w.flush().map_err(conn_err)?;
        let mut r = BufReader::new(w);
        let (status_line, headers) = read_headers(&mut r)?;
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .ok_or_else(|| NetError::Connection(format!("bad status line: {status_line:?}")))?;
        let mut body = Vec::new();
        if req.method != Method::Head
            && !(100..200).contains(&status)
            && status != 204
            && status != 304
        {
            if header(&headers, "transfer-encoding")
                .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
            {
                loop {
                    let mut size = String::new();
                    (&mut r)
                        .take(MAX_HEAD)
                        .read_line(&mut size)
                        .map_err(conn_err)?;
                    let size = size.trim().split(';').next().unwrap_or("").trim();
                    let n = u64::from_str_radix(size, 16)
                        .map_err(|_| NetError::Connection("bad chunk size".into()))?;
                    if n == 0 {
                        let mut trailer = String::new();
                        let mut trailers = (&mut r).take(MAX_HEAD);
                        while trailers.read_line(&mut trailer).map_err(conn_err)? > 2 {
                            trailer.clear();
                        }
                        break;
                    }
                    read_sized(&mut r, n, &mut body)?;
                    let mut crlf = [0; 2];
                    r.read_exact(&mut crlf).map_err(conn_err)?;
                }
            } else if let Some(n) =
                header(&headers, "content-length").and_then(|v| v.parse::<u64>().ok())
            {
                read_sized(&mut r, n, &mut body)?;
            } else {
                (&mut r)
                    .take(MAX_BODY as u64 + 1)
                    .read_to_end(&mut body)
                    .map_err(conn_err)?;
                if body.len() > MAX_BODY {
                    return Err(too_big());
                }
            }
        }
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc) = header(&headers, "location") {
                let next = redirected(&req.url, loc)?;
                if !same_origin(&req.url, &next) {
                    req.headers.retain(|(k, _)| {
                        !["authorization", "cookie", "proxy-authorization"]
                            .iter()
                            .any(|secret| k.eq_ignore_ascii_case(secret))
                    });
                }
                req.url = next;
                if status == 303 {
                    req.method = Method::Get;
                    req.body.clear();
                }
                continue;
            }
        }
        return Ok(HttpResponse {
            status,
            headers,
            body,
        });
    }
    Err(NetError::Connection("too many redirects".into()))
}

/// An [`HttpClient`] over [`fetch`], each request on a worker thread.
#[derive(Clone)]
pub struct TcpClient {
    pub timeout: Duration,
    pub redirects: u32,
    waker: Arc<dyn FrameWaker>,
    trust: Trust,
}

impl std::fmt::Debug for TcpClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl Default for TcpClient {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
            redirects: 5,
            waker: Arc::new(NoWaker),
            trust: Trust::web(),
        }
    }
}

impl TcpClient {
    /// Wake frames through `waker` when responses land.
    #[must_use]
    pub fn with_waker(mut self, waker: Arc<dyn FrameWaker>) -> Self {
        self.waker = waker;
        self
    }

    /// Accept the certificates `trust` vouches for, in place of the public
    /// web's.
    #[must_use]
    pub fn with_trust(mut self, trust: Trust) -> Self {
        self.trust = trust;
        self
    }
}

impl HttpClient for TcpClient {
    fn send(&self, request: HttpRequest) -> Task<HttpResponse, NetError> {
        let (t, n, trust) = (self.timeout, self.redirects, self.trust.clone());
        Task::spawn(&Threads, self.waker.clone(), move || {
            fetch_trusting(&request, t, n, &trust)
        })
    }
}

// ───────────────────────────── WebSocket ─────────────────────────────

/// SHA-1 (FIPS 180-4). Used only for the WebSocket handshake.
#[must_use]
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend(bits.to_be_bytes());
    for block in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

/// Standard base64 with padding.
#[must_use]
pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for (k, shift) in [18, 12, 6, 0].iter().enumerate() {
            if k <= c.len() {
                s.push(A[((n >> shift) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// A number nobody outside this process can guess: the standard library's
/// hasher keys, which the operating system's random numbers seed.
fn unpredictable() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

fn accept_key(key: &str) -> String {
    base64(&sha1(format!("{key}{GUID}").as_bytes()))
}

/// A message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    /// Close with a status code and reason.
    Close(u16, String),
}

/// An open WebSocket.
#[derive(Debug)]
pub struct WebSocket {
    stream: Stream,
    /// Clients mask what they send; servers do not.
    client: bool,
    rng: u64,
}

impl WebSocket {
    /// Connect to `ws://host:port/path` (or `wss://`, with the `tls`
    /// feature) and perform the opening handshake.
    ///
    /// # Errors
    /// Connection failures, `wss` without the `tls` feature, a non-101
    /// answer or a wrong accept key.
    pub fn connect(url: &str, timeout: Duration) -> Result<Self, NetError> {
        Self::connect_trusting(url, timeout, &Trust::web())
    }

    /// [`WebSocket::connect`], accepting the certificates `trust` vouches
    /// for.
    ///
    /// # Errors
    /// As [`WebSocket::connect`].
    pub fn connect_trusting(url: &str, timeout: Duration, trust: &Trust) -> Result<Self, NetError> {
        let http = url
            .replacen("ws://", "http://", 1)
            .replacen("wss://", "https://", 1);
        let u = Url::parse(&http)?;
        check_target(&u)?;
        let mut s = connect(&u, timeout, trust)?;
        let mut rng = unpredictable() | 1;
        let mut key = [0u8; 16];
        for b in &mut key {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            *b = rng as u8;
        }
        let key = base64(&key);
        let req = format!(
            "GET {} HTTP/1.1\r\nHost: {}:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n",
            target(&u),
            u.host(),
            u.port()
        );
        s.write_all(req.as_bytes()).map_err(conn_err)?;
        s.flush().map_err(conn_err)?;
        // A byte at a time: nothing past the handshake's blank line may be
        // taken, for what follows it is the first frame.
        let (status, headers) = read_headers(&mut BufReader::with_capacity(1, &mut s))?;
        if !status.contains(" 101") {
            return Err(NetError::Connection(format!("handshake refused: {status}")));
        }
        if header(&headers, "sec-websocket-accept") != Some(accept_key(&key).as_str()) {
            return Err(NetError::Connection("Sec-WebSocket-Accept mismatch".into()));
        }
        Ok(Self {
            stream: s,
            client: true,
            rng,
        })
    }

    /// Server side: read a client's handshake from `stream` and answer 101.
    ///
    /// # Errors
    /// A request that is not a WebSocket upgrade.
    pub fn accept(stream: TcpStream) -> Result<Self, NetError> {
        let mut r = BufReader::new(stream.try_clone().map_err(conn_err)?);
        let (_, headers) = read_headers(&mut r)?;
        let key = header(&headers, "sec-websocket-key")
            .ok_or_else(|| NetError::Connection("not a WebSocket upgrade".into()))?
            .to_owned();
        let mut s = stream;
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            accept_key(&key)
        );
        s.write_all(resp.as_bytes()).map_err(conn_err)?;
        Ok(Self {
            stream: Stream::Plain(s),
            client: false,
            rng: 0x9E37_79B9,
        })
    }

    /// The next masking key. Each is hashed under a key of its own that the
    /// system's random numbers seed, so the ones a server has already seen do
    /// not give away the next (RFC 6455 §5.3).
    fn mask(&mut self) -> [u8; 4] {
        self.rng = self.rng.wrapping_add(unpredictable());
        #[allow(clippy::cast_possible_truncation)]
        (self.rng as u32).to_be_bytes()
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), NetError> {
        let mut f = vec![0x80 | opcode];
        let mask_bit = if self.client { 0x80 } else { 0 };
        let n = payload.len();
        if n < 126 {
            #[allow(clippy::cast_possible_truncation)]
            f.push(mask_bit | n as u8);
        } else if n <= 0xFFFF {
            f.push(mask_bit | 126);
            #[allow(clippy::cast_possible_truncation)]
            f.extend((n as u16).to_be_bytes());
        } else {
            f.push(mask_bit | 127);
            f.extend((n as u64).to_be_bytes());
        }
        if self.client {
            let mask = self.mask();
            f.extend(mask);
            f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        } else {
            f.extend(payload);
        }
        self.stream.write_all(&f).map_err(conn_err)?;
        self.stream.flush().map_err(conn_err)
    }

    /// Send a message.
    ///
    /// # Errors
    /// The socket failed.
    pub fn send(&mut self, m: &Message) -> Result<(), NetError> {
        match m {
            Message::Text(t) => self.write_frame(0x1, t.as_bytes()),
            Message::Binary(b) => self.write_frame(0x2, b),
            Message::Close(code, why) => {
                let mut p = code.to_be_bytes().to_vec();
                p.extend(why.as_bytes());
                self.write_frame(0x8, &p)
            }
        }
    }

    fn read_frame(&mut self) -> Result<(bool, u8, Vec<u8>), NetError> {
        let mut h = [0u8; 2];
        self.stream.read_exact(&mut h).map_err(conn_err)?;
        let (fin, op, masked) = (h[0] & 0x80 != 0, h[0] & 0x0F, h[1] & 0x80 != 0);
        let mut n = u64::from(h[1] & 0x7F);
        if n == 126 {
            let mut b = [0u8; 2];
            self.stream.read_exact(&mut b).map_err(conn_err)?;
            n = u64::from(u16::from_be_bytes(b));
        } else if n == 127 {
            let mut b = [0u8; 8];
            self.stream.read_exact(&mut b).map_err(conn_err)?;
            n = u64::from_be_bytes(b);
        }
        let mut mask = [0u8; 4];
        if masked {
            self.stream.read_exact(&mut mask).map_err(conn_err)?;
        }
        let mut p = Vec::new();
        read_sized(&mut self.stream, n, &mut p)?;
        if masked {
            for (i, b) in p.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
        }
        Ok((fin, op, p))
    }

    /// Receive the next message (answering pings, reassembling fragments).
    ///
    /// # Errors
    /// The socket failed or a text message was not UTF-8.
    pub fn recv(&mut self) -> Result<Message, NetError> {
        let mut buf = Vec::new();
        let mut kind = 0u8;
        loop {
            let (fin, op, p) = self.read_frame()?;
            match op {
                0x9 => {
                    self.write_frame(0xA, &p)?;
                    continue;
                }
                0xA => continue,
                0x8 => {
                    let code = if p.len() >= 2 {
                        u16::from_be_bytes([p[0], p[1]])
                    } else {
                        1005
                    };
                    let why = String::from_utf8_lossy(p.get(2..).unwrap_or(&[])).into_owned();
                    let _ = self.write_frame(0x8, &p);
                    return Ok(Message::Close(code, why));
                }
                0x0 => {
                    if buf.len() + p.len() > MAX_BODY {
                        return Err(too_big());
                    }
                    buf.extend(p);
                }
                _ => {
                    kind = op;
                    buf = p;
                }
            }
            if fin {
                return Ok(if kind == 0x1 {
                    Message::Text(
                        String::from_utf8(buf)
                            .map_err(|_| NetError::Connection("text frame is not UTF-8".into()))?,
                    )
                } else {
                    Message::Binary(buf)
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn sha1_and_base64_match_the_rfc_vectors() {
        let hex = |b: [u8; 20]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        assert_eq!(
            hex(sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        // RFC 6455 §1.3's worked example.
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(
            hex(sha1(&[b'a'; 100])),
            "7f9000257a4918d7072655ea468540cdcbd42e0c",
            "two blocks"
        );
    }

    fn serve(reply: &'static str) -> u16 {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().take(2) {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let (line, headers) = read_headers(&mut r).unwrap();
                let n: usize = header(&headers, "content-length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; n];
                r.read_exact(&mut body).unwrap();
                if line.starts_with("GET /old") {
                    s.write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /new\r\nContent-Length: 0\r\n\r\n",
                    )
                    .unwrap();
                } else {
                    let msg = format!("{reply}|{line}|{}", String::from_utf8_lossy(&body));
                    let chunked = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX-T: y\r\n\r\n{:x}\r\n{msg}\r\n0\r\n\r\n", msg.len());
                    s.write_all(chunked.as_bytes()).unwrap();
                }
            }
        });
        port
    }

    #[test]
    fn http_over_tcp_with_chunked_body_and_redirect() {
        let port = serve("hello");
        let url = Url::parse(&format!("http://127.0.0.1:{port}/old?x=1")).unwrap();
        let r = fetch(&HttpRequest::get(url), Duration::from_secs(5), 3).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.header_value("x-t"), Some("y"));
        let body = String::from_utf8(r.body).unwrap();
        assert!(body.starts_with("hello|GET /new HTTP/1.1|"), "{body}");
    }

    #[test]
    fn the_client_runs_on_a_task() {
        let port = serve("posted");
        let url = Url::parse(&format!("http://127.0.0.1:{port}/p")).unwrap();
        let mut t = TcpClient::default().send(HttpRequest::post(url, b"payload".to_vec()));
        for _ in 0..500 {
            if t.poll() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let r = t.value().ready().expect("answered");
        assert!(String::from_utf8_lossy(&r.body).ends_with("|payload"));
    }

    #[cfg(not(feature = "tls"))]
    #[test]
    fn https_is_refused_by_name() {
        let e = fetch(
            &HttpRequest::get(Url::parse("https://example.test/").unwrap()),
            Duration::from_secs(1),
            0,
        )
        .unwrap_err();
        assert!(e.to_string().contains("TLS"));
    }

    #[test]
    fn websocket_echo_round_trip() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut ws = WebSocket::accept(s).unwrap();
            loop {
                match ws.recv().unwrap() {
                    Message::Close(..) => break,
                    m => ws.send(&m).unwrap(),
                }
            }
        });
        let mut ws = WebSocket::connect(
            &format!("ws://127.0.0.1:{port}/echo"),
            Duration::from_secs(5),
        )
        .unwrap();
        ws.send(&Message::Text("héllo".into())).unwrap();
        assert_eq!(ws.recv().unwrap(), Message::Text("héllo".into()));
        let big = vec![7u8; 70_000];
        ws.send(&Message::Binary(big.clone())).unwrap();
        assert_eq!(
            ws.recv().unwrap(),
            Message::Binary(big),
            "64-bit length path"
        );
        ws.send(&Message::Close(1000, "bye".into())).unwrap();
        assert_eq!(ws.recv().unwrap(), Message::Close(1000, "bye".into()));
    }

    /// Answers each connection with the next of `replies`, sending back what
    /// it was asked on the channel.
    fn script(replies: Vec<String>) -> (u16, std::sync::mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (s, reply) in l.incoming().zip(replies) {
                let mut s = s.unwrap();
                let (line, headers) =
                    read_headers(&mut BufReader::new(s.try_clone().unwrap())).unwrap();
                let _ = tx.send(format!("{line} {headers:?}"));
                let _ = s.write_all(reply.as_bytes());
            }
        });
        (port, rx)
    }

    fn get(port: u16, path: &str) -> HttpRequest {
        HttpRequest::get(Url::parse(&format!("http://127.0.0.1:{port}{path}")).unwrap())
    }

    const SOON: Duration = Duration::from_secs(5);

    #[test]
    fn a_name_with_an_address_nobody_answers_on_still_connects() {
        // As `localhost` is on many machines: `::1` first, with nothing there.
        let closed = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap()
        };
        let open = TcpListener::bind("127.0.0.1:0").unwrap();
        let there = open.local_addr().unwrap();
        let s = dial_any("two.test", [closed, there].into_iter(), SOON).unwrap();
        assert_eq!(s.peer_addr().unwrap(), there);

        let refused = dial_any("one.test", [closed].into_iter(), SOON).unwrap_err();
        assert!(!refused.to_string().contains("resolve"), "{refused}");
        let nowhere = dial_any("none.test", std::iter::empty(), SOON).unwrap_err();
        assert!(nowhere.to_string().contains("did not resolve"), "{nowhere}");
    }

    #[test]
    fn a_length_the_server_made_up_is_refused_not_allocated() {
        for head in [
            "HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551615\r\n\r\n",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\n",
        ] {
            let (port, _rx) = script(vec![head.into()]);
            let e = fetch(&get(port, "/"), SOON, 0).unwrap_err();
            assert!(e.to_string().contains("larger than"), "{e}");
        }
        // One within the limit that then sends less is a short read.
        let (port, _rx) = script(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc".into()
        ]);
        let e = fetch(&get(port, "/"), SOON, 0).unwrap_err();
        assert!(e.to_string().contains("3 of 9"), "{e}");
    }

    #[test]
    fn a_redirect_elsewhere_does_not_take_the_credentials() {
        let ok = || "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n".to_owned();
        let (other, seen_there) = script(vec![ok()]);
        let (port, seen_here) = script(vec![
            "HTTP/1.1 302 Found\r\nLocation: /same\r\nContent-Length: 0\r\n\r\n".into(),
            format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{other}/\r\nContent-Length: 0\r\n\r\n"),
        ]);
        let req = get(port, "/a")
            .header("Authorization", "Bearer hidden")
            .header("Accept", "text/plain");
        assert_eq!(fetch(&req, SOON, 3).unwrap().status, 200);
        assert!(seen_here.recv().unwrap().contains("hidden"));
        assert!(seen_here.recv().unwrap().contains("hidden"), "same origin");
        let there = seen_there.recv().unwrap();
        assert!(!there.contains("hidden"), "{there}");
        assert!(there.contains("text/plain"), "{there}");
    }

    #[test]
    fn redirects_resolve_as_a_browser_would() {
        let from = Url::parse("https://a.test/x/y?q=1").unwrap();
        let to = |l: &str| {
            let u = redirected(&from, l).unwrap();
            format!("{}://{}{}", u.scheme().as_str(), u.host(), target(&u))
        };
        assert_eq!(to("/z#part"), "https://a.test/z");
        assert_eq!(to("z"), "https://a.test/x/z");
        assert_eq!(to("?p=2"), "https://a.test/x/y?p=2");
        assert_eq!(to("//b.test/k"), "https://b.test/k");
        assert_eq!(
            to("/go?u=http://c.test/"),
            "https://a.test/go?u=http://c.test/"
        );
        let e = redirected(&from, "http://a.test/").unwrap_err();
        assert!(e.to_string().contains("https to http"), "{e}");
    }

    #[test]
    fn a_request_cannot_smuggle_a_header() {
        let e = fetch(&get(1, "/").header("X", "a\r\nHost: evil.test"), SOON, 0).unwrap_err();
        assert!(e.to_string().contains("header"), "{e}");
        assert!(matches!(
            fetch(&get(1, "/a b"), SOON, 0),
            Err(NetError::NotAUrl(_))
        ));
    }

    /// A local HTTPS server with a certificate for `localhost` from a
    /// throwaway authority; answers `connections` requests. Returns its
    /// port and the authority's certificate as PEM.
    #[cfg(feature = "tls")]
    fn serve_tls(connections: usize, websocket: bool) -> (u16, String) {
        use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
        let mut authority = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        authority.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        let authority_key = rcgen::KeyPair::generate().unwrap();
        let authority = authority.self_signed(&authority_key).unwrap();
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .signed_by(&key, &authority, &authority_key)
            .unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(cert.der().to_vec())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )
            .unwrap();
        let config = Arc::new(config);
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().take(connections) {
                let session = rustls::ServerConnection::new(config.clone()).unwrap();
                let mut tls = rustls::StreamOwned::new(session, s.unwrap());
                // A client that refuses the certificate hangs up here.
                let Ok((line, headers)) = read_headers(&mut BufReader::with_capacity(1, &mut tls))
                else {
                    continue;
                };
                if websocket {
                    let key = header(&headers, "sec-websocket-key").unwrap();
                    let answer = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", accept_key(key));
                    tls.write_all(answer.as_bytes()).unwrap();
                    // One unmasked text frame, as a server sends.
                    tls.write_all(&[0x81, 5]).unwrap();
                    tls.write_all(b"hello").unwrap();
                    tls.flush().unwrap();
                    // Stay until the client has read it and gone.
                    let _ = tls.read(&mut [0; 64]);
                } else {
                    let n: usize = header(&headers, "content-length")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    let mut body = vec![0; n];
                    tls.read_exact(&mut body).unwrap();
                    let msg = format!("secure|{line}|{}", String::from_utf8_lossy(&body));
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{msg}",
                        msg.len()
                    );
                    tls.write_all(answer.as_bytes()).unwrap();
                    tls.conn.send_close_notify();
                    let _ = tls.flush();
                }
            }
        });
        (port, authority.pem())
    }

    #[cfg(feature = "tls")]
    #[test]
    fn https_round_trip_with_a_trusted_authority() {
        let (port, pem) = serve_tls(2, false);
        let trust = Trust::only_pem(pem.as_bytes()).unwrap();
        let url = Url::parse(&format!("https://localhost:{port}/v1/vault?x=1")).unwrap();
        let r = fetch_trusting(
            &HttpRequest::post(url.clone(), b"sealed".to_vec()),
            Duration::from_secs(5),
            0,
            &trust,
        )
        .unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(
            String::from_utf8(r.body).unwrap(),
            "secure|POST /v1/vault?x=1 HTTP/1.1|sealed"
        );

        // And through the client, on a task.
        let mut t = TcpClient::default()
            .with_trust(trust)
            .send(HttpRequest::get(url));
        for _ in 0..500 {
            if t.poll() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(t.value().ready().expect("answered").status, 200);
    }

    #[cfg(feature = "tls")]
    #[test]
    fn https_refuses_a_certificate_nobody_vouches_for() {
        // The same server, but the caller trusts only the public web.
        let (port, pem) = serve_tls(2, false);
        let url = Url::parse(&format!("https://localhost:{port}/")).unwrap();
        let e = fetch(&HttpRequest::get(url), Duration::from_secs(5), 0).unwrap_err();
        assert!(e.to_string().contains("TLS with localhost"), "{e}");

        // And a certificate for another name is refused though its authority
        // is trusted: 127.0.0.1 is not `localhost`.
        let trust = Trust::only_pem(pem.as_bytes()).unwrap();
        let url = Url::parse(&format!("https://127.0.0.1:{port}/")).unwrap();
        let e =
            fetch_trusting(&HttpRequest::get(url), Duration::from_secs(5), 0, &trust).unwrap_err();
        assert!(e.to_string().contains("TLS with 127.0.0.1"), "{e}");
    }

    #[cfg(feature = "tls")]
    #[test]
    fn trust_wants_a_real_certificate() {
        assert!(Trust::with_pem(b"not a certificate").is_err());
        assert!(Trust::only_pem(b"").is_err());
        let _ = Trust::web();
    }

    #[cfg(feature = "tls")]
    #[test]
    fn wss_handshake_and_a_frame() {
        let (port, pem) = serve_tls(1, true);
        let trust = Trust::only_pem(pem.as_bytes()).unwrap();
        let mut ws = WebSocket::connect_trusting(
            &format!("wss://localhost:{port}/live"),
            Duration::from_secs(5),
            &trust,
        )
        .unwrap();
        assert_eq!(ws.recv().unwrap(), Message::Text("hello".into()));
    }
}
