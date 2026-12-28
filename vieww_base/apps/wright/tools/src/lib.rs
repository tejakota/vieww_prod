//! # wright-tools
//!
//! Tool implementations. Every entry point takes a [`Permit`] — proof,
//! checked by the compiler, that the permission gate allowed this exact
//! call. There is no other way in.
//!
//! | Tool          | What it does                                  | Guard                         |
//! |---------------|-----------------------------------------------|-------------------------------|
//! | write-output  | write one declared `out` artifact             | name must be declared         |
//! | files-read    | read a project file (64 KiB pages)            | [`paths::resolve`]            |
//! | files-list    | list a project directory                      | [`paths::resolve`]            |
//! | files-write   | create/overwrite a project file (≤ 1 MiB)     | [`paths::resolve`]            |
//! | edit          | replace one exact unique snippet              | [`paths::resolve`]            |
//! | apply-patch   | apply a unified diff, all-or-nothing          | [`paths::resolve`]            |
//! | git           | status / diff / log / add / commit            | [`sandbox`] + flag allowlist  |
//! | run-tests     | the project's test command                    | [`sandbox`]                   |
//! | shell         | any command                                   | [`sandbox`] (net only if granted) |
//! | http-read     | GET a public URL (≤ 1 MiB, text)              | no private/metadata addresses |
//! | http-post     | POST to a public URL (body ≤ 1 MiB)           | same; approval-eligible       |
//! | browser       | render / screenshot-project / assert-visual   | [`browser`] (WR-11)           |

#[cfg(windows)]
mod appcontainer;
pub mod browser;
pub mod console_text;
pub mod degraded;
pub mod mcp;
pub mod mcp_install;
pub mod patch;
pub mod paths;
pub mod png;
pub mod sandbox;
pub mod setup;
#[cfg(windows)]
mod winjob;
pub mod worker;

use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use wright_core::blueprint::{PermissionSet, SecretRef};
use wright_core::convention;
use wright_core::wire::http::{parse_url, Request};
use wright_core::wire::json::Value;
pub use wright_runtime::config as config_shim;
use wright_runtime::gate::Permit;
use wright_runtime::net::{self, NetConfig};
use wright_runtime::secrets;

/// Everything a tool needs to run. Built once per task by the engine.
#[derive(Debug, Clone)]
pub struct ToolCtx {
    /// Canonical project directory.
    pub project: PathBuf,
    /// The calling task's declared outputs (for `write-output`).
    pub outputs: Vec<String>,
    /// Effective test command (blueprint's, else the convention's).
    pub test_cmd: String,
    /// The blueprint's secret references (for `http-post` auth).
    pub secrets: Vec<SecretRef>,
    pub net: NetConfig,
    /// Allow http tools to reach private / loopback addresses. Off by
    /// default (SSRF guard); local development and tests turn it on.
    pub allow_private_network: bool,
    /// Let the BROWSER tool serve the project's built web output on a
    /// loopback listener it owns (WR-11). Off by default; opted in with
    /// `wright run --browser-loopback` or WRIGHT_BROWSER_LOOPBACK=1.
    /// This is the tool's own private-network reach — it never relaxes
    /// the http tools' guards (`allow_private_network`).
    pub browser_loopback: bool,
    /// Extra writable dirs for the sandbox (e.g. CARGO_HOME).
    pub sandbox_extra_rw: Vec<PathBuf>,
    /// The worker this task hands its step to, if any (ADR-026).
    pub worker: Option<crate::config_shim::WorkerEntry>,
    /// The name the card used, for error sentences when unconfigured.
    pub worker_name: Option<String>,
    /// The files the card allows a worker to change (empty = all).
    pub worker_files: Vec<String>,
    /// Wall-clock seconds for the worker run.
    pub worker_timeout_secs: u64,
    /// The hash-pinned MCP server this card may call (ADR-029).
    pub mcp_server: Option<crate::config_shim::McpEntry>,
    /// The server tools this card may call (empty = none).
    pub mcp_allow: Vec<String>,
    /// The person's own commands this card may run (resolved from config;
    /// a name the card lists that this machine lacks is simply absent).
    pub commands: Vec<crate::config_shim::CommandEntry>,
    /// The organization's network allow-list (`network allow=...` in its
    /// policy): http tools reach only these hosts. None = no such rule.
    pub allowed_hosts: Option<Vec<String>>,
    /// Folders (project-relative, `/`-terminated) the file tools may
    /// write under; empty = anywhere but `artifacts/`. A checker's
    /// contract made binding: the Testwright writes `tests/` only.
    pub write_only_under: Vec<String>,
}

impl ToolCtx {
    pub fn new(project: &Path) -> Result<ToolCtx, String> {
        Ok(ToolCtx {
            project: project
                .canonicalize()
                .map_err(|e| format!("project dir {}: {e}", project.display()))?,
            outputs: Vec::new(),
            write_only_under: Vec::new(),
            test_cmd: String::new(),
            secrets: Vec::new(),
            net: NetConfig::from_env(),
            allow_private_network: std::env::var("WRIGHT_ALLOW_PRIVATE_NETWORK")
                .map(|v| v == "1")
                .unwrap_or(false),
            browser_loopback: std::env::var("WRIGHT_BROWSER_LOOPBACK")
                .map(|v| v == "1")
                .unwrap_or(false),
            sandbox_extra_rw: Vec::new(),
            worker: None,
            worker_name: None,
            worker_files: Vec::new(),
            worker_timeout_secs: 0,
            mcp_server: None,
            mcp_allow: Vec::new(),
            commands: Vec::new(),
            allowed_hosts: None,
        })
    }

    pub fn artifacts_dir(&self) -> PathBuf {
        self.project.join("artifacts")
    }
}

/// What a tool call produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    /// Text the model sees.
    pub text: String,
    /// Project-relative files this call wrote (for ArtifactWritten events).
    pub wrote: Vec<String>,
}

fn ok(text: impl Into<String>) -> Result<ToolOutput, ToolError> {
    Ok(ToolOutput {
        text: text.into(),
        wrote: Vec::new(),
    })
}

/// A tool failure. The text goes back to the model as an error result,
/// so it is written to be acted on ("call again with offset=...").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolError {
    NotImplemented(&'static str),
    BadInput(String),
    Failed(String),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ToolError::NotImplemented(name) => write!(f, "tool '{name}' is not implemented yet"),
            ToolError::BadInput(m) => write!(f, "bad input: {m}"),
            ToolError::Failed(m) => write!(f, "{m}"),
        }
    }
}

fn s<'a>(input: &'a Value, key: &str) -> Result<&'a str, ToolError> {
    input
        .str_of(key)
        .ok_or_else(|| ToolError::BadInput(format!("missing string field '{key}'")))
}

/// Run the tool named by `permit` with a JSON object `input`.
pub fn run(permit: Permit, input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    match permit.tool().name {
        "write-output" => write_output(input, ctx),
        "files-read" => files_read(input, ctx),
        "files-list" => files_list(input, ctx),
        "files-write" => files_write(input, ctx),
        "edit" => edit(input, ctx),
        "apply-patch" => apply_patch(input, ctx),
        "git" => git(&permit, input, ctx),
        "run-tests" => run_tests(&permit, ctx),
        "shell" => shell(&permit, input, ctx),
        "http-read" => http_read(input, ctx),
        "http-post" => http_post(&permit, input, ctx),
        "worker" => worker::run(&permit, input, ctx),
        "mcp-call" => mcp::run(&permit, input, ctx),
        "command" => command(&permit, input, ctx),
        "browser" => browser::run(&permit, input, ctx),
        other => Err(ToolError::Failed(format!(
            "tool '{other}' has no implementation"
        ))),
    }
}

// ── files ────────────────────────────────────────────────────────

/// Maximum bytes per `files-read` page.
pub const READ_PAGE: usize = 64 * 1024;
/// Maximum bytes per write.
pub const WRITE_LIMIT: usize = 1024 * 1024;

fn resolve(ctx: &ToolCtx, rel: &str) -> Result<PathBuf, ToolError> {
    paths::resolve(&ctx.project, rel).map_err(ToolError::Failed)
}

/// Whether the file tools may change `full`. A deliverable in
/// `artifacts/` is written only by the agent whose card declares it — so
/// no helper or other agent can produce or replace one; and a scoped
/// agent (the Testwright) writes only its folders.
fn check_writable(ctx: &ToolCtx, full: &Path) -> Result<(), ToolError> {
    let rel = rel_of(ctx, full);
    if rel == "artifacts" || rel.starts_with("artifacts/") {
        let declared = rel
            .strip_prefix("artifacts/")
            .is_some_and(|name| ctx.outputs.iter().any(|o| o == name));
        if !declared {
            return Err(ToolError::Failed(format!(
                "'{rel}' is a deliverable this agent does not produce: only the agent whose card declares it may write it{}",
                if ctx.outputs.is_empty() {
                    String::new()
                } else {
                    format!(" (yours: {})", ctx.outputs.join(", "))
                }
            )));
        }
    }
    if !ctx.write_only_under.is_empty()
        && !ctx
            .write_only_under
            .iter()
            .any(|d| rel.starts_with(d.as_str()))
    {
        return Err(ToolError::Failed(format!(
            "'{rel}' is outside what this agent may change (only {})",
            ctx.write_only_under.join(", ")
        )));
    }
    Ok(())
}

fn write_file(ctx: &ToolCtx, rel: &str, content: &str) -> Result<PathBuf, ToolError> {
    if content.len() > WRITE_LIMIT {
        return Err(ToolError::BadInput(format!(
            "content is {} bytes; the limit is {WRITE_LIMIT}",
            content.len()
        )));
    }
    let full = resolve(ctx, rel)?;
    check_writable(ctx, &full)?;
    if full.is_dir() {
        return Err(ToolError::Failed(format!("'{rel}' is a directory")));
    }
    paths::write_pinned(&ctx.project, &full, content.as_bytes()).map_err(ToolError::Failed)?;
    Ok(full)
}

fn rel_of(ctx: &ToolCtx, full: &Path) -> String {
    full.strip_prefix(&ctx.project)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn write_output(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let name = s(input, "name")?;
    if !ctx.outputs.iter().any(|o| o == name) {
        return Err(ToolError::BadInput(format!(
            "'{name}' is not one of your declared outputs ({})",
            if ctx.outputs.is_empty() {
                "you have none".to_string()
            } else {
                ctx.outputs.join(", ")
            }
        )));
    }
    let content = s(input, "content")?;
    let full = write_file(ctx, &format!("artifacts/{name}"), content)?;
    Ok(ToolOutput {
        text: format!("wrote artifacts/{name} ({} bytes)", content.len()),
        wrote: vec![rel_of(ctx, &full)],
    })
}

fn files_read(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let rel = s(input, "path")?;
    let offset = input.get("offset").and_then(|o| o.as_u64()).unwrap_or(0);
    let full = resolve(ctx, rel)?;
    let mut f =
        std::fs::File::open(&full).map_err(|e| ToolError::Failed(format!("read {rel}: {e}")))?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    if offset > 0 {
        use std::io::Seek;
        f.seek(std::io::SeekFrom::Start(offset))
            .map_err(|e| ToolError::Failed(e.to_string()))?;
    }
    // Bounded read: never pull more than one page into memory.
    let mut buf = Vec::with_capacity(READ_PAGE.min(size as usize));
    f.take(READ_PAGE as u64)
        .read_to_end(&mut buf)
        .map_err(|e| ToolError::Failed(format!("read {rel}: {e}")))?;
    if buf.contains(&0) {
        return Err(ToolError::Failed(format!(
            "{rel} looks binary; files-read returns text only"
        )));
    }
    let mut text = String::from_utf8_lossy(&buf).into_owned();
    let end = offset + buf.len() as u64;
    if end < size {
        text.push_str(&format!(
            "\n[... {} more bytes; call again with offset={end} ...]",
            size - end
        ));
    }
    ok(text)
}

fn files_list(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let rel = input.str_of("path").unwrap_or(".");
    let root = resolve(ctx, rel)?;
    let mut out = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if matches!(
                name.as_str(),
                ".wright" | ".git" | "node_modules" | "target" | "__pycache__" | ".venv"
            ) {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            let relp = rel_of(ctx, &e.path());
            if ft.is_symlink() {
                out.push(format!("{relp} -> (link, not followed)"));
            } else if ft.is_dir() {
                out.push(format!("{relp}/"));
                stack.push(e.path());
            } else {
                out.push(format!(
                    "{relp} ({} bytes)",
                    e.metadata().map(|m| m.len()).unwrap_or(0)
                ));
            }
            if out.len() >= 500 {
                out.push("[... listing stopped at 500 entries; list a subdirectory ...]".into());
                return ok(out.join("\n"));
            }
        }
    }
    ok(if out.is_empty() {
        "(empty)".to_string()
    } else {
        out.join("\n")
    })
}

fn files_write(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let rel = s(input, "path")?;
    let content = s(input, "content")?;
    let full = write_file(ctx, rel, content)?;
    Ok(ToolOutput {
        text: format!("wrote {rel} ({} bytes)", content.len()),
        wrote: vec![rel_of(ctx, &full)],
    })
}

fn edit(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let rel = s(input, "path")?;
    let (old, new) = (s(input, "old")?, s(input, "new")?);
    if old.is_empty() {
        return Err(ToolError::BadInput("'old' must not be empty".into()));
    }
    let full = resolve(ctx, rel)?;
    let text = std::fs::read_to_string(&full)
        .map_err(|e| ToolError::Failed(format!("read {rel}: {e}")))?;
    match text.matches(old).count() {
        0 => Err(ToolError::Failed(format!("the 'old' text was not found in {rel}; read the file and copy it exactly"))),
        1 => {
            let full = write_file(ctx, rel, &text.replacen(old, new, 1))?;
            Ok(ToolOutput { text: format!("edited {rel}"), wrote: vec![rel_of(ctx, &full)] })
        }
        n => Err(ToolError::Failed(format!("the 'old' text occurs {n} times in {rel}; include more surrounding lines so it is unique"))),
    }
}

fn apply_patch(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let fps = patch::parse(s(input, "patch")?).map_err(ToolError::BadInput)?;
    // Compute everything first; write only if every file applies.
    let mut writes: Vec<(String, Option<String>)> = Vec::new();
    for fp in &fps {
        let full = resolve(ctx, &fp.path)?;
        check_writable(ctx, &full)?;
        let old = if fp.create {
            String::new()
        } else {
            std::fs::read_to_string(&full)
                .map_err(|e| ToolError::Failed(format!("{}: {e}", fp.path)))?
        };
        if fp.create && full.exists() {
            return Err(ToolError::Failed(format!(
                "{} already exists; patch it instead of creating it",
                fp.path
            )));
        }
        if fp.delete {
            writes.push((fp.path.clone(), None));
        } else {
            writes.push((
                fp.path.clone(),
                Some(patch::apply_to(&old, fp).map_err(ToolError::Failed)?),
            ));
        }
    }
    let mut wrote = Vec::new();
    for (rel, content) in &writes {
        match content {
            Some(c) => {
                let full = write_file(ctx, rel, c)?;
                wrote.push(rel_of(ctx, &full));
            }
            None => {
                std::fs::remove_file(resolve(ctx, rel)?)
                    .map_err(|e| ToolError::Failed(format!("delete {rel}: {e}")))?;
                wrote.push(rel.clone());
            }
        }
    }
    Ok(ToolOutput {
        text: format!("patched {} file(s): {}", writes.len(), wrote.join(", ")),
        wrote,
    })
}

// ── processes ────────────────────────────────────────────────────

fn policy(permit: &Permit, ctx: &ToolCtx, timeout_secs: u64) -> sandbox::Policy {
    let mut p = sandbox::Policy::new(&ctx.project);
    p.allow_network = permit.grants().bits() & PermissionSet::NETWORK != 0;
    p.timeout = Duration::from_secs(timeout_secs.clamp(1, 900));
    p.extra_rw = ctx.sandbox_extra_rw.clone();
    p
}

fn git(permit: &Permit, input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let args: Vec<String> = input
        .get("args")
        .and_then(|a| a.as_arr())
        .ok_or_else(|| ToolError::BadInput("'args' must be an array of strings".into()))?
        .iter()
        .map(|v| {
            v.as_str()
                .map(String::from)
                .ok_or_else(|| ToolError::BadInput("every git arg must be a string".into()))
        })
        .collect::<Result<_, _>>()?;
    let sub = args.first().map(String::as_str).unwrap_or("");
    let allowed_flags: &[&str] = match sub {
        "status" => &["--short", "--porcelain", "-s"],
        "diff" => &[
            "--stat",
            "--cached",
            "--staged",
            "--name-only",
            "--no-color",
            "--",
        ],
        "log" => &[
            "--oneline",
            "--stat",
            "-n",
            "--no-color",
            "-1",
            "-5",
            "-10",
            "-20",
        ],
        "add" => &["-A", "--all", "--"],
        "commit" => &["-m", "--allow-empty"],
        _ => {
            return Err(ToolError::BadInput(
                "git subcommand must be one of: status, diff, log, add, commit".into(),
            ))
        }
    };
    let mut after_m = false;
    for a in &args[1..] {
        if after_m {
            after_m = false;
            continue;
        }
        if a.starts_with('-') {
            if !allowed_flags.contains(&a.as_str()) {
                return Err(ToolError::BadInput(format!(
                    "git flag '{a}' is not allowed (allowed for {sub}: {})",
                    allowed_flags.join(" ")
                )));
            }
            after_m = a == "-m" || a == "-n";
        } else if sub != "commit" {
            // A path argument: it must be a safe project path.
            paths::resolve(&ctx.project, a).map_err(ToolError::BadInput)?;
        }
    }
    let mut pol = policy(permit, ctx, 60);
    pol.allow_network = false; // git never needs the network here
    pol.env = vec![
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
        ("GIT_CONFIG_GLOBAL".into(), "/dev/null".into()),
        ("GIT_TERMINAL_PROMPT".into(), "0".into()),
        (
            "GIT_AUTHOR_NAME".into(),
            format!("Wright ({})", permit.agent()),
        ),
        ("GIT_AUTHOR_EMAIL".into(), "agents@wright.local".into()),
        (
            "GIT_COMMITTER_NAME".into(),
            format!("Wright ({})", permit.agent()),
        ),
        ("GIT_COMMITTER_EMAIL".into(), "agents@wright.local".into()),
    ];
    let mut full_args: Vec<&str> = vec!["-c", "safe.directory=*", "-c", "core.hooksPath=/dev/null"];
    full_args.extend(args.iter().map(String::as_str));
    let out = match sandbox::run("git", &full_args, &pol) {
        Ok(out) => out,
        Err(e) => degraded_run("git", &full_args, &pol, e)?,
    };
    if out.success() {
        Ok(ToolOutput {
            text: out.report(),
            wrote: if sub == "commit" || sub == "add" {
                vec![".git".into()]
            } else {
                Vec::new()
            },
        })
    } else {
        Err(ToolError::Failed(out.report()))
    }
}

fn run_tests(permit: &Permit, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    if ctx.test_cmd.is_empty() {
        return Err(ToolError::Failed("this project has no test command (set project.language or project.test in the blueprint)".into()));
    }
    let pol = policy(permit, ctx, 300);
    let out = run_test_command(ctx, &pol)?;
    // A failing test run is a RESULT, not a tool error: the agent must see it.
    ok(format!("$ {}\n{}", ctx.test_cmd, out.report()))
}

/// Run the project's tests the way the checks run them — sandboxed,
/// network off — for Wright's own break-it check (no agent, no permit).
/// The output says whether they passed; an error means they could not run.
pub fn run_project_tests(ctx: &ToolCtx, timeout_secs: u64) -> Result<sandbox::RunOutput, String> {
    if ctx.test_cmd.is_empty() {
        return Err("this project has no test command".into());
    }
    let mut pol = sandbox::Policy::new(&ctx.project);
    pol.allow_network = false;
    pol.timeout = Duration::from_secs(timeout_secs.clamp(1, 900));
    pol.extra_rw = ctx.sandbox_extra_rw.clone();
    run_test_command(ctx, &pol).map_err(|e| e.to_string())
}

fn run_test_command(ctx: &ToolCtx, pol: &sandbox::Policy) -> Result<sandbox::RunOutput, ToolError> {
    let out = match sandbox::run("/bin/sh", &["-c", &ctx.test_cmd], pol) {
        Ok(out) => out,
        Err(e) => {
            // The degraded native runner takes the command's words, not
            // a shell: syntax the WSL sandbox would have interpreted is
            // refused here instead of half-run.
            let words: Vec<&str> = ctx.test_cmd.split_whitespace().collect();
            if words.is_empty() || degraded::has_shell_syntax(&ctx.test_cmd) {
                return Err(ToolError::Failed(format!(
                    "{e}. The degraded native runner does not interpret shell syntax ('{}'), so this test command needs the WSL 2 + Bubblewrap sandbox — `wright doctor --fix` installs it",
                    ctx.test_cmd
                )));
            }
            degraded_run(words[0], &words[1..], pol, e)?
        }
    };
    Ok(out)
}

/// WR-14(b): the honest degraded fallback. When the POSIX sandbox's
/// RUNTIME is missing (not a path-mapping error) on Windows and the
/// program resolves to a Windows-native binary, run it under WR-05's
/// containment ladder instead of refusing — tier 2 (AppContainer,
/// project-only writes) for `.exe`s, tier 1 (Job object only) for
/// `.cmd` shims — and put the tier IN the report. `shell` never takes
/// this path; other platforms and other errors stay errors.
fn degraded_run(
    program: &str,
    args: &[&str],
    pol: &sandbox::Policy,
    why: String,
) -> Result<sandbox::RunOutput, ToolError> {
    #[cfg(target_os = "windows")]
    if sandbox::capabilities().is_err() {
        if let Some((bin, _)) = degraded::resolve_native(program) {
            let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            match degraded::run_native(&bin, &owned, pol) {
                Ok((mut out, tier)) => {
                    // The tier rides IN the output, so the tool report and
                    // the receipt both carry it — never silent.
                    out.output = format!("[{tier}]\n{}", out.output);
                    return Ok(out);
                }
                Err(e) => {
                    return Err(ToolError::Failed(format!(
                        "the degraded native runner could not run {}: {e}",
                        bin.display()
                    )))
                }
            }
        }
        return Err(ToolError::Failed(format!(
            "{why}. No Windows-native '{}' either; `wright doctor --fix` installs the WSL 2 + Bubblewrap sandbox",
            program
        )));
    }
    let _ = (program, args, pol);
    Err(ToolError::Failed(why))
}

/// One of the person's own commands: a fixed command line from Settings, in
/// the sandbox like `run-tests`. The agent chooses which, never what it runs.
fn command(permit: &Permit, input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let name = s(input, "name")?;
    let Some(c) = ctx.commands.iter().find(|c| c.name == name) else {
        let have: Vec<&str> = ctx.commands.iter().map(|c| c.name.as_str()).collect();
        return Err(ToolError::Failed(format!(
            "'{name}' is not one of your commands (yours: {}). A command not on the card does not exist.",
            if have.is_empty() { "none".into() } else { have.join(", ") }
        )));
    };
    let out = sandbox::run(
        "/bin/sh",
        &["-c", &c.run],
        &policy(permit, ctx, c.timeout_secs),
    )
    .map_err(ToolError::Failed)?;
    // A failing command is a RESULT the agent must see, like a test run.
    ok(format!("$ {}\n{}", c.run, out.report()))
}

fn shell(permit: &Permit, input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let cmd = s(input, "command")?;
    let timeout = input
        .get("timeout_secs")
        .and_then(|t| t.as_u64())
        .unwrap_or(120);
    let out = sandbox::run("/bin/sh", &["-c", cmd], &policy(permit, ctx, timeout))
        .map_err(ToolError::Failed)?;
    ok(out.report())
}

// ── network ──────────────────────────────────────────────────────

/// Refuse addresses an agent should never reach by default: loopback,
/// private ranges, link-local (cloud metadata lives at 169.254.169.254).
///
/// Returns the addresses it approved: the request must connect to those and
/// nothing else (WR-07), or a DNS server answering the check with a public
/// address and the connection with 169.254.169.254 wins the race. `None`
/// when private addresses are allowed (nothing to pin).
fn check_public(host: &str, port: u16, ctx: &ToolCtx) -> Result<Option<Vec<IpAddr>>, ToolError> {
    if let Some(allowed) = &ctx.allowed_hosts {
        if !wright_runtime::policy::host_allowed(allowed, host) {
            return Err(ToolError::Failed(format!(
                "{host} is not on your organization's network allow-list ({}); the request was not sent",
                if allowed.is_empty() { "nothing is allowed".into() } else { allowed.join(", ") }
            )));
        }
    }
    if ctx.allow_private_network {
        return Ok(None);
    }
    let addrs: Vec<IpAddr> = resolve_host(host, port)
        .map_err(|e| ToolError::Failed(format!("cannot resolve {host}: {e}")))?;
    if addrs.is_empty() {
        return Err(ToolError::Failed(format!("{host} has no addresses")));
    }
    for &ip in &addrs {
        let private = match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1])
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if private {
            return Err(ToolError::Failed(format!("{host} resolves to a private or local address ({ip}); agents may only reach public addresses")));
        }
    }
    Ok(Some(addrs))
}

/// DNS resolution, with a test seam so the rebinding race can be staged.
fn resolve_host(host: &str, port: u16) -> std::io::Result<Vec<IpAddr>> {
    #[cfg(test)]
    if let Some(ips) = test_dns::answer(host) {
        return Ok(ips);
    }
    Ok((host, port).to_socket_addrs()?.map(|a| a.ip()).collect())
}

#[cfg(test)]
pub(crate) mod test_dns {
    use std::cell::RefCell;
    use std::net::IpAddr;
    thread_local! {
        static ANSWERS: RefCell<Vec<(String, Vec<Vec<IpAddr>>)>> = const { RefCell::new(Vec::new()) };
    }
    /// Answer successive lookups of `host` with `answers`, one per lookup.
    pub fn stage(host: &str, answers: Vec<Vec<IpAddr>>) {
        ANSWERS.with(|a| a.borrow_mut().push((host.to_string(), answers)));
    }
    pub fn answer(host: &str) -> Option<Vec<IpAddr>> {
        ANSWERS.with(|a| {
            let mut a = a.borrow_mut();
            let (_, list) = a.iter_mut().find(|(h, _)| h == host)?;
            if list.len() > 1 {
                Some(list.remove(0))
            } else {
                list.first().cloned()
            }
        })
    }
}

/// The network settings for one agent request to `url`: the SSRF check,
/// and its answer pinned into the connection.
fn request_cfg(url: &wright_core::wire::http::Url, ctx: &ToolCtx) -> Result<NetConfig, ToolError> {
    let pinned = check_public(&url.host, url.port, ctx)?;
    let mut cfg = ctx.net.clone();
    cfg.pinned_ips = pinned;
    Ok(cfg)
}

const HTTP_READ_LIMIT: usize = 1024 * 1024;

fn http_read(input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let url = parse_url(s(input, "url")?).map_err(ToolError::BadInput)?;
    let mut cfg = request_cfg(&url, ctx)?;
    cfg.limits.max_body = HTTP_READ_LIMIT;
    cfg.io_timeout = Duration::from_secs(30);
    let req = Request::new("GET", url.clone())
        .header("User-Agent", "Wright/0.2 (+agent harness)")
        .header("Accept", "*/*");
    let resp = net::send(&req, &cfg).map_err(ToolError::Failed)?;
    let ctype = resp
        .header("content-type")
        .unwrap_or("")
        .to_ascii_lowercase();
    let textual = ctype.is_empty()
        || ctype.starts_with("text/")
        || ctype.contains("json")
        || ctype.contains("xml")
        || ctype.contains("javascript");
    // The header is the server's word; the bytes are checked too (WR-20):
    // a binary body labelled text/plain is refused all the same.
    if !textual || !looks_textual(&resp.body) {
        return Err(ToolError::Failed(format!(
            "{url} returned {ctype}, not text"
        )));
    }
    ok(format!("HTTP {}\n{}", resp.status, resp.body_text()))
}

/// How much of a POST's answer is read (only 4000 characters are shown).
const HTTP_POST_RESPONSE_LIMIT: usize = 64 * 1024;

/// Text, judged by the bytes: no NUL, and at most 1% of it not UTF-8.
fn looks_textual(body: &[u8]) -> bool {
    if body.contains(&0) {
        return false;
    }
    let text = String::from_utf8_lossy(body);
    let bad = text
        .chars()
        .filter(|&c| c == char::REPLACEMENT_CHARACTER)
        .count();
    bad * 100 <= text.chars().count().max(1)
}

fn http_post(permit: &Permit, input: &Value, ctx: &ToolCtx) -> Result<ToolOutput, ToolError> {
    let url = parse_url(s(input, "url")?).map_err(ToolError::BadInput)?;
    let body = s(input, "body")?;
    // The same bound as a file write (WR-20): an outbound body is never
    // larger than anything an agent could have written to disk.
    if body.len() > WRITE_LIMIT {
        return Err(ToolError::BadInput(format!(
            "the body is {} bytes; the limit is {WRITE_LIMIT}",
            body.len()
        )));
    }
    let mut cfg = request_cfg(&url, ctx)?;
    cfg.limits.max_body = HTTP_POST_RESPONSE_LIMIT;
    let ctype = input.str_of("content_type").unwrap_or("application/json");
    let mut req = Request::new("POST", url.clone())
        .header("Content-Type", ctype)
        .header("User-Agent", "Wright/0.2");
    if let Some(name) = input.str_of("auth_secret") {
        // Secrets are per identity: an agent resolves only what its own
        // task-scoped identity was delegated, never the blueprint's set.
        if !permit.may_use_secret(name) {
            return Err(ToolError::Failed(format!(
                "'{}' may not use the secret '{name}': its identity was not given it (add `secret \"{name}\"` to its card)",
                permit.agent()
            )));
        }
        let r = ctx.secrets.iter().find(|s| s.name == name).ok_or_else(|| {
            ToolError::BadInput(format!("'{name}' is not a secret in this blueprint"))
        })?;
        let value = secrets::resolve(&r.reference).map_err(ToolError::Failed)?;
        req = req.header("Authorization", &format!("Bearer {}", value.expose()));
    }
    let req = req.body(body.as_bytes().to_vec());
    cfg.io_timeout = Duration::from_secs(30);
    let resp = net::send(&req, &cfg).map_err(ToolError::Failed)?;
    let text: String = resp.body_text().chars().take(4000).collect();
    if resp.status >= 400 {
        return Err(ToolError::Failed(format!(
            "POST {url} -> HTTP {}: {text}",
            resp.status
        )));
    }
    ok(format!("HTTP {}\n{text}", resp.status))
}

/// The effective test command for a project (used by the engine).
pub fn test_cmd_for(bp: &wright_core::blueprint::Blueprint) -> String {
    convention::test_cmd(bp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wright_core::palette;
    use wright_core::wire::json;

    fn ctx(name: &str) -> ToolCtx {
        let d = std::env::temp_dir().join(format!("wright-tools-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let mut c = ToolCtx::new(&d).unwrap();
        c.outputs = vec!["out.json".into()];
        c
    }

    fn permit(tool: &str, bits: u32) -> Permit {
        Permit::for_tests("Agent", palette::find(tool).unwrap(), PermissionSet(bits))
    }

    fn call(tool: &str, input: &str, c: &ToolCtx) -> Result<ToolOutput, ToolError> {
        run(permit(tool, 0b11111), &json::parse(input).unwrap(), c)
    }

    #[test]
    fn write_output_is_limited_to_declared_names() {
        let c = ctx("output");
        let r = call("write-output", r#"{"name":"out.json","content":"{}"}"#, &c).unwrap();
        assert_eq!(r.wrote, vec!["artifacts/out.json"]);
        assert!(call("write-output", r#"{"name":"other.json","content":"x"}"#, &c).is_err());
        assert!(call("write-output", r#"{"name":"../escape","content":"x"}"#, &c).is_err());
    }

    /// A helper once wrote the deliverable itself (the Logwright, four
    /// times in one run). Only the agent whose card declares an artifact
    /// may write it — by any route — and a scoped agent stays in scope.
    #[test]
    fn deliverables_and_scopes_hold_on_every_write_route() {
        let mut helper = ctx("scope-helper");
        helper.outputs.clear();
        std::fs::create_dir_all(helper.project.join("artifacts")).unwrap();
        std::fs::write(helper.project.join("artifacts/report.md"), "# real\n").unwrap();
        for (tool, input) in [
            ("files-write", r#"{"path":"artifacts/report.md","content":"fake"}"#),
            ("edit", r#"{"path":"artifacts/report.md","old":"real","new":"fake"}"#),
            (
                "apply-patch",
                "{\"patch\":\"--- a/artifacts/report.md\\n+++ b/artifacts/report.md\\n@@ -1,1 +1,1 @@\\n-# real\\n+# fake\\n\"}",
            ),
            ("files-write", r#"{"path":"artifacts/new.md","content":"x"}"#),
        ] {
            let err = call(tool, input, &helper).expect_err(tool);
            assert!(format!("{err:?}").contains("deliverable"), "{tool}: {err:?}");
        }
        assert_eq!(
            std::fs::read_to_string(helper.project.join("artifacts/report.md")).unwrap(),
            "# real\n",
            "the deliverable is untouched"
        );

        // The declaring agent still writes its own output, either way.
        let mut maker = ctx("scope-maker");
        maker.outputs = vec!["report.md".into()];
        call(
            "files-write",
            r#"{"path":"artifacts/report.md","content":"ok"}"#,
            &maker,
        )
        .unwrap();
        call(
            "write-output",
            r#"{"name":"report.md","content":"ok2"}"#,
            &maker,
        )
        .unwrap();
        assert!(call(
            "files-write",
            r#"{"path":"artifacts/other.md","content":"x"}"#,
            &maker
        )
        .is_err());

        // A checker scoped to tests/ cannot fix the product.
        let mut checker = ctx("scope-checker");
        checker.outputs.clear();
        checker.write_only_under = vec!["tests/".into()];
        call(
            "files-write",
            r#"{"path":"tests/test_x.py","content":"pass"}"#,
            &checker,
        )
        .unwrap();
        let err = call(
            "files-write",
            r#"{"path":"src/app.py","content":"x"}"#,
            &checker,
        )
        .unwrap_err();
        assert!(format!("{err:?}").contains("only tests/"), "{err:?}");
    }

    #[test]
    fn read_write_edit_list() {
        let c = ctx("rw");
        call(
            "files-write",
            r#"{"path":"src/a.py","content":"x = 1\ny = 2\n"}"#,
            &c,
        )
        .unwrap();
        assert_eq!(
            call("files-read", r#"{"path":"src/a.py"}"#, &c)
                .unwrap()
                .text,
            "x = 1\ny = 2\n"
        );
        call(
            "edit",
            r#"{"path":"src/a.py","old":"y = 2","new":"y = 3"}"#,
            &c,
        )
        .unwrap();
        assert!(call("files-read", r#"{"path":"src/a.py"}"#, &c)
            .unwrap()
            .text
            .contains("y = 3"));
        assert!(
            call("edit", r#"{"path":"src/a.py","old":"nope","new":"x"}"#, &c)
                .unwrap_err()
                .to_string()
                .contains("not found")
        );
        assert!(call("files-list", r#"{}"#, &c)
            .unwrap()
            .text
            .contains("src/a.py"));
    }

    #[test]
    fn reads_are_paged_not_slurped() {
        let c = ctx("paged");
        let big = "a".repeat(READ_PAGE + 100);
        std::fs::write(c.project.join("big.txt"), &big).unwrap();
        let first = call("files-read", r#"{"path":"big.txt"}"#, &c)
            .unwrap()
            .text;
        assert!(first.contains(&format!("offset={READ_PAGE}")));
        let rest = call(
            "files-read",
            &format!(r#"{{"path":"big.txt","offset":{READ_PAGE}}}"#),
            &c,
        )
        .unwrap()
        .text;
        assert_eq!(rest.len(), 100);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_reads_are_refused() {
        let c = ctx("link");
        std::os::unix::fs::symlink("/etc/hostname", c.project.join("innocent.txt")).unwrap();
        assert!(call("files-read", r#"{"path":"innocent.txt"}"#, &c)
            .unwrap_err()
            .to_string()
            .contains("symbolic link"));
    }

    #[test]
    fn patches_apply_all_or_nothing() {
        let c = ctx("patch");
        call(
            "files-write",
            r#"{"path":"a.txt","content":"one\ntwo\n"}"#,
            &c,
        )
        .unwrap();
        let bad = "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-one\n+ONE\n--- a/missing.txt\n+++ b/missing.txt\n@@ -1 +1 @@\n-x\n+y\n";
        let input = json::to_string(&Value::obj(vec![("patch", Value::str(bad))]));
        assert!(call("apply-patch", &input, &c).is_err());
        assert_eq!(
            std::fs::read_to_string(c.project.join("a.txt")).unwrap(),
            "one\ntwo\n",
            "nothing written"
        );
        let good = "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-one\n+ONE\n";
        let input = json::to_string(&Value::obj(vec![("patch", Value::str(good))]));
        call("apply-patch", &input, &c).unwrap();
        assert_eq!(
            std::fs::read_to_string(c.project.join("a.txt")).unwrap(),
            "ONE\ntwo\n"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_runs_only_if_it_is_on_the_card() {
        let mut c = ctx("command");
        let e = call("command", r#"{"name":"greet"}"#, &c).unwrap_err();
        assert!(e.to_string().contains("not one of your commands"), "{e}");
        c.commands = vec![crate::config_shim::CommandEntry {
            name: "greet".into(),
            run: "echo hello from my tool > greeting.txt && cat greeting.txt".into(),
            summary: "Say hello".into(),
            timeout_secs: 30,
        }];
        let out = call("command", r#"{"name":"greet"}"#, &c).unwrap();
        assert!(out.text.starts_with("$ echo hello"), "{}", out.text);
        assert!(out.text.contains("hello from my tool"), "{}", out.text);
        assert!(call("command", r#"{"name":"rm"}"#, &c).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn git_runs_sandboxed_with_a_flag_allowlist() {
        let c = ctx("git");
        let init = sandbox::run("git", &["init", "-q"], &sandbox::Policy::new(&c.project)).unwrap();
        assert!(init.success(), "{}", init.report());
        call("files-write", r#"{"path":"a.txt","content":"x"}"#, &c).unwrap();
        call("git", r#"{"args":["add","-A"]}"#, &c).unwrap();
        let commit = call("git", r#"{"args":["commit","-m","first"]}"#, &c).unwrap();
        assert!(commit.text.contains("exit code 0"), "{}", commit.text);
        assert!(call("git", r#"{"args":["log","--oneline"]}"#, &c)
            .unwrap()
            .text
            .contains("first"));
        assert!(call("git", r#"{"args":["push"]}"#, &c).is_err());
        assert!(call("git", r#"{"args":["diff","--output=/tmp/x"]}"#, &c).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn run_tests_reports_failures_as_results() {
        let mut c = ctx("tests");
        c.test_cmd = "echo 'FAILED: 1 of 3'; exit 1".into();
        let r = call("run-tests", "{}", &c).unwrap();
        assert!(
            r.text.contains("exit code 1") && r.text.contains("FAILED: 1 of 3"),
            "{}",
            r.text
        );
    }

    #[test]
    fn private_addresses_are_refused_by_default() {
        let c = ctx("ssrf");
        for u in [
            "http://127.0.0.1:9/",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
        ] {
            let input = json::to_string(&Value::obj(vec![("url", Value::str(u))]));
            let err = call("http-read", &input, &c).unwrap_err().to_string();
            assert!(err.contains("private or local"), "{u}: {err}");
        }
    }

    /// WR-07: the check's answer is what the connection uses; a rebinding
    /// second answer (here 169.254.169.254) is never consulted.
    #[test]
    fn dns_rebinding_cannot_swap_the_address() {
        let c = ctx("rebind");
        let public: IpAddr = "93.184.216.34".parse().unwrap();
        let metadata: IpAddr = "169.254.169.254".parse().unwrap();
        test_dns::stage("rebind.example", vec![vec![public], vec![metadata]]);
        let url = parse_url("http://rebind.example/latest/meta-data/").unwrap();
        let cfg = request_cfg(&url, &c).unwrap();
        assert_eq!(cfg.pinned_ips, Some(vec![public]));
        // The race is real: a second lookup now answers with metadata...
        assert_eq!(resolve_host("rebind.example", 80).unwrap(), vec![metadata]);
        // ...but the request config is already pinned and never re-resolves.
        assert!(!cfg.pinned_ips.unwrap().contains(&metadata));
    }

    #[test]
    fn any_private_answer_refuses_the_host() {
        let c = ctx("mixed");
        test_dns::stage(
            "mixed.example",
            vec![vec![
                "93.184.216.34".parse().unwrap(),
                "10.0.0.7".parse().unwrap(),
            ]],
        );
        let url = parse_url("http://mixed.example/").unwrap();
        let err = request_cfg(&url, &c).unwrap_err().to_string();
        assert!(err.contains("private or local"), "{err}");
    }

    /// WR-20: an outbound body larger than a file write is refused before
    /// any connection is made.
    #[test]
    fn an_oversized_post_body_is_refused() {
        let c = ctx("bigpost");
        let input = json::to_string(&Value::obj(vec![
            ("url", Value::str("http://93.184.216.34/send")),
            ("body", Value::str("x".repeat(WRITE_LIMIT + 1))),
        ]));
        let err = call("http-post", &input, &c).unwrap_err().to_string();
        assert!(err.contains("the limit is"), "{err}");
    }

    #[test]
    fn text_is_judged_by_its_bytes_too() {
        assert!(looks_textual(b"plain text\n"));
        assert!(looks_textual("caf\u{e9} \u{1f980}".as_bytes()));
        assert!(!looks_textual(b"PK\x03\x04\x00binary"));
        let png_like: Vec<u8> = (0u8..=255).filter(|b| *b != 0).cycle().take(4096).collect();
        assert!(
            !looks_textual(&png_like),
            "mostly invalid UTF-8 is not text"
        );
    }

    #[test]
    fn browser_refuses_loudly() {
        let _guard = crate::browser::tests::ENV_LOCK
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let c = ctx("browser");
        // Through the dispatcher, a browser that is not there is a refusal
        // that says what to fix. Pinned to a path that does not exist:
        // this used to rely on the machine having no browser, and GitHub's
        // Ubuntu runners ship Chrome — so it launched a real one at a
        // public address and waited on it. A machine WITH a browser is
        // exercised by the self-hosted render loop, not here.
        std::env::set_var("WRIGHT_BROWSER_BIN", "/no/such/browser/chrome");
        let r = call(
            "browser",
            r#"{"action":"render","url":"http://93.184.216.34/"}"#,
            &c,
        );
        std::env::remove_var("WRIGHT_BROWSER_BIN");
        match r {
            Err(ToolError::Failed(msg)) => assert!(
                msg.contains("WRIGHT_BROWSER_BIN") && msg.contains("not a file"),
                "a refusal that names the problem: {msg}"
            ),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}
