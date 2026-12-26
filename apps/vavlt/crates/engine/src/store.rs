//! The vault: where a file is kept once it has been made smaller.
//!
//! One file per photo, named by the BLAKE3 of the original, so the same
//! photo handed over twice is kept once. Each carries a short text header
//! (what it was called, what it was, how to get it back) and the encoded
//! bytes.
//!
//! # The order things happen in
//!
//! [`Store::keep`] writes to a temporary name, flushes to the disk, **reads
//! the file back, decodes it and hashes the result**, and only then gives it
//! its real name. What `keep` answers for is therefore the bytes on the disk
//! and not the ones that were in memory: a full disk, a bad sector or a codec
//! fault costs an error message and never a photograph. Nothing in this module
//! touches an original.
//!
//! Not encrypted. SPEC §7's crypto needs a passphrase and a way to recover
//! from losing it; until there is one, this is the app's private folder and
//! says so.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context as _, Result};

const MAGIC: &str = "vavlt 1";
const EXT: &str = "vavlt";

/// What the vault knows about one file it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// BLAKE3 of the original, in hex. Also its name in the vault.
    pub id: String,
    pub name: String,
    pub codec: String,
    /// BLAKE3 of what comes back out. The same as `id` when the original is
    /// reproduced byte for byte; different for a PNG, whose pixels come back
    /// in a smaller file.
    pub returns: String,
    pub before: u64,
    /// Bytes on the disk, header included.
    pub stored: u64,
}

impl Kept {
    /// Whether what comes back is the original, byte for byte.
    #[must_use]
    pub fn exact(&self) -> bool {
        self.id == self.returns
    }
}

/// What the vault holds, added up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holdings {
    pub files: usize,
    pub before: u64,
    pub stored: u64,
}

impl Holdings {
    #[must_use]
    pub const fn saved(&self) -> u64 {
        self.before.saturating_sub(self.stored)
    }
}

#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// The vault inside an app's data folder. Nothing is created until
    /// something is kept.
    #[must_use]
    pub fn in_data_dir(data_dir: &Path) -> Self {
        Self { dir: data_dir.join("vault") }
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.{EXT}"))
    }

    /// Keep `packed` as the vault's copy of `original`. Answers only once the
    /// copy has been read back from the disk and shown to return what it
    /// should.
    ///
    /// # Errors
    ///
    /// If the copy cannot be written, or does not come back right. Nothing is
    /// left behind then.
    pub fn keep(&self, name: &str, codec: &str, original: &[u8], packed: &[u8]) -> Result<Kept> {
        let id = hash(original);
        if let Ok(already) = self.header(&self.path(&id)) {
            if self.restore(&id).is_ok() {
                return Ok(already);
            }
            // A damaged copy, and the original in hand: replace it.
        }
        let returned = vavlt_codecs::unpack(codec, packed)?;
        let returns = hash(&returned);
        ensure!(
            returns == id || codec == "oxipng",
            "{codec} did not return the original"
        );

        let header = format!(
            "{MAGIC}\nid {id}\nreturns {returns}\ncodec {codec}\nbefore {}\nname {}\n\n",
            original.len(),
            name.replace(['\n', '\r'], " "),
        );
        fs::create_dir_all(&self.dir).with_context(|| format!("creating {}", self.dir.display()))?;
        let partial = self.dir.join(format!("{id}.partial"));
        let written = (|| -> Result<Kept> {
            let mut file = fs::File::create(&partial)?;
            file.write_all(header.as_bytes())?;
            file.write_all(packed)?;
            file.sync_all()?;
            drop(file);
            let kept = self.header(&partial)?;
            read_back(&partial, &kept)?;
            fs::rename(&partial, self.path(&id))?;
            Ok(kept)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&partial);
        }
        written.context("keeping a copy")
    }

    /// Everything held, by name.
    #[must_use]
    pub fn list(&self) -> Vec<Kept> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut held: Vec<Kept> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == EXT))
            .filter_map(|p| match self.header(&p) {
                Ok(kept) => Some(kept),
                Err(error) => {
                    log::error!("vault: {}: {error:#}", p.display());
                    None
                }
            })
            .collect();
        held.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        held
    }

    #[must_use]
    pub fn holdings(&self) -> Holdings {
        self.list().iter().fold(Holdings::default(), |sum, k| Holdings {
            files: sum.files + 1,
            before: sum.before + k.before,
            stored: sum.stored + k.stored,
        })
    }

    /// The file itself, checked against its hash.
    ///
    /// # Errors
    ///
    /// If it is not held, or no longer returns what it did when it was kept.
    pub fn restore(&self, id: &str) -> Result<Vec<u8>> {
        let path = self.path(id);
        let kept = self.header(&path)?;
        read_back(&path, &kept)
    }

    /// Remove one copy from the vault.
    ///
    /// # Errors
    ///
    /// If the file cannot be removed.
    pub fn forget(&self, id: &str) -> Result<()> {
        fs::remove_file(self.path(id)).context("removing a copy")
    }

    fn header(&self, path: &Path) -> Result<Kept> {
        use std::io::{BufRead as _, BufReader};
        let file = fs::File::open(path)?;
        let stored = file.metadata()?.len();
        let mut lines = BufReader::new(file);
        let mut line = String::new();
        let mut fields = std::collections::HashMap::new();
        // Seven short lines; a file that is not one of ours ends the loop at
        // once, on the first.
        for n in 0..16 {
            line.clear();
            lines.read_line(&mut line).context("not a vavlt file")?;
            let text = line.trim_end_matches('\n');
            if n == 0 {
                ensure!(text == MAGIC, "not a vavlt file");
            } else if text.is_empty() {
                break;
            } else if let Some((key, value)) = text.split_once(' ') {
                fields.insert(key.to_string(), value.to_string());
            }
        }
        let mut take = |key: &str| fields.remove(key).with_context(|| format!("no {key} in the header"));
        Ok(Kept {
            id: take("id")?,
            returns: take("returns")?,
            codec: take("codec")?,
            before: take("before")?.parse()?,
            name: take("name")?,
            stored,
        })
    }
}

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

fn read_back(path: &Path, kept: &Kept) -> Result<Vec<u8>> {
    let raw = fs::read(path)?;
    let start = raw
        .windows(2)
        .position(|w| w == b"\n\n")
        .context("the header has no end")?
        + 2;
    let bytes = vavlt_codecs::unpack(&kept.codec, &raw[start..])?;
    if hash(&bytes) != kept.returns {
        bail!("{} no longer matches what was kept", kept.name);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vavlt_codecs::{Codec as _, LeptonJpeg, Oxipng, Zstd};

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("vavlt-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Store::in_data_dir(&dir)
    }

    fn picture() -> image::RgbImage {
        image::RgbImage::from_fn(320, 240, |x, y| {
            image::Rgb([(x / 2) as u8, y as u8, ((x * y) / 97 % 255) as u8])
        })
    }

    fn encoded(format: image::ImageFormat) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        picture().write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_jpeg_is_kept_smaller_and_comes_back_byte_for_byte() {
        let store = store("jpeg");
        let original = encoded(image::ImageFormat::Jpeg);
        let packed = LeptonJpeg.run(&original).unwrap().packed;
        let kept = store.keep("IMG 1.jpg", "lepton", &original, &packed).unwrap();
        assert!(kept.exact());
        assert!(kept.stored < kept.before, "{} on disk for {}", kept.stored, kept.before);
        assert_eq!(store.restore(&kept.id).unwrap(), original);
        assert_eq!(store.list(), std::slice::from_ref(&kept));
        assert_eq!(store.holdings(), Holdings { files: 1, before: kept.before, stored: kept.stored });
        // The same photo again is the same copy.
        store.keep("copy of IMG 1.jpg", "lepton", &original, &packed).unwrap();
        assert_eq!(store.holdings().files, 1);
    }

    #[test]
    fn a_png_comes_back_with_the_same_pixels_and_says_it_is_not_the_same_file() {
        let store = store("png");
        let original = encoded(image::ImageFormat::Png);
        let packed = Oxipng { preset: 2 }.run(&original).unwrap().packed;
        let kept = store.keep("a.png", "oxipng", &original, &packed).unwrap();
        assert!(!kept.exact());
        let back = image::load_from_memory(&store.restore(&kept.id).unwrap()).unwrap().to_rgb8();
        assert_eq!(back, picture());
    }

    #[test]
    fn a_copy_that_would_not_come_back_is_refused_and_leaves_nothing() {
        let store = store("bad");
        let packed = Zstd { level: 3 }.run(b"something else").unwrap().packed;
        assert!(store.keep("a.txt", "zstd", b"the original", &packed).is_err());
        assert!(store.keep("a.txt", "no such codec", b"the original", b"x").is_err());
        assert!(store.list().is_empty());
        assert!(fs::read_dir(&store.dir).map_or(true, |mut d| d.next().is_none()));
    }

    #[test]
    fn damage_on_the_disk_is_noticed_and_repaired_by_the_original() {
        let store = store("damage");
        let original = b"a letter worth keeping ".repeat(50);
        let packed = Zstd { level: 3 }.run(&original).unwrap().packed;
        let kept = store.keep("letter.txt", "zstd", &original, &packed).unwrap();
        let path = store.path(&kept.id);
        let mut raw = fs::read(&path).unwrap();
        let last = raw.len() - 6;
        raw[last] ^= 0x55;
        fs::write(&path, raw).unwrap();
        assert!(store.restore(&kept.id).is_err(), "damage must not be handed back as a photo");
        store.keep("letter.txt", "zstd", &original, &packed).unwrap();
        assert_eq!(store.restore(&kept.id).unwrap(), original);
        store.forget(&kept.id).unwrap();
        assert!(store.list().is_empty());
    }

    #[test]
    fn a_strange_file_in_the_folder_is_passed_over() {
        let store = store("strange");
        fs::create_dir_all(&store.dir).unwrap();
        fs::write(store.dir.join("x.vavlt"), [0xff; 4096]).unwrap();
        fs::write(store.dir.join("y.partial"), b"half").unwrap();
        assert!(store.list().is_empty());
    }
}
