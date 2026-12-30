<!-- Written by ci/release/crate-files.py. Delete this line to keep your own edits. -->

# vieww-plugin-macros

The #[vieww_plugin] registration macro: generates the extern "C" entry point vieww-plugin's host loader looks for, so a plugin author writes one attribute instead of hand-rolling the ABI's export shape.

This crate is one layer of [vieww](https://github.com/tejakota/vieww_prod), a UI framework for Rust. To build
an application, start with the [`vieww`](https://crates.io/crates/vieww) crate
and [the guide](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/docs/guide/README.md); depend on `vieww-plugin-macros` directly when
this layer is all you need.

- [API documentation](https://docs.rs/vieww-plugin-macros)
- [Changelog](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/CHANGELOG.md)

Every vieww crate has the same version. Before 1.0, a minor release may break
the API and a patch release does not. The oldest supported Rust is
1.89.

## Licence

[Apache-2.0](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/LICENSE).
