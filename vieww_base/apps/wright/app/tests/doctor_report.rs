//! `wright doctor --report`: one file for a bug report, with the
//! credentials taken out and the latest crash in it.

use std::process::Command;

#[test]
fn the_report_bundles_doctor_config_and_crashes_without_credentials() {
    let home = std::env::temp_dir().join(format!("wright-report-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("crashes")).unwrap();
    std::fs::write(
        home.join("config.kdl"),
        "provider \"zai\" kind=\"openai\" base_url=\"https://api.z.ai/api/paas/v4\" key=\"env:WRIGHT_SECRET_WRIGHT_ZAI\"\n\
         // pasted by mistake: api_key=sk-live-0123456789abcdef0123456789\n",
    )
    .unwrap();
    std::fs::write(
        home.join("crashes").join("crash-1.txt"),
        "Wright crash report\nwhere app/src/ui/shell.rs:1:1\nBearer abcdefghijklmnop0123456789xyz\n",
    )
    .unwrap();
    let out = home.join("report.txt");
    let status = Command::new(env!("CARGO_BIN_EXE_wright"))
        .args(["doctor", "--report"])
        .arg(&out)
        .env("WRIGHT_HOME", &home)
        .status()
        .unwrap();
    assert!(status.success());
    let text = std::fs::read_to_string(&out).unwrap();
    for part in [
        "Wright diagnostics report",
        "== doctor ==",
        "doctor —",
        "== config ==",
        "env:WRIGHT_SECRET_WRIGHT_ZAI",
        "== crash reports (1 kept",
        "app/src/ui/shell.rs:1:1",
    ] {
        assert!(text.contains(part), "{part:?} missing from:\n{text}");
    }
    for secret in [
        "sk-live-0123456789abcdef0123456789",
        "abcdefghijklmnop0123456789xyz",
    ] {
        assert!(!text.contains(secret), "{secret} leaked into the report");
    }
    let _ = std::fs::remove_dir_all(&home);
}
