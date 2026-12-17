# Roadmap

## Done (this rebuild)

- [x] Real 3D: tracking, fusion, closed meshing and texturing of the person,
      all the way round, measured against ground truth.
- [x] The surroundings: the place around the person, fused, meshed open and
      painted, with the floor completed under the bench and in the person's
      shadow.
- [x] Tolerance of a living subject: rigid sway absorbed, larger moves
      flagged ("they moved") and left out.
- [x] Exposure and white-balance matching across photos.
- [x] The guided capture, with walk-around and turn-in-place modes.
- [x] `.3` v2, with optional surroundings.
- [x] The viewer: Blender-style orbit, pinch zoom to a point, pan, flick,
      double-tap home, the moment near the front.
- [x] The social app: feed, viewer, comments, explore and search, profiles
      with privacy, activity, create → capture → build → caption → share.

## Next

- [ ] **Device adapters** (see `DEVICE-ADAPTERS.md`): ARKit on iPhone Pro
      (LiDAR scene depth + world tracking), ARCore Depth API on Android. Lock
      exposure and white balance during the rings where the platform allows.
- [ ] GPU fusion and raycasting (Metal / Vulkan compute). The CPU path
      takes 15–20 s at fast settings.
- [ ] Network service behind `three-social`'s `Op`s: auth, media storage
      and CDN with progressive `.3` loading, push, moderation.
- [ ] Non-rigid capture (a person who can't hold still): per-part tracking
      or a body model.
- [ ] Wall and sky completion beyond the floor plane, clearly marked as
      inferred.
