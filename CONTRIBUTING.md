# Contributing to vieww

Bug reports, fixes, documentation and examples are all welcome. For a new
feature or a change to a public API, open an issue first, so nobody spends a
week on something that will not be merged.

## Set up

The framework is the Cargo workspace in `vieww_base/`. `rustup` installs the
pinned toolchain the first time you run `cargo` there.

```sh
sudo apt install libx11-dev libxkbcommon-dev libwayland-dev libvulkan1 \
  libasound2-dev libudev-dev pkg-config          # Debian, Ubuntu
cd vieww_base
cargo test -p vieww-widget                       # one crate
cargo run --release -p fixtures -- /tmp/gallery  # every screen, as pictures
```

## Before you open a pull request

```sh
cd vieww_base
ci/check/checks.sh --quick
```

It runs what CI runs: formatting, lints, docs, the oldest supported Rust,
licences and every test. The first run takes a while and about 30 GB of disk.
It reports every failure at the end, not only the first.

CI is started by hand, so a pull request has no checks until a maintainer
starts them.

## What a change needs

- **A test** that fails without it.
- **A line in [`CHANGELOG.md`](vieww_base/CHANGELOG.md)** under `[Unreleased]`,
  if someone using vieww would notice.
- **The same pixels.** The CPU renderer's output is compared byte for byte. If
  you mean to change it, say so with a `Pixels-Changed:` line in the commit
  message ([the rule](vieww_base/docs/FIDELITY.md)).
- **Honest comments.** Say why, not what. If something does not work on a
  platform yet, say that rather than pretend it succeeded.
- **Few dependencies.** Give the reason for a new one beside it in
  `Cargo.toml`.

## Find your way

- [Architecture](vieww_base/docs/architecture/README.md): why the crates are
  shaped as they are.
- [`PENDING.md`](vieww_base/PENDING.md): every known gap, with where to start.
- [`ci/README.md`](ci/README.md): how the checks are put together.

## Licence of your work

Contributions are under [Apache-2.0](LICENSE), as its section 5 sets out. Only
send work you have the right to give. Everyone taking part follows the
[code of conduct](CODE_OF_CONDUCT.md).
