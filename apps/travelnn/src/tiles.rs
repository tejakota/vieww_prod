//! Detail tiles: kept on the phone, fetched a region at a time.
//!
//! This is the one part of the app that uses the network, and it asks a
//! server for exactly one thing: map tiles, by number. No account, no
//! location, no trip — a tile request says which square of the map was
//! wanted and nothing about who wanted it or why.
//!
//! # Which server
//!
//! There is deliberately no default. Public OpenStreetMap tile servers
//! forbid bulk downloading, which is what an offline pack is; the address
//! has to be a server that permits it (your own, or a provider's plan that
//! allows offline use). Until one is set the app runs on its built-in map.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use vieww::foundation::task::AsyncValue;
use vieww::foundation::Image;
use vieww::network::{HttpClient, HttpRequest, HttpResponse, NetError, Url};

use crate::map::TileId;

type Fetch = vieww::foundation::task::Task<HttpResponse, NetError>;

/// The tiles on this phone: a folder of `z/x/y.png`, and the ones decoded
/// for the screen.
#[derive(Debug)]
pub struct TileStore {
    dir: PathBuf,
    /// Decoded tiles, most recently wanted last. `None` is "looked, not there".
    decoded: RefCell<HashMap<TileId, Option<Image>>>,
    order: RefCell<VecDeque<TileId>>,
}

impl TileStore {
    /// Tiles kept decoded: a phone screen shows a dozen at a time.
    const KEEP: usize = 48;

    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), decoded: RefCell::default(), order: RefCell::default() }
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, tile: TileId) -> PathBuf {
        self.dir.join(tile.z.to_string()).join(tile.x.to_string()).join(format!("{}.png", tile.y))
    }

    #[must_use]
    pub fn has(&self, tile: TileId) -> bool {
        self.path(tile).is_file()
    }

    /// Keep a tile's bytes.
    ///
    /// # Errors
    /// Whatever the file system says: a full disk, a folder that cannot be made.
    pub fn put(&self, tile: TileId, bytes: &[u8]) -> std::io::Result<()> {
        let path = self.path(tile);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Written beside and renamed, so a tile is never half a file.
        let partial = path.with_extension("part");
        std::fs::write(&partial, bytes)?;
        std::fs::rename(&partial, &path)?;
        self.decoded.borrow_mut().remove(&tile);
        Ok(())
    }

    /// The tile as a picture, if it is on the phone and is one.
    #[must_use]
    pub fn image(&self, tile: TileId) -> Option<Image> {
        if let Some(known) = self.decoded.borrow().get(&tile) {
            return known.clone();
        }
        let image = std::fs::read(self.path(tile))
            .ok()
            .and_then(|bytes| vieww_image::codec::decode(&bytes).ok())
            .map(vieww_image::codec::Decoded::into_image);
        self.decoded.borrow_mut().insert(tile, image.clone());
        let mut order = self.order.borrow_mut();
        order.push_back(tile);
        while order.len() > Self::KEEP {
            if let Some(old) = order.pop_front() {
                self.decoded.borrow_mut().remove(&old);
            }
        }
        image
    }

    /// Forget what was looked up, so tiles that have arrived since are seen.
    pub fn refresh(&self) {
        self.decoded.borrow_mut().retain(|_, image| image.is_some());
    }
}

/// How a download is going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub done: u64,
    pub failed: u64,
    pub total: u64,
}

impl Progress {
    #[must_use]
    pub const fn finished(&self) -> bool {
        self.done + self.failed >= self.total
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            1.0
        } else {
            (self.done + self.failed) as f32 / self.total as f32
        }
    }
}

/// One region on its way to the phone.
///
/// Call [`Download::step`] each frame: it keeps a few requests in the air,
/// files what has landed, and skips what is already there — so a download
/// that was interrupted picks up where it stopped.
pub struct Download {
    template: String,
    queue: VecDeque<TileId>,
    flying: Vec<(TileId, Fetch)>,
    lost: Vec<TileId>,
    /// Requests in the air at once.
    pub at_once: usize,
    pub progress: Progress,
}

impl std::fmt::Debug for Download {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Download").field("progress", &self.progress).finish_non_exhaustive()
    }
}

impl Download {
    /// Requests in the air at once: polite to a server, and enough.
    pub const AT_ONCE: usize = 4;
    /// Who is asking: tile servers (OpenStreetMap's among them) want an
    /// app to say.
    pub const AGENT: &'static str = "travelnn/0.1 (+https://github.com/tejakota/vieww_prod)";

    /// Ask for exactly these and no longer for anything else not yet in
    /// the air: for tiles fetched as the map is looked at, where what was
    /// wanted a moment ago may have been panned away from.
    pub fn want(&mut self, tiles: impl IntoIterator<Item = TileId>) {
        self.queue = tiles.into_iter().filter(|t| !self.flying.iter().any(|(f, _)| f == t)).collect();
    }

    /// The tiles that have just failed, since last asked.
    pub fn take_failed(&mut self) -> Vec<TileId> {
        std::mem::take(&mut self.lost)
    }

    #[must_use]
    pub fn new(template: &str, tiles: Vec<TileId>) -> Self {
        let total = tiles.len() as u64;
        Self {
            template: template.to_owned(),
            queue: tiles.into(),
            flying: Vec::new(),
            lost: Vec::new(),
            at_once: Self::AT_ONCE,
            progress: Progress { done: 0, failed: 0, total },
        }
    }

    /// Move the download along. `true` if anything changed.
    pub fn step(&mut self, client: &dyn HttpClient, store: &TileStore) -> bool {
        let mut changed = false;
        let mut still = Vec::with_capacity(self.flying.len());
        for (tile, mut fetch) in self.flying.drain(..) {
            fetch.poll();
            let landed = match fetch.value() {
                AsyncValue::Pending => {
                    still.push((tile, fetch));
                    continue;
                }
                AsyncValue::Ready(response) => {
                    response.is_success()
                        && vieww_image::codec::sniff(&response.body).is_some()
                        && store.put(tile, &response.body).is_ok()
                }
                _ => false,
            };
            if landed {
                self.progress.done += 1;
            } else {
                self.progress.failed += 1;
                self.lost.push(tile);
            }
            changed = true;
        }
        self.flying = still;
        while self.flying.len() < self.at_once {
            let Some(tile) = self.queue.pop_front() else {
                break;
            };
            changed = true;
            if store.has(tile) {
                self.progress.done += 1;
                continue;
            }
            match Url::parse(&tile.url(&self.template)) {
                Ok(url) => self.flying.push((tile, client.send(HttpRequest::get(url).header("User-Agent", Self::AGENT)))),
                Err(_) => self.progress.failed += 1,
            }
        }
        changed
    }

    /// The address tiles are asked for at.
    #[must_use]
    pub fn template(&self) -> &str {
        &self.template
    }

    #[must_use]
    pub fn finished(&self) -> bool {
        self.queue.is_empty() && self.flying.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{pack_tiles, Detail, REGIONS};
    use vieww::network::MemoryClient;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("travelnn-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn png() -> Vec<u8> {
        vieww_image::codec::png::encode(2, 2, &[200, 180, 140, 255].repeat(4))
    }

    #[test]
    fn a_region_downloads_and_is_then_on_the_phone() {
        let store = TileStore::new(temp("download"));
        let goa = REGIONS.iter().find(|r| r.name == "Goa").unwrap();
        let tiles = pack_tiles(goa, Detail::Overview);
        let mut client = MemoryClient::new();
        for tile in &tiles {
            client = client.route(format!("/{}/{}/{}.png", tile.z, tile.x, tile.y), |_| HttpResponse::ok(png()));
        }
        let mut download = Download::new("http://tiles.test/{z}/{x}/{y}.png", tiles.clone());
        let mut steps = 0;
        while !download.finished() {
            download.step(&client, &store);
            steps += 1;
            assert!(steps < 10_000);
        }
        assert_eq!(download.progress, Progress { done: tiles.len() as u64, failed: 0, total: tiles.len() as u64 });
        assert!(download.progress.finished());
        assert!(tiles.iter().all(|t| store.has(*t)));
        let image = store.image(tiles[0]).expect("a tile that is there is a picture");
        assert_eq!((image.width(), image.height()), (2, 2));
        assert_eq!(client.requests().len(), tiles.len(), "each tile was asked for once");
        assert!(client.requests().iter().all(|r| r.url.query().is_none()), "and nothing else was said");

        // Again: everything is there, so nothing is asked for.
        let mut again = Download::new("http://tiles.test/{z}/{x}/{y}.png", tiles.clone());
        while !again.finished() {
            again.step(&client, &store);
        }
        assert_eq!(client.requests().len(), tiles.len());
        assert_eq!(again.progress.done, tiles.len() as u64);
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn what_is_not_a_tile_is_not_kept() {
        let store = TileStore::new(temp("refuse"));
        let tiles = vec![TileId { z: 6, x: 45, y: 28 }, TileId { z: 6, x: 46, y: 28 }, TileId { z: 6, x: 47, y: 28 }];
        let client = MemoryClient::new()
            .route("/6/45/28.png", |_| HttpResponse::status(404, "no"))
            .route("/6/46/28.png", |_| HttpResponse::ok("<html>sign in to continue</html>"));
        let mut download = Download::new("http://tiles.test/{z}/{x}/{y}.png", tiles.clone());
        while !download.finished() {
            download.step(&client, &store);
        }
        assert_eq!(download.progress, Progress { done: 0, failed: 3, total: 3 });
        assert!(tiles.iter().all(|t| !store.has(*t)));
        assert!(store.image(tiles[0]).is_none());
        // A tile that arrives later is seen after a refresh.
        store.put(tiles[0], &png()).unwrap();
        assert!(store.image(tiles[0]).is_some());
        let _ = std::fs::remove_dir_all(store.dir());
    }
}
