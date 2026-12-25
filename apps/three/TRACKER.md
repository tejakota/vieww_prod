# Three implementation tracker

## 2026-12-25 — any phone, and motion

Status: implemented and verified headless (`crates/three-app/tests/app.rs`:
six sizes on the low and high tiers, gestures, frame pacing).

- Layout reads the surface (size, safe area, tier) instead of one 414 × 896
  phone. Two overflows found by the size test and fixed: the create intro on
  a 4-inch phone, the profile counts on a 280-wide one.
- Pushed screens slide in and are swiped back; scrolling is flung and no
  longer rebuilds the feed per frame; haptics; the system Back button.
- Leaning the phone turns the post in focus (the accelerometer).
- The frame pacer is parked unless something moves, and the feed's turntable
  makes one turn and rests. It used to draw sixty frames a second for ever.

- **The iPhone camera** (`src/arkit.rs`, `src/device.rs`): ARKit world
  tracking with LiDAR scene depth, turned upright and into this app's camera
  axes. The arithmetic is tested on the host (a point in the room lands on
  the pixel that shows it, in both pictures, at several poses); the ARKit
  half is type-checked and linked for iOS and **has not run on a device**.
- Where there is no depth camera the create flow says so and offers a
  practice capture of a made-up figure, instead of filming a stranger as if
  it were the person in front of you.
- A capture that ends by itself (every side in, or the camera refused) leaves
  the viewfinder. It used to stay there.

### Open

- **Android capture.** ARCore needs Google's own client library and its
  installer activity in the app package, which `cargo-apk` cannot add, and
  its depth is estimated from motion rather than measured. Until then Android
  can view, turn, like and comment on posts, and practise.
- GPU fusion. The network service behind the social `Op`s: the feed on a
  phone is that phone's own store.

## 2026-12-17 — rebuilt as real 3D: the person, all the way round, in their place

Status: implemented and verified on the desktop (workspace tests, clippy
`-D warnings`, fmt, headless renders of every screen, the Rust side of the
app type-checked for `aarch64-linux-android`). Not built here: the APK and
the iOS app, which need the NDK and Xcode.

### Why

The depth-video design (one viewpoint plus per-pixel depth, warped) can't
show the side or the back of a person. The product needs posts you can turn
all the way round, like a model in Blender. So the app now reconstructs a
real 3D model from a guided capture.

### What changed

- New crates: `three-sim` (the simulated phone), `three-recon`
  (reconstruction), `three-viewer` (orbit camera + renderer). Rewritten:
  `three-core`, `three-capture` (guided capture), `three-format` (.3 v2),
  `three-social`, `three-app`, `three-cli`.
- Removed: the depth-video stack (`three-runtime`, `three-vieww`, the
  depth-warp viewer, the camera2 / AVFoundation depth-video backends and the
  `examples/` apps). The new device adapters need world-tracking poses, so
  they go through ARKit / ARCore (`docs/DEVICE-ADAPTERS.md`).
- Each post carries the surroundings: the place around the person, fused
  with the device's poses, meshed open, and painted with the person as an
  occluder.
- Tolerance of a living subject: rigid sway is absorbed by tracking. Jumps
  and changes of shape are flagged ("they moved") and left out.
- Photos are matched for exposure and white balance before painting.
- `three-app` builds a `cdylib` with `android_main` (CI: `package =
  "three-app"`). It opens the user's own store on a phone, and the demo store
  on the desktop.

### Measured (`renders/metrics.txt`)

- Walk-around, against the truth: tracking 3.2 mm mean, person 1.9 mm
  median, surroundings 1.5 mm median.
- Turn-in-place: 2.9 mm / 1.3 mm / 1.4 mm.

### Open

- The ARKit / ARCore adapters, and the first run on a real device.
- GPU fusion. The network service behind the social `Op`s.

---

## 2026-09-12 — social product pass

Status: implemented; runtime verification requires a Rust toolchain.

### Completed

- Replaced the placeholder `three-social` command enum with an executable,
  transport-independent social domain and `SocialBackend` contract.
- Added profiles, `.3` asset upload/download, posts, cursor feeds, likes,
  comments, follows, search, notifications, privacy, deletion and remixes.
- Added `MemorySocialBackend` as a deterministic offline/reference backend.
- Rebuilt `three-app` around product routes, tabs, feed state, composer state,
  search, profile feeds and media opening.
- Made publishing an end-to-end transaction: encode/validate `.3` -> upload
  asset -> publish post -> refresh feed.
- Added a Vieww `three-social-app` reference application with Home, Explore,
  Create, Activity and Profile surfaces.
- Embedded the existing interactive `.3` Vieww viewer into the Home feed so
  the native social post is spatial media, not a disconnected viewer demo.
- Preserved `three-viewer` as a focused media diagnostic.
- Added social architecture/product documentation and verification script.

### Verification state

The execution container used for this pass does not provide `cargo`, `rustc`
or `rustfmt`, so no build/test result is claimed here. Run `./verify.sh` in a
Rust 1.89+ environment; the script is the canonical gate.

### Production-service work that remains deployment-specific

- authenticated remote `SocialBackend` adapter;
- durable user/post relational store;
- object storage/CDN and progressive `.3` streaming;
- moderation/abuse systems and server-side privacy authorization;
- push notification transport;
- real Android/iOS capture backends and reconstruction acceleration.

These are service/device adapters, not missing social product semantics in the
client architecture.

## 2026-10-04 — the depth-video redesign

Status: implemented and verified (host tests, clippy -D warnings, fmt,
Android cross-compile, APK build, real-video import round trip).

### The redesign

The product is **actual video converted to depth**, not reconstructed or
cartoonized geometry. Replaced wholesale:

- `three-core`: `Capture3D` (meshes/points/cameras) → `DepthVideo`
  (per-frame RGBA + u16 mm depth + one `CameraIntrinsics` + a
  `DepthSourceKind` that separates measured from generated from absent).
- `three-format`: v0 mesh container → v1 (JPEG color q82 + zstd u16
  depth, deterministic, strictly front-to-back) with a `LazyCapture`
  per-frame reader — a 3 s capture is ~2 MB compressed vs ~130 MB raw,
  and a phone feed cannot hold the raw.
- `three-reconstruction`: deleted. There is nothing to reconstruct; the
  device measured the depth at capture time.
- `three-vieww`: triangle projection + orbit camera → the depth-warp
  splat renderer + `ViewCamera` (pan=orbit, pinch=dolly-in-depth,
  hold=recentre spring). At the neutral pose the warp is the identity —
  feed autoplay costs a copy, not a re-projection.
- The viewer: flat-shaded triangles through a Painter → warped RGBA into
  the framework's own `Image` widget (its rasterizer, its BoxFit).

### Platform capture

- Android `camera2` through a Java shim compiled and dexed in-build (the
  vavlt pattern — no Gradle): `YUV_420_888` color + `DEPTH16` where the
  device has it (confidence-filtered), `LENS_INTRINSIC_CALIBRATION` when
  published, CAMERA permission in the manifest, honest `no-depth`
  degradation otherwise.
- iOS AVFoundation backend (LiDAR depth where present), compile-verified;
  first device run pending.
- `Recording` — the per-frame-tick capture driver a UI needs; completion
  is the frame count, never the source's silence.
- The Create tab records real moments on Android; the same publish
  pipeline runs on desktop through the sample/import path.

### Verification

- 60+ tests across the workspace, including hand-computed warp-position
  assertions (independent of the renderer's own math).
- `three import` round-trips real MP4s (ffmpeg on PATH) — 72 frames,
  3 s, verified through inspect and five rendered camera poses.
- The APK builds: 3.9 MB, signed, `uses-permission CAMERA`, minSdk 24.
