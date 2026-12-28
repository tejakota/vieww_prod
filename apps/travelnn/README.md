# travelnn

Trips planned from the leave you actually have. Built on vieww, like every
app in this folder: one crate, a desktop binary and an Android `cdylib`, on
`vieww-ui-kit`'s motion (`flow`) and sensor (`sense`) layers.

```sh
cargo run                                  # the app in a window
cargo test                                 # 57 unit, 21 screen and 8 account tests
(cd crypto && cargo test)                  # 16: key agreement, ratchet, vault, groups
(cd worker && npx wrangler dev)            # the API and site as a Cloudflare Worker, locally
(cd server && cargo test)                  # 11: the API; and Qdrant itself with
                                           #     TRAVELNN_TEST_QDRANT=http://127.0.0.1:6333
                                           #     (and TRAVELNN_TEST_QDRANT_KEY, for one with a key)
web/build.sh                               # the website, into web/dist
cargo run --example shots -- /tmp/shots    # every screen as a PNG
```

## The website

The same crate builds for the browser (`web/build.sh`), **browser-native**:

* **The pages are real elements.** `vieww-platform-web-dom` walks the same
  widget tree the phone draws and emits HTML and CSS (`src/dom.rs` is the
  frame around the screens; the screens are the ones in `screens.rs`). The
  browser lays out, scrolls, draws the text, animates and takes the typing,
  so text is selectable and searchable, fields are the browser's own, and a
  page costs nothing to scroll. Icons and drawings are the same vieww
  painters, exported as SVG.
* **The map is a canvas.** It is the one part that is pixels: a second
  instance of the app showing only the map, on a canvas the size of the
  window behind the pages, paired with the first (`App::pair`). It repaints
  when the map moves and at no other time.

The layout follows the window:

* **Phone widths** get the phone app: a page and the tabs along the bottom.
* **16:9 laptops** (900 px and wider, and at least 1.25 times as wide as
  tall) get a rail on the left, the tab showing as a column, and the map
  beside it all the time, framing the plan on offer or the trip open. On the
  Map tab the map takes the whole window.

**The base map is OpenStreetMap.** Its tiles are the browser's own images in
a layer under the canvas, placed as the view moves, with the
"© OpenStreetMap contributors" credit; the canvas above draws the route, the
places and the rings. Where no tile arrives (offline, or a page that may not
load remote images) the built-in outline is drawn instead. To use another
tile server set `window.TRAVELNN_TILES = "https://…/{z}/{x}/{y}.png"` before
the script; `""` keeps the built-in map.

The site talks to the API at `/v1` on its own address (`travelnn-server
--site web/dist` serves both), or at `window.TRAVELNN_API`. Where there is no
server it says so and offers a look round without an account.

`web/style.css` holds what a widget tree has no word for (entrances, hover,
press, the scrollers). `cargo run --example domshots -- out` writes every
page as static HTML, to look at without a wasm build.

This needed three additions to `vieww-platform-web-dom`: a sized `Painting`
becomes an SVG image; an image whose source changes is updated; and a box of
fixed size passes that size to its one child, as tight constraints do.

## What it does

| | |
|---|---|
| **Leave calendar** | India's 2027 gazetted holidays preloaded; tap a working day to take it off; weekend rule (Sat+Sun, alternate Saturdays, Sunday only); leaves-a-year stepper; paste a company holiday list (CSV, table, free text or `.ics`). |
| **Bridge finder** | `leave::windows`: every break that starts and ends on days already off, for a leave budget, best first. Three leaves around Holi and Good Friday 2027 is nine days. |
| **Auto planning** | `plan::auto_plan`: picks a place for the month, the wish list and the time (nobody flies for a weekend), fills the rest with places a short hop away, orders the shortest loop. Shake the phone, or tap shuffle, for another. |
| **Custom planning** | The same `Trip`: add and remove places, a day more or less at each, shortest-route button, add from the map. It says by how many days a trip does not fit. |
| **Map** | Web Mercator, pan, pinch and wheel zoom about the fingers, coast after a fling, tap a place. Reach rings: half a day by road, and a night's journey. |
| **Offline** | The base map (India's outline, 49 places, routes) is in the binary and needs no network, ever. Detail tiles download a state at a time at three levels of detail. |
| **Group planning** | Start a group, add people by username. Members see which days each is free and how many leaves are left (not why), the finder shows breaks that suit everyone, and a trip can be put to the group. All of it sealed to the group. |
| **Travel history** | Past trips, with totals, and the places been to marked on the map. |

## Holiday lists from a file

`src/files/` reads the list a company sends out: PDF, Excel (`.xlsx`, `.xlsm`
and the older `.xls`), and also CSV, `.ics` and the web tables some portals
call `.xls`. The readers are written for this app, on vieww's own DEFLATE.
The file is read on the device and goes nowhere. What was found is shown
first, and used only when the person says so.

* A PDF only says where letters go, so rows and cells are rebuilt from
  positions. A **scanned** PDF has no text and is refused, as is a file
  **locked with a password**; each says why.
* The name column is found by its heading or by which cells differ from row
  to row. `tests/files/` holds the same list from LibreOffice, ReportLab,
  Chrome and openpyxl; they must all read alike.
* Only the website has a file chooser so far. The phone and desktop builds
  still paste: vieww has no file picker, and `Host::pick` is where one goes.

## Accounts, and what leaves the device

Sign-in is by username and password, and it is required wherever a server is
configured: the site uses its own address, and the phone and desktop builds
use `SERVER` in `src/lib.rs` (`TRAVELNN_SERVER=https://host` for another,
`TRAVELNN_SERVER=off` for none).

```
 app / site ──(ciphertext only)──▶ travelnn-server (Rust) ──▶ Qdrant
```

### On Cloudflare

`worker/` is the same API as a Cloudflare Worker (Rust, compiled to
WebAssembly), which also serves the website's files: one deployment, one
address, the site at `/` and the API at `/v1`.

```sh
web/build.sh                              # the site, into web/dist
cd worker
npx wrangler login                        # once
npx wrangler secret put QDRANT_URL        # paste the cluster's endpoint
npx wrangler secret put QDRANT_KEY        # paste the cluster's API key
npx wrangler secret put QDRANT_COLLECTION # what to call the collection: travelnn
npx wrangler secret put SERVER_SECRET     # paste: openssl rand -hex 32
npx wrangler deploy                       # prints https://travelnn.<you>.workers.dev
```

Where the database is, its key and the collection's name are kept by
Cloudflare and are in no file that is committed. `npx wrangler dev` runs it on this machine, reading the
secrets from `worker/.dev.vars` (git-ignored; `.dev.vars.example` is the
blank). The phone and desktop app use it with
`TRAVELNN_SERVER=https://travelnn.<you>.workers.dev`.

Needs: `rustup target add wasm32-unknown-unknown`, Node for wrangler, and a
`wasm-bindgen` CLI for `web/build.sh`. The Worker is about 0.4 MB and the
site's largest file about 5.4 MB, inside the free plan's limits.

Workers run as many copies in many places and keep nothing between
requests, so the API keeps nothing in memory: login attempts are counted in
Qdrant, and whatever must not be overwritten (a username, a vault, a group,
a one-time prekey) is written with Qdrant's conditional upsert
(`update_mode`, `update_filter`; Qdrant 1.17 or later), so of two writers
who read the same thing only one writes. On an older Qdrant the condition
is checked by the server instead, which is safe for one copy only.

#### By hand, with no command line

`pages/build.sh` makes a folder (`pages/upload`) to drop on Cloudflare Pages
in the dashboard: the website, and the API as one `_worker.js`. Pages' drag
and drop takes no WebAssembly module beside the script, so the same Rust is
compiled to WebAssembly and translated to JavaScript (`wasm2js`). Each
request gets its own instance of it. Set the secrets `QDRANT_URL`,
`QDRANT_KEY` and `QDRANT_COLLECTION` in the project's settings (and, if
wanted, `SERVER_SECRET`), then upload the folder again: settings reach only
deployments made after them. `node pages/test.mjs` tests the built file.

### Running the server yourself

The same API as a program, for a machine of your own:

With **Qdrant Cloud**: take the cluster's endpoint and an API key from the
cloud console (the key belongs in the environment, not on the command line,
where other users of the machine could read it):

```sh
cd server
export TRAVELNN_QDRANT=https://<cluster-id>.<region>.<provider>.cloud.qdrant.io:6333
export TRAVELNN_QDRANT_KEY=<the cluster's API key>
export TRAVELNN_SECRET=$(openssl rand -hex 32)   # keep it: see below
cargo run --release -- --listen 0.0.0.0:443 --site ../web/dist \
    --cert fullchain.pem --key privkey.pem
```

The same settings can live in `server/.env` (see `.env.example`), read when
the server starts from that folder; it is git-ignored, and then the command
is only `cargo run --release -- --site ../web/dist`. A Qdrant Cloud address
given without a port gets `:6333`.

With your own Qdrant it is `--qdrant http://127.0.0.1:6333` and no key.
`--memory` keeps everything in memory, to try it.

| Setting | Flag | Environment | |
|---|---|---|---|
| Qdrant's address | `--qdrant` | `TRAVELNN_QDRANT` | `https://…:6333` for the cloud |
| Qdrant's API key | `--qdrant-key` | `TRAVELNN_QDRANT_KEY` | sent as the `api-key` header |
| Collection | `--collection` | `TRAVELNN_COLLECTION` | `travelnn` if not given |
| Where to listen | `--listen` | `TRAVELNN_LISTEN` | `127.0.0.1:8787` if not given |
| The website's files | `--site` | `TRAVELNN_SITE` | served beside the API at `/v1` |
| Certificate and key | `--cert`, `--key` | `TRAVELNN_CERT`, `TRAVELNN_KEY` | PEM files; with them the server answers https itself |
| Server secret | | `TRAVELNN_SECRET` | 64 hex digits. It makes the decoy answer for usernames that do not exist the same each time; without it one is made at each start |

What the server does in Qdrant, on its first start and after:

* It makes **one collection** (`travelnn`) **with no vectors**
  (`{"vectors": {}}`): the points are payload only, because what is stored is
  ciphertext and there is nothing in it to search by meaning.
* It makes **three payload indexes**: keyword on `kind` and `tags`, integer
  on `rev` (the count of writes, which conditional writes filter on), so "the
  mail waiting for this user" and "the groups this user is in" are filtered
  scrolls, not scans.
* **Every document is one point**: `payload = { kind, key, tags, doc, rev,
  stamps }`, where `kind` is `account`, `session`, `attempts`, `vault`,
  `keys`, `mail` or `group`.
  The point's id is a UUID made from a hash of the kind and key, so writing
  a document again replaces it.
* Writes use `wait=true`: a write that has been answered has happened.

Nothing needs making by hand in the cloud console: a cluster and a key are
enough. The API key needs write access to that collection (and, the first
time, the right to create it).

Everything that leaves the device is encrypted on it first (`crypto/`, written
for this app from the published Signal specifications and built on the
RustCrypto primitives; none of Signal's code is used):

| What | How |
|---|---|
| **Password** | Never sent. Argon2id over it and a per-account salt, then HKDF, gives a login key and a vault key. The server sees the login key only, and stores its hash. |
| **Calendar, trips, history** (the vault) | AES-256-GCM under the vault key, bound to the username. Versioned, so two devices cannot silently overwrite each other. |
| **Person to person** (handing over a group's key) | X3DH key agreement (X25519, signed prekey, one-time prekeys) then the Double Ratchet, as in Signal. |
| **Groups** | One secret per group, as with Signal's sender keys, delivered to each member over their pairwise session; every write is sealed under it. Removing a member replaces the secret for whoever is left. |
| **Identity** | The first key seen for a username is pinned; a different one later is refused. Each account shows its key's fingerprint to compare. |

What the server and Qdrant can see: usernames, who is in which group, sizes
and times. What they cannot: the password, holidays, leaves, trips, places,
group names, free days. The browser test checks the stored points for
exactly that.

Qdrant is used as the document store: one payload-only collection, keyword
indexes on `kind` and `tags`, point ids derived from kind and key.

**Travel history** is the trips whose dates have passed: places been to,
days away, kilometres, and suns on the map. It is part of the vault.

Map tiles are the one thing fetched in the clear, as tiles must be.

## HTTPS

The phone and desktop builds use vieww's own transport with its `tls`
feature (added to `vieww-network` for this app: rustls, TLS 1.2 and 1.3,
Mozilla's root certificates carried in the binary, the server's name
checked). So the server and the tiles are reached over `https://`.
`TRAVELNN_CA=ca.pem` adds a private certificate authority, for a server
whose certificate is not from a public one. The website uses the browser's.

## Known gaps

* **The crypto has had no outside review.** It follows the Signal
  specifications and has its own tests; have it audited before trusting it
  with other people's data. A forgotten password cannot be recovered, by design.
* **Offline packs need a tile server that allows downloads.** The map itself
  is OpenStreetMap's, fetched as it is looked at and kept on the phone;
  OpenStreetMap's own servers do not allow a region to be taken in bulk, so
  the app refuses that until another server is set. The tile cache is not
  trimmed yet.
* **Not yet deployed to Cloudflare by me.** The Worker and the Pages upload
  were run in Cloudflare's local runtime (`wrangler dev`, `wrangler pages dev`) against a local Qdrant, with
  the whole browser test passing; it has not been deployed to an account or
  pointed at Qdrant Cloud from here.
* **The outline is a sketch.** About 130 points, for trip planning. It is not
  a survey and not for navigation; replace it with Survey of India-compliant
  boundary data before release.
* **Holiday list is 2027.** Other years come in through import.
* **Holiday import is paste, not a file picker**, and codes are text, not QR.
* **No "you are here".** Location is not requested.
* **Not yet run on a device.** Rendered and driven headless on Linux, and the
  site in desktop Chrome, only; Android and iOS builds have not been made,
  and touch has not been tried on real hardware.
* Light theme only.
