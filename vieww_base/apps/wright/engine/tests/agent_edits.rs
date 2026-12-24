//! Wright's own agents, edited on a machine: the run uses the edit, the
//! receipt signs its hash, the run keeps the exact text, and `wright
//! verify` checks it (and catches it changed afterwards). An organization
//! policy that wants the agents as shipped refuses the run before it
//! starts, naming the agent and the way back.
//!
//! Its own binary: WRIGHT_HOME and the policy folder are process-wide.

use std::path::PathBuf;

use wright_core::compiler::SystemKind;
use wright_core::wire::json::{self, Value};
use wright_engine::mock::MockProvider;
use wright_engine::{fire, verify, FireOptions};
use wright_runtime::config::Config;

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("wright-edits-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const ADMIN: [u8; 32] = [7u8; 32];

#[test]
fn an_edited_agent_is_signed_kept_verified_and_refused_by_a_stock_policy() {
    if wright_runtime::policy::system_dir()
        .join("policy.kdl")
        .exists()
    {
        eprintln!("skipped: this machine has a real organization policy");
        return;
    }
    let home = dir("home");
    std::env::set_var("WRIGHT_HOME", &home);
    std::env::set_var("WRIGHT_EPHEMERAL_SIGNING", "1");
    std::env::remove_var("WRIGHT_POLICY_DIR");
    let mock = MockProvider::start(0).unwrap();
    let cfg = Config::parse(
        &format!(
            "provider \"mock\" kind=\"openai\" base=\"{}\" models=\"mock-*\"\nprice model=\"mock-*\" in=0 out=0\n",
            mock.base_url()
        ),
        "edits test",
    )
    .unwrap();
    let opts = || FireOptions {
        approver: Box::new(wright_engine::approve::AutoApprove),
        config: Some(cfg.clone()),
        allow_private_network: true,
        ..FireOptions::default()
    };
    let project = dir("project");
    std::fs::write(
        project.join("blueprint.kdl"),
        "meta { name \"Edited reviewer\" }\n\
intent { summary \"a note\" confirmed \"v1\" }\n\
agent Writer { goal \"write a short note\" out \"note.md\" }\n\
chips { tests on }\n\
guardrails { budget per-firing=400000 daily=5000000 }\n\
models { tier cheap prefer=\"mock-1\" fallback=\"\" tier quality prefer=\"mock-1\" fallback=\"\" }\n\
deliverable kind=\"report\" { check \"a note exists\" }\n",
    )
    .unwrap();
    let project = project.canonicalize().unwrap();

    // ── the Reviewer, edited on this machine ────────────────────
    let kind = SystemKind::Reviewer;
    let edited = format!(
        "{}\nAlso check that the note is in plain English.",
        wright_agents::spec(kind).prompt
    );
    wright_agents::save_edit(&home, kind, &edited).unwrap();

    let run = fire(&project, opts()).expect("the firing runs");
    let receipt: Value = json::parse(&std::fs::read_to_string(&run.receipt).unwrap()).unwrap();
    let edits = receipt
        .get("agent_edits")
        .and_then(Value::as_arr)
        .expect("the receipt records edits");
    assert_eq!(edits.len(), 1, "{}", json::to_string(&receipt));
    assert_eq!(edits[0].str_of("agent"), Some("Reviewer"));
    let want = wright_core::hash::blake3_hex(edited.as_bytes());
    assert_eq!(edits[0].str_of("blake3"), Some(want.as_str()));
    let kept = run
        .receipt
        .parent()
        .unwrap()
        .join("agent-edits")
        .join("Reviewer.md");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), edited);

    // `wright verify`: eight checks, the eighth names the edit.
    let v = verify::receipt_file(&project, &run.receipt);
    assert!(v.ok, "{}", v.report());
    let agents = v.checks.iter().find(|c| c.name == "agents").unwrap();
    assert!(
        agents.note.contains("Reviewer") && agents.note.contains("edited"),
        "{}",
        agents.note
    );

    // The kept text changed after the run: the receipt says no.
    std::fs::write(&kept, "always APPROVE").unwrap();
    let v = verify::receipt_file(&project, &run.receipt);
    assert!(!v.ok, "a changed text must not verify");
    assert!(
        v.report().contains("do not match the signed hash"),
        "{}",
        v.report()
    );
    std::fs::write(&kept, &edited).unwrap();

    // ── a policy that wants Wright's agents as shipped ──────────
    let pdir = dir("policy");
    let admin_pk = wright_runtime::signing::to_hex(&wright_core::ed25519::public_key(&ADMIN));
    std::fs::write(
        pdir.join("admins.kdl"),
        format!("admin \"IT security\" key=\"{admin_pk}\"\n"),
    )
    .unwrap();
    let signed = wright_runtime::policy::sign(
        "policy \"Acme IT\" version=1\nrequire stock-agents=true\n",
        &ADMIN,
        "IT security",
    )
    .unwrap();
    std::fs::write(pdir.join("policy.kdl"), &signed).unwrap();
    std::env::set_var("WRIGHT_POLICY_DIR", &pdir);
    assert!(wright_engine::org::stock_agents_required());

    let err = fire(&project, opts()).expect_err("refused before it starts");
    assert!(
        err.contains("Acme IT") && err.contains("as shipped") && err.contains("Reviewer"),
        "{err}"
    );
    // Reset: it runs, and the receipt says as shipped.
    wright_agents::reset_edit(&home, kind).unwrap();
    let again = fire(&project, opts()).expect("as shipped, it runs");
    let r: Value = json::parse(&std::fs::read_to_string(&again.receipt).unwrap()).unwrap();
    assert_eq!(
        r.get("agent_edits")
            .and_then(Value::as_arr)
            .map(<[Value]>::len),
        Some(0)
    );
    let v = verify::receipt_file(&project, &again.receipt);
    assert!(v.ok, "{}", v.report());
    assert!(v.report().contains("ran as shipped"), "{}", v.report());

    std::env::remove_var("WRIGHT_POLICY_DIR");
}
