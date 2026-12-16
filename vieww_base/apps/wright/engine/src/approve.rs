//! Approvals: how a paused tool call reaches a human and comes back.
//!
//! The gate decides THAT a call needs a human (approval policy + a tool
//! that touches the world). An [`Approver`] decides HOW to ask:
//!
//! * [`AutoDeny`] — headless and scheduled runs with nobody watching.
//!   Fail closed: an unanswered send is a send that does not happen.
//! * [`YesApprover`] — `wright run --yes` and `wright bench`: approves the
//!   ordinary asks the person pre-approved by saying `--yes`, and DECLINES
//!   every Rule-of-Two ask (ADR-024): an agent holding private data,
//!   untrusted input and an outbound channel at once needs a person, not
//!   a flag.
//! * [`AutoApprove`] — approves everything, Rule-of-Two asks included.
//!   For tests that drive the engine; no person-facing flag uses it.
//! * [`StoreApprover`] — posts the request to the project store and
//!   waits for any UI or CLI (`wright approve`) to answer, up to a
//!   timeout, then denies. This is how the desktop UI and a phone-sized
//!   remote answer the same request.
//! * [`TerminalApprover`] — asks on this terminal, y/N.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use wright_core::events::RunId;
use wright_runtime::store::Store;

/// One request for a human decision.
#[derive(Debug, Clone)]
pub struct Ask {
    pub run: RunId,
    /// 1-based request number within the run.
    pub n: u32,
    pub agent: String,
    pub tool: String,
    pub reason: String,
    /// What the agent wants to send (shortened), so the human can judge.
    pub preview: String,
    /// The Rule of Two's ask (ADR-024): only a person may answer it.
    pub rule_of_two: bool,
}

pub trait Approver: Send + Sync {
    /// Return true to approve. Blocks until decided.
    fn decide(&self, ask: &Ask) -> bool;
    fn name(&self) -> &'static str;
    /// Why this approver said no WITHOUT a person deciding, when that is
    /// the case — so the run's words never claim "a person declined".
    fn declined_note(&self, _ask: &Ask) -> Option<String> {
        None
    }
}

pub struct AutoDeny;
impl Approver for AutoDeny {
    fn decide(&self, _: &Ask) -> bool {
        false
    }
    fn name(&self) -> &'static str {
        "auto-deny (nobody watching)"
    }
}

/// Approves everything — Rule-of-Two asks included. Tests only: no
/// command a person types is wired to it (`--yes` is [`YesApprover`]).
pub struct AutoApprove;
impl Approver for AutoApprove {
    fn decide(&self, _: &Ask) -> bool {
        true
    }
    fn name(&self) -> &'static str {
        "auto-approve (tests)"
    }
}

/// `wright run --yes`: yes to the asks a person can pre-approve, and no
/// to the Rule of Two's — the README's promise that "3-leg agents need a
/// human approval, and the gate asks anyway" holds even under `--yes`.
pub struct YesApprover;
impl Approver for YesApprover {
    fn decide(&self, ask: &Ask) -> bool {
        !ask.rule_of_two
    }
    fn name(&self) -> &'static str {
        "auto-approve (--yes), except Rule-of-Two asks"
    }
    fn declined_note(&self, ask: &Ask) -> Option<String> {
        ask.rule_of_two.then(|| {
            format!(
                "--yes does not answer a Rule-of-Two ask: '{}' holds private data, untrusted input and an outbound channel at once, so a person must approve its '{}' step. Run without --yes in a terminal, or with --headless and answer with `wright approve`.",
                ask.agent, ask.tool
            )
        })
    }
}

pub struct StoreApprover {
    pub store: Store,
    pub timeout: Duration,
}

impl Approver for StoreApprover {
    fn decide(&self, ask: &Ask) -> bool {
        let reason = format!("{}\n{}", ask.reason, ask.preview);
        if self
            .store
            .post_approval(ask.run, ask.n, &ask.agent, &reason)
            .is_err()
        {
            return false;
        }
        let deadline = Instant::now() + self.timeout;
        while Instant::now() < deadline {
            if let Some(answer) = self.store.approval_answer(ask.run, ask.n) {
                return answer;
            }
            // Stopped while waiting: the answer is no.
            if wright_runtime::killswitch::is_stopped() {
                let _ = self.store.answer_approval(ask.run, ask.n, false);
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = self.store.answer_approval(ask.run, ask.n, false);
        false
    }
    fn name(&self) -> &'static str {
        "store (UI / wright approve)"
    }
}

pub struct TerminalApprover;
impl Approver for TerminalApprover {
    fn decide(&self, ask: &Ask) -> bool {
        let mut err = std::io::stderr();
        let _ = writeln!(err, "\n  APPROVAL NEEDED  {}", ask.reason);
        if !ask.preview.is_empty() {
            for l in ask.preview.lines().take(12) {
                let _ = writeln!(err, "    | {l}");
            }
        }
        let _ = write!(err, "  Allow it? [y/N] ");
        let _ = err.flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim(), "y" | "Y" | "yes")
    }
    fn name(&self) -> &'static str {
        "terminal"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(rule_of_two: bool) -> Ask {
        Ask {
            run: 1,
            n: 1,
            agent: "Mailer".into(),
            tool: "http-post".into(),
            reason: String::new(),
            preview: String::new(),
            rule_of_two,
        }
    }

    #[test]
    fn yes_approves_ordinary_asks_and_declines_the_rule_of_two() {
        let yes = YesApprover;
        assert!(
            yes.decide(&ask(false)),
            "--yes pre-approves an ordinary send"
        );
        assert!(yes.declined_note(&ask(false)).is_none());
        assert!(!yes.decide(&ask(true)), "but never a Rule-of-Two ask");
        let why = yes.declined_note(&ask(true)).unwrap();
        assert!(
            why.contains("Mailer") && why.contains("wright approve"),
            "{why}"
        );
    }
}
