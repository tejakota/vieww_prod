# vieww

A UI framework for Rust that draws every pixel itself: one widget tree for
Linux, Windows, macOS, Android, iOS and the web.

![An editor with a command palette over blurred glass, drawn by vieww](https://raw.githubusercontent.com/tejakota/vieww_prod/main/docs/images/editor.png)

**This is an early release.** Minor versions may break the API until 1.0, and
[some things are missing](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/PENDING.md).

## Start

```sh
cargo install vieww-cli
vieww new my-app
cd my-app
cargo run
```

On Debian or Ubuntu, first
`sudo apt install libx11-dev libxkbcommon-dev libwayland-dev libvulkan1`.

```rust
use vieww::prelude::*;

#[derive(Debug)]
struct Counter {
    count: Signal<i32>,
}

#[widget]
impl Counter {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        // Reading the signal subscribes this widget to it, and only it.
        let value = self.count.get();
        let count = self.count.clone();

        Flex::column().children(children![
            Text::new(format!("Count: {value}")),
            Button::new("Add one").on_pressed(move || count.update(|n| *n += 1)),
        ])
    }
}
```

This crate is the widgets, the state and everything around them. The window
comes from [`vieww-platform-winit`](https://crates.io/crates/vieww-platform-winit),
which `vieww new` adds for you.

**Adding it to a project by hand?** Copy the `[profile.dev.package.…]` lines
from a generated `Cargo.toml` as well, or debug builds draw about ten times
slower.

## Features

| Feature | Adds |
|---|---|
| `tls` | `https://` and `wss://` in `vieww::network` |
| `native` | The CPU renderer without a window, for tests and pictures. `vieww-platform-winit` turns it on. |

## More

- [The guide](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/docs/guide/README.md)
- [API documentation](https://docs.rs/vieww)
- [Examples](https://github.com/tejakota/vieww_prod/tree/main/vieww_base/examples)
- [Changelog](https://github.com/tejakota/vieww_prod/blob/main/vieww_base/CHANGELOG.md)

The oldest supported Rust is 1.89.

## Licence

[Apache-2.0](https://github.com/tejakota/vieww_prod/blob/main/LICENSE). Bundled
fonts and some audio codec code carry
[their own terms](https://github.com/tejakota/vieww_prod/blob/main/THIRD_PARTY.md).
