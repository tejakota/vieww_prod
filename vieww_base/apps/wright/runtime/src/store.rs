//! The project store: everything Wright remembers about a project, on
//! disk, OUTSIDE the project, under `~/.wright/projects/<name>-<id>/`.
//!
//! Why outside (v0.2 decision): agents may run sandboxed shell commands
//! that can write anywhere inside the project, and the kernel sandbox
//! (Landlock) cannot carve a read-only hole out of a writable tree. If
//! the store lived in `<project>/.wright/`, an agent could forge a cache
//! entry or rewrite the event log. Outside, it is simply invisible to
//! them. `wright where` prints the path for any project.
//!
//! ```text
//! ~/.wright/projects/<name>-<id>/
//!   runs/<run>/events.jsonl   the event spine, one JSON line per event, fsynced
//!   runs/<run>/receipt.json   the run receipt (the Operator writes it)
//!   objects/<ab>/<hash>       content-addressed artifacts (BLAKE3), git's layout
//!   cache/<key>.json          task cache entries (key -> artifact hashes)
//!   blueprints/<hash>.kdl     every committed blueprint version
//!   blueprints/log            one line per commit: seq hash time message
//!   approvals/<run>-<n>.req   a pending approval (any UI or CLI may answer)
//!   approvals/<run>-<n>.res   the answer: "approve" or "deny"
//!   spend.jsonl               one line per finished run: day, run, cost
//! ```
//!
//! Durability rules: an event is appended and `fsync`ed before the
//! action it describes is considered done, so a crash leaves a log that
//! says exactly how far the firing got (resume reads it). Every other
//! file is written to a temp name and renamed into place — readers see
//! the old file or the new one, never half of one.
//!
//! Local-first: no server, no account. Delete the store directory and
//! the project is exactly as it was before Wright ran, minus its memory.
//! One refinement (ADR-045): the store directory a project uses can be
//! a SHARED one — a network mount or synced folder every member of a
//! team points at (`wright team join`); see [`crate::team`] for the
//! convergence rules. Still no server: the spine is the files.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use wright_core::events::{Event, EventKind, EventLog, RunId};
use wright_core::hash;
use wright_core::wire::json::{self, Value};

use crate::cache::CacheEntry;

/// Top-level directories that are state, not workspace.
const NOT_WORKSPACE_TOP: &[&str] = &[".wright", ".git", "logs", "artifacts"];
/// Build output, skipped at any depth.
const NOT_WORKSPACE_ANY: &[&str] = &["target", "node_modules", "__pycache__", ".venv"];

/// Handle to one project's store.
#[derive(Debug, Clone)]
pub struct Store {
    pub project_dir: PathBuf,
    root: PathBuf,
}

fn io(context: &str, path: &Path, e: std::io::Error) -> String {
    format!("{context} {}: {e}", path.display())
}

/// Write a file atomically: temp file, fsync, rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io("create", parent, e))?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    {
        let mut f = File::create(&tmp).map_err(|e| io("create", &tmp, e))?;
        f.write_all(bytes).map_err(|e| io("write", &tmp, e))?;
        f.sync_all().map_err(|e| io("sync", &tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io("rename", path, e))
}

/// The file in a store root naming the project folder it belongs to.
const PLACE_FILE: &str = "project-path";

/// The file in a store root naming the layout it was written in.
pub const FORMAT_FILE: &str = "format";
/// The layout this Wright reads and writes. Raise it (and add the step
/// from the one before to [`Store::migrate`]) when the layout changes.
pub const STORE_FORMAT: u32 = 1;
const FORMAT_NAME: &str = "wright.store/";

/// The layout a store root was written in: `Ok(None)` for a root with no
/// stamp (a new one, or one from before stamps — both are format 1).
pub fn store_format(root: &Path) -> Result<Option<u32>, String> {
    match fs::read_to_string(root.join(FORMAT_FILE)) {
        Err(_) => Ok(None),
        Ok(text) => text
            .trim()
            .strip_prefix(FORMAT_NAME)
            .and_then(|n| n.parse::<u32>().ok())
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "{} says {:?}, which is not a Wright store format",
                    root.join(FORMAT_FILE).display(),
                    text.trim()
                )
            }),
    }
}

impl Store {
    /// Where the store for `project_dir` lives: a readable name plus a
    /// short hash of the project's canonical path (two projects with the
    /// same folder name never collide).
    pub fn default_root(project_dir: &Path) -> PathBuf {
        let canon = project_dir
            .canonicalize()
            .unwrap_or_else(|_| project_dir.to_path_buf());
        let name: String = canon
            .file_name()
            .map(|n| {
                n.to_string_lossy()
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect()
            })
            .unwrap_or_else(|| "project".into());
        let id = hash::blake3_hex(canon.to_string_lossy().as_bytes());
        crate::config::wright_home()
            .join("projects")
            .join(format!("{name}-{}", &id[..10]))
    }

    /// Open (creating if needed) the store for a project directory.
    ///
    /// WR-18 team mode: when this project's store is redirected to a
    /// shared directory (`WRIGHT_STORE`, or the pointer `wright team
    /// join` wrote next to the default root — see [`crate::team`]),
    /// that redirect is honored here, once, so EVERY command that
    /// opens a store follows it. The redirect lives outside the
    /// project, in Wright's own trust domain: a sandboxed agent can
    /// write the project tree, never where its memory lives.
    pub fn open(project_dir: &Path) -> Result<Store, String> {
        // The default root lives under Wright's home: make that private
        // first, so creating the store never makes the home world-readable.
        let _ = crate::config::ensure_wright_home();
        let default = Self::default_root(project_dir);
        if !default.exists() {
            // A project moved or renamed keeps its history (it once
            // started over, every run and receipt left behind).
            Self::adopt_moved(project_dir, &default);
        }
        let root = crate::team::active(&default).unwrap_or_else(|| default.clone());
        let store = Self::open_at(project_dir, &root)?;
        if root == default {
            // Where this project lives, so a later move can be followed.
            let here = project_dir
                .canonicalize()
                .unwrap_or_else(|_| project_dir.to_path_buf())
                .to_string_lossy()
                .to_string();
            let place = root.join(PLACE_FILE);
            if fs::read_to_string(&place).ok().as_deref() != Some(here.as_str()) {
                let _ = write_atomic(&place, here.as_bytes());
            }
        }
        Ok(store)
    }

    /// Find the history of a project that was moved here and take it
    /// over. A candidate store must (1) record a folder that no longer
    /// exists — a copy, whose original is still there, starts its own
    /// history — and (2) have committed exactly the plan this folder
    /// holds. Only a single match is taken; anything ambiguous starts
    /// fresh rather than guess.
    fn adopt_moved(project_dir: &Path, default: &Path) {
        let Ok(text) = fs::read_to_string(project_dir.join("blueprint.kdl")) else {
            return;
        };
        let Ok(bp) = wright_core::blueprint::parse::blueprint(&text) else {
            return;
        };
        let mine = hash::blake3_hex(wright_core::blueprint::canon::canonical(&bp).as_bytes());
        let Some(projects) = default.parent() else {
            return;
        };
        let Ok(entries) = fs::read_dir(projects) else {
            return;
        };
        let mut matches: Vec<PathBuf> = Vec::new();
        for e in entries.flatten() {
            let dir = e.path();
            if !dir.is_dir() || dir == default {
                continue;
            }
            let Ok(was) = fs::read_to_string(dir.join(PLACE_FILE)) else {
                continue;
            };
            if Path::new(was.trim()).exists() {
                continue;
            }
            let log = fs::read_to_string(dir.join("blueprints").join("log")).unwrap_or_default();
            if log
                .lines()
                .any(|l| l.split('\t').nth(1) == Some(mine.as_str()))
            {
                matches.push(dir);
            }
        }
        if let [from] = matches.as_slice() {
            if fs::rename(from, default).is_ok() {
                let team = |r: &Path| PathBuf::from(format!("{}.team", r.display()));
                if team(from).exists() {
                    let _ = fs::rename(team(from), team(default));
                }
            }
        }
    }

    /// Open a store at an explicit location (tests, custom layouts).
    pub fn open_at(project_dir: &Path, root: &Path) -> Result<Store, String> {
        let root = root.to_path_buf();
        // A store written by a newer Wright is not this one's to change: an
        // older binary writing into a newer layout is how history gets lost.
        let found = store_format(&root)?;
        if let Some(n) = found {
            if n > STORE_FORMAT {
                return Err(format!(
                    "this project's history ({}) was written by a newer Wright (store format {n}); \
                     this is Wright {}, which reads format {STORE_FORMAT}. Update Wright to open it; \
                     nothing was changed.",
                    root.display(),
                    env!("CARGO_PKG_VERSION"),
                ));
            }
        }
        for sub in ["runs", "objects", "cache", "blueprints", "approvals"] {
            fs::create_dir_all(root.join(sub)).map_err(|e| io("create", &root.join(sub), e))?;
        }
        let store = Store {
            project_dir: project_dir.to_path_buf(),
            root,
        };
        store.migrate(found.unwrap_or(1))?;
        Ok(store)
    }

    /// Bring a store written in format `from` up to [`STORE_FORMAT`], one
    /// step at a time, and stamp it. Format 1 is the first stamped layout:
    /// an unstamped store is already format 1, so there is no step yet.
    fn migrate(&self, from: u32) -> Result<(), String> {
        let mut at = from;
        while at < STORE_FORMAT {
            // match at { 1 => self.migrate_1_to_2()?, … }
            at += 1;
        }
        let stamp = self.root.join(FORMAT_FILE);
        let want = format!("{FORMAT_NAME}{STORE_FORMAT}\n");
        if fs::read_to_string(&stamp).ok().as_deref() != Some(want.as_str()) {
            write_atomic(&stamp, want.as_bytes())?;
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    // ── runs ─────────────────────────────────────────────────────

    /// All run ids, ascending.
    pub fn runs(&self) -> Vec<RunId> {
        let mut ids: Vec<RunId> = fs::read_dir(self.root.join("runs"))
            .map(|rd| {
                rd.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    }

    /// The newest run that has finished (it has its receipt): what to
    /// hand off or show while a newer run is still going.
    pub fn last_finished_run(&self) -> Option<RunId> {
        self.runs()
            .into_iter()
            .rev()
            .find(|r| self.run_dir(*r).join("receipt.json").exists())
    }

    pub fn run_dir(&self, run: RunId) -> PathBuf {
        self.root.join("runs").join(run.to_string())
    }

    /// Start a new run: allocate the next id, create its event file.
    pub fn new_run(&self) -> Result<RunWriter, String> {
        let id = self.runs().last().copied().unwrap_or(0) + 1;
        let dir = self.run_dir(id);
        fs::create_dir_all(&dir).map_err(|e| io("create", &dir, e))?;
        RunWriter::open(&dir.join("events.jsonl"), EventLog::new(id))
    }

    /// Reopen a run to append more events (resume).
    pub fn reopen_run(&self, run: RunId) -> Result<RunWriter, String> {
        let log = self.read_events(run)?;
        RunWriter::open(&self.run_dir(run).join("events.jsonl"), log)
    }

    /// Read a run's events. A torn last line (a crash mid-write) is
    /// dropped; anything else malformed is an error.
    pub fn read_events(&self, run: RunId) -> Result<EventLog, String> {
        let path = self.run_dir(run).join("events.jsonl");
        let f = File::open(&path).map_err(|e| io("open", &path, e))?;
        let lines: Vec<String> = BufReader::new(f).lines().map_while(Result::ok).collect();
        let mut events = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            match Event::from_json_line(line) {
                Ok(e) => events.push(e),
                Err(_) if i == lines.len() - 1 => break, // torn tail
                Err(e) => return Err(format!("{}: line {}: {e}", path.display(), i + 1)),
            }
        }
        EventLog::from_events(run, events)
    }

    // ── objects ──────────────────────────────────────────────────

    fn object_path(&self, h: &str) -> PathBuf {
        self.root.join("objects").join(&h[..2.min(h.len())]).join(h)
    }

    /// Store bytes; returns their BLAKE3 hash. Idempotent.
    pub fn put_object(&self, bytes: &[u8]) -> Result<String, String> {
        let h = hash::blake3_hex(bytes);
        let p = self.object_path(&h);
        if !p.exists() {
            write_atomic(&p, bytes)?;
        }
        Ok(h)
    }

    pub fn get_object(&self, h: &str) -> Result<Vec<u8>, String> {
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("'{h}' is not an object hash"));
        }
        let p = self.object_path(h);
        let bytes = fs::read(&p).map_err(|e| io("read object", &p, e))?;
        // Content addressing is also an integrity check: a tampered or
        // corrupted object is refused, never served.
        if hash::blake3_hex(&bytes) != h {
            return Err(format!(
                "object {} is corrupt (its content no longer matches its hash)",
                hash::short(h)
            ));
        }
        Ok(bytes)
    }

    // ── cache ────────────────────────────────────────────────────

    pub fn cache_get(&self, key: &str) -> Option<CacheEntry> {
        let text = fs::read_to_string(self.root.join("cache").join(format!("{key}.json"))).ok()?;
        let v = json::parse(&text).ok()?;
        let artifacts = v
            .get("artifacts")?
            .as_arr()?
            .iter()
            .filter_map(|a| Some((a.str_of("name")?.to_string(), a.str_of("hash")?.to_string())))
            .collect();
        Some(CacheEntry {
            key: key.to_string(),
            artifacts,
            cost_micro_usd: v.get("cost_micro_usd")?.as_u64()?,
            produced_by_run: v.get("run")?.as_u64()?,
        })
    }

    pub fn cache_put(&self, e: &CacheEntry) -> Result<(), String> {
        let v = Value::obj(vec![
            ("key", Value::str(e.key.clone())),
            (
                "artifacts",
                Value::Arr(
                    e.artifacts
                        .iter()
                        .map(|(n, h)| {
                            Value::obj(vec![
                                ("name", Value::str(n.clone())),
                                ("hash", Value::str(h.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("cost_micro_usd", Value::int(e.cost_micro_usd as i64)),
            ("run", Value::int(e.produced_by_run as i64)),
        ]);
        write_atomic(
            &self.root.join("cache").join(format!("{}.json", e.key)),
            json::to_string(&v).as_bytes(),
        )
    }

    // ── blueprint history ────────────────────────────────────────

    /// Commit a blueprint version (canonical text). Returns its hash.
    /// Re-committing identical text is a no-op.
    pub fn commit_blueprint(&self, canonical_text: &str, message: &str) -> Result<String, String> {
        let h = hash::blake3_hex(canonical_text.as_bytes());
        let p = self.root.join("blueprints").join(format!("{h}.kdl"));
        let history = self.blueprint_history();
        if history.last().map(|c| c.hash == h).unwrap_or(false) {
            return Ok(h);
        }
        if !p.exists() {
            write_atomic(&p, canonical_text.as_bytes())?;
        }
        let seq = history.len() + 1;
        let line = format!(
            "{seq}\t{h}\t{}\t{}\n",
            wright_core::events::now_ms(),
            message.replace(['\n', '\t'], " ")
        );
        let log = self.root.join("blueprints").join("log");
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log)
            .map_err(|e| io("open", &log, e))?;
        f.write_all(line.as_bytes())
            .map_err(|e| io("append", &log, e))?;
        f.sync_all().map_err(|e| io("sync", &log, e))?;
        Ok(h)
    }

    pub fn blueprint_history(&self) -> Vec<Commit> {
        let text = fs::read_to_string(self.root.join("blueprints").join("log")).unwrap_or_default();
        text.lines()
            .filter_map(|l| {
                let mut p = l.splitn(4, '\t');
                Some(Commit {
                    seq: p.next()?.parse().ok()?,
                    hash: p.next()?.to_string(),
                    at_ms: p.next()?.parse().ok()?,
                    message: p.next().unwrap_or("").to_string(),
                })
            })
            .collect()
    }

    pub fn blueprint_at(&self, hash: &str) -> Result<String, String> {
        let p = self.root.join("blueprints").join(format!("{hash}.kdl"));
        fs::read_to_string(&p).map_err(|e| io("read", &p, e))
    }

    // ── approvals (cross-process) ────────────────────────────────

    /// Post an approval request; any UI or CLI watching can answer it.
    pub fn post_approval(
        &self,
        run: RunId,
        n: u32,
        agent: &str,
        reason: &str,
    ) -> Result<PathBuf, String> {
        let p = self.root.join("approvals").join(format!("{run}-{n}.req"));
        let v = Value::obj(vec![
            ("run", Value::int(run as i64)),
            ("agent", Value::str(agent)),
            ("reason", Value::str(reason)),
        ]);
        write_atomic(&p, json::to_string(&v).as_bytes())?;
        Ok(p)
    }

    /// The answer to a posted request, if one has arrived.
    pub fn approval_answer(&self, run: RunId, n: u32) -> Option<bool> {
        let p = self.root.join("approvals").join(format!("{run}-{n}.res"));
        let t = fs::read_to_string(p).ok()?;
        match t.trim() {
            "approve" => Some(true),
            "deny" => Some(false),
            _ => None,
        }
    }

    /// Answer a pending request (used by `wright approve` and the UI).
    pub fn answer_approval(&self, run: RunId, n: u32, approve: bool) -> Result<(), String> {
        write_atomic(
            &self.root.join("approvals").join(format!("{run}-{n}.res")),
            if approve { b"approve" } else { b"deny" },
        )
    }

    /// Requests without an answer yet: (run, n, agent, reason).
    pub fn pending_approvals(&self) -> Vec<(RunId, u32, String, String)> {
        let dir = self.root.join("approvals");
        let mut out = Vec::new();
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(stem) = name.strip_suffix(".req") else {
                continue;
            };
            let Some((r, n)) = stem.split_once('-') else {
                continue;
            };
            let (Ok(r), Ok(n)) = (r.parse::<RunId>(), n.parse::<u32>()) else {
                continue;
            };
            if self.approval_answer(r, n).is_some() {
                continue;
            }
            let v = fs::read_to_string(e.path())
                .ok()
                .and_then(|t| json::parse(&t).ok());
            let (agent, reason) = v
                .map(|v| {
                    (
                        v.str_of("agent").unwrap_or("").to_string(),
                        v.str_of("reason").unwrap_or("").to_string(),
                    )
                })
                .unwrap_or_default();
            out.push((r, n, agent, reason));
        }
        out.sort();
        out
    }

    // ── spend ────────────────────────────────────────────────────

    pub fn record_spend(&self, day: &str, run: RunId, micro_usd: u64) -> Result<(), String> {
        let p = self.root.join("spend.jsonl");
        let line = json::to_string(&Value::obj(vec![
            ("day", Value::str(day)),
            ("run", Value::int(run as i64)),
            ("micro_usd", Value::int(micro_usd as i64)),
        ]));
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&p)
            .map_err(|e| io("open", &p, e))?;
        writeln!(f, "{line}").map_err(|e| io("append", &p, e))?;
        f.sync_all().map_err(|e| io("sync", &p, e))
    }

    /// Total spend recorded for one UTC day (YYYY-MM-DD).
    pub fn spent_on(&self, day: &str) -> u64 {
        fs::read_to_string(self.root.join("spend.jsonl"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| json::parse(l).ok())
            .filter(|v| v.str_of("day") == Some(day))
            .filter_map(|v| v.get("micro_usd").and_then(|n| n.as_u64()))
            .sum()
    }

    // ── workspace ────────────────────────────────────────────────

    /// BLAKE3 over every workspace file's path and contents, sorted.
    /// Skips `.wright`, `.git`, logs, artifacts and build output.
    pub fn workspace_hash(&self) -> String {
        let mut files = Vec::new();
        collect_files(&self.project_dir, &self.project_dir, &mut files);
        files.sort();
        let mut h = hash::Hasher::new();
        for rel in files {
            let bytes = fs::read(self.project_dir.join(&rel)).unwrap_or_default();
            h.update(&(rel.len() as u64).to_le_bytes());
            h.update(rel.as_bytes());
            h.update(&(bytes.len() as u64).to_le_bytes());
            h.update(&bytes);
        }
        h.finalize_hex()
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue; // never follow links out of the project
        }
        let path = e.path();
        if ft.is_dir() {
            if (dir == root && NOT_WORKSPACE_TOP.contains(&name.as_str()))
                || NOT_WORKSPACE_ANY.contains(&name.as_str())
            {
                continue;
            }
            collect_files(root, &path, out);
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// One committed blueprint version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub seq: usize,
    pub hash: String,
    pub at_ms: u64,
    pub message: String,
}

/// Appends events to a run's log, durably.
pub struct RunWriter {
    file: File,
    log: EventLog,
    path: PathBuf,
}

impl RunWriter {
    fn open(path: &Path, log: EventLog) -> Result<RunWriter, String> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| io("open", path, e))?;
        Ok(RunWriter {
            file,
            log,
            path: path.to_path_buf(),
        })
    }

    pub fn run(&self) -> RunId {
        self.log.run()
    }

    pub fn log(&self) -> &EventLog {
        &self.log
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append, write, fsync. The event exists once this returns Ok.
    pub fn append(
        &mut self,
        kind: EventKind,
        agent: Option<&str>,
        note: impl Into<String>,
        data: String,
    ) -> Result<Event, String> {
        let e = self.log.append_with(kind, agent, note, data);
        let line = e.to_json_line();
        self.file
            .write_all(line.as_bytes())
            .and_then(|_| self.file.write_all(b"\n"))
            .map_err(|er| io("append", &self.path, er))?;
        self.file
            .sync_data()
            .map_err(|er| io("sync", &self.path, er))?;
        Ok(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(dir: &Path) -> Store {
        Store::open_at(dir, &dir.join(".state")).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wright-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn events_survive_reopen_and_torn_tails() {
        let dir = tmp("events");
        let store = st(&dir);
        let mut w = store.new_run().unwrap();
        assert_eq!(w.run(), 1);
        w.append(EventKind::RunStarted, None, "go", String::new())
            .unwrap();
        w.append(EventKind::AgentStarted, Some("A"), "a", r#"{"x":1}"#.into())
            .unwrap();
        drop(w);
        // Simulate a crash mid-write: a torn trailing line.
        let p = store.run_dir(1).join("events.jsonl");
        let mut f = OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"{\"seq\":3,\"ru").unwrap();
        let log = store.read_events(1).unwrap();
        assert_eq!(log.len(), 2);
        assert_eq!(log.events()[1].agent.as_deref(), Some("A"));
        assert_eq!(store.new_run().unwrap().run(), 2);
    }

    #[test]
    fn objects_are_content_addressed() {
        let store = st(&tmp("objects"));
        let h = store.put_object(b"hello").unwrap();
        assert_eq!(h, hash::blake3_hex(b"hello"));
        assert_eq!(store.get_object(&h).unwrap(), b"hello");
        assert!(store.get_object("../../etc/passwd").is_err());
    }

    #[test]
    fn cache_entries_round_trip() {
        let store = st(&tmp("cache"));
        let e = CacheEntry {
            key: "k".repeat(64),
            artifacts: vec![("a.json".into(), "h".repeat(64))],
            cost_micro_usd: 1234,
            produced_by_run: 7,
        };
        store.cache_put(&e).unwrap();
        assert_eq!(store.cache_get(&e.key), Some(e));
    }

    #[test]
    fn blueprint_commits_dedupe_and_list() {
        let store = st(&tmp("bp"));
        let h1 = store.commit_blueprint("meta {}\n", "first").unwrap();
        store.commit_blueprint("meta {}\n", "same again").unwrap();
        let h2 = store
            .commit_blueprint("meta { name \"x\" }\n", "second")
            .unwrap();
        let hist = store.blueprint_history();
        assert_eq!(hist.len(), 2);
        assert_eq!(
            (hist[0].hash.as_str(), hist[1].hash.as_str()),
            (h1.as_str(), h2.as_str())
        );
        assert_eq!(store.blueprint_at(&h1).unwrap(), "meta {}\n");
    }

    #[test]
    fn approvals_round_trip_across_handles() {
        let dir = tmp("approvals");
        let a = st(&dir);
        a.post_approval(3, 1, "Mailer", "wants to send").unwrap();
        let b = st(&dir); // another process, same project
        assert_eq!(b.pending_approvals().len(), 1);
        b.answer_approval(3, 1, true).unwrap();
        assert_eq!(a.approval_answer(3, 1), Some(true));
        assert!(a.pending_approvals().is_empty());
    }

    #[test]
    fn workspace_hash_ignores_state_and_follows_content() {
        let dir = tmp("ws");
        let store = st(&dir);
        fs::write(dir.join("a.py"), "x = 1").unwrap();
        let h1 = store.workspace_hash();
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::write(dir.join("logs/run.log"), "noise").unwrap();
        assert_eq!(h1, store.workspace_hash(), "logs are not the workspace");
        fs::write(dir.join("a.py"), "x = 2").unwrap();
        assert_ne!(h1, store.workspace_hash());
    }

    #[test]
    fn spend_is_summed_per_day() {
        let store = st(&tmp("spend"));
        store.record_spend("2026-10-20", 1, 100).unwrap();
        store.record_spend("2026-10-20", 2, 250).unwrap();
        store.record_spend("2026-10-21", 3, 999).unwrap();
        assert_eq!(store.spent_on("2026-10-20"), 350);
    }

    /// Moving or renaming a project folder once started its history over
    /// (every run and receipt left behind under the old path). A move is
    /// followed; a copy — its original still there — starts fresh.
    #[test]
    fn a_moved_project_keeps_its_history_and_a_copy_does_not_take_it() {
        let _env = crate::TEST_ENV_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let base = tmp("moves");
        let home = base.join("home");
        std::env::set_var("WRIGHT_HOME", &home);
        std::env::remove_var("WRIGHT_STORE");
        let plan = "meta { name \"moves\" }\nintent { summary \"s\" confirmed \"v1\" }\nagent A { goal \"g\" }\n";
        let canonical = |dir: &Path| {
            let bp = wright_core::blueprint::parse::blueprint(
                &fs::read_to_string(dir.join("blueprint.kdl")).unwrap(),
            )
            .unwrap();
            wright_core::blueprint::canon::canonical(&bp)
        };

        let first = base.join("first");
        fs::create_dir_all(&first).unwrap();
        fs::write(first.join("blueprint.kdl"), plan).unwrap();
        let store = Store::open(&first).unwrap();
        store
            .commit_blueprint(&canonical(&first), "confirmed")
            .unwrap();
        store.new_run().unwrap();
        assert_eq!(store.runs(), vec![1]);

        // A copy, with the original still in place: its own, empty history.
        let copy = base.join("copy");
        fs::create_dir_all(&copy).unwrap();
        fs::write(copy.join("blueprint.kdl"), plan).unwrap();
        assert!(
            Store::open(&copy).unwrap().runs().is_empty(),
            "a copy starts fresh"
        );
        assert_eq!(
            Store::open(&first).unwrap().runs(),
            vec![1],
            "the original keeps its own"
        );

        // A move: the old folder is gone, the plan is the same.
        let moved = base.join("renamed");
        fs::rename(&first, &moved).unwrap();
        let after = Store::open(&moved).unwrap();
        assert_eq!(after.runs(), vec![1], "the history followed the move");
        assert_eq!(
            fs::read_to_string(after.root().join(PLACE_FILE)).unwrap(),
            moved.canonicalize().unwrap().to_string_lossy()
        );

        // A different plan in a new folder never takes someone's history.
        let other = base.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(
            other.join("blueprint.kdl"),
            plan.replace("moves", "different"),
        )
        .unwrap();
        fs::remove_dir_all(&moved).unwrap();
        assert!(Store::open(&other).unwrap().runs().is_empty());

        std::env::remove_var("WRIGHT_HOME");
    }

    #[test]
    fn a_store_is_stamped_with_its_format() {
        let root = std::env::temp_dir().join(format!("wright-store-fmt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        let store_root = root.join("store");
        Store::open_at(&proj, &store_root).unwrap();
        assert_eq!(store_format(&store_root).unwrap(), Some(STORE_FORMAT));

        // A store from before stamps (history, no stamp) opens and is stamped.
        fs::remove_file(store_root.join(FORMAT_FILE)).unwrap();
        Store::open_at(&proj, &store_root).unwrap();
        assert_eq!(store_format(&store_root).unwrap(), Some(STORE_FORMAT));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_store_from_a_newer_wright_is_refused_and_left_alone() {
        let root = std::env::temp_dir().join(format!("wright-store-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        let store_root = root.join("store");
        fs::create_dir_all(&store_root).unwrap();
        let newer = format!("{FORMAT_NAME}{}\n", STORE_FORMAT + 1);
        fs::write(store_root.join(FORMAT_FILE), &newer).unwrap();
        let err = match Store::open_at(&proj, &store_root) {
            Ok(_) => panic!("a newer store was opened"),
            Err(e) => e,
        };
        assert!(
            err.contains("newer Wright") && err.contains("nothing was changed"),
            "{err}"
        );
        assert_eq!(
            fs::read_to_string(store_root.join(FORMAT_FILE)).unwrap(),
            newer
        );
        assert!(
            !store_root.join("runs").exists(),
            "not a single folder was added"
        );

        fs::write(store_root.join(FORMAT_FILE), "something else").unwrap();
        assert!(
            Store::open_at(&proj, &store_root).is_err(),
            "an unreadable stamp is not guessed at"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
