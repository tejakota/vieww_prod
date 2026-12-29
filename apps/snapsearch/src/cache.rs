//! Where embedding vectors are kept between launches.
//!
//! One vector per photo, written once and never changed — an append-only
//! log is exactly that shape. The framework's general key-value store
//! rewrites its whole file on every `set`, which is right for a handful of
//! settings and quadratic for a camera roll: two thousand photos would mean
//! two thousand rewrites of a file that ends up megabytes long, on the frame
//! thread. Here a new vector costs one short append.
//!
//! The file is `key<TAB>value` lines; a later line for the same key wins, a
//! torn last line (the app was killed mid-write) is ignored, and a log that
//! has grown far past what a library can use is started afresh.
//!
//! **Each line is sealed** under the device's key (`sealed`) before it is
//! written. A vector says what is in a photograph and its key says which
//! photograph, so neither is left readable; a log from before is sealed in
//! place when it is opened. A line that will not open (another device's, or
//! the key was lost) is skipped: the photo is simply embedded again.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use vieww::foundation::{ServiceError, Storage};

const FILE: &str = "vectors.log";

/// Past this the log holds mostly photos that no longer exist.
const MAX_BYTES: u64 = 96 * 1024 * 1024;

pub struct VectorLog {
    path: PathBuf,
    entries: RefCell<HashMap<String, String>>,
    file: RefCell<Option<File>>,
    /// `None` only where a key could neither be read nor made; then nothing
    /// is written to the disk at all and the vectors last as long as the run.
    key: Option<sealed::Key>,
}

/// What a line is sealed as.
const SEALED_AS: &str = "snapsearch/vectors";

impl VectorLog {
    /// Open (or start) the log in `dir`.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = fs::remove_file(&path);
        }
        let mut entries = HashMap::new();
        let key = sealed::Key::load_or_create(dir).ok();
        if let Some(key) = &key {
            let _ = sealed::seal_lines_in_place(key, &path, SEALED_AS);
        }
        if let (Some(key), Ok(text)) = (&key, fs::read_to_string(&path)) {
            // `split_inclusive` so a final line with no newline — a torn
            // write — can be told apart and dropped.
            for line in text.split_inclusive('\n') {
                let Some(line) = line.strip_suffix('\n') else { continue };
                let Ok(line) = sealed::open_line(key, SEALED_AS, line) else { continue };
                if let Some((name, value)) = line.split_once('\t') {
                    entries.insert(name.to_string(), value.to_string());
                }
            }
        }
        Self { path, entries: RefCell::new(entries), file: RefCell::new(None), key }
    }

    fn append(&self, line: &str) -> Result<(), ServiceError> {
        // No key, no file: a vector is never written where it can be read.
        let Some(key) = &self.key else { return Ok(()) };
        let line = format!("{}\n", sealed::seal_line(key, SEALED_AS, line));
        let mut slot = self.file.borrow_mut();
        if slot.is_none() {
            if let Some(dir) = self.path.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .map_err(|e| ServiceError::failed(format!("{}: {e}", self.path.display())))?;
            // If the last run was cut off mid-line, end that line so this
            // run's first entry does not get glued onto it.
            let torn = fs::read(&self.path).is_ok_and(|b| b.last().is_some_and(|c| *c != b'\n'));
            if torn {
                let _ = file.write_all(b"\n");
            }
            *slot = Some(file);
        }
        slot.as_mut()
            .map_or(Ok(()), |file| file.write_all(line.as_bytes()))
            .map_err(|e| ServiceError::failed(format!("{}: {e}", self.path.display())))
    }
}

impl Storage for VectorLog {
    fn get(&self, key: &str) -> Result<Option<String>, ServiceError> {
        Ok(self.entries.borrow().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), ServiceError> {
        if key.contains(['\t', '\n']) || value.contains(['\t', '\n']) {
            return Err(ServiceError::failed("a cache entry cannot contain a tab or a newline"));
        }
        self.append(&format!("{key}\t{value}"))?;
        self.entries.borrow_mut().insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), ServiceError> {
        self.entries.borrow_mut().remove(key);
        Ok(())
    }

    fn keys(&self) -> Result<Vec<String>, ServiceError> {
        Ok(self.entries.borrow().keys().cloned().collect())
    }

    fn clear(&self) -> Result<(), ServiceError> {
        self.entries.borrow_mut().clear();
        *self.file.borrow_mut() = None;
        let _ = fs::remove_file(&self.path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("snapsearch-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn what_one_run_writes_the_next_run_reads() {
        let dir = dir("roundtrip");
        let log = VectorLog::open(&dir);
        log.set("a", "1").unwrap();
        log.set("b", "2").unwrap();
        log.set("a", "3").unwrap();
        drop(log);
        let log = VectorLog::open(&dir);
        assert_eq!(log.get("a").unwrap().as_deref(), Some("3"), "the later line wins");
        assert_eq!(log.get("b").unwrap().as_deref(), Some("2"));
        assert_eq!(log.keys().unwrap().len(), 2);
    }

    /// The point of the type: a new entry costs its own length, not the
    /// file's.
    #[test]
    fn adding_an_entry_appends_and_does_not_rewrite() {
        let dir = dir("append");
        let log = VectorLog::open(&dir);
        let value = "f".repeat(4096);
        log.set("first", &value).unwrap();
        let after_one = fs::metadata(dir.join(FILE)).unwrap().len();
        for i in 0..50 {
            log.set(&format!("k{i}"), &value).unwrap();
        }
        let after_all = fs::metadata(dir.join(FILE)).unwrap().len();
        // A sealed line is the entry in base64 (four bytes for three) and a
        // few dozen bytes of nonce, tag and marker.
        assert!(after_all - after_one < 51 * (4096 * 4 / 3 + 96));
        assert!(after_all > 50 * 4096);
    }

    #[test]
    fn a_write_cut_off_mid_line_loses_only_that_line() {
        let dir = dir("torn");
        fs::write(dir.join(FILE), "good\t1\nhalf\t99").unwrap();
        let log = VectorLog::open(&dir);
        assert_eq!(log.get("good").unwrap().as_deref(), Some("1"));
        assert_eq!(log.get("half").unwrap(), None);
        log.set("next", "2").unwrap();
        drop(log);
        let log = VectorLog::open(&dir);
        assert_eq!(log.get("next").unwrap().as_deref(), Some("2"));
        assert_eq!(log.get("good").unwrap().as_deref(), Some("1"));
    }

    #[test]
    fn an_entry_that_would_break_the_format_is_refused() {
        let log = VectorLog::open(&dir("bad"));
        assert!(log.set("a\tb", "1").is_err());
        assert!(log.set("a", "1\n2").is_err());
    }

    #[test]
    fn nothing_about_a_photo_is_readable_in_the_log_and_an_old_log_is_sealed() {
        let dir = dir("sealed");
        fs::write(dir.join(FILE), "holiday/beach.jpg\t0.25,0.5\n").unwrap();
        let log = VectorLog::open(&dir);
        assert_eq!(log.get("holiday/beach.jpg").unwrap().as_deref(), Some("0.25,0.5"), "the old log is still read");
        log.set("family/anna.jpg", "0.75,0.125").unwrap();
        drop(log);
        let on_disk = fs::read_to_string(dir.join(FILE)).unwrap();
        for word in ["beach.jpg", "anna.jpg", "0.25", "0.75", "\t"] {
            assert!(!on_disk.contains(word), "{word:?} is readable in the log");
        }
        let log = VectorLog::open(&dir);
        assert_eq!(log.get("family/anna.jpg").unwrap().as_deref(), Some("0.75,0.125"));
        // Another device's key: the vectors are not read, and nothing fails.
        fs::remove_file(dir.join("sealed.key")).unwrap();
        assert_eq!(VectorLog::open(&dir).keys().unwrap().len(), 0);
    }
}
