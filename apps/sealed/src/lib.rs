//! What an app keeps about a person, encrypted before it is written anywhere.
//!
//! The apps in this folder that learn something about the person holding the
//! phone — U's decisions and persona, twin's memory — kept it as plain JSON
//! in the app's private directory. This crate is what they keep it through
//! instead:
//!
//! * a [`Key`], made on the device the first time it is needed and never
//!   sent anywhere;
//! * [`Key::seal`] and [`Key::open`], AES-256-GCM with a fresh nonce for
//!   every sealing and the record's own name bound in, so one record cannot
//!   be put in another's place;
//! * [`write`] and [`read`], a file that is only ever ciphertext on disk —
//!   and that still reads a file written before this crate existed, once, on
//!   the way to replacing it;
//! * a [`Record`], the shape handed to a database: an opaque owner, a kind,
//!   a name and the sealed bytes. A database that holds records holds
//!   nothing it can read.
//!
//! # What this protects, and what it does not
//!
//! **Anything that leaves the device is ciphertext**, and the key does not
//! leave with it: a database, a backup or a server operator sees which
//! opaque owner has how many records of what size, and when — and nothing
//! of what they say.
//!
//! **On the device, the key is a file beside the data** (readable only by the
//! app, mode 0600). That stops a copied data file from being read without
//! the key file; it does not stop someone who has the whole of the app's
//! private directory, who has both. Keeping the key in the phone's hardware
//! keystore would; that is a platform bridge this crate does not have yet.
//!
//! **Plaintext exists in memory while the app uses it** — while a decision is
//! being assessed, a memory recalled. That is the only place it exists.
//!
//! A person who loses the device loses the key, and with it everything
//! sealed under it, unless they kept the [`Key::recovery_code`].
//!
//! The primitives are RustCrypto's. This has not had an independent security
//! review, and should have one before it protects anything that matters.

use std::fmt;
use std::io;
use std::path::Path;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine as _;
use hkdf::Hkdf;
use rand_core::{OsRng, RngCore};
use sha2::Sha256;

/// What a sealed blob starts with: the format, and its version.
const MAGIC: &[u8; 4] = b"SLD1";
/// The name of the key's file in an app's private directory.
pub const KEY_FILE: &str = "sealed.key";

/// What can go wrong.
#[derive(Debug)]
pub enum Error {
    /// The bytes are not something this key sealed under this name: a wrong
    /// key, a wrong name, or a single changed bit.
    Tampered,
    /// A recovery code that is not one.
    BadCode,
    /// The file system refused.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tampered => f.write_str("the data was not sealed by this key under this name"),
            Self::BadCode => f.write_str("that is not a recovery code"),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// A 256-bit key. Never printed: its `Debug` says only that it is one.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; 32]);

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    /// A new key from the system's random source.
    #[must_use]
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        Self(bytes)
    }

    /// The key kept in `dir`, made there if this is the first time.
    ///
    /// # Errors
    /// The directory cannot be made or the file cannot be read or written.
    /// A key file of the wrong length is refused, not replaced: replacing it
    /// would make everything sealed under the old one unreadable for good.
    pub fn load_or_create(dir: &Path) -> Result<Self, Error> {
        let path = dir.join(KEY_FILE);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let bytes: [u8; 32] = bytes.try_into().map_err(|_| {
                    Error::Io(io::Error::new(io::ErrorKind::InvalidData, "the key file is not a key"))
                })?;
                Ok(Self(bytes))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                std::fs::create_dir_all(dir)?;
                let key = Self::generate();
                write_private(&path, &key.0)?;
                Ok(key)
            }
            Err(error) => Err(error.into()),
        }
    }

    /// A key for one purpose, derived from this one: knowing it says nothing
    /// about this key or about a key derived under another label.
    #[must_use]
    pub fn derive(&self, label: &str) -> Self {
        let mut out = [0u8; 32];
        Hkdf::<Sha256>::new(None, &self.0)
            .expand(label.as_bytes(), &mut out)
            .expect("32 bytes is a valid HKDF-SHA-256 output length");
        Self(out)
    }

    /// Who this key's records belong to, as a database may know it: 32 hex
    /// digits that are the same on every launch, say nothing about the
    /// person, and cannot be turned back into the key.
    #[must_use]
    pub fn owner(&self) -> String {
        self.derive("sealed/owner/1").0[..16].iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// The key as words a person can keep somewhere safe, to read their data
    /// on another device. Whoever has this has the key.
    #[must_use]
    pub fn recovery_code(&self) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(self.0)
    }

    /// The key a [`recovery_code`](Self::recovery_code) was made from.
    ///
    /// # Errors
    /// [`Error::BadCode`] for anything else.
    pub fn from_recovery_code(code: &str) -> Result<Self, Error> {
        let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(code.trim())
            .map_err(|_| Error::BadCode)?;
        Ok(Self(bytes.try_into().map_err(|_| Error::BadCode)?))
    }

    /// Encrypt `plain`, bound to `name`: what is sealed as one record does
    /// not open as another. A fresh random nonce every time, so sealing the
    /// same thing twice gives two different results.
    #[must_use]
    pub fn seal(&self, name: &str, plain: &[u8]) -> Vec<u8> {
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let sealed = Aes256Gcm::new((&self.0).into())
            .encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: name.as_bytes() })
            .expect("AES-256-GCM with a 12-byte nonce does not fail to encrypt");
        let mut out = Vec::with_capacity(MAGIC.len() + nonce.len() + sealed.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        out
    }

    /// Decrypt what [`seal`](Self::seal) made under the same `name`.
    ///
    /// # Errors
    /// [`Error::Tampered`] if the key, the name or a single bit is wrong.
    pub fn open(&self, name: &str, sealed: &[u8]) -> Result<Vec<u8>, Error> {
        if !is_sealed(sealed) || sealed.len() < MAGIC.len() + 12 + 16 {
            return Err(Error::Tampered);
        }
        let (nonce, body) = sealed[MAGIC.len()..].split_at(12);
        Aes256Gcm::new((&self.0).into())
            .decrypt(Nonce::from_slice(nonce), Payload { msg: body, aad: name.as_bytes() })
            .map_err(|_| Error::Tampered)
    }
}

/// Whether `bytes` is something [`Key::seal`] made, as opposed to a file from
/// before the app sealed anything.
#[must_use]
pub fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(MAGIC)
}

/// Write `plain` to `path`, sealed under `name`: written whole to a file
/// beside it and moved into place, so a crash leaves the old file or the new
/// one and never half of either.
///
/// # Errors
/// The file system refused.
pub fn write(key: &Key, path: &Path, name: &str, plain: &[u8]) -> Result<(), Error> {
    let partial = path.with_extension("partial");
    write_private(&partial, &key.seal(name, plain))?;
    std::fs::rename(&partial, path)?;
    Ok(())
}

/// Read what [`write`] wrote. A file that is not sealed — one this app wrote
/// before it sealed anything — is returned as it is, so the caller can read
/// it once and write it back sealed.
///
/// # Errors
/// The file cannot be read, or it is sealed and does not open.
pub fn read(key: &Key, path: &Path, name: &str) -> Result<Vec<u8>, Error> {
    let bytes = std::fs::read(path)?;
    if is_sealed(&bytes) {
        key.open(name, &bytes)
    } else {
        Ok(bytes)
    }
}

/// What a sealed line starts with, in a file that is appended to a line at a
/// time. No line an app wrote before it sealed anything starts with it.
const LINE: char = '~';

/// One line of an append-only file, sealed: a marker and base64, so the file
/// is still lines and can still be appended to, and no line can be read.
/// `name` says which file's lines these are.
#[must_use]
pub fn seal_line(key: &Key, name: &str, line: &str) -> String {
    let mut out = String::from(LINE);
    base64::engine::general_purpose::STANDARD_NO_PAD.encode_string(key.seal(name, line.as_bytes()), &mut out);
    out
}

/// Whether [`seal_line`] made this line.
#[must_use]
pub fn is_sealed_line(line: &str) -> bool {
    line.starts_with(LINE)
}

/// The line [`seal_line`] was given. A line that is not sealed — one written
/// before the file was — is returned as it is.
///
/// # Errors
/// [`Error::Tampered`] for a sealed line that does not open: another key,
/// another file's line, a changed character.
pub fn open_line(key: &Key, name: &str, line: &str) -> Result<String, Error> {
    let Some(body) = line.strip_prefix(LINE) else {
        return Ok(line.to_owned());
    };
    let sealed = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(body.trim_end())
        .map_err(|_| Error::Tampered)?;
    String::from_utf8(key.open(name, &sealed)?).map_err(|_| Error::Tampered)
}

/// Seal every line of the file at `path` that is not sealed yet, in place.
/// What an app calls once on a file from before it sealed anything; a file
/// that is already sealed, or is not there, is left alone. Returns how many
/// lines were sealed.
///
/// A last line with no newline after it is a write that was cut off; these
/// are append-only logs and every reader of one drops such a line, so it is
/// dropped here too and not sealed into something that looks whole.
///
/// # Errors
/// The file system refused.
pub fn seal_lines_in_place(key: &Key, path: &Path, name: &str) -> Result<usize, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let whole = || text.split_inclusive('\n').filter_map(|line| line.strip_suffix('\n'));
    let plain = whole().filter(|line| !line.trim().is_empty() && !is_sealed_line(line)).count();
    if plain == 0 {
        return Ok(0);
    }
    let mut out = String::with_capacity(text.len() * 2);
    for line in whole() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || is_sealed_line(line) {
            out.push_str(line);
        } else {
            out.push_str(&seal_line(key, name, line));
        }
        out.push('\n');
    }
    let partial = path.with_extension("partial");
    write_private(&partial, out.as_bytes())?;
    std::fs::rename(&partial, path)?;
    Ok(plain)
}

/// A file only its owner can read, where the platform has such a thing.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, bytes)
    }
}

/// What a database is handed: nothing it can read.
///
/// `owner` is [`Key::owner`], `kind` and `name` say which record this is
/// (and are bound into the sealing, as `kind/name`), `sealed` is the
/// ciphertext, in base64 so it can sit in a JSON payload. A vector database
/// stores this as a point's payload; the point needs no vector, and must not
/// be given one made from the plaintext — an embedding of what a person
/// wrote says a good deal about what they wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Whose it is, opaquely.
    pub owner: String,
    /// What sort of record: `"decision"`, `"persona"`, `"memory"`.
    pub kind: String,
    /// Which one.
    pub name: String,
    /// The sealed bytes, base64.
    pub sealed: String,
}

impl Record {
    /// Seal `plain` as the record `kind`/`name`.
    #[must_use]
    pub fn seal(key: &Key, kind: &str, name: &str, plain: &[u8]) -> Self {
        Self {
            owner: key.owner(),
            kind: kind.to_owned(),
            name: name.to_owned(),
            sealed: base64::engine::general_purpose::STANDARD.encode(key.seal(&format!("{kind}/{name}"), plain)),
        }
    }

    /// The plaintext, for the key that sealed it.
    ///
    /// # Errors
    /// [`Error::Tampered`] if anything about the record was changed — its
    /// kind and name included.
    pub fn open(&self, key: &Key) -> Result<Vec<u8>, Error> {
        let sealed = base64::engine::general_purpose::STANDARD
            .decode(&self.sealed)
            .map_err(|_| Error::Tampered)?;
        key.open(&format!("{}/{}", self.kind, self.name), &sealed)
    }
}

/// Somewhere records are kept that is not this device: a database behind a
/// server. Implemented by whatever an app is given to reach one; nothing in
/// this crate opens a connection.
pub trait Remote {
    /// What the other side said when it refused.
    type Failure: fmt::Debug;

    /// Keep `record`, replacing one of the same owner, kind and name.
    ///
    /// # Errors
    /// The other side could not be reached or refused.
    fn put(&self, record: &Record) -> Result<(), Self::Failure>;

    /// Every record of `owner`.
    ///
    /// # Errors
    /// The other side could not be reached or refused.
    fn all(&self, owner: &str) -> Result<Vec<Record>, Self::Failure>;

    /// Forget `owner`'s record `kind`/`name`.
    ///
    /// # Errors
    /// The other side could not be reached or refused.
    fn forget(&self, owner: &str, kind: &str, name: &str) -> Result<(), Self::Failure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sealed-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    #[test]
    fn what_is_sealed_opens_and_is_not_the_plaintext() {
        let key = Key::generate();
        let plain = b"I am thinking of leaving my job";
        let sealed = key.seal("decision/1", plain);
        assert!(is_sealed(&sealed));
        assert!(!sealed.windows(plain.len()).any(|window| window == plain));
        assert_eq!(key.open("decision/1", &sealed).expect("opens"), plain);
        // Twice is two different ciphertexts: a nonce is never used again.
        assert_ne!(sealed, key.seal("decision/1", plain));
    }

    #[test]
    fn a_wrong_key_a_wrong_name_or_one_changed_bit_does_not_open() {
        let key = Key::generate();
        let sealed = key.seal("decision/1", b"private");
        assert!(matches!(Key::generate().open("decision/1", &sealed), Err(Error::Tampered)));
        assert!(matches!(key.open("decision/2", &sealed), Err(Error::Tampered)));
        for at in [4, 16, sealed.len() - 1] {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert!(matches!(key.open("decision/1", &changed), Err(Error::Tampered)), "byte {at}");
        }
        assert!(matches!(key.open("decision/1", b"SLD1"), Err(Error::Tampered)));
        assert!(matches!(key.open("decision/1", b"{\"plain\":true}"), Err(Error::Tampered)));
    }

    #[test]
    fn the_key_is_made_once_and_is_the_same_on_the_next_launch() {
        let dir = scratch("key");
        let first = Key::load_or_create(&dir).expect("made");
        let again = Key::load_or_create(&dir).expect("read");
        assert_eq!(first, again);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.join(KEY_FILE)).expect("the file").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "only its owner may read the key");
        }
        // A damaged key file is refused, not replaced.
        std::fs::write(dir.join(KEY_FILE), b"short").expect("write");
        assert!(Key::load_or_create(&dir).is_err());
        assert_eq!(std::fs::read(dir.join(KEY_FILE)).expect("still there"), b"short");
    }

    #[test]
    fn a_file_is_ciphertext_on_disk_and_an_old_plain_one_is_still_read() {
        let dir = scratch("file");
        let key = Key::generate();
        let path = dir.join("life.json");
        // A file from before anything was sealed.
        std::fs::write(&path, b"{\"name\":\"Teja\"}").expect("write");
        assert_eq!(read(&key, &path, "life").expect("the old file"), b"{\"name\":\"Teja\"}");
        // Written back, it is sealed.
        write(&key, &path, "life", b"{\"name\":\"Teja\"}").expect("sealed");
        let on_disk = std::fs::read(&path).expect("read");
        assert!(is_sealed(&on_disk));
        assert!(!String::from_utf8_lossy(&on_disk).contains("Teja"));
        assert_eq!(read(&key, &path, "life").expect("opens"), b"{\"name\":\"Teja\"}");
        assert!(!path.with_extension("partial").exists());
        // Under another name, or another key, it does not.
        assert!(read(&key, &path, "other").is_err());
        assert!(read(&Key::generate(), &path, "life").is_err());
    }

    #[test]
    fn a_log_is_sealed_a_line_at_a_time_and_an_old_one_is_sealed_in_place() {
        let dir = scratch("lines");
        let key = Key::generate();
        let sealed = seal_line(&key, "events", "answer 19000 0 a");
        assert!(is_sealed_line(&sealed) && !sealed.contains("answer") && !sealed.contains('\n'));
        assert_eq!(open_line(&key, "events", &sealed).expect("opens"), "answer 19000 0 a");
        assert_eq!(open_line(&key, "events", "answer 19000 0 a").expect("an old line"), "answer 19000 0 a");
        assert!(open_line(&key, "decisions", &sealed).is_err());
        assert!(open_line(&Key::generate(), "events", &sealed).is_err());

        // A file from before: two plain lines, then one already sealed.
        let path = dir.join("events.log");
        std::fs::write(&path, format!("u-log 1\nname Teja Kota\n{sealed}\n")).expect("write");
        assert_eq!(seal_lines_in_place(&key, &path, "events").expect("sealed"), 2);
        let text = std::fs::read_to_string(&path).expect("read");
        assert!(!text.contains("Teja") && text.lines().all(is_sealed_line));
        let lines: Vec<String> = text.lines().map(|l| open_line(&key, "events", l).expect("opens")).collect();
        assert_eq!(lines, ["u-log 1", "name Teja Kota", "answer 19000 0 a"]);
        // Again, there is nothing left to do; a file that is not there is no error.
        assert_eq!(seal_lines_in_place(&key, &path, "events").expect("nothing"), 0);
        assert_eq!(seal_lines_in_place(&key, &dir.join("absent.log"), "events").expect("absent"), 0);
    }

    #[test]
    fn derived_keys_differ_and_the_owner_is_stable_and_opaque() {
        let key = Key::generate();
        assert_ne!(key.derive("a"), key.derive("b"));
        assert_ne!(key.derive("a"), key);
        assert_eq!(key.derive("a"), key.derive("a"));
        let owner = key.owner();
        assert_eq!(owner.len(), 32);
        assert_eq!(owner, key.owner());
        assert_ne!(owner, Key::generate().owner());
        assert!(!format!("{key:?}").contains(&owner));
    }

    #[test]
    fn a_recovery_code_is_the_key_and_nothing_else_is() {
        let key = Key::generate();
        let code = key.recovery_code();
        assert_eq!(Key::from_recovery_code(&format!("  {code}\n")).expect("the key"), key);
        assert!(matches!(Key::from_recovery_code("not a code"), Err(Error::BadCode)));
        assert!(matches!(Key::from_recovery_code("c2hvcnQ"), Err(Error::BadCode)));
    }

    #[test]
    fn a_record_holds_nothing_readable_and_cannot_be_renamed() {
        let key = Key::generate();
        let record = Record::seal(&key, "decision", "42", b"move to the coast");
        assert_eq!(record.owner, key.owner());
        assert!(!format!("{record:?}").contains("coast"));
        assert_eq!(record.open(&key).expect("opens"), b"move to the coast");
        let mut renamed = record.clone();
        renamed.name = "43".to_owned();
        assert!(renamed.open(&key).is_err());
        let mut retyped = record;
        retyped.kind = "persona".to_owned();
        assert!(retyped.open(&key).is_err());
    }
}
