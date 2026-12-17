# Vieww Beta Release Checklist

> **Filled by `ci/vieww checklist`** on 2026-12-17 18:38 UTC
> from 3 run(s): `gate-linux-export` (linux-cpu), `gate-macos-gpu` (macos-gpu), `gate-windows-cpu` (windows-cpu).
> ✅ 25 passed · ❌ 6 failed · ⚠️ 0 software GPU · ⏭️ 4 skipped · ☐ 141 still open (manual, or no run for that column).
> Only automated cells are filled. Every ☐ left is for a person.

| | |
|---|---|
| **Release** | |
| **Version** | 0.1.0 |
| **Certified commit / tag** | bc70cb159f2c7a70f63b9e9c68e403691473897d |
| **Release date** | |
| **Release owner** | |

## How to use this

This beta is certified with the machines at hand:

| Leg | Where | Command |
|---|---|---|
| Linux, CPU pass | Your laptop | `ci/vieww gate --mode cpu` |
| Linux, GPU pass | The same laptop, afterwards | `ci/vieww gate --mode gpu`. This is the narrow GPU slice; see below. |
| Windows, CPU pass | GitHub-hosted runner | Actions → **release-gate** → Run workflow |
| macOS, CPU pass | GitHub-hosted runner | Same workflow run as Windows |
| macOS, GPU pass (Apple paravirtual GPU through MoltenVK) | GitHub-hosted runner | Same workflow run. Pixels are valid evidence; timings are not. |
| Linux export route (Android `.apk`, Windows cross `.exe`) | GitHub-hosted Ubuntu runner | Same workflow run, job `linux-export`. Your laptop's gate also runs it if the Android toolchain is installed. |
| Windows / macOS GPU and real windows | A real PC and Mac, if one can be borrowed | `ci/vieww gate --mode gpu`; otherwise WAIVED (see B15) |

1. Freeze a commit and tag it as a candidate. Every run must come from that exact commit, and G0.12 checks it.
2. **Linux:** run `ci/vieww gate --mode cpu`, then `ci/vieww gate --mode gpu`. Keep the laptop plugged in and don't use it heavily while the timing suites run.
3. **Windows and macOS:** push the tag, or run the workflow by hand. It uploads `gate-windows-cpu`, `gate-macos-cpu`, `gate-macos-gpu`, `gate-linux-export`, the installers, and a merged `checklist-ci` that also contains every log.
4. **Merge** the downloaded run folders with the Linux ones:

   ```bash
   ci/vieww checklist target/release-gate/linux-cpu-*/ target/release-gate/linux-gpu-*/ gate-windows-cpu/ gate-macos-cpu/ gate-macos-gpu/ gate-linux-export/ -o CHECKLIST.md
   ```

5. Do the **[manual]** rows by hand on the installed packages.

**Disk:** builds are lean, and each build tree is deleted when its stages finish. Plan for roughly 30 GB free for a CPU pass and under 10 GB for the GPU pass. Both are estimates; `logs/disk.tsv` records the real numbers.

### The GPU pass (`--mode gpu`)

Only the checks a GPU can change. Everything else renders on the CPU and gives the same answer with or without a GPU, so the CPU pass or CI already covered it.

- Device class: real hardware, not a software renderer.
- The Vulkan compositor parity suite (17 pixel-exact tests at 128×96).
- The GPU workload (640×400, 24 frames).
- The fixture census.
- The real-window desktop suite.

Every GPU test is small: its largest render target is a few MB, so a 2 GB GPU is ample. On a laptop with two GPUs, the framework picks the discrete one. Choose explicitly with `VIEWW_VK_DEVICE=<part of the name>`, e.g. `VIEWW_VK_DEVICE=intel`. `vulkaninfo --summary` lists the names. Use whichever GPU has a working Vulkan driver; the Intel HD 620 on Mesa does.

**Verdicts**

- **PASS**: verified, with evidence.
- **FAIL**: a known defect. P0 and P1 items block the release.
- **N/A**: not applicable, with a reason.
- **WAIVED**: an accepted risk, with owner, rationale and issue.

**Release policy:** the beta ships when every P0 below is closed, and every row in the Linux, Windows and macOS columns has a verdict with evidence.

### What "CPU" and "GPU" mean for this product

These are facts about the current code, and they decide what each column can prove.

| Layer | Linux | Windows | macOS |
|---|---|---|---|
| **Pixels users see** | CPU renderer (`vieww_paint::native`) | CPU renderer | CPU renderer |
| **How pixels reach the window** | Vulkan swapchain | Vulkan swapchain | Vulkan through **MoltenVK** |
| **Runtime needed to open any window** | Vulkan loader + driver (Mesa/NVIDIA/AMD) | Vulkan runtime (ships with GPU drivers) | MoltenVK. **Not bundled today (B1).** |
| **GPU compositor** (`vieww-gpu` + Vulkan executor) | Headless only, parity-tested | Headless only | Headless via MoltenVK |
| **D3D12 / Metal executors** | — | **Not implemented**: BUILD-ONLY, not claimed | **Not implemented**: BUILD-ONLY, not claimed |

So "**GPU testing**" means two things:

- Presentation works on the real driver.
- The headless GPU compositor matches the CPU renderer on real hardware.

"**CPU testing**" means the product still works and stays within budget on a weak machine. A machine with no Vulkan driver at all cannot open Studio. That is a documented limitation (B6), not a pass.

Software Vulkan (lavapipe, llvmpipe, SwiftShader) proves correctness only. `--mode gpu` fails on it.

---

## Gate 0: Release identity and repository integrity

| ID | Check | How | Result | Evidence |
|---|---|---|---|---|
| G0.1 | Workspace version is the intended beta version, e.g. `0.1.0-beta.1` | [auto] records the version; a person confirms | 📝 RECORDED (0.1.0) | `gate-windows-cpu/host.txt` |
| G0.2 | `Cargo.lock` is current | [auto] `cargo metadata --locked` | ✅ PASS | `gate-windows-cpu/logs/G0.2.txt` |
| G0.3 | `rustc` matches `rust-toolchain.toml` (1.98.1) on every machine | [auto] | ✅ PASS | `gate-macos-gpu/host.txt`<br>`gate-windows-cpu/host.txt` |
| G0.4 | No `.orig`, `.rej` or `.bak` files, nested archives, stale evidence, generated output or local paths | [auto] `ci/vieww clean` | ✅ PASS | `gate-windows-cpu/logs/G0.4.txt` |
| G0.5 | Git working tree is clean and the tag points at the certified commit | [auto] plus a person checks the tag | ✅ PASS | `gate-windows-cpu/logs/G0.5.txt` |
| G0.6 | `LICENSE` present and correct | [auto] present; [manual] correct | ✅ PASS | `gate-windows-cpu/logs/G0.6.txt` |
| G0.7 | No private keys, tokens or credentials | [auto] pattern scan | ✅ PASS | `gate-windows-cpu/logs/G0.7.txt` |
| G0.8 | `cargo deny check all` (licences, advisories, bans, sources) | [auto]. Fails if cargo-deny is missing. | ❌ FAIL (exit=1) | `gate-windows-cpu/logs/G0.8.txt` |
| G0.9 | `README.md` describes the beta and its supported platforms accurately | [manual] | ☐ |  |
| G0.10 | Known limitations are documented (release notes template, Known limitations section) | [manual] | ☐ |  |
| G0.11 | `CHANGELOG.md` or release notes are finalized. **Neither exists yet (B4).** | [manual] | ☐ |  |
| G0.12 | Every run in this checklist used the same source digest (`cert/meta/source.txt`) | [auto] `ci/vieww checklist` across all runs | ❌ FAIL (2 different source digests) | `gate-linux-export/cert/meta/source.txt`<br>`gate-macos-gpu/cert/meta/source.txt`<br>`gate-windows-cpu/cert/meta/source.txt` |

## Gate 1: Framework certification

`ci/vieww gate` covers every [auto] row below.

For a single-row rerun:

- `ci/vieww checks`
- `ci/vieww platform <os>`
- `ci/vieww certify` (Windows: `pwsh ci/certify/certify-windows.ps1`)

`checks` runs every stage and lists every failure at the end.

### 1.1 Build and test matrix

Columns: Linux · Windows · macOS

| ID | Check | Linux | Windows | macOS |
|---|---|:-:|:-:|:-:|
| G1.1 | `ci/vieww checks`: fmt, clippy `-D warnings` and docs `-D warnings`, all with `--features vieww-paint/native,vieww-hal/vulkan`; check `--all-targets`; MSRV 1.89; deny; workspace tests; fixtures; hot reload; packaging smoke | ☐ | ❌ FAIL (exit=1) | ☐ |
| G1.2 | `ci/vieww platform <os>`: native backends build for this OS | ☐ | ✅ PASS | ☐ |
| G1.3 | `ci/vieww certify`: overall verdict `FAILED=0`. The GPU run should also show `COMPLETE=true`. | ☐ | ❌ FAIL (exit=1) | ❌ FAIL (exit=1) |

### 1.2 Rendering: CPU and GPU

Columns: Linux CPU · Linux GPU · Windows CPU · Windows GPU · macOS CPU · macOS GPU

| ID | Check | L-CPU | L-GPU | W-CPU | W-GPU | M-CPU | M-GPU |
|---|---|:-:|:-:|:-:|:-:|:-:|:-:|
| G1.4 | GPU device class: real hardware | N/A | ☐ | N/A | ☐ | N/A | ✅ PASS |
| G1.5 | Vulkan compositor pixel parity (17 tests, max channel difference 1) | N/A | ☐ | N/A | ☐ | N/A | ❌ FAIL (exit=101) |
| G1.6 | GPU census: 23/23 fixtures plan complete, 0 flat-region mismatches | N/A | ☐ | N/A | ☐ | N/A | ✅ PASS |
| G1.7 | CPU renderer: premium UI (0 overflows) and fixtures | ☐ | N/A (CPU work) | ✅ PASS | N/A (CPU work) | ☐ | N/A (CPU work) |
| G1.8 | Animation stress p95 ≤ 16.6 ms **on release-class hardware** (B7). Hosted CI runners are shared, so treat their timings as indicative. | ☐ | N/A (CPU work) | ✅ PASS | N/A (CPU work) | ☐ | N/A (CPU work) |
| G1.9 | Vieww Standard: all 12 clauses measured, 0 steady allocations, 0 unsupported GPU commands | ☐ | N/A (CPU work) | ✅ PASS | N/A (CPU work) | ☐ | N/A (CPU work) |
| G1.10 | Desktop suite: real windows open, first frame is not blank, no panic | ☐ | ☐ | ⏭️ SKIPPED | ☐ | ☐ | ⏭️ SKIPPED |
| G1.11 | D3D12 backend | N/A | N/A | N/A | N/A (BUILD-ONLY) | N/A | N/A |
| G1.12 | Metal backend | N/A | N/A | N/A | N/A | N/A | N/A (BUILD-ONLY) |
| G1.13 | Cross-machine shots: pixels byte-identical to another OS's `shots/`. Run `ci/vieww shots --against gate-windows/shots` (and the macOS one) on Linux. | ☐ | N/A (CPU pixels) | ☐ | N/A (CPU pixels) | ☐ | N/A (CPU pixels) |
| G1.14 | A machine **without** a Vulkan driver shows a clear error, not a crash or a blank window | ☐ | N/A | ☐ | N/A | ☐ | N/A |

## Gate 2: Vieww Studio

| ID | Check | Linux | Windows | macOS |
|---|---|:-:|:-:|:-:|
| G2.1 | [auto] `ci/vieww studio` passes in full (not `--quick`): `release_check`, `tour`, `walkthrough` | ☐ | ✅ PASS | ☐ |
| G2.2 | [manual] Gallery `studio/index.html` reviewed: light and dark, normal and small window. No clipped widgets, missing glyphs, overlaps, stray lines or stale layers. Icons aligned. Hover, focus and pressed states intentional. Empty, error and loading states intentional. | ☐ | ☐ | ☐ |
| G2.3 | [auto with `gate --hidpi`] desktop suite on a HiDPI display (N/A if none) | ☐ | ☐ | ☐ |
| G2.4 | [auto with `gate --multi-monitor`] desktop suite across two displays (N/A if none) | ☐ | ☐ | ☐ |
| G2.5 | [manual] Window: move, resize, minimize, restore, close. Dialogs and child windows behave. Exits with no hang. | ☐ | ☐ | ☐ |
| G2.6 | [manual] OS conventions: ⌘ on macOS and Ctrl elsewhere. Native clipboard round-trip. File picker. Data dir: Linux `$XDG_DATA_HOME` or `~/.local/share`; Windows `%APPDATA%`; macOS `~/Library/Application Support`. | ☐ | ☐ | ☐ |

### 2.1 Studio's export route: desktop, Windows, Android, iOS

This is what a user's **Export** button runs, not the framework's own examples. `ci/vieww gate` runs `ci/certify/export-suite.sh`, which:

1. Scaffolds a Rust project and a Say project exactly as New Project does.
2. Compiles both for every target.
3. Runs Studio's own export plans and checks each produced its file.

The projects are built **outside the repository**, like a user's project, so this repo's `.cargo/config.toml` can't affect them. A missing toolchain is recorded as SKIPPED with the install command Studio would show. The hosted CI jobs install everything needed.

**Toolchains each export needs**

| Export | Needs | Hosted CI job |
|---|---|---|
| Desktop binary | cargo | all |
| Windows `.exe` | Windows: nothing extra. Linux/macOS: MinGW-w64 + `rustup target add x86_64-pc-windows-gnu` | windows-cpu (native), linux-export (cross) |
| Android `.apk` | Android SDK (`ANDROID_HOME`), NDK (`ANDROID_NDK_HOME`), JDK 17, Gradle 8.7+, `cargo install cargo-ndk`, `rustup target add aarch64-linux-android` | linux-export, windows-cpu, macos-cpu |
| iOS simulator `.app` | macOS, Xcode, `rustup target add aarch64-apple-ios-sim` | macos-cpu |
| iOS device `.ipa` | The above, plus an Apple signing identity | manual (G2.13) |

A scaffolded project pins `channel = "stable"`, so on your own machine add those targets for `stable` as well, e.g. `rustup target add --toolchain stable aarch64-linux-android`.

| ID | Check | Linux | Windows | macOS |
|---|---|:-:|:-:|:-:|
| G2.7 | [auto] Scaffolded Rust and Say projects compile for desktop, Android and Windows, plus iOS on macOS (`cargo check --target`) | ✅ PASS | ⏭️ SKIPPED | ☐ |
| G2.8 | [auto] Export → desktop binary is produced | ✅ PASS | ✅ PASS | ☐ |
| G2.9 | [auto] Export → Windows `.exe` is produced (native on Windows, MinGW cross elsewhere) | ✅ PASS | ✅ PASS | ☐ |
| G2.10 | [auto] Export → Android `.apk` is produced (cargo-ndk + Gradle) | ✅ PASS | ✅ PASS | ☐ |
| G2.11 | [auto] Export → iOS simulator `.app` is produced | N/A | N/A | ☐ |
| G2.12 | [manual] The exported `.apk` installs and launches on an arm64 phone (developer mode), and the `.app` launches in the iOS simulator (`xcrun simctl install booted …`) | ☐ | ☐ | ☐ |
| G2.13 | [manual] Signed iOS `.ipa` from a machine with an Apple developer identity (see B3) | N/A | N/A | ☐ |
| G2.14 | [manual] The same exports from an **installed** Studio, not a checkout (see B16) | ☐ | ☐ | ☐ |

## Gate 3: Packaged build and install

| ID | Check | Linux | Windows | macOS |
|---|---|:-:|:-:|:-:|
| G3.1 | [auto] `ci/vieww artifacts`: installers build, and the bundle compiles a guest against its own SDK | ☐ | ✅ PASS | ☐ |
| G3.2 | [manual] Clean machine (VM or fresh user with no checkout and no Rust): install, launch, launcher or Start-menu entry, icon | ☐ | ☐ | ☐ |
| G3.3 | [manual] Uninstall removes the app and **keeps user projects**. Reinstall or upgrade over the previous beta works. | ☐ | ☐ | ☐ |
| G3.4 | [manual] No missing runtime: Linux Vulkan loader; Windows DLLs and Vulkan runtime; macOS **MoltenVK (B1)** | ☐ | ☐ | ☐ |

**Artifacts `packaging/package.sh --installers` produces today**

| OS | Artifacts | Build tools |
|---|---|---|
| Linux | `viewwstudio-linux-x86_64.deb`, `.AppImage`, `.tar.gz` | `dpkg-deb`; `APPIMAGETOOL` must be set |
| Windows | `viewwstudio-windows-x86_64.msi`, `.zip` | WiX (`dotnet tool install --global wix`) |
| macOS | `viewwstudio-macos-<arch>.dmg`, one per architecture | `hdiutil`. **No macOS archive exists**, unlike the draft's assumption. |

Linux and Windows file names say `x86_64` whatever the host. Do not publish ARM64 builds under those names (B8).

## Gate 4: Packaged runtime smoke test

Run the **installed** app. Columns: Linux · Windows · macOS

| ID | Check | L | W | M |
|---|---|:-:|:-:|:-:|
| G4.1 | Launch from installed location; startup; main window renders | ☐ | ☐ | ☐ |
| G4.2 | Create or open a workspace, edit, save, reopen | ☐ | ☐ | ☐ |
| G4.3 | **Preview/guest build using the installed SDK bundle** (not the checkout) | ☐ | ☐ | ☐ |
| G4.4 | Export sheet from the installed app: desktop, and Android where its toolchain is installed (G2.14) | ☐ | ☐ | ☐ |
| G4.5 | Clipboard, file picker, theme switch, resize and DPI | ☐ | ☐ | ☐ |
| G4.6 | Quit and relaunch: session and settings restored | ☐ | ☐ | ☐ |

## Gate 5: Upgrade, persistence and failure recovery

| ID | Check | L | W | M |
|---|---|:-:|:-:|:-:|
| G5.1 | Previous beta's workspace and settings open after upgrade (N/A for the first beta) | ☐ | ☐ | ☐ |
| G5.2 | Unsaved-changes warning is correct | ☐ | ☐ | ☐ |
| G5.3 | A failed guest build is reported clearly; Studio stays usable; the next build succeeds | ☐ | ☐ | ☐ |
| G5.4 | Restart after a failure needs no data deletion | ☐ | ☐ | ☐ |

## Gate 6: Performance and stability

Record **release-hardware** numbers separately from headless results. The measured suites land in `cert/quality/metrics.txt`.

| ID | Check | L | W | M |
|---|---|:-:|:-:|:-:|
| G6.1 | Startup time (cold and warm) recorded | ☐ | ☐ | ☐ |
| G6.2 | Idle CPU and steady-state memory recorded | ☐ | ☐ | ☐ |
| G6.3 | Scroll and animation feel smooth on the weakest supported machine (the CPU-mode machine) | ☐ | ☐ | ☐ |
| G6.4 | 30 minutes of open, edit and rebuild cycles: no growth or degradation | ☐ | ☐ | ☐ |
| G6.5 | Large file (10k+ lines) editing is responsive | ☐ | ☐ | ☐ |

## Gate 7: Accessibility, input and text

| ID | Check | L | W | M |
|---|---|:-:|:-:|:-:|
| G7.1 | Keyboard-only navigation of primary workflows; focus visible | ☐ | ☐ | ☐ |
| G7.2 | Selection, cut, copy, paste, undo, redo, find and replace | ☐ | ☐ | ☐ |
| G7.3 | IME entry (e.g. Japanese, Chinese) | ☐ | ☐ | ☐ |
| G7.4 | Screen reader exposes the main controls (Orca, Narrator, VoiceOver) | ☐ | ☐ | ☐ |
| G7.5 | Unicode, long lines, wrapping and mixed sizes render without layout corruption | ☐ | ☐ | ☐ |

## Gate 8: Supply chain and artifact integrity

| ID | Check | Result |
|---|---|:-:|
| G8.1 | [auto] `SHA256SUMS` generated for every artifact on each OS | ✅ PASS |
| G8.2 | [auto] `MANIFEST.txt` records version, commit, toolchain, host and signing state | ✅ PASS |
| G8.3 | [manual] Merge the three OS files with `ci/vieww sums linux/ windows/ macos/`, then publish as `SHA256SUMS`. The download page links that exact name. | ☐ |
| G8.4 | [auto] `ci/vieww checklist`: all artifacts built from the certified commit (compare `git_rev` in the three manifests) | ✅ PASS |
| G8.5 | [manual] Release archive contents reviewed (`tar tzf`, `unzip -l`, DMG mounted) | ☐ |
| G8.6 | [manual] Reproducibility documented: **not reproducible today** (timestamps, bundled toolchain) | ☐ |
| G8.7 | Optional: SBOM (`cargo cyclonedx`) and provenance attestation | ✅ PASS |

## Gate 9: Signing and trust

`packaging/package.sh` signs nothing. There are two options:

- Ship an **unsigned developer beta** and say so on the download page and in the release notes. Mark G9.* WAIVED with an owner.
- Close B2 and B3.

| ID | Check | Result |
|---|---|:-:|
| G9.1 | Linux: package signing policy decided; integrity via published `SHA256SUMS` documented | ☐ |
| G9.2 | Windows: Authenticode certificate; `.exe` and `.msi` signed; signature validates on a clean machine; SmartScreen behaviour documented | ☐ |
| G9.3 | macOS: Developer ID signed with Hardened Runtime; notarized; ticket stapled; Gatekeeper launch verified on a clean Mac | ☐ |

## Gate 10: Publishing

| ID | Check | Result |
|---|---|:-:|
| G10.1 | Release notes written from `docs/release/RELEASE-NOTES-TEMPLATE.md`: supported OS and arch, install steps, known limitations, signing state | ☐ |
| G10.2 | Tag created from the certified commit; release draft created | ☐ |
| G10.3 | `packaging/site/index.html` `__REPO__` resolved; every artifact name matches the page | ☐ |
| G10.4 | Assets and checksums uploaded and reviewed before publishing | ☐ |
| G10.5 | After publishing: download, verify checksum, install and launch on one clean machine per OS | ☐ |

---

## Known blockers (pre-filled from the repository review)

| ID | Sev | Description | Fix | Status |
|---|---|---|---|---|
| B1 | **P0** | **MoltenVK is not bundled in the macOS `.app`.** Without the Vulkan SDK installed, Studio cannot open a window on a user's Mac. The instance and device portability flags needed for MoltenVK were added in this pass, but have **not been run on a Mac yet**. | Copy `libMoltenVK.dylib` into `Contents/Frameworks` and `MoltenVK_icd.json` into `Contents/Resources/vulkan/icd.d`. `vieww_hal::vulkan::load_entry` now looks there first (`Contents/Frameworks/libvulkan.1.dylib`, then `libMoltenVK.dylib`), then in `$VULKAN_SDK` and Homebrew. The remaining work is copying those files in `package.sh`. Verify with G3.2 and G3.4 on a clean Mac. | Open |
| B2 | P0 for public, P2 for dev preview | Windows artifacts are unsigned (SmartScreen warning) | Authenticode certificate plus a `signtool` step, or WAIVE with disclosure | Open |
| B3 | P0 for public, P2 for dev preview | macOS artifacts are neither signed nor notarized. Gatekeeper blocks the first launch. | Developer ID, Hardened Runtime, `notarytool`, staple, or WAIVE with disclosure | Open |
| B4 | P1 | No `CHANGELOG.md` and no release notes | Fill in `RELEASE-NOTES-TEMPLATE.md` | Open |
| B5 | P1 | Version is `0.1.0`, not a beta pre-release version | Set `[workspace.package] version` and re-lock | Open |
| B6 | P1 | A Vulkan runtime is required on every OS; machines or VMs without one cannot open Studio | Document it in the release notes (G1.14). A CPU-only presentation fallback would be later work. | Open |
| B7 | P1 | `test-animation-stress` misses its 16.6 ms budget. p95 was 24 ms on a 2-core container; on the first real run (Linux, i5-7200U, 2017 laptop) it was **35 ms**, with 72 of 72 frames over budget. | Decide the minimum supported CPU and publish it, or optimise the 200-tile animation path. Re-measure G1.8 on that minimum machine. | Open |
| B8 | P2 | Linux and Windows artifact names hard-code `x86_64` | Use the host arch in `package.sh`, or build x86_64 only | Open |
| B9 | P2 | No hosted CI | 4 · Release's `gate` job runs the Windows and macOS legs | Fixed |
| B10 | P2 | GPU compositor: geometry edges have no anti-aliasing; not used by the live window | Not user-facing in this beta. Keep it out of the marketing claims. | Accepted |
| B11 | **P0** | **Desktop app segfaulted on real Linux (Wayland, Intel Mesa)** during the desktop suite. Cause: window teardown destroyed the winit window and the Vulkan device while the swapchain and `VkSurfaceKHR` were still alive (Vulkan validation: `VUID-vkDestroyDevice-device-05137`, `VUID-vkDestroyInstance-instance-00629`). Any closing dialog or app exit could crash. | **Fixed** in this tree (`Drop for Gpu` releases the swapchain first). Validation errors are now 0 on X11 and Wayland. Confirm with G1.10 on the same laptop. | Fixed, awaiting re-run |
| B12 | P1 | Vieww Standard startup took 52.7 ms against a 33.3 ms budget on the i5-7200U. The same run measured the **system font scan at 46 s**. Every window runs that scan synchronously before its first frame (`use_system_fonts`), so Studio may take tens of seconds to open on slower disks. | Measure Studio launch time (G6.1) on that laptop. If it's slow, move the scan off the first frame or cache it. | Open |
| B13 | P2 | Layout overflow warnings while Studio runs: `RenderRow` overflowed by 9 px (release_check) and by up to 73 px (walkthrough); `RenderColumn` overflowed by 41 px in the desktop demo. | Review in G2.2; fix or accept | Open |
| B14 | P2 | On a pure Wayland session with no XWayland, the clipboard does not work: `arboard` is built without Wayland data-control. | Document it, or enable `arboard`'s `wayland-data-control` feature and test on GNOME and KDE | Open |
| B15 | P1 | **No real Windows or Mac in the test plan.** Hosted CI runners have no GPU and no Vulkan driver, so Studio cannot open a window there. Automated builds, tests and installers are covered, but "the installed app opens and works" (G1.10, G3.2–G3.4, G4) is not, on either OS. | Borrow one Windows PC (any GPU with a current driver) and one Mac for an hour each: install the CI-built installer and do G3.2 + G4. Run `ci/vieww gate --mode gpu` there if Rust is installed. Otherwise WAIVE for a Linux-first developer preview and say so in the release notes. | Open |
| B16 | **P0 for exports** | **A project created by an installed Studio cannot be built.** New Project writes `vieww = { path = <checkout> }` only when the Studio binary finds the source checkout it was compiled from (`scaffold::checkout_root`, a compile-time path). On a user's machine that path doesn't exist, so the project gets `vieww = "0.0.1"`. No such crate is on crates.io, and the workspace version is 0.1.0. Preview still works (it uses the bundled SDK), but `cargo build`, Export and every mobile build fail with a dependency resolution error. Invisible on a developer machine, where the checkout exists. | Publish the vieww crates at the workspace version and scaffold that version, or ship the crate sources in the SDK bundle and scaffold a path to them. Verify with G2.14. | Open |
| B17 | P1 | **Android templates did not compile.** The Say template called `run_android(mount, android)` with its arguments swapped, and both templates called `log::error!` without depending on `log`. Hidden because those lines are `#[cfg(target_os = "android")]`, which no desktop build compiles. | **Fixed** in this tree, with a regression test (`the_mobile_entry_points_match_the_platform_api`) and a real Android compile in G2.7. Confirm on CI. | Fixed, awaiting CI |
| B18 | P1 | **iOS simulator export could not work.** It demanded a signing identity (simulator builds don't need one), and the `.app` stayed in Xcode's DerivedData, so the export folder never got the file. | **Fixed**: identity only required for `.ipa`; `xcodebuild` writes into the export folder. Confirm with G2.11 on macOS CI. | Fixed, awaiting CI |
| B19 | P2 | Android export builds `arm64-v8a` only, so it won't install on an x86_64 emulator on an Intel/AMD PC. | Document, or add `x86_64` to the `cargo ndk -t` list and `abiFilters` | Open |
| B20 | P2 | The scaffold pins `channel = "stable"`, but Studio's Toolchains view checks the targets of Studio's own toolchain (1.98.1 here). A user can see "ready" and still have the export fail with a missing target for `stable`. | Pin the scaffold to the Studio's exact version, or check targets inside the project directory | Open |
| B21 | P1 | Vulkan compositor diverges on NVIDIA (Tesla T4, Linux): 10/17 parity tests fail — every test that runs a post pass (layers, blur, blend, shadow, mask); plain draws, gradients, images and strokes pass; a steady frame renders differently the second time; workload parity 31%, census flat-region mismatch. lavapipe passes 17/17 with 0 core validation errors. Not user-facing today (Studio presents CPU pixels, B10), but blocks G1.5/G1.6. | Shader image loads are now bounds-checked (naga `ReadZeroSkipWrite`) to remove one class of driver-dependent UB; `certify` re-runs a failing suite under the Khronos validation layer (`gpu/vulkan-validation.txt`). Re-run `ci/vieww gate --mode gpu` on NVIDIA with `vulkan-validationlayers` installed and fix what it names | Open |

---

## Platform evidence records

Paste `host.txt` from each gate run.

| Field | Linux | Windows | macOS |
|---|---|---|---|
| Machine / OS version | runnervm5g69j · Ubuntu 26.04.1 LTS | runnervm8z2it · Microsoft Windows [Version 10.0.26100.34034] | sjc20-bb712-617d20ca-4336-47da-8db7-f3402b76573c-7E3E7AA6DF43.local · macOS 26.7.3 |
| Arch / CPU | x86_64 · AMD EPYC 9V74 80-Core Processor | x86_64 · Intel(R) Xeon(R) 6973P-C | arm64 · Apple M1 (Virtual) |
| GPU / driver / Vulkan device | not found (vulkaninfo missing) | Microsoft Hyper-V Video (driver 10.0.26100.1150) | Apple Paravirtual device · 1.4.2 |
| Display server |  | N/A | N/A |
| Rust / Cargo | rustc 1.98.1 (48a229cea 2026-09-01) · cargo 1.98.1 (797e8a9bc 2026-08-05) | rustc 1.98.1 (48a229cea 2026-09-01) · cargo 1.98.1 (797e8a9bc 2026-08-05) | rustc 1.98.1 (48a229cea 2026-09-01) · cargo 1.98.1 (797e8a9bc 2026-08-05) |
| Commit / source digest | bc70cb159f2c7a70f63b9e9c68e403691473897d | bc70cb159f2c7a70f63b9e9c68e403691473897d · git-tree:f98359c | bc70cb159f2c7a70f63b9e9c68e403691473897d · git-tree:f98359c |
| Gate folders (gpu, cpu) | `gate-linux-export` | `gate-windows-cpu` | `gate-macos-gpu` |
| Artifacts + SHA256SUMS |  | viewwstudio-windows-x86_64-symbols.tar.gz, viewwstudio-windows-x86_64.zip, viewwstudio-windows-x86_64.msi, viewwstudio.cdx.json |  |
| Signing status |  | UNSIGNED: viewwstudio-windows-x86_64.msi |  |
| Known deviations |  |  |  |
| **Verdict** | cpu: auto ❌ 1 failed | cpu: auto ❌ 6 failed | gpu: auto ❌ 3 failed |

## Final release decision

| Gate | Status | Owner | Evidence |
|---|---|---|---|
| 0 Repository / identity | ❌ 2 failed |  |  |
| 1 Framework (CPU + GPU) | ❌ 4 failed |  |  |
| 2 Studio | 🟡 30 open |  |  |
| 3–4 Packaged install / runtime | 🟡 29 open |  |  |
| 5 Upgrade / recovery | 🟡 12 open |  |  |
| 6 Performance | 🟡 15 open |  |  |
| 7 Accessibility / input | 🟡 15 open |  |  |
| 8 Supply chain | 🟡 3 open |  |  |
| 9 Signing / trust | 🟡 3 open |  |  |
| 10 Publishing | 🟡 5 open |  |  |
| Blockers B1–B21 closed or waived | ☐ | | |

**BETA RELEASE: NOT APPROVED — 6 automated cell(s) failed**

Approved by: ______ Date: ______ Certified commit: ______

---

## Appendix: automated results per run

### `gate-linux-export` (linux-cpu)

| Row | Check | Verdict | Evidence |
|---|---|---|---|
| PRE.1 | at least 15 GB free for target/ | PASS(98 GB free) | `host.txt` |
| G2.7 | scaffolded Rust + Say projects compile for every target | PASS | `export/results.txt` |
| G2.8 | Studio export: desktop binary | PASS | `export/results.txt` |
| G2.9 | Studio export: Windows .exe | PASS | `export/results.txt` |
| G2.10 | Studio export: Android .apk (cargo-ndk + Gradle) | PASS | `export/results.txt` |
| G2.11 | Studio export: iOS simulator .app | N/A(macOS only — Apple's toolchain) |  |
| G0.12 | same source digest in every run | FAIL(2 different source digests) | `cert/meta/source.txt` |

### `gate-macos-gpu` (macos-gpu)

| Row | Check | Verdict | Evidence |
|---|---|---|---|
| PRE.1 | at least 10 GB free for target/ | PASS(100 GB free) | `host.txt` |
| G0.3 | rustc matches rust-toolchain.toml (1.98.1) | PASS | `host.txt` |
| G1.3 | certification (gpu) | FAIL(exit=1) | `logs/G1.3.txt` |
| G1.4 | GPU device class | PASS(virtual GPU: Apple Paravirtual device; pixels are evidence, timings are not) | `cert/quality/stages.txt` |
| G1.5 | Vulkan compositor pixel parity (17 tests) | FAIL(exit=101) | `cert/quality/stages.txt` |
| G1.6 | GPU census: every fixture plans complete | PASS | `cert/quality/stages.txt` |
| G1.10 | desktop suite (real windows) | SKIPPED(VIEWW_CERT_NO_DESKTOP=1) | `cert/quality/stages.txt` |
| G1.11 | D3D12 backend | N/A(BUILD-ONLY: no ScenePlan executor; not claimed) |  |
| G1.12 | Metal backend | N/A(BUILD-ONLY: no ScenePlan executor; not claimed) |  |
| G0.12 | same source digest in every run | FAIL(2 different source digests) | `cert/meta/source.txt` |

### `gate-windows-cpu` (windows-cpu)

| Row | Check | Verdict | Evidence |
|---|---|---|---|
| PRE.1 | at least 30 GB free for target/ | PASS(218 GB free) | `host.txt` |
| G0.1 | workspace version | RECORDED(0.1.0) — confirm it is the beta version | `host.txt` |
| G0.2 | Cargo.lock is current (--locked) | PASS | `logs/G0.2.txt` |
| G0.3 | rustc matches rust-toolchain.toml (1.98.1) | PASS | `host.txt` |
| G0.4 | release-clean (no patch leftovers, stale evidence, local paths) | PASS | `logs/G0.4.txt` |
| G0.5 | git working tree clean | PASS | `logs/G0.5.txt` |
| G0.6 | LICENSE present | PASS | `logs/G0.6.txt` |
| G0.7 | no private keys or credentials in the tree | PASS | `logs/G0.7.txt` |
| G0.8 | cargo deny check all | FAIL(exit=1) | `logs/G0.8.txt` |
| G1.1 | ci/vieww checks (fmt, clippy, check, docs, MSRV, tests, fixtures, packaging) | FAIL(exit=1) | `logs/G1.1.txt` |
| G1.2 | ci/vieww platform windows | PASS | `logs/G1.2.txt` |
| G1.3 | certification (cpu) | FAIL(exit=1) | `logs/G1.3.txt` |
| G1.4 | GPU device class | SKIPPED(CPU-only run requested) | `cert/quality/stages.txt` |
| G1.5 | Vulkan compositor pixel parity (17 tests) | SKIPPED(CPU-only run requested) | `cert/quality/stages.txt` |
| G1.6 | GPU census: every fixture plans complete | NOT RUN | `cert/quality/stages.txt` |
| G1.7 | CPU renderer: premium UI, fixtures | PASS | `cert/quality/stages.txt` |
| G1.8 | animation stress p95 within budget | PASS | `cert/quality/stages.txt` |
| G1.9 | Vieww Standard (12 clauses, measured) | PASS | `cert/quality/stages.txt` |
| G1.10 | desktop suite (real windows) | SKIPPED(VIEWW_CERT_NO_DESKTOP=1) | `cert/quality/stages.txt` |
| G1.11 | D3D12 backend | N/A(BUILD-ONLY: no ScenePlan executor; not claimed) |  |
| G1.12 | Metal backend | N/A(BUILD-ONLY: no ScenePlan executor; not claimed) |  |
| G1.13x | feature screenshots captured | PASS | `logs/G1.13x.txt` |
| G2.1 | Studio release_check + tour + walkthrough (full, not --quick) | PASS | `logs/G2.1.txt` |
| G2.7 | scaffolded Rust + Say projects compile for every target | SKIPPED(compile/windows-rust: rustup target add x86_64-pc-windows-gnu (for this project's toolchain);compile/windows-say: rustup target add x86_64-pc-windows-gnu (for this project's toolchain)) | `export/results.txt` |
| G2.8 | Studio export: desktop binary | PASS | `export/results.txt` |
| G2.9 | Studio export: Windows .exe | PASS | `export/results.txt` |
| G2.10 | Studio export: Android .apk (cargo-ndk + Gradle) | PASS | `export/results.txt` |
| G2.11 | Studio export: iOS simulator .app | N/A(macOS only — Apple's toolchain) |  |
| G3.0 | PGO profile trained for this host (gallery byte-identical) | FAIL(exit=101) | `logs/G3.0.txt` |
| G8.8 | release binaries built with the trained profile | FAIL(pixel check or training) | `logs/G3.0.txt` |
| G3.1 | installers build (package.sh --installers) + bundle compiles a guest | PASS | `logs/G3.1.txt` |
| G8.1 | SHA256SUMS generated for every artifact | PASS | `package/SHA256SUMS` |
| G8.2 | toolchain + source recorded with the artifacts | PASS | `package/MANIFEST.txt` |
| G8.7 | SBOM (CycloneDX) for the shipped binary | PASS | `package/viewwstudio.cdx.json` |
| G0.12 | same source digest in every run | FAIL(2 different source digests) | `cert/meta/source.txt` |
| G8.4 | artifacts from the certified commit | PASS | `package/MANIFEST.txt` |

## Failures, with logs

### `gate-linux-export`

No failed rows.

### `gate-macos-gpu`

#### ❌ G1.3 — certification (gpu)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.3.txt</summary>

```text
FAILED: gpu/vulkan-suite (see target/release-gate/macos-gpu/cert/gpu/vulkan-suite.txt)

    FAILED: gpu/workload (see target/release-gate/macos-gpu/cert/gpu/workload.txt)

FAILED=1
```

</details>

<details><summary>end of logs/G1.3.txt</summary>

```text
… 8 earlier lines omitted
    FAILED: gpu/workload (see target/release-gate/macos-gpu/cert/gpu/workload.txt)
>>> cargo run --release -p fixtures -- target/release-gate/macos-gpu/cert/gpu/census-out --census --receipt target/release-gate/macos-gpu/cert/gpu/census-out/receipt.json --shadow target/release-gate/macos-gpu/cert/gpu/census-out/shadow.jsonl
    skipped: desktop/suite — VIEWW_CERT_NO_DESKTOP=1
Vieww macos certification
===========================
COMPLETE=false (skipped stages: 1)
FAILED=1
git_rev=bc70cb159f2c7a70f63b9e9c68e403691473897d
git_dirty=0
source_digest=git-tree:f98359c213f24fa014fde0f3dd15789584bafb0f

gpu/hal-build                PASS
gpu/metal-build              PASS
gpu/metal-backend            BUILD-ONLY(metal does not execute a ScenePlan yet; not certified)
gpu/adapter                  PASS
gpu/device-class             PASS(virtual GPU: Apple Paravirtual device; pixels are evidence, timings are not)
gpu/vulkan-suite             FAIL(exit=101)
gpu/vulkan-validation        INFO(validation layer not installed: apt install vulkan-validationlayers)
gpu/workload                 FAIL(exit=1)
gpu/census                   PASS
desktop/suite                SKIPPED(VIEWW_CERT_NO_DESKTOP=1)
gate/gpu-unsupported-zero    PASS
gate/census-all-complete     PASS
gate/census-no-flat-region-mismatch PASS
exit=1
```

</details>

- certification stage **gpu/vulkan-suite**: `FAIL(exit=101)`

<details><summary>errors in cert/gpu/vulkan-suite.txt</summary>

```text
test gpu_time_is_split_by_the_kind_of_work_that_spent_it ... FAILED

failures:

---- gpu_time_is_split_by_the_kind_of_work_that_spent_it stdout ----

thread 'gpu_time_is_split_by_the_kind_of_work_that_spent_it' (42332) panicked at crates/vieww-hal/tests/vulkan_damage.rs:585:5:
GpuPassTimes { draw: 0ns, layers: 0ns, filters: 0ns, shadows: 0ns, blit: 0ns }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.37s

error: test failed, to rerun pass `-p vieww-hal --test vulkan_damage`
exit=101
seconds=137
```

</details>

<details><summary>end of cert/gpu/vulkan-suite.txt</summary>

```text
… 66 earlier lines omitted
test a_blur_inside_a_blur_matches_a_full_redraw_under_partial_damage ... ok
test a_damaged_frame_is_the_full_frame_through_blurs_shadows_and_blends ... ok
test a_new_clear_colour_or_size_redraws_everything ... ok
test a_partially_damaged_backdrop_blur_matches_a_full_redraw ... ok
test gpu_time_is_split_by_the_kind_of_work_that_spent_it ... FAILED
test overlapping_damage_rectangles_draw_each_pixel_once ... ok
test pixels_outside_the_damage_are_last_frames ... ok

failures:

---- gpu_time_is_split_by_the_kind_of_work_that_spent_it stdout ----

thread 'gpu_time_is_split_by_the_kind_of_work_that_spent_it' (42332) panicked at crates/vieww-hal/tests/vulkan_damage.rs:585:5:
GpuPassTimes { draw: 0ns, layers: 0ns, filters: 0ns, shadows: 0ns, blit: 0ns }
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    gpu_time_is_split_by_the_kind_of_work_that_spent_it

test result: FAILED. 8 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.37s

error: test failed, to rerun pass `-p vieww-hal --test vulkan_damage`
exit=101
seconds=137
```

</details>

- certification stage **gpu/workload**: `FAIL(exit=1)`

<details><summary>end of cert/gpu/workload.txt</summary>

```text
>>> cargo run --release -p test-gpu-work -- target/release-gate/macos-gpu/cert/gpu/workload
    Finished `release` profile [optimized] target(s) in 36.10s
     Running `target/release/test-gpu-work target/release-gate/macos-gpu/cert/gpu/workload`
adapter.name=Apple Paravirtual device
adapter.type=INTEGRATED_GPU
adapter.backend=vulkan
frames=24
changed_from_first=24
mean_triangles=42.000
mean_draw_calls=11.000
mean_offscreen_steps=5.000
gpu_render_mean_ms=31.467
gpu_render_worst_ms=291.397
parity_tolerance=8
parity_worst_fraction=0.02155
parity_worst_channel_diff=211
unsupported_gpu_commands=0
gif=target/release-gate/macos-gpu/cert/gpu/workload/gpu-scene.gif
Error: "GPU/CPU parity: 2.16% of a frame differs by more than 8"
exit=1
seconds=40
```

</details>

#### ❌ G1.5 — Vulkan compositor pixel parity (17 tests)

`FAIL(exit=101)`

### `gate-windows-cpu`

#### ❌ G0.8 — cargo deny check all

`FAIL(exit=1)`

<details><summary>errors in logs/G0.8.txt</summary>

```text
warning[duplicate]: found 2 duplicate entries for crate 'bitflags'
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:52:1
52 │ ╭ bitflags 1.3.2 registry+https://github.com/rust-lang/crates.io-index
53 │ │ bitflags 2.13.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'font-types'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:217:1
217 │ ╭ font-types 0.11.3 registry+https://github.com/rust-lang/crates.io-index
218 │ │ font-types 0.12.5 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'getrandom'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:232:1
232 │ ╭ getrandom 0.3.4 registry+https://github.com/rust-lang/crates.io-index
233 │ │ getrandom 0.4.3 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'jni'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:246:1
246 │ ╭ jni 0.21.1 registry+https://github.com/rust-lang/crates.io-index
247 │ │ jni 0.22.4 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'jni-sys'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:249:1
249 │ ╭ jni-sys 0.3.1 registry+https://github.com/rust-lang/crates.io-index
250 │ │ jni-sys 0.4.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'linux-raw-sys'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:258:1
258 │ ╭ linux-raw-sys 0.4.15 registry+https://github.com/rust-lang/crates.io-index
259 │ │ linux-raw-sys 0.12.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'miniz_oxide'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:272:1
272 │ ╭ miniz_oxide 0.8.9 registry+https://github.com/rust-lang/crates.io-index
273 │ │ miniz_oxide 0.9.1 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:286:1
286 │ ╭ objc2 0.5.2 registry+https://github.com/rust-lang/crates.io-index
287 │ │ objc2 0.6.4 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2-app-kit'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:288:1
288 │ ╭ objc2-app-kit 0.2.2 registry+https://github.com/rust-lang/crates.io-index
289 │ │ objc2-app-kit 0.3.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'objc2-foundation'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:293:1
293 │ ╭ objc2-foundation 0.2.2 registry+https://github.com/rust-lang/crates.io-index
294 │ │ objc2-foundation 0.3.2 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'read-fonts'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:326:1
326 │ ╭ read-fonts 0.37.0 registry+https://github.com/rust-lang/crates.io-index
327 │ │ read-fonts 0.41.0 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'rustc-hash'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:335:1
335 │ ╭ rustc-hash 1.1.0 registry+https://github.com/rust-lang/crates.io-index
336 │ │ rustc-hash 2.1.3 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'rustix'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:338:1
338 │ ╭ rustix 0.38.44 registry+https://github.com/rust-lang/crates.io-index
339 │ │ rustix 1.1.5 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'skrifa'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:360:1
360 │ ╭ skrifa 0.40.0 registry+https://github.com/rust-lang/crates.io-index
361 │ │ skrifa 0.44.0 registry+https://github.com/rust-lang/crates.io-index


warning[duplicate]: found 2 duplicate entries for crate 'smol_str'
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:366:1
366 │ ╭ smol_str 0.2.2 registry+https://github.com/rust-lang/crates.io-index
367 │ │ smol_str 0.3.6 registry+https://github.com/rust-lang/crates.io-index


… more errors in the full log
```

</details>

<details><summary>end of logs/G0.8.txt</summary>

```text
… 342 earlier lines omitted
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:350:1
    │
350 │ serde_derive 1.0.229 registry+https://github.com/rust-lang/crates.io-index
    │ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ yanked version

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:72:6
   │
72 │     "RUSTSEC-2026-0370",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:73:6
   │
73 │     "RUSTSEC-2026-0371",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

warning[advisory-not-detected]: advisory was not encountered
   ┌─ D:\a\vieww_prod\vieww_prod\vieww_base\deny.toml:74:6
   │
74 │     "RUSTSEC-2026-0372",
   │      ━━━━━━━━━━━━━━━━━ no crate matched advisory criteria

advisories FAILED, bans ok, licenses ok, sources ok
exit=1
```

</details>

#### ❌ G1.1 — ci/vieww checks (fmt, clippy, check, docs, MSRV, tests, fixtures, packaging)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.1.txt</summary>

```text
FAILED: formatting (exit 1)

error: the loop variable `k` is used to index `p`
   --> crates\vieww-mesh\src\geom.rs:460:22
    |
460 |             for k in 0..3 {
    |                      ^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\sculpt.rs:272:13
    |
272 |     source: Option<(Vec<u32>, Vec<[f32; 2]>, Vec<u32>)>,
    |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#type_complexity

error: the loop variable `k` is used to index `weights`
   --> crates\vieww-mesh\src\skin.rs:240:14
    |
240 |     for k in 0..bones.len() {
    |              ^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `s` is only used to index `v`
   --> crates\vieww-mesh\src\skin.rs:280:22
    |
280 |             for s in 1..4 {
    |                      ^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `k` is used to index `acc`
  --> crates\vieww-mesh\src\texpaint.rs:87:38
   |
87 | ...                   for k in 0..4 {
   |                                ^^^^
   |
   = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `t` is used to index `extra`
   --> crates\vieww-mesh\src\texpaint.rs:223:18
    |
223 |         for t in 0..nt {
    |                  ^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: use of `extend` instead of `append` for adding the full range of a second vector
   --> crates\vieww-mesh\src\texpaint.rs:277:17
    |
277 |                 merged.extend(extra[t].drain(..));
    |                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ help: try: `merged.append(&mut extra[t])`
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#extend_with_drain

error: this function has too many arguments (8/7)
   --> crates\vieww-mesh\src\texpaint.rs:316:5
    |
316 | /     pub fn dab(
317 | |         &self,
318 | |         tex: &mut Texture,
319 | |         center: [f32; 3],

error: the loop variable `c` is used to index `count`
   --> crates\vieww-mesh\src\uv.rs:173:18
    |
173 |         for c in 0..nch as usize {
    |                  ^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: the loop variable `t` is only used to index `chart`
   --> crates\vieww-mesh\src\uv.rs:190:26
    |
190 |                 for t in 0..nt {
    |                          ^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#needless_range_loop

error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\uv.rs:221:24
    |
221 |     let mut charts_uv: Vec<(Vec<u32>, Vec<[f64; 2]>, Vec<usize>)> = Vec::with_capacity(nch);
    |                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.98.0/index.html#type_complexity

… more errors in the full log
```

</details>

<details><summary>end of logs/G1.1.txt</summary>

```text
… 1957 earlier lines omitted
--- tests (workspace): its diagnostics ---
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll.lib
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.dll.exp
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\android.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\baseline.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\baseline.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\snapshot.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\snapshot.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\bench.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\bench.pdb
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\render.exe
warning: output filename collision at D:\a\vieww_prod\vieww_prod\vieww_base\target\debug\examples\render.pdb
test cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing ... FAILED
---- cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing stdout ----
thread 'cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing' (2092) panicked at examples\u\crates\u-ml-runtime\src\cohort.rs:211:9:
error: test failed, to rerun pass `-p u-ml-runtime --lib`

5 stage(s) failed:
  - formatting (exit 1)
  - clippy (workspace, all targets, warnings are errors) (exit 101)
  - docs (workspace, broken intra-doc links are errors) (exit 101)
  - licences and advisories (exit 1)
  - tests (workspace) (exit 101)
exit=1
```

</details>

Failed stages in `checks`:

- formatting (exit 1)
- clippy (workspace, all targets, warnings are errors) (exit 101)
- docs (workspace, broken intra-doc links are errors) (exit 101)
- licences and advisories (exit 1)
- tests (workspace) (exit 101)

<details><summary>errors in stage: formatting</summary>

```text
    FAILED: formatting (exit 1)
```

</details>

<details><summary>errors in stage: clippy (workspace, all targets, warnings are errors)</summary>

```text
error: the loop variable `k` is used to index `p`
   --> crates\vieww-mesh\src\geom.rs:460:22
    |
460 |             for k in 0..3 {
error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\sculpt.rs:272:13
    |
272 |     source: Option<(Vec<u32>, Vec<[f32; 2]>, Vec<u32>)>,
error: the loop variable `k` is used to index `weights`
   --> crates\vieww-mesh\src\skin.rs:240:14
    |
240 |     for k in 0..bones.len() {
error: the loop variable `s` is only used to index `v`
   --> crates\vieww-mesh\src\skin.rs:280:22
    |
280 |             for s in 1..4 {
error: the loop variable `k` is used to index `acc`
  --> crates\vieww-mesh\src\texpaint.rs:87:38
   |
87 | ...                   for k in 0..4 {
error: the loop variable `t` is used to index `extra`
   --> crates\vieww-mesh\src\texpaint.rs:223:18
    |
223 |         for t in 0..nt {
error: use of `extend` instead of `append` for adding the full range of a second vector
   --> crates\vieww-mesh\src\texpaint.rs:277:17
    |
277 |                 merged.extend(extra[t].drain(..));
error: this function has too many arguments (8/7)
   --> crates\vieww-mesh\src\texpaint.rs:316:5
    |
316 | /     pub fn dab(
error: the loop variable `c` is used to index `count`
   --> crates\vieww-mesh\src\uv.rs:173:18
    |
173 |         for c in 0..nch as usize {
error: the loop variable `t` is only used to index `chart`
   --> crates\vieww-mesh\src\uv.rs:190:26
    |
190 |                 for t in 0..nt {
error: very complex type used. Consider factoring parts into `type` definitions
   --> crates\vieww-mesh\src\uv.rs:221:24
    |
221 |     let mut charts_uv: Vec<(Vec<u32>, Vec<[f64; 2]>, Vec<usize>)> = Vec::with_capacity(nch);
error: redundant redefinition of a binding `chart`
   --> crates\vieww-mesh\src\uv.rs:257:5
    |
257 |     let mut chart = chart;
error: could not compile `vieww-mesh` (lib) due to 12 previous errors
warning: build failed, waiting for other jobs to finish...
    Checking vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
    Checking vieww-spatial v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-spatial)
warning: build failed, waiting for other jobs to finish...
    Checking vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
    Checking vieww-spatial v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-spatial)
    Checking vieww-physics v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-physics)
error: could not compile `vieww-mesh` (lib test) due to 12 previous errors
    FAILED: clippy (workspace, all targets, warnings are errors) (exit 101)
    FAILED: clippy (workspace, all targets, warnings are errors) (exit 101)
```

</details>

<details><summary>errors in stage: docs (workspace, broken intra-doc links are errors)</summary>

```text
error: unresolved link to `crate::platform_views`
 --> crates\vieww-platform-winit\src\platform_views_win32.rs:3:51
  |
3 | //! The Windows counterpart of [`platform_views`](crate::platform_views)'s
error: could not document `vieww-platform-winit`
warning: build failed, waiting for other jobs to finish...
    Checking u-feedback v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u\crates\u-feedback)
 Documenting u v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u)
warning: build failed, waiting for other jobs to finish...
    Checking u-feedback v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u\crates\u-feedback)
 Documenting u v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\u)
 Documenting wright_film v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\wright_film)
error: unresolved link to `D3d12Device`
  |
  = note: the link appears in this line:
error: unresolved link to `HalDevice::render_clear_to_pixels`
  |
  = note: the link appears in this line:
error: unresolved link to `D3d12Device::render_mesh_to_pixels`
  |
  = note: the link appears in this line:
error: unresolved link to `self::scene`
  |
  = note: the link appears in this line:
error: unresolved link to `super::D3d12SceneRenderer::render_planned_to_window`
  |
  = note: the link appears in this line:
error: unresolved link to `super::D3d12SceneRenderer::with_queue`
  |
  = note: the link appears in this line:
error: public documentation for `set_memory_trim_frames` links to private item `TARGET_TRIM_FRAMES`
   --> crates\vieww-hal\src\d3d12\scene.rs:938:20
    |
938 |     /// default ([`TARGET_TRIM_FRAMES`]) is for a production process; a test
error: could not document `vieww-hal`
 Documenting viewwstudio-plugin-example v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\apps\viewwstudio\plugins\example)
 Documenting full-showcase v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\full-showcase)
 Documenting market-watch v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\examples\market-watch)
error: unresolved link to `MidiInput::open_virtual`
  --> crates\vieww-audio\src\midi_io.rs:18:35
   |
18 | //! applications to connect to ([`MidiInput::open_virtual`],
error: unresolved link to `MidiOutput::open_virtual`
  --> crates\vieww-audio\src\midi_io.rs:19:7
   |
19 | //! [`MidiOutput::open_virtual`]): a synth announces an input, a controller
error: could not document `vieww-audio`
 Documenting vieww-video v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-video)
 Documenting vieww-accessibility v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-accessibility)
 Documenting vieww-test-harness v0.1.0 (D:\a\vieww_prod\vieww_prod\vieww_base\crates\vieww-test-harness)
    FAILED: docs (workspace, broken intra-doc links are errors) (exit 101)
```

</details>

<details><summary>errors in stage: licences and advisories</summary>

```text
error[vulnerability]: Deserializing RawValue from Map skips JSON validation
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[vulnerability]: Parsing Value from untrusted input can overflow stack
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[vulnerability]: Deserialization of `bool` in a map key can produce non-UTF-8 error message
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:351:1
    │
351 │ serde_json 1.0.151 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p owned_ttf_parser`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:301:1
    │
301 │ owned_ttf_parser 0.25.1 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p pin-project-lite`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:312:1
    │
312 │ pin-project-lite 0.2.17 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p serde`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:348:1
    │
348 │ serde 1.0.229 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (`cargo update -p serde_core` will most likely not work)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:349:1
    │
349 │ serde_core 1.0.229 registry+https://github.com/rust-lang/crates.io-index
error[yanked]: detected yanked crate (try `cargo update -p serde_derive`)
    ┌─ D:\a\vieww_prod\vieww_prod\vieww_base/Cargo.lock:350:1
    │
350 │ serde_derive 1.0.229 registry+https://github.com/rust-lang/crates.io-index
advisories FAILED, bans ok, licenses ok, sources ok
    FAILED: licences and advisories (exit 1)
```

</details>

<details><summary>errors in stage: tests (workspace)</summary>

```text
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 34.28s
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

</details>

#### ❌ G1.3 — certification (cpu)

`FAIL(exit=1)`

<details><summary>errors in logs/G1.3.txt</summary>

```text
FAILED: build\fmt

    FAILED: tests\workspace

FAILED=True
```

</details>

<details><summary>end of logs/G1.3.txt</summary>

```text
… 21 earlier lines omitted
gpu\hal-build-vulkan         PASS
gpu\device-class             SKIPPED(CPU-only run requested)
gpu\adapter                  SKIPPED(CPU-only run requested)
gpu\vulkan-suite             SKIPPED(CPU-only run requested)
gpu\workload                 SKIPPED(CPU-only run requested)
gpu\census                   SKIPPED(CPU-only run requested)
gpu\d3d12-build              PASS
gpu\d3d12-backend            BUILD-ONLY(d3d12 does not execute a ScenePlan yet; not certified)
visual\premium               PASS
visual\fixtures              PASS
suites\layout-stress         PASS
suites\animation-stress      PASS
suites\text-fidelity         PASS
suites\image-effects         PASS
suites\scroll-stress         PASS
suites\native-surface        PASS
standard\vieww-standard      PASS
web\baseline                 PASS
web\build                    SKIPPED(wasm32 target, wasm-bindgen or bash unavailable)
web\verify                   SKIPPED(no freshly built wasm to verify)
desktop\suite                SKIPPED(VIEWW_CERT_NO_DESKTOP=1)
gate\premium-overflows-zero  PASS
gate\standard-passed         PASS
gate\standard-allocations-measured PASS
exit=1
```

</details>

- certification stage **build/fmt**: `FAIL(exit=1)`

<details><summary>end of cert/build/fmt.txt</summary>

```text
… 6 earlier lines omitted
Arguments:
  [rustfmt_options]...  Options passed to rustfmt

Options:
  -q, --quiet
          No output printed to stdout
  -v, --verbose
          Use verbose output
      --version
          Print rustfmt version and exit
  -p, --package <package>...
          Specify package to format
      --manifest-path <manifest-path>
          Specify path to Cargo.toml
      --message-format <message-format>
          Specify message-format: short|json|human
      --all
          Format all packages, and also their local path-based dependencies
      --check
          Run rustfmt in check mode
  -h, --help
          Print help

exit=1
seconds=1
```

</details>

- certification stage **tests/workspace**: `FAIL(exit=101)`

<details><summary>errors in cert/tests/workspace.txt</summary>

```text
test cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing ... FAILED

failures:

---- cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing stdout ----

thread 'cohort::tests::meminfo_parsing_tolerates_the_kernels_own_spacing' (1924) panicked at examples\u\crates\u-ml-runtime\src\cohort.rs:211:9:
assertion `left == right` failed
  left: None
 right: Some(33566908416)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:

test result: FAILED. 28 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: test failed, to rerun pass `-p u-ml-runtime --lib`
     Running unittests src\lib.rs (target\debug\deps\u_persona-27d8b117ec572201.exe)

running 8 tests
test tests::a_correction_supersedes_the_old_reading ... ok
test tests::an_explicit_statement_beats_a_weak_inference ... ok
test tests::contexts_do_not_average_into_mush ... ok

test package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked ... FAILED

failures:

---- package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked stdout ----

thread 'package::tests::no_moltenvk_anywhere_names_every_place_that_was_looked' (212) panicked at crates\vieww-build\src\package.rs:2257:13:
missing /definitely/not/an/sdk/lib in "/definitely/not/an/sdk\\lib ; /brew-a\\lib ; /brew-b\\lib ; /nowhere/app"
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 76 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 10815.74s

error: test failed, to rerun pass `-p vieww-build --lib`
     Running tests\scaffold_build.rs (target\debug\deps\scaffold_build-7911930f95a4ff2b.exe)

running 1 test
test a_scaffolded_project_builds has been running for over 60 seconds
test a_scaffolded_project_builds ... ok


error: could not find `Cargo.toml` in `C:\Users\RUNNER~1\AppData\Local\Temp\vieww-cli-dev-fail` or any parent directory
test dev::tests::a_first_build_failure_is_fatal_rather_than_looped ... ok
test dev::tests::a_new_file_and_a_deleted_file_are_both_changes ... ok
test dev::tests::the_first_poll_after_start_up_is_not_a_rebuild ... ok
test tests::a_command_that_cannot_be_spawned_is_a_failure_not_a_panic ... ok
test dev::tests::cargo_toml_is_watched_because_dependencies_are_edits ... ok
test dev::tests::artifacts_in_target_do_not_look_like_edits ... ok

error: could not find `Cargo.toml` in `C:\Users\RUNNER~1\AppData\Local\Temp\vieww-cli-cmd-cargo-test` or any parent directory
test tests::cmd_cargo_runs_in_the_given_directory_and_propagates_failure ... ok
test tests::a_nonzero_exit_status_is_propagated ... ok

test result: ok. 26 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.35s

     Running tests\cli.rs (target\debug\deps\cli-6f25980959496c45.exe)

thread '<unnamed>' (8596) panicked at src\lib.rs:51:24:
on purpose
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

thread '<unnamed>' (8936) panicked at src\lib.rs:51:24:
on purpose
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

test tests::a_newer_signed_manifest_is_ready_and_stages_and_applies ... FAILED

failures:

---- tests::a_newer_signed_manifest_is_ready_and_stages_and_applies stdout ----

thread 'tests::a_newer_signed_manifest_is_ready_and_stages_and_applies' (2256) panicked at crates\vieww-update\src\lib.rs:827:14:
applies: Io(Os { code: 5, kind: PermissionDenied, message: "Access is denied." })
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace



failures:

test result: FAILED. 45 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.09s

error: test failed, to rerun pass `-p vieww-update --lib`
     Running unittests src\lib.rs (target\debug\deps\vieww_video-2809d5fda64bcc0e.exe)

running 63 tests
test comp::tests::a_3d_layer_at_z_zero_under_the_default_camera_renders_as_2d ... ok
test comp::tests::a_layer_turned_away_from_a_parallel_light_darkens ... ok
test comp::tests::blend_modes ... ok

… more errors in the full log
```

</details>

<details><summary>end of cert/tests/workspace.txt</summary>

```text
… 10951 earlier lines omitted
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests viewwstudio

running 1 test
test apps\viewwstudio\src\lib.rs - (line 35) - compile ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s

   Doc-tests wrightsite

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

error: 7 targets failed:
    `-p u-ml-runtime --lib`
    `-p vieww-build --lib`
    `-p vieww-update --lib`
    `-p viewwstudio --lib`
    `-p viewwstudio --test component_library`
    `-p viewwstudio --test device_mirror`
    `-p viewwstudio --test scaffold_exports`
exit=101
seconds=11457
```

</details>

#### ❌ G3.0 — PGO profile trained for this host (gallery byte-identical)

`FAIL(exit=101)`

<details><summary>errors in logs/G3.0.txt</summary>

```text
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
```

</details>

<details><summary>end of logs/G3.0.txt</summary>

```text
>>> bash ci/check/pgo.sh target/pgo
Thu Dec 17 18:03:34 CUT 2026
pgo: stage 1 — the plain release build (the identity reference)
    Finished `release` profile [optimized] target(s) in 2m 51s
pgo: stage 2 — the instrumented build
    Finished `release` profile [optimized] target(s) in 2m 57s
pgo: stage 3 — the training run (the whole fixture gallery)
pgo: stage 4 — merging the profile
pgo: stage 5 — the trained build
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
exit=101
```

</details>

#### ❌ G8.8 — release binaries built with the trained profile

`FAIL(pixel check or training)`

<details><summary>errors in logs/G3.0.txt</summary>

```text
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
```

</details>

<details><summary>end of logs/G3.0.txt</summary>

```text
>>> bash ci/check/pgo.sh target/pgo
Thu Dec 17 18:03:34 CUT 2026
pgo: stage 1 — the plain release build (the identity reference)
    Finished `release` profile [optimized] target(s) in 2m 51s
pgo: stage 2 — the instrumented build
    Finished `release` profile [optimized] target(s) in 2m 57s
pgo: stage 3 — the training run (the whole fixture gallery)
pgo: stage 4 — merging the profile
pgo: stage 5 — the trained build
error: file `target/pgo/merged.profdata` passed to `-C profile-use` does not exist

error: could not compile `quote` (build script) due to 1 previous error
warning: build failed, waiting for other jobs to finish...
error: could not compile `unicode-ident` (lib) due to 1 previous error
error: could not compile `libm` (build script) due to 1 previous error
error: could not compile `proc-macro2` (build script) due to 1 previous error
exit=101
```

</details>
