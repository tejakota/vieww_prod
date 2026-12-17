# 3: a social feed of real 3D moments

Every post on `3` is a **real 3D model of a person in the place where they
were**. Viewers turn it all the way round (sides and back included), zoom in
and pan, the way you orbit a model in Blender. From the front, the short
clip filmed at the start of the capture (a smile, a blink) plays on the
face. The floor, walls and plants around the person are modelled too, as
far as the camera saw them.

Posts can only be made with the app's own guided capture. A photo or video
from the gallery can't become a post, because a single viewpoint can't show
anyone's back. The social layer won't publish a file unless it decodes as a
real capture covering at least half the way round.

## How a post is made

1. **Aim.** Point the phone at the person.
2. **The moment.** Hold still for 2 seconds, facing them. This clip becomes
   the front loop.
3. **Ring 1.** Make one slow circle at chest height. A dial shows 24 target
   angles, and each turns green once a sharp photo covers it.
4. **Ring 2.** Raise the phone above their head, angle it down and go round
   again.
5. **Build, on the phone.** Fuse the depth, mesh and paint the subject, fuse
   and paint the surroundings, place the moment, caption and share.

There are two capture modes:

- **Walk around them.** The person holds still and you circle them. The
  surroundings come out all the way round.
- **They turn in place.** The phone sits on a stand and the person turns on
  the spot. The person comes out in full 3D. The surroundings are what one
  camera saw from the front, so they fall away when you orbit behind.

The guide reacts as you capture. It warns when you're too close or too far,
asks you to slow down when photos blur and to go back when tracking is
lost. It says "they moved" when the person shifts in a way tracking can't
absorb, such as turning their head. Small sway and breathing are fine:
tracking follows the person as a rigid body.

## Workspace

```text
crates/three-core      types: poses, images, depth, frames, the model (Moment)
crates/three-sim       the simulated phone: a person in a stone courtyard,
                       sphere-traced colour + LiDAR-like depth, drifting
                       tracking, sway, auto-exposure
crates/three-recon     reconstruction: ICP tracking, TSDF fusion, meshing,
                       atlas, texture baking, exposure matching, surroundings
crates/three-capture   the guided capture: phases, rings of target angles, prompts
crates/three-format    .3 v2: one post's 3D media in one file
crates/three-viewer    orbit / zoom / pan camera and a CPU renderer with the loop
crates/three-social    accounts, posts, likes, comments, follows, privacy,
                       feeds, notifications; journal-backed local store
crates/three-app       the app (vieww UI): feed, viewer, explore, profiles,
                       activity, the create flow
crates/three-cli       `three`: sim-capture, inspect, render, seed
```

## Try it

```bash
cargo test --workspace                            # everything, headless
cargo run --release -p three-cli -- seed /tmp/3   # demo accounts + 4 captured posts
cargo run --release -p three-app -- /tmp/3        # the app, in a window
cargo run --release -p three-app -- /tmp/3 --snapshot shots/   # every screen to PNG
cargo run --release -p three-cli -- sim-capture walk walk.3     # one capture, with prompts
cargo run --release -p three-cli -- render walk.3 frames/ 72 540x720   # a turntable
cargo run --release -p three-recon --example sim_recon -- walk out/ fast  # scored against truth
```

## What is measured

On the simulated capture, scored against the known truth (`sim_recon`, fast
settings):

| | walk-around | turn-in-place |
|---|---|---|
| camera tracking, mean / worst | 3.2 mm / 6.9 mm | 2.9 mm / 6.7 mm |
| subject surface, median / 90 % | 1.9 mm / 11.4 mm | 1.3 mm / 11.1 mm |
| surroundings surface, median / 90 % | 1.5 mm / 3.9 mm | 1.4 mm / 3.8 mm |
| surroundings extent | 5.8 × 1.8 × 4.9 m | 2.8 × 1.4 × 2.2 m (front only) |

These runs use subject sway and auto-exposure drift (both on by default).

## Honest limits

- **No phone build yet.** The pipeline takes what ARKit / ARCore deliver per
  frame: a colour photo, a depth map with confidence, intrinsics and the
  world-tracking pose (`three_core::RgbdFrame`). The adapters that read those
  from a device are not written, because this repository has no iOS/Android
  toolchain. On a computer, the capture runs on the simulated phone and every
  model says `synthetic-test` in its provenance and in the UI.
- **CPU only.** Fusion, meshing and baking run on the CPU (about 15–20 s on
  two desktop cores at fast settings). A phone would run fusion on the GPU.
- **Local social layer.** Accounts and posts live in an append-only journal on
  disk. The network service (auth, storage/CDN, push, moderation) is the next
  piece, behind the same `Op`s.
- **The surroundings are what was seen.** They stop where the camera stopped
  looking: no sky, no far side of a wall. Holes in a level floor (under the
  bench, in the person's shadow) are closed with the plane and painted from
  the floor around them.
- **Large movements are refused, not modelled.** A head turned mid-capture
  is flagged and its frames left out. The model is of the person holding
  still.
