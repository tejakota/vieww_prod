# strandcare

Strandcare: a home care prototype built on vieww. A sign-in screen with a
live preview, then thirteen connected sections on sample data for a
fictional agency. No real data, no server.

The sections share one model, so a change in one shows in the others:

- **Scheduling** will not book a caregiver whose certificate has expired
  (**Workforce compliance** renews it).
- **Visit verification** is the caregiver's phone: check in, tick the care
  plan, slide to check out. It works offline (the Online button beside Sign
  out) and syncs later. Checking out counts the hours against the client's
  authorisation.
- **Clinical notes**: a completed visit needs a note before **Billing**
  marks it ready to bill. Dictation needs the client's consent.
- **Clinical photos** can be shared with the family only when both consents
  are on file under **Client records**; turn family sharing off and the
  **Family portal** shows nothing.
- **Care plans** tasks appear on the caregiver's phone straight away.
- **Assistant** drafts the next message for each open issue; **Audit log**
  records every action.

It is real HTML through vieww's DOM backend. The design system, shell,
gestures, stylesheets and fonts come from `../kit`, in its teal
`brand-care` colours, with light and dark themes. About 383 KB of wasm
(150 KB gzipped).

An earlier version of this prototype also drew itself on a canvas with
vieww's own rasteriser; that build was retired when the website moved to
HTML and is in the repository's history. The canvas work it prompted
(`vieww-platform-web`'s browser bridge and WebGPU path) is still in
`vieww_base`.

## Get the website files

**From CI:** Actions → **3 · Build** → Run workflow → Project `strandcare`,
platform web. The run's artifact `site-strandcare` is the whole site:

    index.html
    strand.css  icons.css    the design system and icons
    strand.js                pointer gestures
    strandcare.js            the wasm loader
    strandcare_bg.wasm       the application
    fonts/

Unzip it and upload the folder as it is to Cloudflare Pages or any other
static host.

**Locally:**

```sh
rustup target add wasm32-unknown-unknown
prototypes/strandcare/build-site.sh        # -> prototypes/strandcare/dist/
```

## Work on it

```sh
cd prototypes/strandcare
cargo run --example html -- out.html 3              # one section as an HTML file
cargo run --example html -- out.html 13 narrow      # the sign-in screen, phone layout
```

`src/model.rs` holds the sample data and every rule; `src/pages.rs` the
thirteen screens; `src/lib.rs` the name, section list and sign-in pitch.
