# vieww

A UI framework for Rust that draws every pixel itself: one widget tree for
Linux, Windows, macOS, Android, iOS and the web, with a CPU renderer and a GPU
renderer that are tested against each other.

![An editor with a command palette over blurred glass, drawn by vieww](docs/images/editor.png)

```rust
use vieww::prelude::*;
use vieww_platform_winit::App;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    App::new().title("Counter").run(|driver| {
        let count = driver.elements().runtime().signal(0i32);
        driver.set_root(Counter { count });
    })?;
    Ok(())
}

#[derive(Debug)]
struct Counter {
    count: Signal<i32>,
}

#[widget]
impl Counter {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        // Reading the signal subscribes this widget to it.
        let value = self.count.get();
        let count = self.count.clone();

        Container::new()
            .padding(EdgeInsets::all(24.0))
            .child(Flex::column().children(children![
                Text::new(format!("Count: {value}")),
                SizedBox::height(12.0),
                Button::new("Add one").on_pressed(move || count.update(|n| *n += 1)),
            ]))
    }
}
```

Press the button and only `Counter` rebuilds.

## Status

**vieww is an early release (0.1).** The API will change between minor
versions. It is good enough to build with and too young to bet a product on
without reading [what is missing](vieww_base/PENDING.md).

| Platform | Where it has run | Still open |
|---|---|---|
| Linux | A laptop (Wayland, X11), CI | Screen readers are not proven |
| Android | Phones, an emulator, TalkBack | Slow first frame on some phones |
| Windows | A laptop (Direct3D 12), CI | Screen readers are not proven; installers are unsigned |
| macOS | A Mac (Metal), CI | Installers are neither signed nor notarized |
| iOS | iPhones through device clouds, a simulator | VoiceOver has not been tried |
| Web | Chromium, Firefox, WebKit | Canvas by default; WebGPU is optional |

A window draws on the CPU unless you ask otherwise: `App::prefer_gpu()` uses
the GPU, and `App::auto_rasterizer()` measures both on the device and keeps
the faster.

## Start

You need Rust 1.89 or newer. On Debian or Ubuntu, install the windowing
packages too:

```sh
sudo apt install libx11-dev libxkbcommon-dev libwayland-dev libvulkan1
```

Then make a project from a checkout:

```sh
git clone --depth 1 https://github.com/tejakota/vieww_prod
cd vieww_prod/vieww_base
cargo run -p vieww-cli -- new my-app
cd my-app
cargo run
```

Once the crates are on crates.io, `cargo install vieww-cli` and
`vieww new my-app` do the same with no checkout.

Next: [the guide](vieww_base/docs/guide/README.md), from an empty directory to
widgets, state, layout, theming, testing and accessibility.

## What is in it

- **Widgets and state.** A retained tree with signals: a write rebuilds the
  widgets that read it and nothing else.
- **Text.** Real shaping, bidirectional text, font fallback and colour emoji.
- **Motion.** Springs, gestures, shared elements, and frames that repaint only
  what changed.
- **Two renderers.** A CPU rasterizer, and GPU paths on Vulkan, Metal, Direct3D
  12 and WebGPU, held to the CPU's pixels by tests.
- **Tools.** Hot reload that keeps state, an inspector, headless tests and
  golden images.
- **More, each in its own crate:** audio, 3D, charts, canvas, physics,
  networking and Lottie.

![A card growing into a detail page](docs/images/shared-element.gif)

## Find your way around

| Folder | What it holds |
|---|---|
| [`vieww_base/`](vieww_base/README.md) | The framework: crates, examples, docs, and vieww Studio, its editor |
| [`vieww_base/examples/`](vieww_base/examples) | One small program per feature |
| [`apps/`](apps/README.md) | Real applications built on it |
| [`receipts/`](receipts/README.md) | Benchmark records, with the machine and commit behind each |
| [`docs/ARTIFACTS.md`](docs/ARTIFACTS.md) | Films and rendered experiments made with vieww |

## Take part

Read [CONTRIBUTING.md](CONTRIBUTING.md) before a pull request. Report a
security problem privately, as [SECURITY.md](SECURITY.md) says.

## Licence

[Apache-2.0](LICENSE). Bundled fonts and some audio codec code carry their own
terms, listed in [THIRD_PARTY.md](THIRD_PARTY.md).
