# Third-party work in this repository

vieww is under [Apache-2.0](LICENSE). These parts come from others and keep
their own terms. Rust dependencies are not listed here: `cargo deny list` and
the release's SBOM name each one with its licence.

| What | Where | Terms |
|---|---|---|
| DejaVu Sans, DejaVu Sans Mono (subsets) | `vieww_base/crates/vieww-text/assets/` | [Bitstream Vera licence](vieww_base/crates/vieww-text/assets/DejaVuSans-LICENSE.txt) |
| Noto Serif SC (subset, named `NotoSansCJK-subset.ttf`) | `vieww_base/crates/vieww-text/assets/` | [SIL OFL 1.1](vieww_base/crates/vieww-text/assets/NotoSansCJK-LICENSE.txt) |
| Noto Serif SC, Noto Color Emoji (subsets) | `vieww_base/examples/test-text-fidelity/assets/` | [SIL OFL 1.1](vieww_base/examples/test-text-fidelity/assets/Noto-LICENSE.txt) |
| Geist, Geist Mono | `assets/fonts/` and `web/fonts/` of the apps and sites | SIL OFL 1.1, as `Geist-LICENSE.txt` beside them |
| Inter | `assets/fonts/` of `apps/u` and `examples/lumen` | SIL OFL 1.1, as `Inter-LICENSE.txt` beside them |
| Opus decoder, a port of libopus | `vieww_base/crates/vieww-audio/src/codec/opusdec/` | [BSD-3-Clause](vieww_base/crates/vieww-audio/tools/LICENSE-libopus.txt) |
| Codec tables for MP3, AAC, HE-AAC and Vorbis | `vieww_base/crates/vieww-audio/src/codec/` | [Each source and its licence](vieww_base/crates/vieww-audio/tools/THIRD_PARTY.md) |

**If you ship an application,** its binary holds the fonts embedded by
`vieww-text`, and the audio codecs if you use them. Put their notices among
your own. Some audio formats are also covered by patents:
[what is known about each](vieww_base/crates/vieww-audio/PATENTS.md).

## Cheyi (`apps/cheyi`)

- The hand's shape and joints, `assets/hand/hand.glb`: the generic hand of
  the WebXR input profiles (`@webxr-input-profiles/assets` 1.0.20), MIT,
  Copyright (c) 2019 Amazon. `assets/hand/LICENSE.txt`.
- Baloo 2 and Hind, SIL Open Font License 1.1. `assets/fonts/`.
