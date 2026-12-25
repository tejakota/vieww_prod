# What a phone adapter must deliver

The iPhone column is implemented: `crates/three-app/src/arkit.rs` reads the
sensor, `device.rs` converts it. The Android column is not (see TRACKER.md).

Everything after the camera is platform-independent and tested. A device
adapter turns one camera frame into a `three_core::RgbdFrame`:

| field | iPhone (ARKit) | Android (ARCore) |
|---|---|---|
| `color` | `ARFrame.capturedImage` (YCbCr → RGB, scaled to about 720 px tall) | `Frame.acquireCameraImage()` |
| `color_k` | `ARCamera.intrinsics`, scaled with the image | `Camera.getImageIntrinsics()` |
| `depth`, confidence | `ARFrame.sceneDepth` (+ `confidenceMap`), 256×192 | `Frame.acquireDepthImage16Bits()` + `acquireRawDepthConfidenceImage()` |
| `depth_k` | colour intrinsics scaled to the depth size | `getTextureIntrinsics()` scaled |
| `pose` | `ARCamera.transform`, converted to +y up, camera +z forward / +y down | `Camera.getPose()`, the same conversion |
| `tracking` | `ARCamera.trackingState` | `Camera.getTrackingState()` |
| `source` | `Lidar` | `ArcoreDepth` |

Notes:

- **Lock exposure and white balance** once the moment begins, where the
  platform allows it (ARKit 6:
  `configurableCaptureDeviceForPrimaryCamera`). Reconstruction matches
  exposure anyway; locking makes the matching small.
- **Depth confidence** maps onto 0 (drop), 1 (low weight) and 2 (full weight).
  The simulated phone marks silhouettes 0, as LiDAR does.
- Feed frames at the camera rate. The capture keeps what it needs: every
  second tracked frame's depth, and the sharpest photo per direction.
- The pose convention matters most. `three-sim` produces exactly the frames
  an adapter must produce, so a correct adapter passes the same tests as the
  simulated phone: `cargo test -p three-capture`.
