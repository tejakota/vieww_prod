# Architecture

```text
 phone (ARKit / ARCore, not yet written)      three-sim (the simulated phone)
   colour + depth + confidence + pose               same RgbdFrame
                    \                               /
                     v                             v
                  three-capture     guided capture: moment → ring 1 → ring 2
                        |           prompts, target angles, sharpness / speed /
                        |           distance gates, "they moved"
                        v
                  three-recon       per frame: ICP tracking against the model,
                        |           TSDF fusion (1 cm); on finish: fusion at 5 mm,
                        |           closed mesh of the person, atlas, exposure
                        |           matching, texture; surroundings fused in the
                        |           world at 3 cm, open mesh, floor completed,
                        |           painted with the person as occluder; the moment
                        v
                  three-core        Moment { mesh, surroundings, front_loop,
                        |                    provenance, home, poster }
                        v
                  three-format      .3 v2 — META MESH ATLS POST [LOOP] [ENVM ENVA]
                        |
           +------------+-------------+
           v                          v
     three-social               three-viewer      Orbit (Blender turntable, zoom
     Op state machine,          to the pinch point, pan, flick, fly home) +
     journal store,             CPU renderer (subject + surroundings in one
     3D-only publishing         depth buffer, the loop near the front)
           \                          /
            v                        v
                  three-app (vieww)  feed · viewer · comments · explore ·
                                     profiles · activity · create
```

## Frames of reference

- **The device's world** is +y up, in metres, as ARKit / ARCore report it.
  The camera is +x right, +y down, +z forward. A `Pose` is camera-to-world.
- **The model frame** is the device's world at the first capture frame. The
  person's model is fused relative to the person: tracking estimates the
  camera relative to them, so a turn-in-place capture and a little sway both
  come out right. The surroundings are fused with the device's own poses,
  because the walls don't turn with the person. The two line up because at
  the first frame the person's pose is the identity.
- **The published model** is normalised: the person's axis at x = z = 0, the
  lowest point at y = 0, and the first capture view looking from +z, so yaw 0
  is always the front.

## Why these choices

- **Fuse the person relative to the person.** Tracking with ICP against the
  model so far makes the person the reference. A turn-in-place capture is
  then the same problem as a walk-around, and small rigid sway is absorbed.
- **Fuse the surroundings with the device's poses.** Using the
  person-relative poses would carry the person's sway to the walls: a 1.5°
  sway moves a wall 3 m away by 8 cm. ICP against the sparse, distant
  surroundings was tried and drifted, landing at a 61 mm median error
  against 1.5 mm with the device's poses.
- **A closed mesh for the person, an open one for the place.** Unseen space
  inside the person's cylinder is decided by a vote of six axis directions,
  so the body closes and the pocket under a bench stays open. The
  surroundings keep only surfaces that were seen from both sides of their
  zero crossing. A level floor is the one exception: its holes, within the
  floor that was seen, are closed with its plane.
- **Matched exposure before painting.** Phones re-expose as the background
  changes. Points that several photos see give each photo a gain per
  channel, so the texture isn't patchy.
