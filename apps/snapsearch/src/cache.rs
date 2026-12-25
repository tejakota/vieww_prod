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
}

impl VectorLog {
    /// Open (or start) the log in `dir`.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(FILE);
        if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
            let _ = fs::remove_file(&path);
        }
        let mut entries = HashMap::new();
        if let Ok(text) = fs::read_to_string(&path) {
            // `split_inclusive` so a final line with no newline — a torn
            // write — can be told apart and dropped.
            for line in text.split_inclusive('\n') {
                let Some(line) = line.strip_suffix('\n') else { continue };
                if let Some((key, value)) = line.split_once('\t') {
                    entries.insert(key.to_string(), value.to_string());
                }
            }
        }
        Self { path, entries: RefCell::new(entries), file: RefCell::new(None) }
    }

    fn append(&self, line: &str) -> Result<(), ServiceError> {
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
        self.append(&format!("{key}\t{value}\n"))?;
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
        assert!(after_all - after_one < 51 * (4096 + 16));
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
}
