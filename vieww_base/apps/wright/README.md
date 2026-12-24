# Wright

**Describe the outcome. Agents set up the project, build it, check it, and keep it understandable.**

Wright turns a person's intent into a working, repeatable project. You describe
what should exist; Wright drafts a typed **blueprint**, shows you — in plain
words generated from that blueprint, never by a model — exactly what will run,
what each step may touch, what it may cost and how "done" is checked; and only
after you approve does a workforce of agents build it inside a sandbox, test
it, have it reviewed, and deliver it. Change one requirement later and only the
affected work runs again.

> Working name. *Wright* (Old English: maker): you write it, agents wright it,
> the artifact is wrought. See `docs/DECISIONS.md` ADR-008.

## Status: v1.0.2 — trust before reach, recipes at the end — the receipt in the window

| Area | v1.0.2 | Notes |
|---|---|---|
| Blueprint: parse, validate, canonical form, diff, refire plan | ✅ | 84 core tests; every refire rule pinned |
| Compiler: stages, checks-before-delivery, tier-weighted budgets | ✅ | nothing touches the world before Testwright + Reviewer |
| Agent loop: streaming tool calls, gate, approvals, budget, compaction | ✅ | Anthropic + OpenAI-compatible (OpenAI, DeepSeek, GLM, Kimi, xAI, local) |
| Task cache with freshness rules | ✅ | live-data and delivery steps are never served from cache |
| Durable run store, resume after crash, receipts | ✅ | fsynced event log, BLAKE3 content-addressed objects |
| Tools: files, edit, apply-patch, git, run-tests, shell, http, browser | ✅ | `browser`: render / screenshot-project / assert-visual; the render loop needs a real browser (CI/self-hosted), refusal-first without one |
| Command sandbox: Linux Landlock + seccomp + PID namespace; macOS Seatbelt; Windows WSL 2 + Bubblewrap for POSIX shell/git/tests | ✅ | Linux adds a seccomp-BPF filter and an unconditional PID namespace (WR-02), and never makes `$HOME` or a PATH entry's parent a root (WR-01); macOS uses Seatbelt with the same policy and still fails closed if it is unavailable (`sandbox_macos.rs`, WR-03); Windows requires WSL 2 + Bubblewrap, and native worker CLIs run on the containment ladder (tier 2 AppContainer for `.exe`s, tier 1 Job object for `.cmd` shims) — reported as DEGRADED, never silently unsandboxed (WR-05) |
| TLS: OS OpenSSL via dlopen, Linux; HTTP CONNECT proxies | ✅ | macOS/Windows: through the system curl (ADR-023); native FFI is W-6b |
| Built-in models: Qwen3-1.7B (text, tools), Whisper base (voice), run in-process | ✅ | checked against llama.cpp / whisper.cpp; `docs/MODELS.md` |
| Schedules: cron + IANA time zones (TZif), background daemon | ✅ | systemd / launchd unit installer |
| Interview → Confirm Gate → blueprint | ✅ | the summary is code-generated; questions with choices are cards to tap |
| Small models: guided steps, schema-held tool calls | ✅ | ADR-047; `engine/src/guided.rs`, `infer/src/guide.rs` |
| Edit plans by hand; your own tools; editable system agents; agent library | ✅ | ADR-048; `engine/src/edit.rs`, the Engine view's Edit plan |
| Universal project convention (python, node, react, rust, shell) | ✅ | every skeleton's own tests pass with no installs |
| vieww window: sessions, swipe, overview, live engine, settings, voice, files | ✅ | driven end to end headlessly; see "The window" |
| Installers: Windows, macOS, Linux — signed, plus a signed update channel | ✅ | wright's `installers` / `installers-release` jobs (`apps/wright/ci.toml`; 3 · Build, 4 · Release) (ADR-020): Authenticode (SHA-256 + RFC3161 timestamp) on Windows, Developer ID + `notarytool` staple on macOS; a publish without its signing secrets fails rather than shipping unsigned (WR-04). `wright update check` reads one static Ed25519-signed manifest, and only when a channel is configured |
| Secrets: OS keychain via `security` / `secret-tool` / Windows Credential Manager, env for CI | ✅ | Windows goes through Credential Manager in-process (`runtime/src/wincred.rs`, WR-06) — no value ever appears in a command line |
| Rule of Two: typed legs, taint fixpoint, validator + gate enforcement | ✅ | ADR-024; 3-leg agents need a human approval, and the gate asks anyway |
| Signed receipts + `wright verify` (Ed25519, SHA-512 reference ports) | ✅ | ADR-025; eight checks, inputs' hashes, acceptance verdicts |
| Workers: claude-code / codex / kimi-code / zcode steps, sandboxed copy, all-or-nothing | ✅ | ADR-026 |
| MCP behind permits: hash-pinned servers, allow-listed tools | ✅ | ADR-029; `wright mcp-hash` |
| Typed edges: out=/in=/schema= over five readable shapes | ✅ | ADR-027; checked at plan and fire time |
| Recipes gallery + signing, `wright recipe list/sign/verify/install` | ✅ | ADR-028; unsigned installs are refused |
| `wright explain`, `wright handoff`, `wright bench`, cost choice in `wright run` | ✅ | one-screen run story; PR folder; public benchmark |
| Teams without a server: one shared store, receipts that verify across member keys | ✅ | ADR-045; `wright team join/status/pull/replay/leave` |
| Exports: zip/wheel/crate/web, plus docker/systemd/gh-actions packagings | ✅ | WR-15; each export is signed into `<out>/receipt.json` — `wright verify` checks it; Docker base images pinned by digest from the project's `export.kdl` (ADR-046), and the docker build itself is the hardware workflow's `wright-docker` step |
| Server mode, tenanted accounts | ❌ | by choice — the shared-store team mode is the audit story without the attack surface (ADR-045) |

**420+ tests passing (plus the live-network opt-in set), clippy clean — `cargo test --release --workspace` on Linux 6.x reports 422 passed, 0 failed. Twelve failures on kernels before 5.13 are the sandbox failing closed (Landlock needs 5.13+) — the same tests pass on 5.13+; the new trust suite (`engine/tests/trust.rs`) runs everywhere.** Eight of them compare the built-in engine with llama.cpp and whisper.cpp, or run the real models; they need fixtures (`scripts/models/`) and skip without them — CI provides them (`docs/MODELS.md`). The headless binary has **zero**
external crates; the `ui` feature adds exactly one dependency — vieww, from
the repository Wright lives in, by path (ADR-002, ADR-011).

### Windows command isolation

Wright never runs its shell, Git, or test commands unsandboxed. On Windows,
those POSIX tools run through WSL 2 and Bubblewrap; the project directory is
the only writable project tree. This backend must be available before those
tools are enabled. `wright doctor --fix` installs the whole stack unattended
behind one UAC prompt: it enables the WSL 2 features, installs an Ubuntu
distribution, apt-installs the isolation utilities as root, and finishes with
the exact Bubblewrap probe Wright's sandbox runs (see
`packaging/windows/bootstrap-wsl.ps1`; ADR-044). Or install it by hand from
elevated PowerShell:

```powershell
wsl --install -d Ubuntu
wsl --set-default Ubuntu
```

Finish the first Ubuntu launch and create its Linux user, then install the
project toolchains your tasks need in that Ubuntu terminal (Windows-installed
Rust, Node, Python, and their packages are not inherited inside WSL —
`doctor --fix` deliberately does not choose them for you):

```bash
sudo apt update
sudo apt install bubblewrap util-linux coreutils
# Add the tools your projects need inside WSL as well, e.g. Rust/Cargo, Node, Python.
```

Keep the Wright project on a local Windows drive (for example, `C:\work\project`),
then restart Wright and check `wright doctor`. If WSL 2, namespaces, or Bubblewrap
are unavailable, Wright refuses the command and names the fix; it does not fall
back to an unrestricted shell. Two honest reliefs short of the full sandbox
exist for tools whose program is a Windows-native binary: `git` and the
project's test runner run under the Windows containment ladder (tier 2:
AppContainer for `.exe`s; tier 1: Job object, no filesystem sandbox, for `.cmd`
shims), REPORTED as DEGRADED in every tool report — `wright shell` never takes
that path. `wright doctor` prints the isolation matrix: where every class of
command runs on this machine. macOS runs the same policy through Seatbelt
(`tools/src/sandbox_macos.rs`), and still fails closed if Seatbelt is
unavailable. Windows-native agent CLIs are run only against a throwaway
workspace copy and are reported as lacking OS-level isolation.

## Quick start (no key needed)

```bash
cargo build --release                       # headless CLI (no external crates)
cargo build --release --features ui         # + the vieww shell

./target/release/wright doctor              # what works on this machine
./target/release/wright model pull          # the built-in models (1.9 GB, once;
                                            # otherwise they download on first use)
./target/release/wright model ask "Plan a tiny CLI that counts words."
```

### The trust tour (all offline, all verifiable)

```bash
# What a plan may touch, in words — the Rule of Two included:
./target/release/wright plan myproject

# Fire it, choose what you pay (the estimate comes first):
./target/release/wright run myproject

# Prove what ran — eight checks over the signed receipt:
./target/release/wright verify myproject

# The one-screen story of the run:
./target/release/wright explain myproject

# Hand the project to a developer as a PR folder:
./target/release/wright handoff myproject

# Time to a checked outcome, interventions per run:
./target/release/wright bench myproject --runs 3

# The recipe gallery — nothing installs unsigned:
./target/release/wright recipe list
```

With no key set up, projects run on the built-in `qwen3-1.7b` (and say
so). For a fully offline demo with scripted answers instead:

```bash
# Scripted answers (the mock provider), for demos and CI:
./target/release/wright mock-provider --port 7878 &
mkdir -p ~/.wright && echo 'provider "mock" base="http://127.0.0.1:7878/v1" models="*"
interview model="mock-1"' > ~/.wright/config.kdl

mkdir demo && cd demo
../target/release/wright new .              # describe it; confirm the summary
../target/release/wright plan .             # what will happen, in plain words
../target/release/wright run . --yes        # fire it (watch the event river)
../target/release/wright run . --yes        # again: unchanged work is cached
../target/release/wright ui .               # the same project, in the vieww shell
../target/release/wright ui . --snapshot shots/   # every screen as PNG, headless
```

With cloud models: `wright secret set keychain:wright/anthropic` (or
`deepseek`, `openai`, `zai`, `moonshot`, `xai`) and remove the mock provider
from the config. On CI and servers, set `WRIGHT_SECRET_WRIGHT_ANTHROPIC`
instead (`wright secret env <ref>` prints the variable name).

### A team, with no server (ADR-045)

The team's shared state is one directory — a network mount or a synced
folder — used as the project's store by every member machine. The
append-only event spine is the sync medium; nothing is edited in place,
so there is nothing to conflict.

```bash
wright team join /mnt/team/project-store --name alice   # probe + roster + pointer
wright team status                                      # who joined, who fired what
wright team pull                                         # verify every receipt against the roster
wright team replay 3                                     # step through a peer's run
wright team leave                                        # back to this machine's own store
```

Each machine's receipts are signed by its own key and pinned in the
shared roster at join time (trust on first use; `wright trust` remains
the stronger, in-person path). `wright team pull` runs the same seven
checks on every receipt — a run Alice fired on her machine verifies on
yours, because the shared store holds the durable copies of the event
log, the artifacts and the blueprint. The task cache is shared too:
cache keys are pure functions of task + model + inputs + tool versions
+ permissions, so a peer's entry is usable exactly when a local one
would be. The STORE converges through the shared spine; the WORKING
TREES still sync through your version control, as always. No server
process, no accounts, no new network protocol.

### Exports that carry their own proof (ADR-046)

`wright export` writes one more file beside the artifacts:
`receipt.json`, signed by this machine's Ed25519 key over its exact
bytes, recording every artifact's SHA-256 and BLAKE3 (the store keeps
the content-addressed copy, so the receipt still verifies after the
export folder is moved or emptied), the blueprint the packagings were
generated from, the run whose passing checks were the proof, and — for
a Dockerfile — the base image and its digest.

```bash
wright export --docker --out dist/          # Dockerfile + dist/receipt.json
wright verify dist/receipt.json .           # signature, artifacts, blueprint, FROM line
```

The digest is yours to pin, in the project's `export.kdl`:

```kdl
export {
  docker {
    digest "python:3.12-slim" value="sha256:…"   # docker buildx imagetools inspect prints it
    require_digest true                          # refuse --docker while it is missing
  }
}
```

Wright cannot read a registry offline (outbound traffic is the update
channel, nothing else), so it never guesses a digest — without one the
Dockerfile builds from the moving tag and its header says so; with
`require_digest` an unpinned export refuses. The docker build itself —
the export's last mile — is the `wright-docker` step of the self-hosted
hardware workflow (`ci/hardware/wright-docker.sh`, runnable by hand on
any Linux machine with docker).

## The window

```
 wright        HN Daily Digest  ● ━ ○        All sessions  Engine  ⚙  ?
 ┌─────────────────────────────────────────────────────────────────────┐
 │  [Home] [HN Daily Digest] [Word Count CLI] [new]  <- two fingers    │
 │                                                                     │
 │   your request                                         (bubble)     │
 │   Run 3 · running      ✓ Collect  ◌ Summarize  ○ Check  ○ Send      │
 │   Mailer is asking before it touches the world   [Allow] [Don't]    │
 │   + │ Ask for a change…                                  mic  send  │
 └─────────────────────────────────────────────────────────────────────┘
 ▌wright  HN Daily Digest  ● Running · Summarizer working   $0.004  Dark
```

| Do | How |
|---|---|
| Next / previous session | two fingers sideways (or ← →) |
| New session | swipe past the last one, or type on Home |
| Every session at once | **All sessions** (or `O`); × closes into Saved |
| Reopen a closed session | Undo, the Saved shelf, or Ctrl/Cmd+Shift+T |
| See the agents and tools, live | hold **Space** to peek; `E` keeps them |
| Approve | the buttons, or drag the card right (allow) / left (refuse) |
| Attach files | `+` in the composer, or drop them on the window |
| Speak | the mic — transcribed on this machine by the built-in Whisper (or any speech model you set) |
| Settings | ⚙, or Ctrl/Cmd+, — models & keys, defaults, appearance, workspace, project |
| Export | **Export** on the result: the source as a .zip, or the package (wheel, crate, web build) once a run has passed its checks |
| Prove it | **See the receipt** on the result: `wright verify`'s eight checks in their own words, the verdict, the report to copy — the same store the CLI reads |
| Answer a question | tap a choice on the card above the composer (or tick several and send), or type your own; swipe the deck to look back at earlier answers |
| Change the plan yourself | **Engine → Edit plan**: tap a card to rename it, rewrite its goal, switch tiers, give or take tools, rewire it; **+ Agent**, **From library**; **Review & save** opens the Confirm Gate with the changes first |
| Your own tools, Wright's own agents | **Settings → Agents & tools**: switch built-in tools off, add a command as a tool, edit how the Testwright (or any built-in agent) works, manage your agent library, choose whether small models are guided |

## The commands

```
wright new [dir]            describe a project; confirm; get a blueprint
wright plan [dir]           what will happen, in plain words, and what an edit refires
wright run [dir]            fire it   (--yes  --headless  --no-cache  --quiet)
wright resume <run> [dir]   continue a run that crashed or was stopped
wright runs [dir]           run history
wright replay <run> [dir]   reconstruct a past run from its log (--at N) — no re-execution
wright approve [dir]        list / answer pending approvals (any terminal, any time)
wright diff [old] [new]     what an edit refires, and why
wright export [dir]         the project as a .zip, plus its package: a Python wheel,
                            a Rust crate or a web build (--zip --wheel --crate --web);
                            deployment packagings from the blueprint (--docker
                            --systemd --gh-actions). Everything made is signed
                            into <out>/receipt.json — wright verify checks it
wright schedule ...         list | remove [dir] | install (login service)
wright daemon               fire schedules in the background
wright secret set <ref>     put a key in the OS keychain
wright model ...            the built-in models: list | pull [id] | rm <id> | ask | listen
wright where [dir]          where the project's history lives
wright team ...              join | status | pull | replay | leave — a team with no
                            server: one shared store directory (ADR-045)
wright doctor [--fix]      what works on this machine; --fix installs the Windows
                            WSL 2 + Bubblewrap sandbox stack (ADR-044)
wright ui [dir]             the window (--snapshot <dir>: all 18 screens as PNG, receipt and light mode included;
                            --icon <png> [--size N] [--padded]: the app icon)
```

## What a firing looks like

```
stage 1  Shipwright (built-in)   lays the universal skeleton — no model, milliseconds
stage 2  Logwright               logging, inside that skeleton            (chip: logging)
stage 3  Fetcher                 live data: always fresh                  (your agent)
stage 4  Summarizer              cached if its input did not change       (your agent)
stage 5  Testwright              writes + runs checks                     (chip: tests)
stage 6  Reviewer                APPROVE or REJECT — rejection stops delivery
stage 7  Mailer                  touches the world: asks first, never cached, never retried
stage 8  Operator (built-in)     registers the schedule; the receipt is written
```

Edit a requirement and `wright diff` says, before anything runs:

```
This change refires Summarizer + Mailer + Testwright + Reviewer.
Fetcher is fresh every run anyway (live data or delivery).
```

## Repo map

```
wright/
├── core/      blueprint, compiler, confirm summary, convention, schedule, events,
│              wire (JSON / HTTP / SSE), BLAKE3 — pure, std-only
├── runtime/   executor, permission gate + permits, cache keys, durable store,
│              net + TLS (+ system curl) + proxies, model providers, built-in
│              model downloads, config, secrets, time zones
├── tools/     tool implementations, path guard, Landlock sandbox, patch engine
├── agents/    the system workforce: prompts as contracts, verdict parsing
├── engine/    agent loop, firing, interview, scheduler, approvals, mock provider
├── infer/     the built-in models: GGUF, tokenizer, Qwen3, Whisper — std-only
├── app/       the binary: CLI + (feature `ui`) the vieww shell
├── examples/  the HN Daily Digest blueprint
└── docs/      ARCHITECTURE, BLUEPRINT-FORMAT, PROJECT-CONVENTION, DECISIONS, SPIKES, MODELS
```

## House rules

See `AGENTS.md`. Short version: one dependency (the vieww repo, UI only),
std-only core, unsafe only where the OS must be called (TLS, sandbox), every
module readable by a sleepy engineer at 3AM, every prompt a contract, every
bug fix ships with the test that would have caught it, secrets are references.
