<!-- Written by ci/release/crate-files.py. Delete this line to keep your own edits. -->

# vieww-audio-macros

#[realtime]: marks a vieww-audio render function as real-time — rejects allocating and blocking calls at compile time, and opens a checked real-time section for the debug allocator.

This crate is one layer of [vieww](https://github.com/tejakota/vieww_prod), a UI framework for Rust. To build
an application, start with the [`vieww`](https://crates.io/crates/vieww) crate
and [the guide](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/docs/guide/README.md); depend on `vieww-audio-macros` directly when
this layer is all you need.

- [API documentation](https://docs.rs/vieww-audio-macros)
- [Changelog](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/CHANGELOG.md)

Every vieww crate has the same version. Before 1.0, a minor release may break
the API and a patch release does not. The oldest supported Rust is
1.89.

## Licence

[Apache-2.0](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/LICENSE).
