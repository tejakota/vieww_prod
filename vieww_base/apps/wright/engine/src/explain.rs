//! `wright explain` — the one-screen story of a run (the memo's
//! "explain any run in one screen").
//!
//! "What happened while I slept" is the question a scheduled run has to
//! answer before a person trusts it. The event spine already knows
//! everything; this module only has to TELL it, in the order a person
//! asks:
//!
//! ```text
//! The plan: what this project is, and what the plan promised
//! What ran: each task, one line — what it did, what it cost
//! What it sent: every world-touching call, with the outcome
//! What it made: artifacts, with hashes short enough to say aloud
//! The verdict: the Reviewer's word, and each acceptance sentence
//! The numbers: cost, cache savings, turns — from the receipt
//! ```
//!
//! The default view of a scheduled run (ADR: the memo's item 5) reads
//! exactly this text: `wright explain` is what the daemon shows.

use std::path::Path;

use wright_core::events::{Event, EventKind};
use wright_core::hash;
use wright_core::wire::json::{self, Value};
use wright_runtime::store::Store;

/// The story of one run, as text. One screen, no scrolling needed for a
/// normal firing; every line is a sentence, not a code fragment.
pub fn story_of_run(store: &Store, run: u64) -> Result<String, String> {
    let log = store.read_events(run)?;
    let receipt_path = store.run_dir(run).join("receipt.json");
    let receipt = std::fs::read_to_string(&receipt_path)
        .ok()
        .and_then(|t| json::parse(&t).ok());
    let events = log.events();
    let mut out = String::new();

    // ── the plan ────────────────────────────────────────────────
    let project = receipt
        .as_ref()
        .and_then(|r| r.str_of("project").map(String::from))
        .unwrap_or_else(|| "the project".into());
    let started = events
        .iter()
        .find(|e| e.kind == EventKind::RunStarted)
        .map(|e| {
            format!(
                "started {} (trigger: {})",
                short_time(e.at_ms),
                e.note.trim()
            )
        })
        .unwrap_or_else(|| "started at an unknown moment".into());
    out.push_str(&format!("What happened in run {run} of {project}\n\n"));
    out.push_str(&format!("THE PLAN  {}\n", started));
    if let Some(r) = &receipt {
        out.push_str(&format!(
            "THE PROMISE  {}\n",
            r.str_of("headline").unwrap_or("(no headline recorded)")
        ));
    }
    // The intent, from the committed blueprint, when it is still around.
    if let Some(commit) = receipt.as_ref().and_then(|r| r.str_of("blueprint")) {
        if let Ok(text) = store.blueprint_at(commit) {
            if let Ok(bp) = wright_core::blueprint::parse::blueprint(&text) {
                if !bp.intent.summary.is_empty() {
                    out.push_str(&format!("IN YOUR WORDS  {}\n", bp.intent.summary));
                }
            }
        }
    }

    // ── what ran ───────────────────────────────────────────────
    out.push_str("\nWHAT RAN\n");
    for e in events {
        match e.kind {
            EventKind::AgentStarted => {
                out.push_str(&format!("  ▶ {}  {}\n", who(e), first_sentence(&e.note)))
            }
            EventKind::AgentFinished => {
                out.push_str(&format!("  ● {}  {}\n", who(e), first_sentence(&e.note)))
            }
            EventKind::AgentFailed => {
                out.push_str(&format!("  ✕ {}  {}\n", who(e), first_sentence(&e.note)))
            }
            EventKind::TaskSkipped => {
                out.push_str(&format!("  - {}  {}\n", who(e), first_sentence(&e.note)))
            }
            EventKind::CacheHit => {
                out.push_str(&format!("  = {}  {}\n", who(e), first_sentence(&e.note)))
            }
            _ => {}
        }
    }

    // ── what it sent ────────────────────────────────────────────
    let sends: Vec<&Event> = events
        .iter()
        .filter(|e| {
            e.kind == EventKind::ToolCalled
                && (e.note.contains("http-post") || e.note.contains("mcp-call"))
        })
        .collect();
    out.push_str("\nWHAT IT SENT\n");
    // Model calls leave the machine too: each prompt carries what the
    // agents read. Grouped by where they went (recorded per call).
    let model_sends = model_destinations(events);
    for (to, calls, tokens_in) in &model_sends {
        if to.is_empty() {
            out.push_str(&format!(
                "  → {calls} model call(s) whose destination this run did not record (a Wright from before destinations were kept) — {tokens_in} tokens of prompt\n"
            ));
        } else {
            out.push_str(&format!(
                "  → {calls} model call(s) to {to} — {tokens_in} tokens of prompt, carrying what the agents read\n"
            ));
        }
    }
    for e in &sends {
        out.push_str(&format!("  → {}  {}\n", who(e), first_sentence(&e.note)));
    }
    if sends.is_empty() && model_sends.is_empty() {
        out.push_str("  nothing left this machine\n");
    }
    let asks: Vec<&Event> = events
        .iter()
        .filter(|e| e.kind == EventKind::ApprovalRequested)
        .collect();
    let answers: Vec<&Event> = events
        .iter()
        .filter(|e| e.kind == EventKind::ApprovalResolved)
        .collect();
    if !asks.is_empty() {
        out.push_str(&format!(
            "  ({} approval(s) were requested, {} answered)\n",
            asks.len(),
            answers.len()
        ));
    }

    // ── what it made ───────────────────────────────────────────
    out.push_str("\nWHAT IT MADE\n");
    if let Some(r) = &receipt {
        let artifacts: Vec<Value> = r
            .get("artifacts")
            .and_then(|a| a.as_arr().map(|x| x.to_vec()))
            .unwrap_or_default();
        if artifacts.is_empty() {
            out.push_str("  no artifact files\n");
        } else {
            for a in artifacts {
                out.push_str(&format!(
                    "  {}  {}\n",
                    a.str_of("name").unwrap_or("?"),
                    a.str_of("blake3").map(hash::short).unwrap_or("no hash"),
                ));
            }
        }
    }

    // ── the verdict ─────────────────────────────────────────────
    out.push_str("\nTHE VERDICT\n");
    if let Some(r) = &receipt {
        match r.get("verdict").and_then(|v| v.as_str()) {
            Some("approve") => out.push_str("  the Reviewer approved the work\n"),
            Some(v) => out.push_str(&format!("  {}\n", v)),
            None => out.push_str("  no verdict (the checks did not run or did not finish)\n"),
        }
        let accepts: Vec<Value> = r
            .get("accepts")
            .and_then(|a| a.as_arr().map(|x| x.to_vec()))
            .unwrap_or_default();
        for a in &accepts {
            let n = a.get("n").and_then(|n| n.as_u64()).unwrap_or(0);
            let sentence = a
                .str_of("sentence")
                .unwrap_or("(the sentence was not recorded)");
            let ok = a.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);
            out.push_str(&format!(
                "  promise {n}: {} — {}\n",
                first_sentence(sentence),
                if ok { "kept" } else { "BROKEN" }
            ));
        }
    } else {
        out.push_str("  no receipt was written for this run\n");
    }
    // The break-it check: Wright broke the deliverables on purpose to see
    // the checks fail. The last record per run is the one that counted.
    if let Some(lines) = events
        .iter()
        .rev()
        .filter_map(|e| {
            let v = json::parse(&e.data).ok()?;
            let arr = v.get("break_it")?.as_arr()?.to_vec();
            Some(
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect::<Vec<_>>(),
            )
        })
        .next()
    {
        out.push_str("\nTHE CHECKS, CHECKED  (Wright broke the deliverables on purpose)\n");
        for l in lines {
            out.push_str(&format!("  {l}\n"));
        }
    }

    // ── the numbers ─────────────────────────────────────────────
    out.push_str("\nTHE NUMBERS\n");
    if let Some(r) = &receipt {
        let cost = r
            .get("cost_micro_usd")
            .and_then(|c| c.as_u64())
            .unwrap_or(0);
        let saved = r
            .get("saved_micro_usd")
            .and_then(|c| c.as_u64())
            .unwrap_or(0);
        let tasks: Vec<Value> = r
            .get("tasks")
            .and_then(|t| t.as_arr().map(|x| x.to_vec()))
            .unwrap_or_default();
        let ran = tasks
            .iter()
            .filter(|t| t.get("status").and_then(|s| s.as_str()) == Some("ran"))
            .count();
        let cached = tasks
            .iter()
            .filter(|t| t.get("status").and_then(|s| s.as_str()) == Some("cached"))
            .count();
        out.push_str(&format!(
            "  {} ran, {} served from cache, cost ${:.4}, saved ${:.4}\n",
            ran,
            cached,
            cost as f64 / 1e6,
            saved as f64 / 1e6
        ));
        out.push_str(&format!(
            "  wright {}, receipt signed: {}\n",
            r.str_of("wright").unwrap_or("?"),
            r.get("signature").is_some()
        ));
    }
    // Where the money went — from the log, so older receipts get it too.
    let spend = crate::spend::attribute(events);
    if !spend.agents.is_empty() {
        out.push_str("\nWHERE THE MONEY WENT\n");
        for l in spend.lines() {
            out.push_str(&format!("  {l}\n"));
        }
    }

    Ok(out)
}

/// The latest run's story (what the daemon's default view shows).
pub fn latest(project_dir: &Path) -> Result<String, String> {
    let store = Store::open(project_dir)?;
    let run = store
        .runs()
        .last()
        .copied()
        .ok_or("this project has no runs to explain")?;
    story_of_run(&store, run)
}

fn who(e: &Event) -> &str {
    e.agent.as_deref().unwrap_or("Wright")
}

/// The first sentence of a note: up to the first line break, or the
/// first full stop that ENDS a sentence — one followed by whitespace or
/// the end of the text. A dot inside a token ("$0.0062", "v1.2",
/// "build-notes.md") is not a full stop.
pub(crate) fn first_sentence(s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return String::new();
    }
    let mut chars = t.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\n' => return t[..i].trim_end().to_string(),
            '.' if i > 3 => {
                let ends = chars.peek().is_none_or(|&(_, next)| next.is_whitespace());
                if ends {
                    return t[..=i].trim_end().to_string();
                }
            }
            _ => {}
        }
    }
    t.trim_end().to_string()
}

fn short_time(ms: u64) -> String {
    let days = (ms / 86_400_000) as i64;
    let (y, m, d) = wright_core::schedule::civil_from_days(days);
    let secs = (ms / 1000) % 86_400;
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60
    )
}

/// Model calls that left this machine, by destination: (host, calls,
/// prompt tokens), in first-seen order. Calls recorded as going to "this
/// machine" (built-in models, loopback servers) are not listed; calls
/// from before destinations were recorded are, under an empty host.
fn model_destinations(events: &[Event]) -> Vec<(String, u64, u64)> {
    let mut out: Vec<(String, u64, u64)> = Vec::new();
    for e in events
        .iter()
        .filter(|e| e.kind == EventKind::TokensRecorded)
    {
        let data = wright_core::wire::json::parse(&e.data).ok();
        let to = data
            .as_ref()
            .and_then(|d| d.str_of("to"))
            .unwrap_or("")
            .to_string();
        if to == wright_runtime::models::THIS_MACHINE {
            continue;
        }
        let tokens = data
            .as_ref()
            .and_then(|d| d.get("in"))
            .and_then(|n| n.as_u64())
            .unwrap_or(0);
        match out.iter_mut().find(|(h, _, _)| *h == to) {
            Some(slot) => {
                slot.1 += 1;
                slot.2 += tokens;
            }
            None => out.push((to, 1, tokens)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_sentences_are_sentences() {
        assert_eq!(first_sentence("One line only"), "One line only");
        assert_eq!(first_sentence("Two lines\nsecond line"), "Two lines");
        assert_eq!(first_sentence("It worked. Then more."), "It worked.");
        assert_eq!(first_sentence(""), "");
    }

    #[test]
    fn a_dot_inside_a_number_or_name_is_not_a_full_stop() {
        // `wright explain` once printed "done in 2 turn(s), $0." and
        // "cached — free (saved ~$0." — the money cut at its decimal point.
        assert_eq!(
            first_sentence("done in 2 turn(s), $0.0062"),
            "done in 2 turn(s), $0.0062"
        );
        assert_eq!(
            first_sentence("cached — free (saved ~$0.0021 from run 1)"),
            "cached — free (saved ~$0.0021 from run 1)"
        );
        assert_eq!(
            first_sentence("Writing build-notes.md. Then the tests."),
            "Writing build-notes.md."
        );
        assert_eq!(
            first_sentence("Upgraded to v1.2 today"),
            "Upgraded to v1.2 today"
        );
        assert_eq!(first_sentence("Cost $0.50.\nMore"), "Cost $0.50.");
    }

    fn tokens(to: Option<&str>, tokens_in: u64) -> Event {
        let mut pairs = vec![("in", Value::int(tokens_in as i64))];
        if let Some(to) = to {
            pairs.push(("to", Value::str(to)));
        }
        Event {
            seq: 1,
            run: 1,
            at_ms: 0,
            kind: EventKind::TokensRecorded,
            agent: Some("Reporter".into()),
            note: String::new(),
            data: json::to_string(&Value::obj(pairs)),
        }
    }

    /// `explain` once said "nothing left this machine" for a run whose
    /// every prompt went to a cloud model. Model calls leave too.
    #[test]
    fn model_calls_that_leave_the_machine_are_what_it_sent() {
        let events = vec![
            tokens(Some("api.z.ai"), 1000),
            tokens(Some("this machine"), 500),
            tokens(Some("api.z.ai"), 200),
            tokens(Some("api.anthropic.com"), 50),
            tokens(None, 7),
        ];
        assert_eq!(
            model_destinations(&events),
            vec![
                ("api.z.ai".to_string(), 2, 1200),
                ("api.anthropic.com".to_string(), 1, 50),
                (String::new(), 1, 7),
            ]
        );
        let local = vec![tokens(Some("this machine"), 500)];
        assert!(
            model_destinations(&local).is_empty(),
            "built-in calls stay home"
        );
    }
}
