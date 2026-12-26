# strandfield

Strandfield: a home services prototype (heating and cooling, pool, pest
control) built on vieww. A sign-in screen with a feature slideshow, then
twelve connected sections on sample data for a fictional Arizona company.
No real data, no server.

The sections share one model, so a change in one shows in the others:

- **Dispatch** only assigns a technician who is trained for the trade and
  whose licence is current (**Team and licences** renews it).
- **Technician app**: set off (the customer gets an on-the-way text, if they
  agreed to texts under **Customers**), arrive, work the checklist, add a
  photo, use parts. A job cannot be completed without checklist and photo.
- Parts used come off **Inventory**; low stock is flagged and reordered.
- A completed job appears under **Invoices** with labour, the parts used and
  the plan member's discount already worked out.
- An approved **Quote**, an answered **Request** and a due **Maintenance
  plan** visit each create a job on the dispatch board.
- **Dashboard** lists everything that needs attention and links to the
  section that resolves it; **Activity log** records who did what.

It is real HTML through vieww's DOM backend. The design system, shell,
gestures, stylesheets and fonts come from `../kit`:

- light and dark themes (the moon or sun button; follows the device at first);
- a service-area map with trucks that move as jobs progress, and the day as
  lanes per technician;
- drag a waiting ticket onto a technician's lane to assign it;
- a phone-framed technician app with a slide-to-complete control;
- charts on Today, Invoices and Maintenance plans;
- a sign-in page whose preview plays a job from waiting to invoiced.

The map is a schematic drawn in CSS, not real map tiles, and the job photos
are illustrations. About 385 KB of wasm (145 KB gzipped).

## Get the website files

**From CI:** Actions → **3 · Build** → Run workflow → Project `strandfield`,
platform web. The run's artifact `site-strandfield` is the whole site:

    index.html
    strand.css  icons.css    the design system and icons
    strand.js                pointer gestures
    strandfield.js           the wasm loader
    strandfield_bg.wasm      the application
    fonts/

Unzip it and upload the folder as it is to Cloudflare Pages or any other
static host.

**Locally:**

```sh
rustup target add wasm32-unknown-unknown
prototypes/strandfield/build-site.sh        # -> prototypes/strandfield/dist/
```

## Work on it

```sh
cd prototypes/strandfield
cargo test                                          # the rules in src/model.rs
cargo run --example html -- out.html 2              # one section as an HTML file
cargo run --example html -- out.html 12 narrow      # the sign-in screen, phone layout
```

`src/model.rs` holds the sample data and every rule; `src/pages.rs` the
twelve screens; `src/lib.rs` the name, colours, section list and slideshow.
