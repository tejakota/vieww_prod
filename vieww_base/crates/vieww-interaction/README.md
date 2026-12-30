<!-- Written by ci/release/crate-files.py. Delete this line to keep your own edits. -->

# vieww-interaction

Input the render tree does not already own: keyboard shortcut/accelerator tables, a named-action command registry, and the portable half of outbound drag-and-drop — sitting beside vieww-gestures rather than inside vieww-render, so an application can bind a shortcut or register a command with no tree, no frame and no window in sight.

This crate is one layer of [vieww](https://github.com/tejakota/vieww_prod), a UI framework for Rust. To build
an application, start with the [`vieww`](https://crates.io/crates/vieww) crate
and [the guide](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/docs/guide/README.md); depend on `vieww-interaction` directly when
this layer is all you need.

- [API documentation](https://docs.rs/vieww-interaction)
- [Changelog](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/CHANGELOG.md)

Every vieww crate has the same version. Before 1.0, a minor release may break
the API and a patch release does not. The oldest supported Rust is
1.89.

## Licence

[Apache-2.0](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/LICENSE).
