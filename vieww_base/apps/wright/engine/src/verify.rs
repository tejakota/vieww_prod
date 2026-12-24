//! `wright verify` (ADR-025): eight checks over a run receipt, four over
//! an export receipt (WR-15, ADR-046).
//!
//! A receipt is only worth something if a third party can check it:
//! a manager, a client, an auditor — anyone with the project and the
//! receipt, no model, no Wright account. This module IS that check.
//! `wright verify` prints one line per check and a verdict; each line
//! says what it compared, in words.
//!
//! The eight checks:
//!
//! 1. **The signature.** The receipt's exact JSON bytes (minus the
//!    signature field) are signed with Ed25519. Verify re-parses,
//!    re-serializes (the JSON writer is insertion-ordered, so the bytes
//!    come back identical), strips the signature field, and verifies
//!    against the embedded public key — reporting the key's provenance
//!    (os-keychain / env / local:generated / ephemeral) honestly. Then
//!    WHO signed: the key must be one this machine trusts (a `--key`
//!    named on the command line, a `trust` line in config.kdl, or this
//!    machine's own key). A valid signature by a stranger's key fails:
//!    anyone can edit a receipt and re-sign it with a fresh key.
//! 2. **The event log.** The receipt names the BLAKE3 of events.jsonl;
//!    hash the file as it is now and compare. A log edited after the
//!    fact fails here.
//! 3. **The artifacts.** Every artifact the receipt lists must be in
//!    the object store, byte-identical to its recorded hash; and every
//!    file in the project's artifacts/ dir that the receipt names must
//!    match too — or be the recorded output of a later run (the project
//!    moving on, not tampering). A file no run produced fails here, with
//!    both hashes named.
//! 4. **The inputs.** Receipt v2 records the hashes of every input the
//!    plan consumed; each one must still be in the store and byte-true.
//!    (Receipts v1 — from before this existed — are reported as such,
//!    not silently passed.)
//! 5. **The blueprint.** The receipt names the blueprint commit's hash;
//!    the store's history must contain it and the stored text must
//!    still parse. A plan nobody can reproduce fails here.
//! 6. **The identities.** Every task acted under its own identity: each
//!    one delegated by the receipt's signer, attesting to its calls, and
//!    every tool call in the log made under one of them, by its agent.
//! 7. **The sampling.** Receipt v3 signs the temperature, top_p and seed
//!    every model call asked for (WR-09); recomputed from the event log,
//!    the rows must match exactly. Receipts v2 are reported as predating
//!    the record, not silently passed.
//! 8. **Wright's own agents.** The receipt names each built-in agent that
//!    followed instructions edited on the machine that ran it, with the
//!    hash of the exact text; the run keeps that text, and it must hash
//!    true. "Ran as shipped" is said as plainly. Receipts from before the
//!    record are reported as such.
//!
//! An **export receipt** (`wright.export-receipt/1`, what `wright export`
//! writes beside the artifacts — WR-15, ADR-046) gets four checks of the
//! same kind: the signature over its exact bytes; every artifact it names
//! (the file beside the receipt and/or the store's content-addressed
//! copy) hashing to the signed sha256; the blueprint the packagings were
//! generated from, committed in the store's history; and, for a
//! Dockerfile, whether the base image is pinned by digest — with the
//! artifact's own `FROM` line read back to prove the pin is really in
//! the bytes, not just claimed in the JSON.

use std::path::Path;

use wright_core::hash;
use wright_core::sha256;
use wright_core::wire::json::{self, Value};
use wright_runtime::store::Store;

/// One check's outcome, in words a person can read aloud.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub note: String,
}

/// The full verdict over one receipt file.
#[derive(Debug, Clone)]
pub struct Verification {
    pub checks: Vec<Check>,
    /// All five passed.
    pub ok: bool,
    /// The receipt's run number, when it parsed.
    pub run: Option<u64>,
}

impl Verification {
    /// One line per check, plus the verdict — exactly what the CLI
    /// prints. Ends with a verdict line, not a trailing newline.
    pub fn report(&self) -> String {
        let mut out = String::new();
        for c in &self.checks {
            let mark = if c.ok { "OK" } else { "FAILED" };
            out.push_str(&format!("[{mark}] {}: {}\n", c.name, c.note));
        }
        out.push_str(if self.ok {
            "\nverified: every check passed. This receipt is evidence of what ran, what it touched and what it cost."
        } else {
            "\nNOT verified: at least one check failed. Do not trust this receipt; ask the person who ran it."
        });
        out
    }
}

/// Verify a receipt file in place, with its project's store.
pub fn receipt_file(project_dir: &Path, receipt: &Path) -> Verification {
    receipt_file_pinned(project_dir, receipt, &[])
}

/// [`receipt_file`], also trusting the public keys in `pins` (hex).
pub fn receipt_file_pinned(project_dir: &Path, receipt: &Path, pins: &[String]) -> Verification {
    let store = match Store::open(project_dir) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot open the project store: {e}")),
    };
    let text = std::fs::read_to_string(receipt).unwrap_or_default();
    if text.is_empty() {
        return fail(format!("cannot read {}", receipt.display()));
    }
    verify_text_pinned(&store, &text, pins)
}

/// Verify the latest (or a named) run of a project.
pub fn project_run(project_dir: &Path, run: Option<u64>) -> Result<Verification, String> {
    project_run_pinned(project_dir, run, &[])
}

/// [`project_run`], also trusting the public keys in `pins` (hex).
pub fn project_run_pinned(
    project_dir: &Path,
    run: Option<u64>,
    pins: &[String],
) -> Result<Verification, String> {
    let store = Store::open(project_dir)?;
    let run = match run {
        Some(r) => r,
        None => store
            .runs()
            .last()
            .copied()
            .ok_or("this project has no runs to verify")?,
    };
    let path = store.run_dir(run).join("receipt.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(verify_text_pinned(&store, &text, pins))
}

fn fail(note: String) -> Verification {
    Verification {
        checks: vec![Check {
            name: "receipt",
            ok: false,
            note,
        }],
        ok: false,
        run: None,
    }
}

// ── export receipts (WR-15, ADR-046) ──────────────────────────────

/// Verify an export receipt (`wright export`'s `receipt.json`) against
/// the project it came from: `wright verify <out>/receipt.json <project>`.
pub fn export_receipt_file(project_dir: &Path, receipt: &Path) -> Verification {
    export_receipt_file_pinned(project_dir, receipt, &[])
}

/// [`export_receipt_file`], also trusting the public keys in `pins`.
pub fn export_receipt_file_pinned(
    project_dir: &Path,
    receipt: &Path,
    pins: &[String],
) -> Verification {
    let store = match Store::open(project_dir) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot open the project store: {e}")),
    };
    let text = std::fs::read_to_string(receipt).unwrap_or_default();
    if text.is_empty() {
        return fail(format!("cannot read {}", receipt.display()));
    }
    // Artifacts are checked beside the receipt (wherever it now lives)
    // and in the store (which is where the durable copies are).
    let dir = receipt
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    verify_export_text_pinned(&store, &text, &dir, pins)
}

/// The whole thing, over an export receipt's JSON: the signature over
/// its exact bytes, every artifact it names (file beside the receipt
/// and/or the store's content-addressed copy), the blueprint it was
/// generated from, and — for a Dockerfile — whether the base image is
/// pinned by digest and the artifact really says `FROM …@digest`.
pub fn verify_export_text_pinned(
    store: &Store,
    text: &str,
    receipt_dir: &Path,
    pins: &[String],
) -> Verification {
    let v = match json::parse(text) {
        Ok(v) => v,
        Err(e) => return fail(format!("the receipt is not valid JSON ({e})")),
    };
    if v.str_of("format") != Some("wright.export-receipt/1") {
        return fail(
            "the receipt is not an export receipt (format wright.export-receipt/1)".into(),
        );
    }
    let mut checks = Vec::new();
    let sig_ok = check_signature(&v, &mut checks, pins);
    let artifacts_ok = check_export_artifacts(store, &v, receipt_dir, &mut checks);
    let blueprint_ok = check_export_blueprint(store, &v, &mut checks);
    let image_ok = check_export_base_image(store, &v, receipt_dir, &mut checks);
    Verification {
        ok: sig_ok && artifacts_ok && blueprint_ok && image_ok,
        checks,
        run: None,
    }
}

/// The bytes of one artifact row: the file beside the receipt if it is
/// still there, else the store's copy. `None` = nobody can witness it.
fn export_artifact_bytes(
    store: &Store,
    receipt_dir: &Path,
    row: &Value,
) -> Option<Result<Vec<u8>, String>> {
    let name = row.str_of("name").unwrap_or("");
    let blake3 = row.str_of("blake3").unwrap_or("");
    if let Ok(bytes) = std::fs::read(receipt_dir.join(name)) {
        return Some(Ok(bytes));
    }
    if blake3.is_empty() {
        return None;
    }
    store.get_object(blake3).ok().map(Ok)
}

fn check_export_artifacts(
    store: &Store,
    v: &Value,
    receipt_dir: &Path,
    checks: &mut Vec<Check>,
) -> bool {
    let Some(rows) = v
        .get("artifacts")
        .and_then(|a| a.as_arr().map(|x| x.to_vec()))
    else {
        checks.push(Check {
            name: "artifacts",
            ok: false,
            note: "the receipt names no artifacts".into(),
        });
        return false;
    };
    if rows.is_empty() {
        checks.push(Check {
            name: "artifacts",
            ok: false,
            note: "the receipt records an export that made nothing".into(),
        });
        return false;
    }
    let mut ok = true;
    let mut beside = 0usize;
    let mut in_store = 0usize;
    let mut problems: Vec<String> = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let name = row.str_of("name").unwrap_or("").to_string();
        let claimed = row.str_of("sha256").unwrap_or("").to_string();
        let blake3 = row.str_of("blake3").unwrap_or("").to_string();
        if name.is_empty() || claimed.is_empty() || blake3.is_empty() {
            problems.push(format!("artifact {n} is malformed (name, sha256, blake3)"));
            ok = false;
            continue;
        }
        match export_artifact_bytes(store, receipt_dir, row) {
            None => {
                problems.push(format!(
                    "'{name}' is gone: not beside the receipt, and the store holds no object {}",
                    hash::short(&blake3)
                ));
                ok = false;
            }
            Some(Err(e)) => {
                problems.push(format!("'{name}': {e}"));
                ok = false;
            }
            Some(Ok(bytes)) => {
                let now = sha256::hex(&bytes);
                if receipt_dir.join(&name).exists() {
                    beside += 1;
                } else {
                    in_store += 1;
                }
                if now != claimed {
                    problems.push(format!(
                        "'{name}' changed after the receipt was signed: it says {}, the bytes are {}",
                        hash::short(&claimed),
                        hash::short(&now)
                    ));
                    ok = false;
                }
            }
        }
    }
    if ok {
        checks.push(Check {
            name: "artifacts",
            ok: true,
            note: format!(
                "{} artifact(s): every one still hashes to its signed sha256 — {beside} beside the receipt, {in_store} only in the store",
                rows.len()
            ),
        });
    } else {
        checks.push(Check {
            name: "artifacts",
            ok: false,
            note: problems.join("; "),
        });
    }
    ok
}

fn check_export_blueprint(store: &Store, v: &Value, checks: &mut Vec<Check>) -> bool {
    let Some(commit) = v.str_of("blueprint") else {
        checks.push(Check {
            name: "blueprint",
            ok: false,
            note: "the receipt names no blueprint commit".into(),
        });
        return false;
    };
    match store.blueprint_at(commit) {
        Ok(text) => match wright_core::blueprint::parse::blueprint(&text) {
            Ok(_) => {
                let in_history = store.blueprint_history().iter().any(|c| c.hash == commit);
                if in_history {
                    checks.push(Check {
                        name: "blueprint",
                        ok: true,
                        note: format!(
                            "the packagings were generated from the committed plan {}",
                            hash::short(commit)
                        ),
                    });
                    true
                } else {
                    checks.push(Check {
                        name: "blueprint",
                        ok: false,
                        note: format!(
                            "the blueprint {} parses, but the store's history does not list it",
                            hash::short(commit)
                        ),
                    });
                    false
                }
            }
            Err(e) => {
                checks.push(Check {
                    name: "blueprint",
                    ok: false,
                    note: format!("the committed blueprint no longer parses: {e}"),
                });
                false
            }
        },
        Err(e) => {
            checks.push(Check {
                name: "blueprint",
                ok: false,
                note: format!(
                    "the receipt names blueprint {}, which is not in the store: {e}",
                    hash::short(commit)
                ),
            });
            false
        }
    }
}

/// For a Dockerfile row: is the base image pinned by digest, and does
/// the artifact itself carry that `FROM` line? A receipt that claims a
/// pin its artifact lacks — or an artifact quietly re-tagged after
/// signing — fails here.
fn check_export_base_image(
    store: &Store,
    v: &Value,
    receipt_dir: &Path,
    checks: &mut Vec<Check>,
) -> bool {
    let Some(rows) = v
        .get("artifacts")
        .and_then(|a| a.as_arr().map(|x| x.to_vec()))
    else {
        checks.push(Check {
            name: "base image",
            ok: true,
            note: "no container packaging in this export".into(),
        });
        return true;
    };
    let mut ok = true;
    let mut notes: Vec<String> = Vec::new();
    let mut saw_docker = false;
    for row in &rows {
        if row.str_of("kind") != Some("docker") {
            continue;
        }
        saw_docker = true;
        let image = row.str_of("base_image").unwrap_or("").to_string();
        let digest = row.str_of("digest").unwrap_or("").to_string();
        if image.is_empty() {
            notes.push("the Dockerfile row records no base image".into());
            ok = false;
            continue;
        }
        match export_artifact_bytes(store, receipt_dir, row) {
            Some(Ok(bytes)) => {
                let text = String::from_utf8_lossy(&bytes);
                if digest.is_empty() {
                    notes.push(format!(
                        "{image} NOT pinned — the Dockerfile builds from the moving tag, and says so in its header"
                    ));
                    if !text.contains(&format!("\nFROM {image}\n"))
                        && !text.starts_with(&format!("FROM {image}\n"))
                    {
                        notes.push(format!(
                            "… but the signed Dockerfile does not build from '{image}' as claimed"
                        ));
                        ok = false;
                    }
                } else {
                    let from = format!("FROM {image}@{digest}");
                    if text.contains(&from) {
                        notes.push(format!("{image} pinned by digest {digest}"));
                    } else {
                        notes.push(format!(
                            "the receipt pins {image}@{digest}, but the signed Dockerfile carries no such FROM line"
                        ));
                        ok = false;
                    }
                }
            }
            _ => {
                // Already failed in the artifacts check; say it plainly here too.
                notes.push(format!(
                    "{image}: the Dockerfile itself is gone, so its FROM line cannot be checked"
                ));
                ok = false;
            }
        }
    }
    if !saw_docker {
        notes.push("no container packaging in this export".into());
    }
    checks.push(Check {
        name: "base image",
        ok,
        note: notes.join("; "),
    });
    ok
}

/// The whole thing. `text` is the receipt's JSON; the store must be the
/// project's own (artifacts, objects, blueprint history).
pub fn verify_text(store: &Store, text: &str) -> Verification {
    verify_text_pinned(store, text, &[])
}

/// [`verify_text`], also trusting the public keys in `pins` (hex).
pub fn verify_text_pinned(store: &Store, text: &str, pins: &[String]) -> Verification {
    let v = match json::parse(text) {
        Ok(v) => v,
        Err(e) => return fail(format!("the receipt is not valid JSON ({e})")),
    };
    let fmt = v.str_of("format").unwrap_or("");
    if fmt != "wright.run-receipt/3" && fmt != "wright.run-receipt/2" {
        return fail(format!(
            "the receipt says its format is '{}', not wright.run-receipt/3 (or /2). v1 receipts predate signatures and input hashes; ask for a fresh run.",
            if fmt.is_empty() { "missing" } else { fmt }
        ));
    }
    let run = v.get("run").and_then(|r| r.as_u64());
    let mut checks = Vec::new();

    // 1. The signature over the exact bytes, minus the signature field.
    let sig_ok = check_signature(&v, &mut checks, pins);

    // 2. The event log's hash.
    let events_ok = match run {
        Some(r) => {
            let path = store.run_dir(r).join("events.jsonl");
            let bytes = std::fs::read(&path);
            match bytes {
                Ok(b) => {
                    let now_hash = hash::blake3_hex(&b);
                    let claimed = v.str_of("events_blake3").unwrap_or("");
                    if claimed.is_empty() {
                        checks.push(Check {
                            name: "event log",
                            ok: false,
                            note: "the receipt names no event-log hash".into(),
                        });
                        false
                    } else if now_hash == claimed {
                        checks.push(Check {
                            name: "event log",
                            ok: true,
                            note: format!(
                                "events.jsonl still hashes to {} as signed",
                                hash::short(&now_hash)
                            ),
                        });
                        true
                    } else {
                        checks.push(Check { name: "event log", ok: false, note: format!("the event log changed after the receipt was signed: receipt says {}, the file now is {}", hash::short(claimed), hash::short(&now_hash)) });
                        false
                    }
                }
                Err(e) => {
                    checks.push(Check {
                        name: "event log",
                        ok: false,
                        note: format!("cannot read {}: {e}", path.display()),
                    });
                    false
                }
            }
        }
        None => {
            checks.push(Check {
                name: "event log",
                ok: false,
                note: "the receipt names no run".into(),
            });
            false
        }
    };

    // 3. The artifacts: recorded hashes vs the object store and the
    //    project's artifacts/ directory.
    let artifacts_ok = check_artifacts(store, &v, &mut checks);

    // 4. The inputs: every consumed input recorded with a hash that
    //    still resolves in the store.
    let inputs_ok = check_inputs(store, &v, &mut checks);

    // 5. The blueprint commit.
    let blueprint_ok = match v.str_of("blueprint") {
        Some(commit) if !commit.is_empty() => match store.blueprint_at(commit) {
            Ok(text) => match wright_core::blueprint::parse::blueprint(&text) {
                Ok(_) => {
                    let in_history = store.blueprint_history().iter().any(|c| c.hash == commit);
                    if in_history {
                        checks.push(Check {
                            name: "blueprint",
                            ok: true,
                            note: format!(
                                "the plan is committed in this project's history as {}",
                                hash::short(commit)
                            ),
                        });
                        true
                    } else {
                        checks.push(Check { name: "blueprint", ok: false, note: format!("the blueprint {} exists but the store's history does not list it; the log was truncated or forged", hash::short(commit)) });
                        false
                    }
                }
                Err(e) => {
                    checks.push(Check {
                        name: "blueprint",
                        ok: false,
                        note: format!("the committed blueprint no longer parses: {e}"),
                    });
                    false
                }
            },
            Err(e) => {
                checks.push(Check {
                    name: "blueprint",
                    ok: false,
                    note: format!(
                        "the receipt names blueprint {}, which is not in the store: {e}",
                        hash::short(commit)
                    ),
                });
                false
            }
        },
        _ => {
            checks.push(Check {
                name: "blueprint",
                ok: false,
                note: "the receipt names no blueprint commit".into(),
            });
            false
        }
    };

    // 6. The identities: every task acted under an identity this
    //    receipt's signer delegated, each attests to its own calls, and
    //    the log's tool calls match those attestations one for one.
    let identities_ok = check_identities(store, &v, run, &mut checks);

    // 7. Sampling (WR-09): the signed rows are exactly what the event
    //    log's model calls asked for. A v2 receipt predates the record;
    //    that is said, not hidden.
    let sampling_ok = check_sampling(store, &v, fmt, run, &mut checks);

    // 8. Wright's own agents: as shipped, or edited — and if edited, the
    //    kept text must be the text whose hash was signed.
    let agents_ok = check_agent_edits(store, &v, run, &mut checks);

    Verification {
        ok: sig_ok
            && events_ok
            && artifacts_ok
            && inputs_ok
            && blueprint_ok
            && identities_ok
            && sampling_ok
            && agents_ok,
        checks,
        run,
    }
}

fn check_agent_edits(store: &Store, v: &Value, run: Option<u64>, checks: &mut Vec<Check>) -> bool {
    let Some(edits) = v.get("agent_edits").and_then(Value::as_arr) else {
        checks.push(Check {
            name: "agents",
            ok: true,
            note: "not recorded: this receipt predates the record of edited agent instructions"
                .into(),
        });
        return true;
    };
    if edits.is_empty() {
        checks.push(Check {
            name: "agents",
            ok: true,
            note: "Wright's own agents ran as shipped".into(),
        });
        return true;
    }
    let mut ok = true;
    let mut said = Vec::new();
    for e in edits {
        let (Some(agent), Some(want)) = (e.str_of("agent"), e.str_of("blake3")) else {
            ok = false;
            said.push("an entry without its agent or hash".to_string());
            continue;
        };
        // Names are Wright's own (letters only); anything else is not ours.
        if !agent.chars().all(|c| c.is_ascii_alphanumeric()) {
            ok = false;
            said.push(format!("'{agent}' is not one of Wright's agents"));
            continue;
        }
        let kept = run.and_then(|r| {
            std::fs::read(
                store
                    .run_dir(r)
                    .join("agent-edits")
                    .join(format!("{agent}.md")),
            )
            .ok()
        });
        match kept {
            Some(bytes) if hash::blake3_hex(&bytes) == want => {
                said.push(format!("the {agent} followed edited instructions (blake3 {}, kept with the run)", hash::short(want)));
            }
            Some(_) => {
                ok = false;
                said.push(format!("the {agent}'s kept instructions do not match the signed hash"));
            }
            None => said.push(format!(
                "the {agent} followed edited instructions (blake3 {}); the text is not here to compare",
                hash::short(want)
            )),
        }
    }
    checks.push(Check {
        name: "agents",
        ok,
        note: said.join("; "),
    });
    ok
}

fn check_sampling(
    store: &Store,
    v: &Value,
    fmt: &str,
    run: Option<u64>,
    checks: &mut Vec<Check>,
) -> bool {
    if fmt == "wright.run-receipt/2" {
        checks.push(Check {
            name: "sampling",
            ok: true,
            note: "not recorded: a v2 receipt predates sampling records (temperature, top_p, seed); a fresh run records them".into(),
        });
        return true;
    }
    let Some(claimed) = v.get("sampling") else {
        checks.push(Check {
            name: "sampling",
            ok: false,
            note: "the v3 receipt has no sampling record".into(),
        });
        return false;
    };
    let Some(run) = run else {
        return false;
    };
    let events = match store.read_events(run) {
        Ok(log) => log.events().to_vec(),
        Err(e) => {
            checks.push(Check {
                name: "sampling",
                ok: false,
                note: format!("cannot read the event log: {e}"),
            });
            return false;
        }
    };
    let recomputed = crate::firing::sampling_rows(&events);
    if json::to_string(&recomputed) == json::to_string(claimed) {
        let n = claimed.as_arr().map_or(0, <[Value]>::len);
        let pinned = claimed.as_arr().is_some_and(|rows| {
            rows.iter().any(|r| {
                ["temperature", "top_p", "seed"]
                    .iter()
                    .any(|k| !matches!(r.get(k), None | Some(Value::Null)))
            })
        });
        checks.push(Check {
            name: "sampling",
            ok: true,
            note: format!(
                "{n} sampling setting(s) recorded, matching the model calls in the log{}",
                if pinned {
                    ""
                } else {
                    " (all provider defaults)"
                }
            ),
        });
        true
    } else {
        checks.push(Check {
            name: "sampling",
            ok: false,
            note: "the receipt's sampling record does not match the model calls in the event log"
                .into(),
        });
        false
    }
}

fn check_signature(v: &Value, checks: &mut Vec<Check>, pins: &[String]) -> bool {
    let Some(sig) = v.get("signature") else {
        checks.push(Check {
            name: "signature",
            ok: false,
            note: "the receipt carries no signature".into(),
        });
        return false;
    };
    let public_hex = sig.str_of("public_key").unwrap_or("");
    let value_hex = sig.str_of("value").unwrap_or("");
    let provenance = sig.str_of("provenance").unwrap_or("unknown");
    if public_hex.len() != 64 || value_hex.len() != 128 {
        checks.push(Check {
            name: "signature",
            ok: false,
            note: "the signature block is malformed (key or signature is not the right length)"
                .into(),
        });
        return false;
    }
    // Re-serialize the receipt WITHOUT the signature field. The writer is
    // insertion-ordered, so a re-parsed receipt serializes to the exact
    // bytes that were signed.
    let mut fields_out: Vec<(String, Value)> = Vec::new();
    if let Value::Obj(fields) = v {
        for (k, val) in fields {
            if k != "signature" {
                fields_out.push((k.clone(), val.clone()));
            }
        }
    }
    let stripped = Value::Obj(fields_out);
    let bytes = json::to_string(&stripped);
    let unhex = |h: &str, n: usize| -> Option<Vec<u8>> {
        if h.len() != n * 2 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        (0..n)
            .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).ok())
            .collect()
    };
    let (Some(key), Some(sig_bytes)) = (unhex(public_hex, 32), unhex(value_hex, 64)) else {
        checks.push(Check {
            name: "signature",
            ok: false,
            note: "the signature block is not valid hex".into(),
        });
        return false;
    };
    let mut key_arr = [0u8; 32];
    key_arr.copy_from_slice(&key);
    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    if wright_core::ed25519::verify(&key_arr, bytes.as_bytes(), &sig_arr) {
        let worth = match provenance {
            "os-keychain" => "an OS-keychain key — the strongest home",
            "env" => "an environment-provided key (CI or a server)",
            "local:generated" => {
                "a key generated on the signer's machine (weaker than an OS keychain, and says so)"
            }
            "ephemeral" => {
                "a key that lasted one process — only useful for replaying the same session"
            }
            other => other,
        };
        match wright_runtime::signing::signer(public_hex, pins) {
            Ok(who) => {
                checks.push(Check { name: "signature", ok: true, note: format!("Ed25519 signature by {} — {who} — verifies over the receipt's exact bytes ({}). The key is {worth}", hash::short(public_hex), provenance) });
                true
            }
            Err(why) => {
                checks.push(Check {
                    name: "signature",
                    ok: false,
                    note: format!("the signature matches the receipt's bytes, but {why}"),
                });
                false
            }
        }
    } else {
        checks.push(Check {
            name: "signature",
            ok: false,
            note: "the signature does NOT match the receipt's bytes — the receipt was edited after it was signed".into(),
        });
        false
    }
}

fn check_identities(store: &Store, v: &Value, run: Option<u64>, checks: &mut Vec<Check>) -> bool {
    let Some(list) = v
        .get("identities")
        .and_then(|a| a.as_arr().map(|x| x.to_vec()))
    else {
        checks.push(Check {
            name: "identities",
            ok: true,
            note: "not recorded — this receipt predates task-scoped identities".into(),
        });
        return true;
    };
    let signer = v
        .get("signature")
        .and_then(|s| s.str_of("public_key"))
        .unwrap_or("");
    let mut by_did: std::collections::BTreeMap<String, (String, u64)> =
        std::collections::BTreeMap::new();
    for id in &list {
        match wright_runtime::identity::verify_closed(id, signer) {
            Ok(agent) => {
                by_did.insert(
                    id.str_of("did").unwrap_or("").to_string(),
                    (agent, id.get("calls").and_then(|n| n.as_u64()).unwrap_or(0)),
                );
            }
            Err(e) => {
                checks.push(Check {
                    name: "identities",
                    ok: false,
                    note: e,
                });
                return false;
            }
        }
    }
    // The log's calls, per identity.
    let mut seen: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    if let Some(log) = run.and_then(|r| store.read_events(r).ok()) {
        for e in log.events() {
            if e.kind != wright_core::events::EventKind::ToolCalled {
                continue;
            }
            let Some(did) = e
                .data_value()
                .and_then(|d| d.str_of("identity").map(String::from))
            else {
                continue;
            };
            if did.is_empty() {
                continue;
            }
            match by_did.get(&did) {
                Some((agent, _)) if Some(agent.as_str()) == e.agent.as_deref() => {
                    *seen.entry(did).or_insert(0) += 1
                }
                Some((agent, _)) => {
                    checks.push(Check {
                        name: "identities",
                        ok: false,
                        note: format!(
                            "a call by {} was made under {agent}'s identity",
                            e.agent.as_deref().unwrap_or("?")
                        ),
                    });
                    return false;
                }
                None => {
                    checks.push(Check {
                        name: "identities",
                        ok: false,
                        note: format!(
                            "a call in the log was made under {}, which this machine never issued",
                            hash::short(&did)
                        ),
                    });
                    return false;
                }
            }
        }
    }
    for (did, (agent, calls)) in &by_did {
        let logged = seen.get(did).copied().unwrap_or(0);
        if logged != *calls {
            checks.push(Check {
                name: "identities",
                ok: false,
                note: format!(
                    "{agent}'s identity attests to {calls} call(s), but the log shows {logged}"
                ),
            });
            return false;
        }
    }
    let total: u64 = by_did.values().map(|(_, c)| c).sum();
    checks.push(Check {
        name: "identities",
        ok: true,
        note: format!("{} task-scoped identit{}, each delegated by the signer and revoked at its task's end; all {total} tool call(s) in the log were made under them", by_did.len(), if by_did.len() == 1 { "y" } else { "ies" }),
    });
    true
}

fn check_artifacts(store: &Store, v: &Value, checks: &mut Vec<Check>) -> bool {
    let Some(list) = v
        .get("artifacts")
        .and_then(|a| a.as_arr().map(|x| x.to_vec()))
    else {
        checks.push(Check {
            name: "artifacts",
            ok: false,
            note: "the receipt lists no artifacts".into(),
        });
        return false;
    };
    if list.is_empty() {
        checks.push(Check {
            name: "artifacts",
            ok: true,
            note: "the run produced no artifacts; nothing to check".into(),
        });
        return true;
    }
    let mut all_ok = true;
    let mut notes = Vec::new();
    for a in &list {
        let Some(name) = a.str_of("name") else {
            continue;
        };
        let Some(claimed) = a.str_of("blake3") else {
            continue;
        };
        // (a) in the object store, byte-true
        match store.get_object(claimed) {
            Ok(bytes) if hash::blake3_hex(&bytes) == claimed => {}
            Ok(_) => {
                all_ok = false;
                notes.push(format!(
                    "the stored copy of {name} no longer matches its hash"
                ));
                continue;
            }
            Err(e) => {
                all_ok = false;
                notes.push(format!("the store cannot serve {name}'s object: {e}"));
                continue;
            }
        }
        // (b) on disk in the project, matching
        let path = store.project_dir.join("artifacts").join(name);
        match std::fs::read(&path) {
            Ok(bytes) => {
                let now = hash::blake3_hex(&bytes);
                if now == claimed {
                    continue;
                }
                // A later run writing the same artifact is the project
                // moving on, not tampering: the store copy checked above
                // is this run's durable witness. Only a file no run made
                // is a swap.
                let this_run = v.get("run").and_then(|r| r.as_u64()).unwrap_or(0);
                if let Some(later) = later_producer(store, this_run, name, &now) {
                    notes.push(format!(
                        "artifacts/{name} was since replaced by run {later}'s output (this run's copy is intact in the store)"
                    ));
                    continue;
                }
                all_ok = false;
                notes.push(format!(
                    "artifacts/{name} was swapped after the run: receipt says {}, file now is {} — and no later run produced it",
                    hash::short(claimed),
                    hash::short(&now)
                ));
            }
            Err(_) => {
                // Absent on disk is not tampering (later runs move on);
                // the store copy above is the durable witness.
                notes.push(format!(
                    "artifacts/{name} is no longer in the project (kept in the store as {}) — fine",
                    hash::short(claimed)
                ));
            }
        }
    }
    if all_ok {
        let mut note = format!(
            "{} artifact(s) are byte-identical to their recorded hashes in the store",
            list.len()
        );
        if !notes.is_empty() {
            note.push_str(" (");
            note.push_str(&notes.join("; "));
            note.push(')');
        }
        checks.push(Check {
            name: "artifacts",
            ok: true,
            note,
        });
        true
    } else {
        checks.push(Check {
            name: "artifacts",
            ok: false,
            note: notes.join("; "),
        });
        false
    }
}

/// The first run after `run` whose receipt lists `name` with hash `now`
/// and whose object the store still holds byte-true: proof that the file
/// on disk is that run's output rather than an edit nobody recorded.
fn later_producer(store: &Store, run: u64, name: &str, now: &str) -> Option<u64> {
    for later in store.runs().into_iter().filter(|r| *r > run) {
        let Ok(text) = std::fs::read_to_string(store.run_dir(later).join("receipt.json")) else {
            continue;
        };
        let Ok(r) = json::parse(&text) else { continue };
        let listed = r
            .get("artifacts")
            .and_then(|a| a.as_arr())
            .is_some_and(|arts| {
                arts.iter()
                    .any(|a| a.str_of("name") == Some(name) && a.str_of("blake3") == Some(now))
            });
        if listed
            && store
                .get_object(now)
                .is_ok_and(|bytes| hash::blake3_hex(&bytes) == now)
        {
            return Some(later);
        }
    }
    None
}

fn check_inputs(store: &Store, v: &Value, checks: &mut Vec<Check>) -> bool {
    let Some(list) = v.get("inputs").and_then(|a| a.as_arr().map(|x| x.to_vec())) else {
        checks.push(Check {
            name: "inputs",
            ok: false,
            note: "the receipt records no inputs (v2 receipts always do — this one is malformed)"
                .into(),
        });
        return false;
    };
    if list.is_empty() {
        checks.push(Check {
            name: "inputs",
            ok: true,
            note: "the plan consumed no upstream inputs; nothing to check".into(),
        });
        return true;
    }
    let mut all_ok = true;
    let mut bad = Vec::new();
    for i in &list {
        let Some(name) = i.str_of("name") else {
            continue;
        };
        let Some(claimed) = i.str_of("blake3") else {
            continue;
        };
        match store.get_object(claimed) {
            Ok(bytes) if hash::blake3_hex(&bytes) == claimed => {}
            _ => {
                all_ok = false;
                bad.push(format!("{name} ({})", hash::short(claimed)));
            }
        }
    }
    if all_ok {
        checks.push(Check {
            name: "inputs",
            ok: true,
            note: format!(
                "all {} recorded input(s) resolve in the object store, byte-true",
                list.len()
            ),
        });
        true
    } else {
        checks.push(Check {
            name: "inputs",
            ok: false,
            note: format!(
                "these recorded inputs are gone or corrupt in the store: {}",
                bad.join(", ")
            ),
        });
        false
    }
}

/// WR-17: the documents that describe `wright verify` say how many checks
/// it makes, and that number is the one the code makes.
#[cfg(test)]
mod docs_agree {
    const WORDS: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];

    #[test]
    fn the_check_count_is_the_same_in_code_module_doc_and_readme() {
        let src = include_str!("verify.rs");
        let in_code = src
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                t.starts_with("// ")
                    && t[3..]
                        .split_once(". ")
                        .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
            })
            .count();
        let in_doc = src
            .lines()
            .filter(|l| {
                l.strip_prefix("//! ")
                    .and_then(|t| t.split_once(". **"))
                    .is_some_and(|(n, _)| n.parse::<u32>().is_ok())
            })
            .count();
        assert_eq!(
            in_code, in_doc,
            "verify.rs makes {in_code} checks; its doc lists {in_doc}"
        );
        let word = WORDS[in_code];
        assert!(src.contains(&format!("{word} checks over a run receipt")));
        let readme = include_str!("../../README.md");
        for (n, w) in WORDS.iter().enumerate() {
            if n != in_code {
                assert!(
                    !readme.contains(&format!("{w} checks over"))
                        && !readme.contains(&format!("`wright verify`'s {w} checks")),
                    "README.md still says {w} checks; the code makes {word}"
                );
            }
        }
        assert!(
            readme.contains(&format!("{word} checks")),
            "README.md does not state the {word} checks"
        );
    }

    #[test]
    fn architecture_does_not_promise_what_the_code_refuses() {
        let arch = include_str!("../../docs/ARCHITECTURE.md");
        assert!(
            !arch.contains("install with a warning badge"),
            "ARCHITECTURE.md says unsigned recipes install; recipe.rs refuses them"
        );
    }
}
