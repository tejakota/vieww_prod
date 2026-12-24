# Decision Register (ADRs)

Every load-bearing decision, written down so it survives us. Each ADR
states the decision, the reasoning, and what it would take to reverse.
Statuses: Accepted (binding), Proposed (leaning), Open (honest doubt).

---

## ADR-001 — The user never writes code · Accepted

**Decision.** Wright's interface is intent (conversation, cards, chips,
sliders, toggles). Code is the product, never the interface.

**Why.** Every competitor moved the setup hurdle rather than removing it:
node-wiring (Dify/n8n), config files (dsh, Claude Code), terminal flags
(Codex, Kimi). The empty quadrant is UI-first + zero-user-code +
project-producing. Removing the hurdle — not automating it — is the product.

**Reversal.** Product death. If users demand an escape hatch to raw code,
Inspector Mode already provides read-only visibility; the fix is better
REFINE, not user code.

**v0.2 note.** A reframing is proposed in ADR-017 ("no code required, code
allowed"); until it is accepted, this ADR stands as written.

---

## ADR-002 — One dependency (vieww), everything else in-house · Accepted

**Decision.** Exactly one direct external dependency: vieww. All other
capability is built from scratch, mimicking proven designs:
tokio's API shape (executor), rig's unified provider surface (models),
reqwest's minimal client + HTTP/1.1 (wire), serde_json's value model
(json), git's object store (artifacts, W-4), Bazel's action cache
(task cache), KDL's grammar (blueprint dialect).

**Why.** Supply-chain trust after OpenClaw's 9 CVEs in 4 days is a
feature, not asceticism. "Direct dependencies: 1. Lines of ours: all of
them." vieww's transitive tree is pinned and audited once (W-1), then
frozen.

**Exception (the only one).** TLS: OS-native backends
(Security.framework / SChannel / system OpenSSL via `dlopen`). Binding
the platform we already ship on is not a dependency; hand-rolled crypto
is an incident report wearing a feature costume.

**Reversal.** An ADR arguing a specific crate replaces a specific
in-house module, with the security math shown.

---

## ADR-003 — An app, not a crate set · Accepted

**Decision.** Wright ships as one installable binary (.dmg / .msi /
.AppImage), new repo, own version train. The internal layout is five
crates: `app`, `core`, `runtime`, `agents`, `tools`. New crates must
argue their way into existence against the 3AM rule.

**Why.** The promise is "install one thing and describe what you want."
An app is a product; crates are parts. vieww becomes a dependency, not
a host — and gets its proof-of-framework story for free.

**v0.2 addendum.** A sixth crate, `engine` (agent loop, firing, interview,
scheduler), argued its way in: `tools` must depend on `runtime` (tools
demand the gate's `Permit` type) and the agent loop must call tools, so the
loop cannot live in `runtime` without a cycle.

**Reversal.** Unthinkable before 1.0.

---

## ADR-004 — Blueprint: KDL-dialect, one file, canonical form · Accepted

**Decision.** Projects are one `blueprint.kdl` file: typed, validated at
the Confirm Gate, canonically serialized (formatting changes do not
change the hash; the hash IS the commit). Structural diffs compile to
refire plans. Recipes are signed, parameterized blueprints.

**Why.** The industry converged on config files as the interface
(AGENTS.md, SKILL.md, subagent YAML) — but untyped, unversioned,
undiffable prose. We make the same idea a typed database with a UI on
top and a workforce underneath.

**Reversal.** Format version `meta.format` exists for that purpose.

---

## ADR-005 — Guardrails never invalidate work · Accepted

**Decision.** Compile-time values (budgets, wall clock, max turns,
schedules, timezone) are excluded from cache keys and refire plans.
Changing them must cost $0.00 in re-runs.

**Why.** The moat is incremental refire. A budget slider that triggers a
$0.50 re-run is a bug in the moat. Pinned by tests in
`core/src/blueprint/diff.rs`.

**Reversal.** Never.

---

## ADR-006 — Permissions are provenance (cache keys include them) · Accepted

**Decision.** An agent's permission set is part of its task cache key.

**Why.** An artifact produced under broader powers is a different
artifact. Without this, the cache would launder provenance — an
OpenClaw-class security bug in ours. Pinned by
`permission_change_invalidates_provenance`.

**Reversal.** Never.

---

## ADR-007 — Interop: export, never import · Accepted

**Decision.** Wrighted projects emit AGENTS.md and SKILL.md so Claude
Code, Codex, Kimi Code, and dsh can work ON wrighted projects. MCP is a
tool source (protocol implementation, not a dependency). We never accept
prose config as truth.

**Why.** Wright is the source of truth; other harnesses are tools at the
edge. Importing prose would import ambiguity.

**Reversal.** An importer may exist someday, but it goes through the
Interviewer (i.e., it becomes a blueprint via confirmation), never the
file system.

---

## ADR-008 — Name: "Wright" (working) · Proposed

**Decision.** Wright — the write/wright/wrought pun encodes the zero-code
promise in the name. System agents are wrights of trades (Shipwright,
Testwright, Logwright, Firewright). Tagline: "Describe it. It's wrought."

**Why.** A name that generates vocabulary (Kubernetes/pods) beats a label.
Kiln is the strong backup (a run is a "firing", a re-run a "refire" —
already the words we use); Heph is the wildcard.

**Outstanding.** Domain + trademark class-9 pass. Research shows clear
water in the agent-tooling category; verify formally before committing.

---

## ADR-009 — Local-first, single user, v1 · Accepted

**Decision.** v1 is a local app with a background daemon. No accounts, no
cloud, no telemetry by default. The store is under `~/.wright` (per project:
`~/.wright/projects/<name>-<id>/`, see ADR-013).

**Why.** "Extremely fast" and "simplest setup" are both lies if the
first screen is a sign-up. Trust is won by not phoning home.

**Reversal.** Multi-user tenancy is a v2+ question (see Open Questions).

---

## ADR-010 — Model tiers, not model names, in blueprints · Accepted

**Decision.** Agents reference tiers (`cheap` / `quality` / `auto`);
the tier table maps to preferred + fallback model ids. Swap vendors by
editing strings.

**Why.** Models are commodities that rename quarterly. Blueprints are
forever artifacts; they must not rot when a model deprecates. Tier
changes invalidate the right agents (and only those) via the diff
engine.

**Reversal.** Advanced users may pin exact models in Inspector Mode
(v2 idea); tiers remain the default surface.

---

## ADR-011 — "One dependency" means one repository at one pinned commit · Accepted

**Decision.** The one dependency is the vieww repository
(`github.com/tejakota/vieww_artifacts`) at a single pinned `rev`. Wright may
use any crate *of that repository*; in v0.2 it uses two: `vieww` (the
umbrella, with its `native` renderer) and `vieww-platform-winit` (the
window). Only the `app` crate's `ui` feature pulls it in; the headless
binary has zero external crates.

**Why.** Spike W-1 found that the umbrella crate deliberately contains no
window — the platform layer is a separate crate of the same workspace. Read
literally as "one crate", the doctrine would have been false the day the UI
landed. One repository at one commit is the reviewable unit (one audit, one
upgrade decision), which is what the doctrine was protecting.

**Consequences.** MSRV is vieww's: 1.89. vieww's own transitive crates
(cosmic-text, winit, accesskit, image…) come with it; the audit artifact is
`cargo tree -e normal -p wright --features ui` at the pinned rev. The git
dependency clones a large repository once (films and plates live there);
splitting `vieww_base/` into its own repository would make this cheap.

**Reversal.** Changing the pinned rev is a reviewed commit; adding a crate
from outside that repository needs its own ADR.

---

## ADR-012 — The crypto boundary · Accepted

**Decision.** Crypto is never written by hand. TLS: the OS library
(OpenSSL via `dlopen` on Linux — done; Security.framework and SChannel —
W-6b). Hashing: the public-domain BLAKE3 reference port, pinned to the
official test vectors. Signatures and MACs (recipe signing with Ed25519,
SSO tokens, webhook HMAC): **only through OS APIs**, per platform, and the
feature that needs one does not ship on a platform until its API is wired.

**Why.** Rule 3 forbids hand-rolled crypto, and several planned features
need more than TLS. Writing that down now prevents someone "just porting"
an Ed25519 implementation in v0.3.

**Reversal.** An ADR naming a specific reviewed reference implementation
for a specific primitive, BLAKE3-style, with vectors.

*(Exercised, 2026-10-22: ADR-025 names Ed25519 — RFC 8032 reference port,
`core/src/ed25519.rs` — and SHA-512 — FIPS 180-4, `core/src/sha512.rs` — for
receipt and recipe signing, pinned to the RFC's and NIST's vectors plus
OpenSSL cross-vectors computed on the build machine.)*

---

## ADR-013 — Wright's state lives outside the project · Accepted

**Decision.** Run logs, cache, objects, blueprint history and approvals live
in `~/.wright/projects/<folder-name>-<hash of path>/`, not in
`<project>/.wright/`.

**Why.** Agents may run sandboxed shell commands that can write anywhere
inside the project, and Landlock cannot make a sub-tree of a writable tree
read-only. Inside the project, an agent could forge a cache entry or
rewrite the event log. Outside, the sandbox makes it invisible. Objects are
additionally verified against their hash on every read.

---

## ADR-014 — The Confirm Gate is written by code · Accepted

**Decision.** The plain-language summary a person approves is generated by
`core/src/confirm.rs` from the typed blueprint. The Interviewer proposes a
blueprint through a tool; Wright validates it; the model never describes
permissions, costs or schedules in its own words.

**Why.** The one text that authorizes everything must be true by
construction. A model that writes "the Mailer won't send anything without
asking" could be wrong; a line generated from the `approval` field cannot.

---

## ADR-015 — Freshness and delivery semantics · Accepted

**Decision.** Every tool declares what it reads (`nothing | workspace |
outside`) and what it changes (`none | workspace | world`). Outside-readers
make an agent volatile (never cached); world-effects make it a delivery
agent (never cached, never retried, scheduled after the Reviewer, skipped
on rejection or test failure). An approval from the cache never outlives a
new test failure.

**Why.** v0.1 cached everything with an unchanged key, so a scheduled
digest would have replayed yesterday's stories and never sent the email —
and ran its tests after the email was sent. Bazel's rule is hermetic
actions; agents are not hermetic, so the palette must say which are not.

---

## ADR-016 — Replay is not re-execution · Accepted

**Decision.** Two guarantees, named separately. **Replay** (`wright
replay`, the UI's scrubber) reconstructs a past run's visible state from
its event log; it executes nothing and sends nothing. **Re-execution**
(`wright run`, `wright resume`) runs work again under recorded or changed
conditions; Wright never promises a model will produce the same output
twice.

**Why.** "Deterministic replay" was being read as "deterministic
re-execution", which LLMs cannot offer. The event spine makes replay exact;
the cache makes re-execution cheap; neither makes models deterministic.

---

## ADR-017 — "No code required, code allowed" · Proposed

**Proposal.** Reframe ADR-001: people never *have to* write code or harness
configuration to get started, but code and `blueprint.kdl` stay
inspectable, editable and exportable. The CLI is a first-class door for
developers, not an escape hatch.

**Why.** The audience runs from core developers to businesses. Developers
will edit the blueprint in their editor and diff it in git — the canonical
form and `wright plan` already make that safe. Business users never see it.

**Status.** Proposed; v0.2 already behaves this way (hand edits are
validated, not forbidden).

---

## ADR-018 — The UI has three levels, plan before machinery · Accepted

**Decision.** Five screens on one engine: Describe → Plan → Run → Result,
and Inspect. The Plan screen is the Confirm Gate with stages, not a
mandatory graph canvas; built-in helpers are labelled, not configured;
spend, status and approvals are always visible; tokens, events and hashes
live in Inspect. The Result screen shows artifacts, test evidence and the
verdict — a model saying "done" is never the proof.

**Why.** From the v0.2 product review: a graph of nine system agents is a
great explanation for an engineer and an obstacle for everyone else.

## ADR-019 — One window, many sessions, moved with gestures · Accepted

Supersedes the five-screen rail of ADR-018 (its rules stand: plan before
machinery, proof on the result, engineering on demand).

**Decision.** The window is a row of full pages: Home, one page per
session (a session IS a project folder), and a new-session page at the
end. Two fingers sideways move along the row; swiping past the last page
starts a new session; the overview (button or `O`) shows every session as
a card with × to close it into **Saved** (closing never stops schedules or
deletes anything; Undo, the Saved shelf and Ctrl/Cmd+Shift+T bring it
back). The agents and tools are a layer *under* the conversation: hidden,
peeked with Space, kept with E. Settings holds models and keys (keys to
the OS keychain), defaults, appearance (any accent colour; every accent
role is derived from it), the workspace, and the project's own limits
(written to its blueprint, so they are versioned like any edit). The
composer takes files (`+`, or drop on the window) and voice (the mic,
transcribed by an OpenAI-compatible `voice model`).

**Why.** The v0.3 brief: "flowy, gesturey, live", for people who never
want to see a graph unless they ask.

**Two vieww facts this design works around** (reported upstream, not
patched here):
1. *Pinch is not delivered.* winit's touchpad pinch is not forwarded by
   `vieww-platform-winit`, and `ScrollEvent` has no modifiers (so
   Ctrl+wheel cannot stand in). The overview is a button and a key until
   it is.
2. *Layers ignore a parent's scale.* A scroll view is a repaint boundary
   with its own layer, and a `Transformed` ancestor's scale is not applied
   to it — a shrunk page draws its scrolling part full size. The overview
   therefore draws miniature cards instead of scaled live pages.

## ADR-020 — Installers are built by CI from scripts anyone can run · Accepted

**Decision.** `.github/workflows/wright-release.yml` builds Windows (Inno
Setup, per-user), macOS (universal `.app` in a `.dmg`, ad-hoc signed) and
Linux (`.deb` + `.tar.gz`) from `packaging/`, smoke-tests every binary on
its own OS (version, plan, headless screens), and publishes a release
only when asked. The app icon is rendered by the app (`wright ui --icon`)
from the same painter as the in-app mark. The shipped binary is built with
`--profile dist` (LTO, stripped) and explicit RUSTFLAGS, which replace
vieww_base's `prefer-dynamic` development setting.

**Not yet.** Code signing and notarization (they need certificates held as
secrets), and TLS/sandbox on macOS and Windows (W-5b, W-6b) — the release
notes say so in a table, per platform.

## ADR-021 — Export: a copy always, a package only with proof · Accepted

**Decision.** `wright export` (and Export on the result card) makes the
project's source as a zip, plus the package its language makes: a Python
wheel, a Rust crate, or a built React app. Packages require the last run
to have passed its checks and the Reviewer's approval; the source zip does
not (a copy is not a claim). Exports go to `Exports/<project>` beside the
project, never inside it, so exporting changes no cache key and the next
export does not include the last. The zip and the wheel are written by
Wright (std only: `core::zip`, `core::sha256`) with fixed timestamps, so
the same project exports the same bytes; the crate and the web build run
`cargo package` / `npm run build` on the user's machine, outside the
sandbox, because a person asked for them.

**React** joins the convention with rule 1 intact: logic in plain
modules tested by `node --test` with nothing installed; JSX and Vite only
for running and building.

## ADR-022 — Built-in models, run by Wright itself · Accepted

**Decision.** Wright runs two small open models in-process — Qwen3-1.7B
(8-bit) for text and tool calls, Whisper base for speech — with its own
std-only engine (`infer/`), not a bundled C++ runtime or a side server.
The files are not in the installer: they download on first use into
`~/.wright/models`, resumably, and are refused unless they match the
SHA-256 pinned in `runtime/src/local.rs`. In config they are an ordinary
provider of kind `builtin`, last in the list; voice uses Whisper by
default, and a model with no provider or no key falls back to Qwen3 with
a line in the event river (`builtin fallback=false` turns that off).

**Why.** The first run should not need an account, a key or a credit
card, and voice should not leave the machine. In-process keeps the
one-dependency rule (ADR-002) and the zero-external-crates headless build;
a 1.8 GB runtime download beats a 1.8 GB installer. Qwen3-1.7B is the
smallest open model that calls tools reliably in its own chat format;
Whisper base is the smallest multilingual Whisper that transcribes
instructions well.

**How we know it is right.** The engine is checked against llama.cpp and
whisper.cpp — tokens, logits, language guesses — on random models in the
real formats in every CI run, and on the real weights on all three
platforms (`docs/MODELS.md`).

**Boundaries.** The runtime does not depend on `infer`: it defines a
`LocalBackend` trait and the app installs the engine at startup. Content
is never encoded with control tokens (a tool result cannot open a turn).
Kernels are safe Rust; hand-written SIMD would need `unsafe` and is an
open question below.

## ADR-023 — HTTPS on macOS and Windows through the system curl · Accepted

**Decision.** Where Wright has no native TLS binding yet (macOS, Windows),
`net.rs` hands `https://` requests to the operating system's own curl
(`/usr/bin/curl`, `%SystemRoot%\System32\curl.exe`), which is built on the
platform's TLS stack and trust store. The whole request, keys included,
goes in as a config file on **stdin** — the command line is only
`-q --config -` — and the raw response (`--include --raw`) comes back
through the same head parser and body reader as a direct connection.
Wright decides proxying (its `NO_PROXY` rules) and passes it explicitly;
`~/.curlrc` and curl's own proxy environment are ignored. Linux keeps the
OpenSSL binding; `WRIGHT_TLS=curl|native` forces either.

**Why.** Cloud providers and model downloads on two of three platforms,
now, without hand-rolled crypto (rule 3), new `unsafe` (rule 2), or a
crate (rule 1). The Security.framework / SChannel FFI (W-6b) remains the
plan; curl is the bridge, not the destination.

---

## Open questions (honest ledger)

1. **Tenancy.** Shared blueprints in v1.5 (LAN/URL share) or hold until
   v2 cloud? Lean: hold — local-first is the trust story.
2. **Recipe governance.** ClawHub's 44K skills in 3 months proves the
   market and the risk. Curated+signed at launch; unsigned community
   recipes with warning badges after. Exact curation bar: Open.
3. **Recursive agents.** May project agents spawn sub-agents? v1 says
   no — the blueprint is the only place structure is declared. Revisit
   with budget caps once the gate proves itself.
6. **Typed edge bindings.** Today an edge orders work and the validator
   proves every `in` has a connected producer. Binding a named output to a
   named input with a schema (and failing early on mismatch) is the
   leading v0.3 format change (raised in the v0.2 review).
4. **Multi-deliverable blueprints.** Multiple `deliverable` nodes are
   legal in the format; the UI for several definitions of done is
   undesigned.
5. **Agent-authored tools.** v1 palette is closed. Tool-packs as signed
   artifacts referenced by hash is the leading v2 design.
7. **SIMD for the built-in engine.** Hand-written AVX2/AVX-512/NEON
   kernels would make prompts ~3x faster (llama.cpp's margin today) but
   need `unsafe` loads. Allow one small, test-pinned `infer/src/simd.rs`,
   or wait for safe SIMD in stable Rust? (`docs/MODELS.md`, "Speed".)

## ADR-024 — The Rule of Two, enforced by the validator and the gate · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's bet #1, made checkable. An agent may not hold private data,
untrusted input and an outbound channel at once unless a human approved
that combination. Every tool on the palette carries its *legs*:
`PrivateData` (it can read the person's own files), `UntrustedInput`
(its output depends on the outside world), `OutboundChannel` (it can
send something out).

- **Legs are typed on the palette**, not inferred from prose:
  `files-read` stands on the private leg, `http-read` on untrusted,
  `http-post` on outbound, `shell` on private+untrusted, and the new
  `worker` and `mcp-call` tools say theirs (ADR-026/029).
- **Taint is a fixpoint** (the memo's bet #4): an artifact is untrusted
  when any producer on the untrusted leg made it; anything that reads
  it inherits the leg, so the mark follows the data through the graph,
  not the tool that touched it last. `core/src/rule_of_two.rs` iterates
  to a fixed point (bounded; validation refuses cycles first).
- **The validator refuses** a 3-leg agent without `approval
  "before-send"` on its card, in one sentence a person can read.
- **The gate asks again** before every outbound step of a 3-leg agent,
  even when the card promised approval — the promise names the
  combination, the ask names the actual send. Belt and braces, because
  a blueprint is compiled, not trusted.
- Artifacts an untrusted-touched task writes say so in the event spine.

The hn-digest's split (fetch, then send) never trips: the Fetcher holds
untrusted, the Mailer outbound + inherited-untrusted — two legs each,
and the Mailer already promised to ask before sending.

## ADR-025 — Signed receipts, acceptance sentences, and `wright verify` · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's moves #1 and #2. A receipt is only worth something if a
third party can check it, so receipts are now `wright.run-receipt/2`:

- **Every input the plan consumed is recorded with its BLAKE3** (stored
  in the object store), so a verifier can name what the work was based on.
- **Every numbered acceptance sentence is recorded with its verdict** —
  the promises a person approved, kept or broken, in the receipt.
- **The Rule of Two agents are named**, so the risky ones are visible.
- **The whole receipt is signed with Ed25519** over its exact JSON bytes
  (the writer is insertion-ordered, so bytes reproduce), with a
  reference port of RFC 8032 in `core/src/ed25519.rs` — no crates, no
  unsafe, pinned byte-for-byte to the RFC's vectors and to three
  OpenSSL-generated pairs computed on this machine. The signing key
  lives in the OS keychain (`keychain:wright/receipt-signing`), with an
  env override for CI and an honest local-generated fallback whose
  provenance the receipt states. SHA-512 (FIPS 180-4) is ported the
  same way, constants computed from their definitions and pinned to
  OpenSSL's digests.
- **`wright verify` runs five checks** and prints them in words:
  signature, event log hash, artifacts vs the store and the folder,
  inputs, blueprint commit. v1 receipts are reported as pre-signature,
  never silently passed.

Acceptance sentences: a deliverable may carry `accept "..."` lines —
promises the person reads in the Confirm Gate, Testwright must check
(`ACCEPT <n>: PASS|FAIL` per numbered promise, parsed strictly by
`wright_agents::parse_accepts`), and the Reviewer may not approve past
a broken one — enforced in the engine, not in the prompt.

## ADR-026 — Other agents as workers · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's move #3 and bet #2. A blueprint hands a step to an external
coding agent — Claude Code, Codex, Kimi Code, ZCode, anything the
machine configures — with Wright as the manager:

```kdl
agent Coder { goal "write the tool" worker "claude-code"
             worker-files "src/" worker-timeout 600 out "done.txt" }
```

- **Workers are config, not blueprints**: `worker "claude-code"
  command="claude" args="--print" timeout=900` in config.kdl; the four
  the memo names ship as defaults.
- **A copy, never the real project**: the tool clones the workspace to
  a throwaway temp dir, writes a `WORKER.md` brief, runs the agent with
  the prompt as its last argument, and diffs the copy back.
- **All or nothing**: when the diff steps outside `worker-files`,
  NOTHING is applied; partial takeovers are refused in words.
- **No keys**: the run gets a scrubbed environment; on Linux with
  Landlock it also gets the kernel sandbox `shell` gets, and where the
  kernel has no Landlock the run says so and proceeds with the copy +
  scrubbed env + the card's clock.
- **No model budget**: the engine runs the step through the gate
  (a `worker` tool call, permit and all), never calls a model; the
  external agent's own account pays for its tokens.
- The worker's output goes through the same Testwright and Reviewer as
  everything else, and worker tasks are never cached — an external
  agent's answer is not a function of the workspace bytes.

## ADR-027 — Typed edges · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's bet #6. An edge may name its artifact and promise a shape:

```kdl
edge from="Fetcher" to="Summarizer" out="stories.json" in="stories.json" schema="json-array"
```

Five shapes, deliberately readable: `any`, `text`, `json-object`,
`json-array`, `csv` — checked over the actual bytes in one pass. Names
are validated at plan time (the binding must match the cards); bytes
are checked at fire time, before the consumer runs, and a broken
promise fails the plan with both sides named. One file, one shape;
unions and regexes would be the start of a type system, and this is a
contract you can say out loud.

## ADR-028 — Recipes are curated and signed, and nothing installs unsigned · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's move #4. A recipe is one KDL file: `recipe "id" { version,
publisher, description, blueprint, publisher-key }` plus a `signature`
line. The signature (Ed25519, the same reference port as receipts)
covers the recipe's canonical bytes — the meaning, not the layout — so
a publisher can reformat the file without re-signing while an edited
blueprint fails verification. `wright recipe sign` signs with this
machine's publishing key; `install` verifies FIRST and refuses an
unsigned or tampered recipe with the sentence that quotes this ADR; the
gallery ships unsigned *sources* by design, because the gallery's own
rule is that nothing installs without a signature. The README in
`recipes/` says exactly that.

## ADR-029 — MCP behind permits · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's bet #3. MCP servers are other people's programs, so they run
inside the same law as everything else:

```kdl
# config.kdl — the pin is BLAKE3 of the executable's bytes
mcp "weather" command="uvx" args="mcp-server-weather,--local" hash="blake3:..." timeout=60
```

```kdl
# the card allow-lists tools; anything else does not exist
agent Looker { goal "weather" mcp server="weather" allow="get_forecast"
               approval "before-send" out "w.txt" }
```

- **Pinned by hash**: before the first spawn, the executable is hashed
  and compared with the pin; a server that changed since the pin was
  approved is refused, loudly. `wright mcp-hash <command>` prints the
  pin to paste. Config refuses an unpinned server at parse time.
- **The card is the law**: the server name must match, the tool must be
  allow-listed, and the server's own tools/list must offer it — both
  sides of the contract must agree.
- **The wire is std-only**: JSON-RPC 2.0, one message per line, over the
  server's stdio (MCP's stdio transport, protocol 2024-11-05). A fresh
  process per call; a watchdog thread owns the clock; teardown kills.
- **Answers are outside data**: the palette marks `mcp-call` untrusted
  and outbound, so taint tracking and the Rule of Two apply — an MCP
  agent reading your files without a human approval is refused at plan
  time (ADR-024).

## ADR-030 — A public benchmark: time to a checked outcome · Accepted

Date: 2026-10-22 · Status: Accepted · Supersedes: none

The memo's bet #8. `wright bench [dir] [--runs N]` fires the project
through the real engine and measures the two numbers that matter to a
person who does not write code:

- **Time to a checked outcome**: from `RunStarted` to a receipt whose
  verdict is `approve` — the OUTCOME CHECKED, not "the model answered".
- **Human interventions**: every `ApprovalRequested` the run raised;
  zero is the number an unattended run is allowed to have.

Two rules keep it honest: the reported median is the pessimistic (lower)
one, and every measured run's receipt stays in the store for
`wright verify` — a benchmark number nobody can audit is marketing.
The release gate is the same numbers over the recipe gallery, recorded
in docs/BENCHMARK.md on a machine that can run the sandbox fully.

## ADR-031 — A signature says who only when the key is pinned · Accepted

Date: 2026-10-22 · Status: Accepted · Amends: ADR-025, ADR-028

The first cut of `wright verify` and `wright recipe install` checked a
signature against the public key **embedded in the same file**. That
proves the bytes were not changed after signing — and nothing about who
signed them: anyone can edit a receipt or a recipe, mint a fresh key,
re-sign, and pass. It is exactly the ClawHub failure the memo cites.

Decision: a valid signature counts only when its key is one this machine
trusts — a `trust "name" key="<hex>"` line in config.kdl (`wright trust
add`), this machine's own signing key, or a key named for one call
(`wright verify --key <hex>`, `wright recipe install --trust <hex>`).
Anything else fails, in words that say how to pin it. The signing seed
now comes from the OS random source (`/dev/urandom`; std's OS-seeded
hasher keys elsewhere) instead of clock/pid mixing, and the key file is
created 0600 from its first byte. Verifying never mints a key.

A recipe's folder name is outside input too: it is reduced to one plain
folder name inside the target (no separators, no `..`).

## ADR-032 — A worker is an outbound channel · Accepted

Date: 2026-10-22 · Status: Accepted · Amends: ADR-026

A worker (Claude Code, Codex, Kimi Code, ZCode) is a model client: it
sends what it reads to its own vendor. ADR-026 modelled it without the
outbound leg and ran it with the network shut — so on any kernel with
Landlock the worker could neither start (its program was outside the
sandbox's executable roots) nor reach its model, and it had no way to
sign in. The suites only passed on a kernel without Landlock.

Decision: the `worker` tool stands on all three Rule-of-Two legs. A plan
with a worker must carry `approval "before-send"`, and the gate asks
before the project copy is handed over (through the same approver as any
other send; a refusal applies nothing). Under the kernel sandbox the
worker gets the network, its program's directories become read+exec, and
its config line may give it a sign-in environment
(`env="ANTHROPIC_API_KEY=keychain:wright/anthropic"`), resolved at start;
nothing else of Wright's environment reaches it. The copy is private
(0700) and deleted after every run; the worker's pipes are drained while
it runs; its process group is killed when it exits. A worker card that
never mentions `retries` gets 1, the most the validator allows.

## ADR-033 — Checks run for every plan that delivers or promises · Accepted

Date: 2026-10-22 · Status: Accepted · Amends: the compiler's placement rule

Testwright and the Reviewer were placed only when the `tests` chip was
on. A plan with `accept` sentences or a delivery agent and the chip off —
the gallery's own recipes — told the person "Testwright must check
this" and then compiled with no Testwright and no Reviewer, so its Mailer
sent unreviewed work. Decision: the checks are placed when the chip is on
**or** any deliverable has an `accept` sentence **or** any agent
delivers. AGENTS.md rule 7 now holds without a chip to forget.

## ADR-034 — Office machines: extra CAs and an environment, in settings · Accepted

Date: 2026-10-22 · Status: Accepted

Company laptops often sit behind a proxy that re-signs HTTPS with the
organization's own root. Wright honoured `SSL_CERT_FILE` (which REPLACES
OpenSSL's default store) and nothing else, so the fix was a shell
variable most people cannot set and that broke public sites.

Decision: `tls ca-file="..."` in config.kdl (Settings > Network, with a
file chooser, or `WRIGHT_CA_FILE`) names a PEM file that is loaded IN
ADDITION to the system store (`SSL_CTX_load_verify_locations` after the
default paths); the OS curl used on macOS/Windows gets it as `--cacert`.
The file is checked (exists, holds PEM certificates) before it is saved
or used, and an unknown-issuer TLS error now says where to add one.
`env "NAME" value="..."` lines set variables for Wright and everything it
starts (proxy, NO_PROXY, package and model mirrors) — applied first thing
in `main`, before any thread, and again when Settings saves; a variable
the person exported themselves wins. Secret-looking names and proxy URLs
with a password must be `keychain:` references (rule 4); Settings stores
such values in the keychain for you. Verified end to end against a real
HTTPS-inspecting proxy: a trust store without the proxy's root fails
with X509 error 19, the same machine with `WRIGHT_CA_FILE` succeeds.

## ADR-035 — MCP servers are pinned whole, never by their launcher · Accepted

Date: 2026-10-22 · Amends: ADR-029

A pin of `npx`/`uvx` pins the launcher, not the server it downloads at
every start. Config now refuses a launcher with a file pin. `wright mcp
install <name> npm:<pkg>@<ver> | pypi:<pkg>==<ver>` installs one EXACT
version into `<wright home>/mcp/<name>/` (npm with `--ignore-scripts`
unless `--allow-scripts`; PyPI in a private virtualenv) and pins the whole
tree (`tree-blake3:` over every file, link and executable bit; bytecode
caches excluded). A call re-hashes the tree and refuses any change; the
command must live inside the pinned tree. Checked against a real
`mcp-server-time` install: a one-line change in its package is refused.

## ADR-036 — One kill switch, and the fleet on one screen · Accepted

`<wright home>/STOP` is the signal every process already looks at. While
it exists no firing starts, the gate denies every tool call (so firings in
flight stop mid-turn), sandboxed commands and workers are killed, pending
approvals are refused and the service fires nothing. `wright stop/start`,
Stop everything in the window (status bar, Settings > Fleet), a banner
while it is pulled. `wright fleet` / Settings > Fleet lists every
scheduled project: state, next run, last run and whether its receipt
verifies, approvals waiting, time to trust; pause, resume, approve.

## ADR-037 — Unattended runs need a go-ahead; time to trust is measured · Accepted

A schedule no longer fires just because its first run registered it: it
waits (`awaiting`) until the person approves unattended runs (`wright
schedule approve`, Let it run unattended) — allowed only after a run has
passed — and waits again whenever the plan's content hash changes.
Registries written before this keep firing (state defaults to active).
The approval records the road to it — runs, passes, approvals asked and
refused, plan changes, elapsed time — and `wright bench` reports it as
**time to trust**.

## ADR-038 — Spend is attributed and signed · Accepted

The receipt's `spend` section attributes cost per agent (model calls,
tokens in/cached/out, models, tool calls and failures, cache savings) and
per model, from the provider usage in the event log. `wright explain`
shows it; `wright spend --csv` exports per-run, per-agent rows to the
micro-dollar for reconciliation.

## ADR-039 — The receipt as a W3C Verifiable Credential · Accepted

Every run also writes `receipt.vc.json`: VC Data Model 2.0, issuer the
signer's `did:key`, Data Integrity proof `eddsa-jcs-2022` (RFC 8785 JCS,
SHA-256, Ed25519, base58btc). JCS, base58 and did:key are std-only in
`wright-core`. Verified independently with Digital Bazaar's reference
cryptosuite (`scripts/verify-credential/`); a one-byte edit fails there
too. `wright verify x.vc.json` checks the proof AND that the issuer is
pinned (ADR-031) — a standard format with a self-certified key proves
nothing. `wright trust add` and `--key` accept a did:key.

## ADR-040 — Task-scoped agent identities · Accepted

Every task gets its own Ed25519 identity for its run (OS randomness), a
delegation signed by the machine key over its claims (agent, run, tools,
permissions, secrets, issued/expires), checked by the gate on every call
(none before the task, after it, past the clock), recorded per call
(tool, input hash, outcome), and revoked at the task's end after it signs
an attestation over its calls. Secrets are per identity: a card's
`secret "name"` lines; with none in the plan, only agents holding a
sending tool get the plan's secrets. The receipt lists every identity;
`wright verify` gains a sixth check that each was delegated by the signer,
each attestation matches, and every tool call in the log was made under
one of them by its own agent.

## ADR-041 — Organization policy and the admin console · Accepted

An organization's rules live in an administrators-only system folder
(`/etc/wright`, `/Library/Application Support/Wright`,
`%ProgramData%\Wright`; `WRIGHT_POLICY_DIR` only when that folder holds
none): `admins.kdl` (administrator keys) and a `policy.kdl` signed by one
of them. Rules: run/day budget caps, forbidden tools, a network
allow-list (enforced at the http tools), allowed model providers, workers
and MCP servers, required tests, and administrator approval of each exact
plan for unattended runs. A plan that breaks a rule does not fire and the
Interviewer is shown why; a policy that is unsigned, signed by a
non-administrator or edited after signing stops everything (fail closed).
`wright admin keygen | policy init/sign/show/check | approve |
fleet-verify [--json]`; Settings > Organization shows the rules, this
project against them, and verifies every receipt on the computer.

## ADR-042 — The update channel: one GET, signed manifests, verify-then-swap · Accepted

Date: 2026-10-26 · Status: Accepted

Wright's distribution story was unsigned installers plus SHA256SUMS on
the same channel it verifies — and no updates at all, so a vulnerable
version lives forever on every machine that installed one. The repo
already owned every primitive a trustworthy channel needs (audited
Ed25519, JCS canonicalization, SHA-256, key provenance); this ADR is
aiming them at distribution.

Decision: each release publishes `wright-v<version>.manifest.json` (and
a copy at the fixed alias `wright-latest.manifest.json`, so a
`releases/latest/download/...` channel URL resolves). The manifest
carries every asset's SHA-256 AND an Ed25519 signature over the asset
bytes, and the whole manifest is signed over its JCS form — the
receipt's scheme, checkable without Wright. `wright update check` makes
exactly one outbound connection: a plain HTTPS GET of that one file,
verified against the release key pinned in config.kdl
(`update url="..." key="..."`, `check=false` to turn it off; no channel
configured means nothing is fetched at all). `wright update apply`
downloads the asset for the platform, checks BOTH the hash and the
signature, then swaps the binary with an atomic rename (old aside, new
in, old deleted; a crash leaves the old or the new, never half), and
asks for a restart. It refuses downgrades and never auto-executes a
downloaded installer. `wright update sign` is the publisher side: the
release workflow builds it, emits the manifest from SHA256SUMS.txt, and
signs with `WRIGHT_SECRET_WRIGHT_RELEASE_SIGNING` — the key resolved
env-then-keychain and NEVER silently generated, its provenance recorded
in the manifest like a receipt records its signer's. The workflow fails
(not warns) when `publish=true` lacks any signing secret: Authenticode
and Developer ID + notarytool run behind `WRIGHT_SECRET_WINDOWS_*` /
`WRIGHT_SECRET_MACOS_*` secrets.

Not decided here: shipping a built-in pinned release key or a default
channel URL. No release has been cut with this machinery yet; when one
is, the owner generates the release key, records it, and the constants
follow. A wrong-but-plausible repository is worse than none
(wrightsite's own rule).

## ADR-043 — The browser is a witness, not an actor · Accepted

Date: 2026-11-02 · Status: Accepted

Every rival agent "looks at" the thing it built; wright had nothing
(WR-11). The tempting design is a browser automation surface (click,
type, fill — CDP or Playwright). That imports a second dependency, a
driver process with full reach, and a steering risk: text on a page
becoming actions taken as the agent. Decision: the browser tool takes
SCREENSHOTS, and only screenshots. Three actions — `render` (a public
URL, the same SSRF rule as `http-read`), `screenshot-project` (the
project's own `wright export --web` output served by a loopback listener
the TOOL owns and stops when the shot is taken), and `assert-visual`
(golden-vs-captured PNG comparison on the in-house decoder, integer
metrics). A screenshot cannot be steered into acting on a page.

Boundaries: the browser runs as an ordinary child process OUTSIDE the
kernel sandbox (it must write its profile and the PNG; Chrome's own
renderer sandbox stays on, with `WRIGHT_BROWSER_NO_SANDBOX=1` as the
documented container escape hatch), behind the same Network capability
and Rule-of-Two legs as any world effect — the palette entry is
`Reads::Outside` + `Effect::World`, so render steps are volatile,
approval-eligible and never retried. The loopback listener is private
network reach for the TOOL, never the agent: it is off unless the run
asks for it (`--browser-loopback` / `WRIGHT_BROWSER_LOOPBACK=1`), and it
never relaxes the http tools' own guards. Refusal-first when no browser
is installed — the sentence names the candidates; `assert-visual` needs
no browser at all. Honest limit: the full render loop needs a real
browser, so it runs where one is installed (CI/self-hosted); a bare
sandbox gets the refusal. No automation, no page cache, no reach beyond
the one URL.

## ADR-044 — doctor fixes the sandbox; degraded tiers are named, never silent · Accepted

Date: 2026-11-03 · Status: Accepted

The Windows POSIX sandbox was correct and fail-closed, but its setup
path was the longest in the market: a wall of elevated PowerShell
before anything fires (WR-14). Decision: `wright doctor --fix` runs the
bootstrap ITSELF — one generated PowerShell script
(`packaging/windows/bootstrap-wsl.ps1`, pinned byte-for-byte to
`tools/src/setup.rs::bootstrap_ps1` by a test, so file and code cannot
drift) that elevates once, enables the WSL 2 features, installs Ubuntu
unattended, apt-installs bubblewrap/util-linux/coreutils as root, and
ends with the exact bwrap namespace probe the sandbox runs. The plan is
data printed before anything executes; never a forced restart; never a
toolchain install inside WSL (the user's choice, as always). Off
Windows the fix refuses with the OS's own reason — doctor does not
pretend to install a kernel.

Second decision — the honest middle ground: when the WSL runtime is
missing but a tool's program is a Windows-NATIVE binary, `git` and
`run-tests` degrade to WR-05's containment ladder instead of refusing:
tier 2 (AppContainer, the project the only writable tree, inside a Job
object) for `.exe`s, tier 1 (Job object only, NO filesystem sandbox)
for `.cmd`/`.bat` shims. Every degraded run puts its tier IN the tool's
report — the same vocabulary the worker tool and doctor's isolation
matrix speak, pinned together by a test. `shell` never degrades: an
arbitrary command is what the kernel sandbox is FOR, and a Job object
is not an answer to it. No shell syntax is guessed at in degraded mode
(operators are refused, not half-run). Doctor's matrix (WR-14c) says
where every class of command runs on THIS machine — kernel sandbox,
degraded tier, or REFUSED — never a silent surprise.

## ADR-045 — A team is a shared store, not a server · Accepted

Date: 2026-11-03 · Status: Accepted

Every rival's team story is a server: accounts, tenancy, a protocol
with a surface to attack (WR-18). Wright already owns what teams
actually need — verifiable receipts, per-task identities delegated by
a machine key, content-addressed artifacts — so the decision is to
build the team ON that, not beside it: ONE store directory, on a
network mount or a synced folder, is the project's store on every
member machine. No server process, no account, no new outbound
protocol; if the folder is reachable, the team is working.

Mechanics: `wright team join <dir>` probes the directory (outside
every checkout — a store an agent could write is a store an agent
could forge; writable; fsync-durable, because the event spine is
fsynced before it counts), appends this machine's `did:key` to the
shared roster (trust on first use, honestly weaker than checking keys
in person — `wright trust` stays the stronger path), and writes a
pointer next to this machine's default store — in Wright's home,
OUTSIDE the project, where a sandboxed agent cannot reach.
`WRIGHT_STORE` overrides the pointer for one shell; `Store::open`
honors the redirect once, so every command follows it. Runs interleave
on the append-only spine, serialized by the store's firing lock (which
also makes run-id allocation safe); objects dedup by content; the task
cache is shared and safe because keys are pure functions of
task+model+inputs+tool versions+permissions — machine-independent by
construction, permission-sensitive by design. `wright team pull`
verifies every receipt against the roster's pins; the identity check
is signer-relative, so machine A's receipt checks on machine B
unchanged, and the store's object copy is the durable witness — B
verifies A's work with B's tree still empty. The working trees still
sync through the VCS: the STORE converges, the checkouts do not, and
that line is documented rather than blurred. Honest limits: no
conflict resolution exists because nothing is edited in place; a
lagging synced folder means pull sees what has arrived; a mount that
silently drops fsync or locks is caught by the join probe and by
verify, not prevented.

## ADR-046 — An export is signed into a receipt; digests are the operator's · Accepted

Date: 2026-11-03 · Status: Accepted

WR-15's deployment packagings were generated from the blueprint, but
they left the machine as anonymous files: nothing tied a Dockerfile to
the plan it came from, and its base image was a moving tag with a
comment suggesting a hand edit. Two decisions close that.

First — every export invocation writes a receipt, the same way a run
does. `<out>/receipt.json`, format `wright.export-receipt/1`, records
the artifact set (each file's SHA-256 for people and BLAKE3 into the
store's content-addressed objects as the durable witness — the same
trick ADR-045 leans on), the blueprint commit the packagings were
generated from (committed to the store's history so the receipt names
its plan), the run whose passing receipt was the proof a package
waited for, and — for a Dockerfile — the base image and its digest.
It is signed over its exact bytes with the machine's Ed25519 key, the
identical machinery as a run receipt, and `wright verify <receipt>
<project>` checks it with four checks of the run receipts' kind:
signature, artifacts (the file beside the receipt and/or the store's
copy — an export folder can be moved or emptied and the receipt still
verifies), blueprint, and the base image's FROM line read back out of
the signed artifact so a claimed pin that is not in the bytes fails.
Exports sit OUTSIDE the event spine: they happen at a person's request
between runs, and the receipt IS the record.

Second — the base-image digest is the operator's to supply, never
Wright's to guess. `export.kdl` in the project root (the operator's
supply-chain config; the blueprint is the plan, this is the deployment
reality) pins `digest "python:3.12-slim" value="sha256:…"` and may set
`require_digest true`, in which case an unpinned export REFUSES with
the command that prints the digest. Wright cannot read a registry
offline — outbound traffic is the update channel and nothing else
(AGENTS.md) — and a network-fetched digest would make the export
unreproducible anyway; `docker buildx imagetools inspect` is one paste
away. Without a config the Dockerfile builds from the tag and its
header says so; the receipt records either state, signed. The
docker-build verification (ci/hardware/wright-docker.sh, the hardware
workflow's `wright-docker` step) resolves the REAL digest with the
box's own docker, pins it, exports, verifies the receipt, builds and
runs the image — the last mile, on the only machine that has it.

## ADR-047 — Small models pick; Wright writes · Accepted

Date: 2026-12-17 · Status: Accepted

People run the Interviewer on small models: the built-in Qwen3-1.7B, a
"mini"/"flash" tier, MiniMax. Asked to write a whole blueprint, these
models invent tools, wire agents to files nobody writes, and loop on
syntax. The validator caught every one of these. The person still saw
a confident model producing nonsense, and a plan arrived late or never.

Decision: a model the setting (or its name) marks as small builds the
plan through typed steps. Each step is validated at once and answered
with the plan so far, and Wright, not the model, writes the KDL. Tool
choices are an `enum` of the tools this machine offers. Names are
normalised, and a name that does not exist is refused with the real
list and the closest one. For the built-in model, whose sampler Wright
owns, tool calls are also held to the request's schemas token by token,
so an invalid call cannot be written at all.

Every Interviewer, small or large, can ask the person a question with
choices (`ask_person`). A choice is easier to answer than an open
question, and much easier for a small model to ask well.

Consequences: a guided plan is plainer than one a large model writes:
artifacts are `<agent>.json`, there are no typed edges, and the budget
is the default. A person who wants more edits it by hand (ADR-048).
The guess from the model's name can be wrong either way. A large model
that is guided still makes a correct plan, only less freely, and
`interview guided=` decides.

## ADR-048 — A plan is edited by hand through the same gate · Accepted

Date: 2026-12-17 · Status: Accepted

Changing an agent used to mean asking the Interviewer. Now a person can
add, remove and rename agents, change goals and tiers, give and take
tools (their own commands included) and rewire who feeds whom, directly
in the Engine view. Two rules keep this as safe as the conversation:

1. **Every edit is a pure function checked before it shows**
   (`wright_engine::edit::apply`): validate, then compile. A refused
   edit changes nothing and says why. Permissions follow tools both
   ways, and a tool that touches the world brings `approval
   "before-send"` with it. No edit can leave a capability granted that
   a tool needs, or a send that does not ask first.
2. **An edited plan is a proposal.** It reaches the project only
   through the Confirm Gate. The gate's summary is generated from the
   edited blueprint by code, and it opens with the changes against the
   confirmed plan and what the next run redoes.

The person's own tools (`command` lines in config.kdl) are fixed
command lines. The agent chooses which one to run, never what it runs,
and runs it in the same sandbox as `run-tests`. Built-in tools can be
switched off per machine; a plan that uses one is refused when it is
drafted and again before it fires.

Wright's own agents may be edited too, per machine. An edit must keep
the words Wright reads back from that agent, but keeping the words does
not keep the job: an edited Reviewer can be told to approve everything.
So an edit is never quiet. It is part of the cache key; the run reads
it once, uses that text for every task, keeps it beside the receipt and
signs its hash there (`agent_edits`), and `wright verify` checks the
kept text against the signed hash. An organization that cannot accept
edited checkers says `require stock-agents=true` in its policy: a run
that would use one is refused before it starts.
