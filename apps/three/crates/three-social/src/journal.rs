//! A durable local store: an append-only journal of accepted operations,
//! plus the posts' `.3` files by content hash.
//!
//! ```text
//! <dir>/journal       one accepted Op per line, tab-separated, escaped
//! <dir>/media/<sha256>.3
//! ```
//!
//! Opening replays the journal through [`Social::apply`], so the state is
//! rebuilt by the same rules that accepted it. A torn last line (power cut
//! mid-write) is dropped; any other unreadable line is an error, never a
//! silently different history.
//!
//! **The journal is sealed.** It holds who the person is here and everything
//! they did — each post, like, comment and follow — so every line is
//! encrypted under the device's key (`sealed`) before it is written, and a
//! journal from before is sealed in place the first time it is opened. The
//! posts' `.3` files are not: a post is the thing this app publishes.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use three_core::CaptureMode;

use crate::{Applied, CommentId, MediaId, Op, PostId, Social, SocialError, UserId};

pub struct Store {
    dir: PathBuf,
    pub social: Social,
    journal: File,
    /// What the journal's lines are sealed under; `None` only where a key
    /// could neither be read nor made, and then nothing is hidden or lost.
    key: Option<sealed::Key>,
}

/// What a journal line is sealed as: a line moved into another file, or
/// another app's, does not open.
const SEALED_AS: &str = "three/journal";

#[derive(Debug)]
pub enum StoreError {
    Io(String),
    Corrupt { line: usize, why: String },
    Social(SocialError),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "{e}"),
            StoreError::Corrupt { line, why } => write!(f, "journal line {line}: {why}"),
            StoreError::Social(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<SocialError> for StoreError {
    fn from(e: SocialError) -> Self {
        StoreError::Social(e)
    }
}

fn io(e: std::io::Error) -> StoreError {
    StoreError::Io(e.to_string())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// One op as one line.
pub fn encode_op(op: &Op) -> String {
    let f: Vec<String> = match op {
        Op::SignUp { handle, name, at } => {
            vec!["signup".into(), esc(handle), esc(name), at.to_string()]
        }
        Op::EditProfile {
            user,
            name,
            bio,
            private,
        } => {
            vec![
                "profile".into(),
                user.0.to_string(),
                esc(name),
                esc(bio),
                (*private as u8).to_string(),
            ]
        }
        Op::Publish {
            author,
            caption,
            media,
            mode,
            synthetic,
            at,
        } => vec![
            "publish".into(),
            author.0.to_string(),
            esc(caption),
            media.0.clone(),
            mode.tag().into(),
            (*synthetic as u8).to_string(),
            at.to_string(),
        ],
        Op::DeletePost { by, post } => vec!["delpost".into(), by.0.to_string(), post.0.to_string()],
        Op::Like { by, post, at } => vec![
            "like".into(),
            by.0.to_string(),
            post.0.to_string(),
            at.to_string(),
        ],
        Op::Unlike { by, post } => vec!["unlike".into(), by.0.to_string(), post.0.to_string()],
        Op::Save { by, post } => vec!["save".into(), by.0.to_string(), post.0.to_string()],
        Op::Unsave { by, post } => vec!["unsave".into(), by.0.to_string(), post.0.to_string()],
        Op::Comment { by, post, text, at } => {
            vec![
                "comment".into(),
                by.0.to_string(),
                post.0.to_string(),
                esc(text),
                at.to_string(),
            ]
        }
        Op::DeleteComment { by, comment } => {
            vec!["delcomment".into(), by.0.to_string(), comment.0.to_string()]
        }
        Op::Follow { by, who, at } => vec![
            "follow".into(),
            by.0.to_string(),
            who.0.to_string(),
            at.to_string(),
        ],
        Op::Unfollow { by, who } => vec!["unfollow".into(), by.0.to_string(), who.0.to_string()],
        Op::Approve {
            owner,
            requester,
            at,
        } => {
            vec![
                "approve".into(),
                owner.0.to_string(),
                requester.0.to_string(),
                at.to_string(),
            ]
        }
        Op::Decline { owner, requester } => vec![
            "decline".into(),
            owner.0.to_string(),
            requester.0.to_string(),
        ],
        Op::Block { by, who } => vec!["block".into(), by.0.to_string(), who.0.to_string()],
        Op::Unblock { by, who } => vec!["unblock".into(), by.0.to_string(), who.0.to_string()],
        Op::Report { by, post, reason } => vec![
            "report".into(),
            by.0.to_string(),
            post.0.to_string(),
            esc(reason),
        ],
        Op::MarkRead { user } => vec!["read".into(), user.0.to_string()],
    };
    f.join("\t")
}

/// Parse one line back.
pub fn decode_op(line: &str) -> Result<Op, String> {
    let f: Vec<&str> = line.split('\t').collect();
    let n = |i: usize| -> Result<u64, String> {
        f.get(i)
            .ok_or("missing field")?
            .parse::<u64>()
            .map_err(|_| format!("field {i} is not a number"))
    };
    let s = |i: usize| -> Result<String, String> { Ok(unesc(f.get(i).ok_or("missing field")?)) };
    let b = |i: usize| -> Result<bool, String> { Ok(n(i)? != 0) };
    let want = |k: usize| {
        if f.len() == k {
            Ok(())
        } else {
            Err(format!("{} fields, expected {k}", f.len()))
        }
    };
    Ok(match f[0] {
        "signup" => {
            want(4)?;
            Op::SignUp {
                handle: s(1)?,
                name: s(2)?,
                at: n(3)?,
            }
        }
        "profile" => {
            want(5)?;
            Op::EditProfile {
                user: UserId(n(1)?),
                name: s(2)?,
                bio: s(3)?,
                private: b(4)?,
            }
        }
        "publish" => {
            want(7)?;
            let media = f[3];
            if media.len() != 64 || !media.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err("media id is not a sha256".into());
            }
            Op::Publish {
                author: UserId(n(1)?),
                caption: s(2)?,
                media: MediaId(media.into()),
                mode: CaptureMode::from_tag(f[4]).ok_or("unknown capture mode")?,
                synthetic: b(5)?,
                at: n(6)?,
            }
        }
        "delpost" => {
            want(3)?;
            Op::DeletePost {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
            }
        }
        "like" => {
            want(4)?;
            Op::Like {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
                at: n(3)?,
            }
        }
        "unlike" => {
            want(3)?;
            Op::Unlike {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
            }
        }
        "save" => {
            want(3)?;
            Op::Save {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
            }
        }
        "unsave" => {
            want(3)?;
            Op::Unsave {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
            }
        }
        "comment" => {
            want(5)?;
            Op::Comment {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
                text: s(3)?,
                at: n(4)?,
            }
        }
        "delcomment" => {
            want(3)?;
            Op::DeleteComment {
                by: UserId(n(1)?),
                comment: CommentId(n(2)?),
            }
        }
        "follow" => {
            want(4)?;
            Op::Follow {
                by: UserId(n(1)?),
                who: UserId(n(2)?),
                at: n(3)?,
            }
        }
        "unfollow" => {
            want(3)?;
            Op::Unfollow {
                by: UserId(n(1)?),
                who: UserId(n(2)?),
            }
        }
        "approve" => {
            want(4)?;
            Op::Approve {
                owner: UserId(n(1)?),
                requester: UserId(n(2)?),
                at: n(3)?,
            }
        }
        "decline" => {
            want(3)?;
            Op::Decline {
                owner: UserId(n(1)?),
                requester: UserId(n(2)?),
            }
        }
        "block" => {
            want(3)?;
            Op::Block {
                by: UserId(n(1)?),
                who: UserId(n(2)?),
            }
        }
        "unblock" => {
            want(3)?;
            Op::Unblock {
                by: UserId(n(1)?),
                who: UserId(n(2)?),
            }
        }
        "report" => {
            want(4)?;
            Op::Report {
                by: UserId(n(1)?),
                post: PostId(n(2)?),
                reason: s(3)?,
            }
        }
        "read" => {
            want(2)?;
            Op::MarkRead {
                user: UserId(n(1)?),
            }
        }
        other => return Err(format!("unknown operation {other:?}")),
    })
}

impl Store {
    /// Open (or create) a store in `dir`, replaying its journal.
    pub fn open(dir: &Path) -> Result<Store, StoreError> {
        std::fs::create_dir_all(dir.join("media")).map_err(io)?;
        let path = dir.join("journal");
        let mut social = Social::new();
        let mut keep_len: Option<u64> = None;
        let key = sealed::Key::load_or_create(dir).ok();
        let mut plain_lines = false;
        if path.exists() {
            let raw = std::fs::read(&path).map_err(io)?;
            let ends_clean = raw.last().is_none_or(|b| *b == b'\n');
            let reader = BufReader::new(&raw[..]);
            let lines: Vec<String> = reader.lines().collect::<Result<_, _>>().map_err(io)?;
            let last = lines.len();
            let mut good = 0u64;
            for (i, line) in lines.iter().enumerate() {
                let torn = i + 1 == last && !ends_clean;
                plain_lines |= !sealed::is_sealed_line(line);
                let opened = match &key {
                    Some(key) => sealed::open_line(key, SEALED_AS, line).map_err(|e| e.to_string()),
                    None if sealed::is_sealed_line(line) => Err("sealed, and this device's key is gone".to_owned()),
                    None => Ok(line.clone()),
                };
                let op = match opened.and_then(|line| decode_op(&line)) {
                    Ok(op) => op,
                    Err(_) if torn => {
                        keep_len = Some(good);
                        break;
                    }
                    Err(why) => return Err(StoreError::Corrupt { line: i + 1, why }),
                };
                social.apply(&op).map_err(|e| StoreError::Corrupt {
                    line: i + 1,
                    why: format!("replay refused: {e}"),
                })?;
                good += line.len() as u64 + 1;
            }
        }
        if let Some(len) = keep_len {
            // Drop the torn tail so the next append starts on a fresh line.
            let f = OpenOptions::new().write(true).open(&path).map_err(io)?;
            f.set_len(len).map_err(io)?;
        }
        if let (Some(key), true) = (&key, plain_lines) {
            // A journal from before this was sealed: seal it where it lies.
            sealed::seal_lines_in_place(key, &path, SEALED_AS).map_err(|e| StoreError::Io(e.to_string()))?;
        }
        let journal = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(io)?;
        Ok(Store {
            dir: dir.to_path_buf(),
            social,
            journal,
            key,
        })
    }

    /// Check, apply and persist one operation.
    pub fn apply(&mut self, op: Op) -> Result<Applied, StoreError> {
        let applied = self.social.apply(&op)?;
        let mut line = encode_op(&op);
        if let Some(key) = &self.key {
            line = sealed::seal_line(key, SEALED_AS, &line);
        }
        line.push('\n');
        self.journal.write_all(line.as_bytes()).map_err(io)?;
        self.journal.flush().map_err(io)?;
        Ok(applied)
    }

    pub fn media_path(&self, id: &MediaId) -> PathBuf {
        self.dir.join("media").join(format!("{}.3", id.0))
    }

    /// Publish a capture: verify it, store its bytes, then journal the post.
    pub fn publish(
        &mut self,
        author: UserId,
        caption: &str,
        bytes: &[u8],
        at: u64,
    ) -> Result<PostId, StoreError> {
        let (op, _) = Social::publish_op(author, caption, bytes, at)?;
        if let Op::Publish { media, .. } = &op {
            let path = self.media_path(media);
            if !path.exists() {
                let tmp = path.with_extension("part");
                std::fs::write(&tmp, bytes).map_err(io)?;
                std::fs::rename(&tmp, &path).map_err(io)?;
            }
        }
        match self.apply(op)? {
            Applied::Post(id) => Ok(id),
            _ => unreachable!("publish makes a post"),
        }
    }

    pub fn media(&self, id: &MediaId) -> Result<Vec<u8>, StoreError> {
        std::fs::read(self.media_path(id)).map_err(io)
    }
}
