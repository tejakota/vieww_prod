# Changelog

All notable changes to the vieww framework, Studio, audio stack and wright.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow the policy in [docs/release/RELEASING.md](docs/release/RELEASING.md)
(pre-1.0: a minor bump may break, a patch never does).

The release job (`ci/jobs/gate-release.toml`, run by **4 · Release**) copies the
section whose heading matches the tag into the GitHub Release notes, so every
tag needs a `## [x.y.z]` section here before it is pushed.

## [Unreleased]

## [0.1.0] - unreleased

The first release.

### Security

- **`vieww-network` no longer sends credentials to another site.** A redirect to a different origin drops `Authorization`, `Cookie` and `Proxy-Authorization`, and one from `https` to `http` is refused.
- **A server cannot make the client run out of memory by naming a huge size**: bodies, chunks, headers and WebSocket messages have limits (`tcp::MAX_BODY`), and memory grows with what arrives.
- **A header or URL with a line break in it is refused**, so untrusted text cannot add headers to a request. WebSocket masks come from the system's random numbers.
- **`zbus` 5.19.2**, for RUSTSEC-2026-0724: one message could cut an application off from D-Bus.
- wright sandbox (WR-01, WR-02, WR-10, WR-16): PATH parents no longer expose
  `$HOME`; own PID namespace; seccomp-BPF filter; 0700 scratch; macOS
  `secret set` no longer leaks the value in argv; symlink-race-free writes;
  private wright home.
- wright prompts (WR-08): every inlined input is fenced and marked PRIVATE
  or UNTRUSTED from the Rule-of-Two taint set, with a data rule in every
  system prompt; an end-to-end test pins it on the bytes sent to the model.
- wright native Windows workers (WR-05): every worker runs in a Job object;
  a worker `.exe` also runs in an AppContainer whose only writable folder
  is its workspace copy, with internet access only.
- wright `http-post` bodies are capped at 1 MiB and its answers read to
  64 KiB; `http-read` checks the bytes as well as the content-type (WR-20).
- wright HTTP tools (WR-07): DNS-rebinding closed by pinning the SSRF-checked
  addresses into the connection.
- `clipboard-win` 5.4.1 (yanked) → 5.4.3; `tokio` → 1.54.1 (RUSTSEC-2026-0384,
  RUSTSEC-2026-0386).

### Added

- **A licence and a README in every crate**, and the licence text of every bundled font (`ci/release/crate-files.py`, `THIRD_PARTY.md`).
- **The Vulkan path draws opaque interiors first**, front to back, against a transient depth attachment, through a shader that computes nothing (`flat.wgsl`): a pixel is never shaded for what it hides, and a pass changes pipeline once. A covered shadow draws only its fringe. On a Redmi Note 7 a full-resolution frame went from 21.4 ms of GPU to 13.4, and Market Watch from 44-46 frames a second to 60. `VIEWW_GPU_FLAT=0` draws in painter's order, the same bytes (`drawing_opaque_first_is_painters_order`).
- **Medium phones draw at full resolution until their GPU shows it cannot** (`vieww_platform_winit::gpu_resolution`), stepping down to 75% only where that buys something. `VIEWW_GPU_SCALE` still pins it.
- **Less planning per frame**: strokes rasterise as the union of their pieces instead of by an edge walk (`rasterize_pieces`), round clips keep their mask while they scroll, and glyph lookups use the framework's own hash. A live list's plan is half what it was.
- **Market Watch against Flutter and Valdi on one phone** (`examples/market-watch/compare/flutter`, `firebase/probe`): three apps, one Test Lab run each, measured from outside. A run whose list is blank fails.
- **A launch splash and what surrounds it**: `vieww_ui_kit::splash`; `Animated::forgive_stalls` and `Animation::forgive_stalls`, for motion one slow frame must not swallow; `vieww_platform_winit::launch_screen_cover`, how long the system's own launch screen still hides an app.
- **HTTPS and WSS in `vieww-network`** (`tls` feature, off by default; `vieww/tls` forwards it): `tcp::fetch`, `TcpClient` and `WebSocket::connect` carry `https://` and `wss://` over rustls (TLS 1.2 and 1.3), the certificate checked against the server's name and against `tcp::Trust` — Mozilla's roots by default, a private authority's by `Trust::with_pem` / `Trust::only_pem` (`fetch_trusting`, `TcpClient::with_trust`, `WebSocket::connect_trusting`). Without the feature an `https` URL is still refused by name. A request's own `User-Agent` is now sent in place of the default. 4 tests against a local TLS server.
- **`vieww-platform-web-dom` draws paintings**: a sized `Painting` becomes an `<img>` with its `Sketchbook` as an SVG data URL; an image whose source or label changes is patched in place; and a box of fixed size passes that size to its one child, as tight constraints do. 2 tests.
- **Panes, sheets and pop-ups that arrive and leave** (UX-04): `vieww_ui_kit::layer` — `Reveal` (a pane that opens along one axis, pushing its neighbours), `Sheet` (a modal that slides in over a scrim, follows a drag and is thrown away), `Pop` (a menu, palette or toast that eases in and out) and `travels`. Each takes `open` and keeps its child in the tree until it has left. `vieww::ui_kit` re-exports the kit from the umbrella.
- **Quality that follows the frames a device draws**: `vieww_platform_winit::governor` (`QualityGovernor`, `App::govern_quality`). Late frames drop the paid-for effects, then travel; room to spare brings them back on a quiet frame; a failed step up doubles the wait. A battery pauses idle motion; battery saver and thermal pressure cap the level. `QualityProfile` gains `layer_motion`, `without_effects`, `allows_layer_motion` and `shadow`, and `Container` draws a hard-edged shadow where blurred ones are off. `VIEWW_QUALITY=auto|full|lean|still`.
- **The power source**: `vieww_platform_winit::power` reads battery or mains and the OS's battery saver on Linux (sysfs), Windows (`GetSystemPowerStatus`) and macOS (IOKit, `NSProcessInfo`).
- **Smooth wheel, gliding trackpad**: a mouse wheel notch is handed out over a few frames instead of as one 40-pixel jump, and on Wayland (where the compositor sends no momentum) a two-finger scroll glides on after the lift. `VIEWW_WHEEL=raw` delivers reports as before (`vieww_platform_winit::wheel`).
- **`App::min_size`**: the smallest a window may be made.
- **A finger's reach** (`RenderTree::hit_test_reaching`, `FrameDriver::hit_test_for`): a touch or pen press beside a small control goes to the nearest one within the theme's touch target. The reach existed and was lost over any painted background, which is every real screen. A mouse is unchanged. `FrameDriver::tap_targets` lists every target with its measured reach; `a_finger_can_press_everything` holds the studio and Wright to it.
- **The pointer's approach** (UX-05): `PointerSense`, and `vieww_ui_kit::near` — `Near`, `Spotlight`.
- **`Wrap`**, a row that breaks; `Pop::showing`, `Present`, `Timed` and `on_pixel` in `vieww_ui_kit`.
- **The studio in small windows and under the hand**: a 960x600 floor with a fit test, springs and swipes on the page tracks, dividers that can be pushed or thrown shut, pinch to size the code, overlays that ease, a Motion and effects setting.
- **Real input in CI**: `ci/tools/with-headless-gnome.sh`, `ci/tools/mutter-input.py`.
- **Studio panes slide**: the activity bar, sidebar, right pane and bottom panel open and shut on `Reveal`; the OS's reduce-motion preference now reaches the chrome; the quality governor is installed (`tests/pane_motion.rs`, `docs/UX-RULES.md`).
- **Image to 3D** (`vieww-mesh::relief`): `heightmap_relief` (a plane displaced by a picture's shading — emboss, terrain, intaglio) and `silhouette_solid` (a watertight, rounded solid grown from an image's alpha silhouette, optionally sculpted by its shading into a bas-relief). The builders take a `vieww-foundation::Image` and return the same `Mesh` the loaders produce. 5 tests, including an edge-pairing proof of watertightness.
- **Say grows** (ST-20): `an image "…"`, `a scroll view:`, `a set of tabs:` with `a tab "…":`, a `the theme:` block over the host's colour slots, fade and slide transitions that now play, and `rust:` / ```` ```rust ```` blocks passed through verbatim. `compile_with` and `Options::asset_root`; `docs/guide/say.md`.
- **Studio performance tools** (ST-09): Preview: Performance Overlay (the window's frame times over the previewed screen) and Preview: Attribute This Frame (the screen's text/shadow/rest breakdown, and a cost on every Inspector row). `RenderTree::paint_subtree`, `FrameDriver::render_of`.
- **Device matrix** (ST-21): the previewed screen on several devices side by side, sharing one state.
- **Inspector** (ST-06, ST-22): an outline with filter, multi-select and keyboard navigation, the screen's kept state, and the stage beside it; `ElementState::debug_fields`, `ElementTree::debug_states`.
- **Studio in French and German** (ST-16), and every dialog and status-bar message in Spanish too.
- **LilyPond export** and schema-checked notation (AU-16): `notation::lilypond`, `ci/check/notation.sh`.
- **`#[realtime]`** (AU-18): compile-time and debug run-time real-time checks (`vieww-audio-macros`, `rt::RtSection`, `rt::CheckedAlloc`).
- **The web AudioPlayer** (AU-01): `vieww_platform_web::services()`, proven in Chromium.
- `docs/guide/music.md`, more in `docs/guide/audio.md`, `examples/features/92-media-player` (AU-21).
- Streaming playback (AU-05): `codec::stream` decodes WAV, AIFF, FLAC, MP3, AAC (MP4/ADTS) and Ogg Vorbis from disk through a bounded window, with seeking; `DiskStream` plays any of them; `Engine::play_streaming` and `MediaPlayer` (`Source::Stream`, and long files automatically) stream instead of decoding whole.
- AAudio exclusive mode, burst-sized buffers that grow on underruns, and latency/disconnect reporting (AU-08).
- Audio route changes are events on Windows, macOS, Linux (PulseAudio / pipewire-pulse), Android and iOS; the engine resamples when the device rate changes (AU-09).
- WASAPI low-latency shared streams via IAudioClient3, with the engine period in `StreamStats` (AU-10).
- Per-device-class performance budgets; a class without a committed budget is held to its own previous run (FW-08).
- Symbolicated crash reports on Linux, macOS and Windows: raw frames with build IDs, `ci/release/symbols.sh` / `symbolize.py`, and a symbols archive with every release (`package.sh --symbols`) (FW-12).
- **Device Farm: audio pass** (AU-02, AU-03, AU-04): on every phone, the demo plays a tone and checks focus loss/duck/resume (Android, through a real competing focus request) or the session category, now-playing entry and interruption handling (iOS); the runners then check media-session pause/play, the foreground service, and that audio keeps playing with the screen off (Android, 60 s) or in the background (iOS, 30 s). The Device Farm APK and .ipa are built with background audio on.
- **Mobile audio: focus and interruptions** (AU-02, AU-03): `vieww_audio::focus` and `vieww_audio::session` — one focus/interruption state machine for both platforms; the engine pauses on the exact sample, ducks smoothly and resumes only what it paused. Android requests `AudioFocusRequest` focus (refused during a call: `PlayError::FocusDenied`); iOS sets the `AVAudioSession` category and follows interruptions, route changes and media-services resets. The device stream is not reopened during an interruption.
- **Mobile audio: background playback and lock-screen controls** (AU-04): `NowPlaying` and `RemoteCommand`, `MediaPlayer::set_metadata` / `poll_remote`; Android `MediaSession` + a `mediaPlayback` foreground service (`apk-add-code.sh --background-audio`), iOS `MPNowPlayingInfoCenter` / `MPRemoteCommandCenter` and an opt-in `UIBackgroundModes` (`background-audio = true` under `[package.metadata.vieww]`). `ci/mobile/lint-background-audio.sh` checks a built APK or plist.
- **CI: Mobile audio workflow**: the logic tests, an Android APK built and linted with the audio classes and service, and the iOS bridge type-checked and linked on macOS; started by hand.
- **Studio: undo for file operations** (ST-11): `Undo File Operation` / `Redo File Operation` reverse Explorer creates, renames and deletes without ever overwriting.
- **Studio: Copy Diagnostics** (ST-17): a bug-report block (version, toolchains, problems, session) that never includes code.
- **Studio: interface language** (ST-16): Spanish catalog for command, view and menu titles; `language` setting and `VIEWWSTUDIO_LANG`.
- **CI: Studio workflow** (ST-12): the Studio suite and screenshots on Linux, macOS and Windows, started by hand.
- **CI, every workflow started by hand** (FW-02): `pr-quick` (checks --quick,
  actionlint, wright sandbox escape suite), the release gate restored to the
  root, self-hosted hardware runs, audio CI; results of every run land on the
  `ci-results` branch.
- **Golden screenshots** (FW-14): 227 committed captures; `goldens` fails a PR
  on any byte difference and uploads the diff report.
- **Supply chain** (FW-23): cargo-deny + cargo-audit for both
  workspaces, CycloneDX SBOMs (`ci/release/sbom.py`, shipped beside the
  installers), a reproducibility check, `SOURCE_DATE_EPOCH` in
  packaging.
- **Publishing** (FW-01): `repository`/`homepage` on all 52 public crates,
  `ci/release/publish-check.sh` + `publish-order.txt`, a `publish` workflow
  (package check, dry-run verify, scaffold-outside-the-checkout build, and
  `cargo publish --workspace` when run on a tag with a token configured).
- **Releases** (FW-03, FW-06): `release-gate` run on a tag drafts a GitHub Release with
  installers, merged SHA256SUMS, SBOM, checklist and Sigstore build provenance.
- **Live scores** (AU-17): `vieww_music::live::LiveScore` plays a score
  through a running stream, sample-for-sample the offline mix.
- **Scene IR** (FW-25): `vieww_paint::ir` encodes and decodes a `Scene`
  as versioned bytes, for tools, fuzzers and bug reports.
- **Parity certificate** (FW-26): GPU suites write per-comparison parity
  rows; CI turns them into `parity-certificate-<leg>.json`.
- **Audio** (AU-20, AU-22, AU-24, AU-25): five new fuzz targets and a
  stable mutation suite; peak-hold and waterfall helpers; web autoplay
  resume, state events and Media Session; ReplayGain/R128 tags read,
  written and used by `MediaPlayer`; ABC export; `docs/guide/audio.md`.
- **wright** (WR-16, WR-19): kill-switch reach tested and shown in
  `wright doctor`; interviews measured, with a strict-format hint after
  repeated invalid drafts.
- **Notation and analysis** (AU-16, AU-22): MusicXML 4.0 export and
  import (`vieww_music::notation::musicxml`), YIN pitch detection and
  chroma (`vieww_audio::analysis`), key and melakarta estimation
  (`vieww_music::western::key`).
- **wright fork** (WR-12): `wright fork <run> --at N` branches a new
  project from a run at one event.
- **wright export targets** (WR-15): `--docker`, `--systemd`,
  `--gh-actions`, generated from the blueprint.
- **Loudness normalization** (AU-25): `MediaPlayer::set_normalization`
  (track mode to a target LUFS with a −1 dBTP peak cap, album mode with
  `album_gain_db`). Media wider than stereo now folds down with the
  standard coefficients (AU-23).
- **Audio patents** (AU-07): `vieww-audio/PATENTS.md` states each
  format's patent status; the AAC decoder is behind the default-on `aac`
  feature so distributors can leave it out.
- **Audio that plays** (AU-01, AU-11): `vieww_audio::Engine`, `EnginePlayer`
  (registered by `vieww-platform-winit` on desktop and Android, device opened on
  first play) and `MediaPlayer` (load / play / pause / seek / position /
  volume fades / looping / ended events).

### Changed

- **A phone measures its rasterizers by default** (`App::auto_rasterizer` is on for Android and iOS), and an Android phone's first launch tries the GPU: an app that did not know to ask drew every frame on the CPU. `App::prefer_cpu` turns it off. Answers kept by earlier builds are measured again.
- **The GPU planner cuts a large shape along its edge** (`GpuSeam::shape_cells`): masks where the outline runs and rectangles inside it, in place of one mask the size of its bounding box. A map being dragged plans in 5 ms where it took 35 (`docs/production-readiness/perf-travelnn-s23u-2026-12.md`), and shapes that were too big for a mask are antialiased instead of hard-edged. Coverage is byte for byte the whole mask's.
- **Crisp text starts at the nearest quarter of a pixel across** (it was exact), so the same letter is drawn once and not once for every place on a line: an eighth of a pixel's difference at most, a page's first frame up to four times faster. LCD text is unchanged.
- **`Enter` and `Lean` move on whole pixels**, as every other transition does.
- **GPU frames of moving panels cost the processor 2 ms to plan, not 330**: a rounded clip, a card's border and a large shadow are masked along their edges only, the mask atlas packs by height, and sliding panes sit on whole pixels. Same pixels, to 1/255.
- **`App::auto_rasterizer`** gives up on a GPU after three launches that never finished measuring it (a driver that takes the process down no longer does so for ever), and on a desktop no longer measures again for every window size. The studio and Wright use it.

### Fixed

- **Moving text reuses its glyphs on the GPU.** The atlas is keyed on the phase a glyph was drawn at (`InkedGlyph::phase`); it was keyed on the position before `set_crisp_text` moved it, so a scroll took every glyph again each frame until the atlas was full and the CPU drew instead.
- **A picture 255 to 510 pixels wide is drawn whole on the GPU.** The first one an app showed could be placed on an atlas narrower than itself, so its right side was missing and its left side overwritten. All GPU backends; the CPU renderer was never affected.
- **One command the GPU cannot draw is reported once**, not once for each piece its clip was cut into.
- **`vieww-network` tries every address a name has.** It tried only the first, so `localhost`, and any host whose IPv6 address could not be reached, failed to connect.
- **Relative redirects** (`Location: page`, `?q=1`, `//host/`) lead where a browser would go.
- **A new project's debug build is usable**: `vieww new` and the studio now optimise the crates that work on every pixel. A blank page took 50 ms a frame and takes 6.
- **The workspace builds on Rust 1.89 again**, the oldest version it promises. A dependency had moved to 1.90; versions are now chosen to fit (`resolver = "3"`), and the quick check in CI builds with 1.89.
- **GPU pass times are absent, not zero, on a device whose timer stands still**, such as the virtual GPU of a macOS virtual machine.
- **A shadow outside its list's clip** stayed on screen on the GPU path; its scissor is now the clip's too.
- **Scene textures were never bound until they first grew**, so an app with no images drew with uninitialised descriptors, and a growing atlas was copied from an image not created for it. The Vulkan suites run clean under the validation layers.
- **A 120 Hz phone is no longer put down to 60 for frames it showed**: the rate policy counts vsyncs the panel really missed, not each interval over a budget and a half (`vieww_platform_winit::cadence`).
- **A route trial ends once it is lost**, is not started against a route that makes its frames, and what a scroll carries counts as work in choosing the retained path.
- **An application's own fonts stay** once the system font scan finishes. `App` starts the scan before the application is built, so it always ended after the application's `set_fonts` and replaced it: an app that shipped a typeface showed it briefly and then changed to the phone's. The scanned faces now go behind the application's (`FontStore::add_fallback`, `RenderTree::add_fallback_fonts`).
- **Android's keyboard is asked for on the UI thread, for the view that has focus**, trying the content view and the window after it (`soft_keyboard`). `winit` names the decor view only, implicitly, and some versions of Android drop that request. A tap on a field whose keyboard was put away asks again. Back puts the keyboard away before it leaves a screen or the app.
- **A form can show one caret**: `TextField::cursor_when_focused` draws it only while the field has the keyboard (`RenderObject::set_focused`).
- Web audio never rendered in a browser: timing each block with `Instant` trapped on wasm.
- Say: files with more than one screen, or with a dialog, generated Rust that did not compile; `a fixed area` and `a list of text` defaults did not compile; a loop variable was read as an editing value; the home screen was assumed to be called "Home".
- Say error messages no longer say "a an image".
- **`vieww-platform-web-dom`: a button says what it is called.** A `Semantics` button's label becomes `aria-label` on the element, so a screen reader can announce an icon-only button and a script can find it. 1 test.
- **A pinch reaches `on_scale_start` / `on_scale_update` / `on_scale_end`.** Every pointer's press made recognisers of its own, so no `ScaleRecognizer` in a mounted tree ever heard of a second finger and the handlers were never called. `PointerRouter` now gives two fingers on one object to one recogniser, ending the first finger's drag if it had begun one. `GestureRecognizer::is_multi_pointer`, `GestureArena::winner`; 4 whole-stack tests (`crates/vieww/tests/two_fingers.rs`).
- **Headset and Bluetooth media keys while the app is open (Android)**: winit marks every key but volume as handled, so Android never routed play/pause/next to the media session while a vieww app had focus. The platform crate now forwards media keys to the audio session itself (Galaxy A73, Device Farm run 40818820451). The session's remote-command queue is bounded.
- **Device Farm audio pass on Android 9**: media keys go straight to `media dispatch` below API 29 and stderr is kept, so a refusal is seen (the Stylo 5's `cmd media_session` failed silently in run 40810844722). The Galaxy S26 Ultra's CPU known-failure entry is removed: it passed three runs in a row.
- **The iOS example builds everywhere again**: its audio-check call is iOS-only (Framework checks on ad768f4 failed clippy and the cross type-check on it).
- **Device Farm audio pass, media keys**: falls back from `cmd media_session dispatch` to `media dispatch` to `input keyevent KEYCODE_MEDIA_PAUSE/PLAY` — Samsung's Android 12 answers the first with its usage text (Galaxy A73, run 40753842110).
- **GPU path on Qualcomm Adreno phones**: built-in shaders are now baked (and translated at run time) as one SPIR-V module per entry point. Since post.wgsl gained its D3D12 entry points, the whole-file module failed pipeline creation on Adreno ("Failed to link shaders", `VK_ERROR_UNKNOWN`): every GPU pass on the Adreno 506, 650 and 840 in Device Farm run 40720367260. A test now holds every baked module to exactly one `OpEntryPoint`.
- **Device Farm audio pass**: reads the media-session state in Android 13+'s `state=PLAYING(3)` form, sends media keys with `media dispatch` on Android 9, and logs each line once; the headphones receiver is registered on the application context so it no longer leaks with the activity.
- `vieww new` / Studio export outside a checkout wrote `vieww = "0.0.1"`, a
  version that never existed (checklist B16).
- wright: two processes creating the receipt signing key at once failed one
  of them.
- D3D12 scene renderer runs on WARP: atlas uploads honour the 256-byte
  row pitch, staging buffers outlive their copies, target states are
  tracked in one order, and the post shader is split so WARP runs it.
- The audio-plugin `Driver` heap-allocated on the audio thread every block
  once a block held a few hundred events (the standard stable sort's
  scratch); it now sorts in place. Clips and step sequencers gain
  `events_into` for allocation-free dispatch (AU-18).
- `84-particles-retarget` captured a different picture on every run.
