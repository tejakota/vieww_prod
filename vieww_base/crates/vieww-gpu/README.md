<!-- Written by ci/release/crate-files.py. Delete this line to keep your own edits. -->

# vieww-gpu

The GPU execution layer: a brutally small backend-agnostic HAL (Device/Queue/Buffer/Texture/Pipeline/Encoder/Fence/Surface), a resource virtualization layer, and CPU-side geometry prep (tessellation, batching, instancing) shared by every backend.

This crate is one layer of [vieww](https://github.com/tejakota/vieww_prod), a UI framework for Rust. To build
an application, start with the [`vieww`](https://crates.io/crates/vieww) crate
and [the guide](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/docs/guide/README.md); depend on `vieww-gpu` directly when
this layer is all you need.

- [API documentation](https://docs.rs/vieww-gpu)
- [Changelog](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/CHANGELOG.md)

Every vieww crate has the same version. Before 1.0, a minor release may break
the API and a patch release does not. The oldest supported Rust is
1.89.

## Licence

[Apache-2.0](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/LICENSE).
