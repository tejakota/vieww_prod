//! The break-it check: proof that the checks can fail.
//!
//! A green test run is a claim, not proof. Agents write tests that pass
//! whatever the deliverable says (a real run's "sorted" check read
//! nothing and passed; another tested a copy of the report rather than
//! the file that ships). So after the Testwright reports PASS, Wright —
//! code, not a model — breaks each deliverable on purpose and reruns the
//! project's tests against it:
//!
//! - **emptied**: the file with nothing in it;
//! - **every number changed**: each run of digits altered in its last
//!   digit (`676.90` → `677.91`), when the file has numbers to check —
//!   binding when the plan carries promises (the person's sentences are
//!   what the checks must prove), noted otherwise;
//! - **lines reversed** (noted, not binding: order may not matter).
//!
//! The checks must fail on every binding breakage. If they still pass,
//! they do not check the deliverable, and the run is refused before the
//! Reviewer — with the reason, so the Testwright's retry can fix it.
//! The original bytes are restored after every probe (and verified), and
//! every probe lands in the event log, so the receipt signs the proof.

use std::path::{Path, PathBuf};
use std::time::Duration;

use wright_core::hash;
use wright_tools::ToolCtx;

/// One deliberate breakage and whether the checks caught it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The deliverable, as `artifacts/<name>`.
    pub artifact: String,
    pub breakage: &'static str,
    pub caught: bool,
    /// A binding probe the checks must catch; others are recorded only.
    pub binding: bool,
}

/// The checks' teeth, as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teeth {
    pub probes: Vec<Probe>,
}

impl Teeth {
    /// The binding breakages the checks let through.
    pub fn escaped(&self) -> Vec<&Probe> {
        self.probes
            .iter()
            .filter(|p| p.binding && !p.caught)
            .collect()
    }

    /// Why the checks cannot be trusted, or None when they caught every
    /// binding breakage.
    pub fn refusal(&self) -> Option<String> {
        let escaped = self.escaped();
        if escaped.is_empty() {
            return None;
        }
        Some(format!(
            "the checks still pass on a broken deliverable ({}) — they do not check what ships; test the real files in artifacts/ against the data and the promises",
            escaped
                .iter()
                .map(|p| format!("{} {}", p.artifact, p.breakage))
                .collect::<Vec<_>>()
                .join("; ")
        ))
    }

    /// One line per probe, for the event log and `wright explain`.
    pub fn lines(&self) -> Vec<String> {
        self.probes
            .iter()
            .map(|p| {
                format!(
                    "{} {}: {}{}",
                    p.artifact,
                    p.breakage,
                    if p.caught { "caught" } else { "NOT caught" },
                    if p.binding {
                        ""
                    } else {
                        " (noted, not binding)"
                    }
                )
            })
            .collect()
    }
}

/// Each run of digits with its last digit moved by one (9 wraps to 0):
/// every number in the text changes, its shape kept.
pub fn shift_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, c) in chars.iter().enumerate() {
        let last_of_run =
            c.is_ascii_digit() && chars.get(i + 1).is_none_or(|n| !n.is_ascii_digit());
        if last_of_run {
            let d = c.to_digit(10).unwrap_or(0);
            out.push(char::from_digit((d + 1) % 10, 10).unwrap_or('0'));
        } else {
            out.push(*c);
        }
    }
    out
}

/// How many separate numbers the text holds.
fn numbers_in(text: &str) -> usize {
    let mut n = 0;
    let mut prev_digit = false;
    for c in text.chars() {
        let d = c.is_ascii_digit();
        if d && !prev_digit {
            n += 1;
        }
        prev_digit = d;
    }
    n
}

/// The breakages to try on a deliverable's bytes: (name, bytes, binding).
pub fn breakages(bytes: &[u8], promises: bool) -> Vec<(&'static str, Vec<u8>, bool)> {
    let mut out = vec![("emptied", Vec::new(), true)];
    let Ok(text) = std::str::from_utf8(bytes) else {
        return out; // binary: emptied is the probe a check must catch
    };
    if numbers_in(text) >= 3 {
        out.push((
            "with every number changed",
            shift_numbers(text).into_bytes(),
            promises,
        ));
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() >= 4 {
        let mut rev = lines.clone();
        rev.reverse();
        let mut joined = rev.join("\n");
        if text.ends_with('\n') {
            joined.push('\n');
        }
        if joined != text {
            out.push(("with its lines reversed", joined.into_bytes(), false));
        }
    }
    out
}

/// Puts a deliverable back as it was, whatever happens in between.
struct Restore {
    path: PathBuf,
    bytes: Vec<u8>,
}

impl Drop for Restore {
    fn drop(&mut self) {
        let _ = std::fs::write(&self.path, &self.bytes);
    }
}

/// Break each deliverable in turn and rerun the tests. `deliverables`
/// are names under `artifacts/`; `budget` bounds each test run.
/// Errors mean the check could not be done (tests would not run, or
/// failed as delivered) — the caller refuses on those too.
pub fn check(
    ctx: &ToolCtx,
    deliverables: &[String],
    promises: bool,
    budget: Duration,
) -> Result<Teeth, String> {
    let secs = budget.as_secs().max(1);
    let run = |what: &str| -> Result<bool, String> {
        let out = wright_tools::run_project_tests(ctx, secs)
            .map_err(|e| format!("the tests could not run {what}: {e}"))?;
        if out.timed_out {
            return Err(format!("the tests ran out of time {what}"));
        }
        Ok(out.success())
    };
    // As delivered, they must pass: the Testwright said so.
    if !run("on the deliverables as they are")? {
        return Err("the tests fail on the deliverables as they are, though the Testwright reported TESTS: PASS".into());
    }
    let mut probes = Vec::new();
    for name in deliverables {
        let path = ctx.project.join("artifacts").join(name);
        let Ok(original) = std::fs::read(&path) else {
            continue;
        };
        let before = hash::blake3_hex(&original);
        for (breakage, broken, binding) in breakages(&original, promises) {
            let restore = Restore {
                path: path.clone(),
                bytes: original.clone(),
            };
            std::fs::write(&path, &broken).map_err(|e| {
                format!(
                    "could not break {} to test the checks: {e}",
                    rel(&path, ctx)
                )
            })?;
            let passed = run(&format!("on artifacts/{name} {breakage}"));
            drop(restore);
            let passed = passed?;
            probes.push(Probe {
                artifact: format!("artifacts/{name}"),
                breakage,
                caught: !passed,
                binding,
            });
        }
        let after = std::fs::read(&path)
            .map(|b| hash::blake3_hex(&b))
            .unwrap_or_default();
        if after != before {
            return Err(format!(
                "artifacts/{name} could not be restored after the break-it check"
            ));
        }
    }
    Ok(Teeth { probes })
}

fn rel(path: &Path, ctx: &ToolCtx) -> String {
    path.strip_prefix(&ctx.project)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_changes_and_keeps_its_shape() {
        assert_eq!(
            shift_numbers("Total: $676.90 (10 rows)"),
            "Total: $677.91 (11 rows)"
        );
        assert_eq!(shift_numbers("9 and 19"), "0 and 10");
        assert_eq!(shift_numbers("no numbers"), "no numbers");
        assert_eq!(numbers_in("a 1 b 22 c 3.5"), 4);
    }

    #[test]
    fn breakages_bind_on_empty_and_numbers_only() {
        let report = "# Sales\nTotal: $676.90\n| South | $238.70 |\n| East | $177.75 |\n";
        let b = breakages(report.as_bytes(), true);
        let names: Vec<(&str, bool)> = b.iter().map(|(n, _, bind)| (*n, *bind)).collect();
        assert_eq!(
            names,
            vec![
                ("emptied", true),
                ("with every number changed", true),
                ("with its lines reversed", false)
            ]
        );
        // No promises: the numbers are noted, not binding.
        assert!(!breakages(report.as_bytes(), false)[1].2);
        // Prose with no numbers to check: only emptied binds.
        assert_eq!(breakages(b"A short poem.", true).len(), 1);
        // Binary: only emptied.
        assert_eq!(breakages(&[0xff, 0xfe, 0x00, 0x01], true).len(), 1);
    }

    /// A pass-through hand-off (an agent copying the input for the next
    /// one) is not what ships; only the end of the line is broken on
    /// purpose. A real plan's copy of sales.csv would otherwise have been
    /// emptied and its correct checks refused.
    #[test]
    fn only_final_outputs_are_what_ships() {
        let bp = wright_core::blueprint::parse::blueprint(
            "meta { name \"x\" }\nintent { summary \"s\" confirmed \"v1\" }\n\
             agent Source { goal \"pass it on\" out \"sales.csv\" }\n\
             agent Reporter { goal \"report\" in \"sales.csv\" out \"report.md\" }\n\
             edge from=\"Source\" to=\"Reporter\"\n",
        )
        .unwrap();
        assert_eq!(bp.final_outputs(), vec!["report.md".to_string()]);
        let ends_by_sending = wright_core::blueprint::parse::blueprint(
            "meta { name \"x\" }\nintent { summary \"s\" confirmed \"v1\" }\n\
             agent A { goal \"a\" out \"x.json\" }\nagent B { goal \"b\" in \"x.json\" }\n\
             edge from=\"A\" to=\"B\"\n",
        )
        .unwrap();
        assert_eq!(ends_by_sending.final_outputs(), vec!["x.json".to_string()]);
    }
}
