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

/// What a thumbnail is sealed as.
const THUMB_SEALED_AS: &str = "snapsearch/thumb";

/// A JPEG that small a thumbnail is not told from its photo at.
const THUMB_QUALITY: u8 = 88;

/// The thumbnails of photos already read, kept between launches.
///
/// # Why
///
/// A vector was kept and a picture was not. So every launch read every
/// photo on the phone again: the whole file out of the library, decoded from
/// twelve or forty-eight megapixels down to a thumbnail, two thousand times,
/// to show a wall that had not changed. The header said INDEXING for as long
/// as that took, every time the app was opened.
///
/// Here a photo is read once. Its thumbnail is kept, sealed under the
/// device's key like its vector (it *is* the photograph, small), under a
/// name that says nothing and changes when the photo does. The next launch
/// opens a few kilobytes for it and never touches the original; only a photo
/// taken or edited since is read and indexed.
pub struct Thumbs {
    dir: PathBuf,
    key: Option<sealed::Key>,
    /// The names on disk, so asking whether one is kept is not a system call.
    kept: std::sync::Mutex<std::collections::HashSet<String>>,
}

impl std::fmt::Debug for Thumbs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Thumbs").field("dir", &self.dir).finish_non_exhaustive()
    }
}

impl Thumbs {
    /// The thumbnails kept under `dir` (in its `thumbs` folder).
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let key = sealed::Key::load_or_create(dir).ok();
        let dir = dir.join("thumbs");
        let _ = fs::create_dir_all(&dir);
        let kept = fs::read_dir(&dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|entry| entry.file_name().into_string().ok())
                    .filter(|name| name.len() == NAME_LEN && !name.contains('.'))
                    .collect()
            })
            .unwrap_or_default();
        Self { dir, key, kept: std::sync::Mutex::new(kept) }
    }

    /// The file a photo's thumbnail is kept in: 32 hex digits of its path,
    /// which for a library photo carries when it was last changed and how
    /// large it is, and for a file is joined by both here.
    #[must_use]
    pub fn name_of(photo: &Path) -> String {
        let meta = fs::metadata(photo).ok();
        let len = meta.as_ref().map_or(0, fs::Metadata::len);
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let text = format!("thumb/1:{}:{len}:{modified}", photo.display());
        // FNV-1a, twice from different starts: the same name on every launch
        // and every build, which the standard hasher does not promise.
        let fnv = |start: u64| {
            text.bytes().fold(start, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
        };
        format!("{:016x}{:016x}", fnv(0xcbf2_9ce4_8422_2325), fnv(0x9e37_79b9_7f4a_7c15))
    }

    /// Whether this photo's thumbnail is kept.
    #[must_use]
    pub fn has(&self, photo: &Path) -> bool {
        self.kept.lock().is_ok_and(|kept| kept.contains(&Self::name_of(photo)))
    }

    /// The thumbnail kept for `photo`, if there is one and it opens.
    #[must_use]
    pub fn get(&self, photo: &Path) -> Option<vieww::foundation::Image> {
        let key = self.key.as_ref()?;
        let name = Self::name_of(photo);
        if !self.kept.lock().is_ok_and(|kept| kept.contains(&name)) {
            return None;
        }
        let bytes = sealed::read(key, &self.dir.join(&name), THUMB_SEALED_AS).ok()?;
        let (image, _) = vieww_asset::decode(&bytes).ok()?;
        (image.width() > 0 && image.height() > 0).then_some(image)
    }

    /// Keep `image` as `photo`'s thumbnail. A failure costs reading the
    /// photo again next launch, nothing more.
    pub fn put(&self, photo: &Path, image: &vieww::foundation::Image) {
        let Some(key) = &self.key else { return };
        let (w, h) = (image.width(), image.height());
        if w == 0 || h == 0 {
            return;
        }
        // A picture you can see through keeps what a JPEG cannot.
        let clear = image.pixels().as_chunks::<4>().0.iter().any(|px| px[3] != 255);
        let bytes = if clear {
            vieww_image::codec::png::encode(w, h, image.pixels())
        } else {
            vieww_image::codec::jpeg::encode(w, h, image.pixels(), THUMB_QUALITY)
        };
        let name = Self::name_of(photo);
        if sealed::write(key, &self.dir.join(&name), THUMB_SEALED_AS, &bytes).is_ok() {
            if let Ok(mut kept) = self.kept.lock() {
                kept.insert(name);
            }
        }
    }

    /// Throw out every thumbnail that is not one of `photos`': those of
    /// photos deleted or edited since. How many went.
    pub fn keep_only<'a>(&self, photos: impl Iterator<Item = &'a Path>) -> usize {
        let wanted: std::collections::HashSet<String> = photos.map(Self::name_of).collect();
        let Ok(mut kept) = self.kept.lock() else { return 0 };
        let gone: Vec<String> = kept.iter().filter(|name| !wanted.contains(*name)).cloned().collect();
        for name in &gone {
            let _ = fs::remove_file(self.dir.join(name));
            kept.remove(name);
        }
        gone.len()
    }

    /// How many are kept.
    #[must_use]
    pub fn len(&self) -> usize {
        self.kept.lock().map_or(0, |kept| kept.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The length of a thumbnail's file name.
const NAME_LEN: usize = 32;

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

    fn picture(seed: u8, clear: bool) -> vieww::foundation::Image {
        // Smooth, as a photograph is: a JPEG of noise is another picture.
        let pixels: Vec<u8> = (0..40 * 30)
            .flat_map(|i: u32| [seed, (i % 40 * 6) as u8, (i / 40 * 8) as u8, if clear && i % 3 == 0 { 90 } else { 255 }])
            .collect();
        vieww::foundation::Image::from_rgba8(pixels, 40, 30)
    }

    #[test]
    fn a_thumbnail_kept_by_one_launch_is_there_for_the_next_and_sealed() {
        let dir = dir("thumbs");
        let photo = Path::new("content://media/external/images/media/42#1700000000-9000/IMG_0042.JPG");
        let thumbs = Thumbs::open(&dir);
        assert!(!thumbs.has(photo) && thumbs.get(photo).is_none());
        thumbs.put(photo, &picture(200, false));
        assert!(thumbs.has(photo));
        drop(thumbs);

        let thumbs = Thumbs::open(&dir);
        assert_eq!(thumbs.len(), 1);
        let back = thumbs.get(photo).expect("kept");
        assert_eq!((back.width(), back.height()), (40, 30));
        // A JPEG: the picture it was, near enough.
        let far = back.pixels().iter().zip(picture(200, false).pixels()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(far < 24, "off by {far}");
        // The same photo edited is another photo.
        let edited = Path::new("content://media/external/images/media/42#1700000060-9100/IMG_0042.JPG");
        assert!(!thumbs.has(edited));

        // On disk: one file, not a picture, not named for its photo.
        let files: Vec<_> = fs::read_dir(dir.join("thumbs")).unwrap().flatten().collect();
        assert_eq!(files.len(), 1);
        let bytes = fs::read(files[0].path()).unwrap();
        assert!(!bytes.starts_with(&[0xFF, 0xD8]));
        assert!(!files[0].file_name().to_string_lossy().contains("0042"));
        // Another device's key opens nothing, and nothing fails.
        fs::remove_file(dir.join("sealed.key")).unwrap();
        assert!(Thumbs::open(&dir).get(photo).is_none());
    }

    #[test]
    fn a_picture_you_can_see_through_keeps_that() {
        let dir = dir("thumbs-clear");
        let photo = Path::new("content://x/1#1-1/sticker.png");
        let thumbs = Thumbs::open(&dir);
        thumbs.put(photo, &picture(7, true));
        let back = Thumbs::open(&dir).get(photo).expect("kept");
        assert!(back.pixels() == picture(7, true).pixels(), "kept exactly, as a PNG");
    }

    #[test]
    fn thumbnails_of_photos_that_are_gone_are_thrown_out() {
        let dir = dir("thumbs-prune");
        let thumbs = Thumbs::open(&dir);
        let photos: Vec<PathBuf> = (0..5).map(|i| PathBuf::from(format!("content://x/{i}#1-1/p{i}.jpg"))).collect();
        for photo in &photos {
            thumbs.put(photo, &picture(9, false));
        }
        assert_eq!(thumbs.keep_only(photos[..3].iter().map(PathBuf::as_path)), 2);
        assert_eq!(thumbs.len(), 3);
        assert_eq!(fs::read_dir(dir.join("thumbs")).unwrap().count(), 3);
        assert!(thumbs.has(&photos[0]) && !thumbs.has(&photos[4]));
        // The names are the same on every launch.
        assert_eq!(Thumbs::name_of(&photos[1]), Thumbs::name_of(&photos[1]));
        assert_ne!(Thumbs::name_of(&photos[1]), Thumbs::name_of(&photos[2]));
        assert_eq!(Thumbs::name_of(&photos[1]).len(), NAME_LEN);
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
