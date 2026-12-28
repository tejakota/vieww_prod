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

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vieww::foundation::task::{AsyncValue, Inline, NoWaker, Spawn, Task};
use vieww::foundation::Image;
use vieww::network::{HttpClient, HttpRequest, HttpResponse, NetError, Url};

use crate::map::TileId;

type Fetch = Task<HttpResponse, NetError>;
type Decode = Task<Image, ()>;

/// The tiles on this phone: a folder of `z/x/y.png`, and the ones decoded
/// for the screen.
///
/// Reading, decoding and writing are the [`Spawn`]'s to do, never the
/// frame's: one 256-pixel PNG is several milliseconds, a finger drags a row
/// of them on screen at once, and the whole frame at 120 Hz is eight.
pub struct TileStore {
    dir: PathBuf,
    workers: Arc<dyn Spawn>,
    /// Decoded tiles, and the drawing that last wanted each. `None` is
    /// "looked, not there".
    decoded: RefCell<HashMap<TileId, (Option<Image>, u64)>>,
    decoding: RefCell<Vec<(TileId, Decode)>>,
    /// Tiles known to be on the phone, so that asking is not a system call
    /// for every tile of every frame.
    filed: RefCell<HashSet<TileId>>,
    drawing: Cell<u64>,
}

impl std::fmt::Debug for TileStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TileStore").field("dir", &self.dir).field("decoded", &self.decoded.borrow().len()).finish_non_exhaustive()
    }
}

fn read(path: &Path) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    vieww_image::codec::decode(&bytes).ok().map(vieww_image::codec::Decoded::into_image)
}

/// Written beside and renamed, so a tile is never half a file.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)
}

impl TileStore {
    /// Tiles kept decoded beyond what the last drawing showed: a phone's
    /// screen is a dozen or two, and the way back is as likely as the way on.
    const KEEP: usize = 64;

    /// A store that does its work where it is asked: tests and pictures.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::with_workers(dir, Arc::new(Inline))
    }

    /// A store that reads, decodes and writes on `workers`.
    #[must_use]
    pub fn with_workers(dir: impl Into<PathBuf>, workers: Arc<dyn Spawn>) -> Self {
        Self {
            dir: dir.into(),
            workers,
            decoded: RefCell::default(),
            decoding: RefCell::default(),
            filed: RefCell::default(),
            drawing: Cell::new(0),
        }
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
        if self.filed.borrow().contains(&tile) {
            return true;
        }
        let there = self.path(tile).is_file();
        if there {
            self.filed.borrow_mut().insert(tile);
        }
        there
    }

    /// Keep a tile's bytes.
    ///
    /// # Errors
    /// Whatever the file system says: a full disk, a folder that cannot be made.
    pub fn put(&self, tile: TileId, bytes: &[u8]) -> std::io::Result<()> {
        write(&self.path(tile), bytes)?;
        self.arrived(tile);
        Ok(())
    }

    /// `body` checked to be a picture and written down, beside the frames.
    /// Tell [`Self::arrived`] when it is done.
    fn file(&self, tile: TileId, body: Vec<u8>) -> Task<(), ()> {
        let path = self.path(tile);
        Task::spawn(&*self.workers, Arc::new(NoWaker), move || {
            vieww_image::codec::sniff(&body).ok_or(())?;
            write(&path, &body).map_err(|_| ())
        })
    }

    /// A tile is on the phone that was not, or is a newer one.
    fn arrived(&self, tile: TileId) {
        self.filed.borrow_mut().insert(tile);
        self.decoded.borrow_mut().remove(&tile);
        // One being read now may have looked before the file was there.
        self.decoding.borrow_mut().retain(|(t, _)| *t != tile);
    }

    /// The tile as a picture, if it is on the phone and is one, however long
    /// that takes. A frame wants [`Self::ready`].
    #[must_use]
    pub fn image(&self, tile: TileId) -> Option<Image> {
        if let Some((known, _)) = self.decoded.borrow().get(&tile) {
            return known.clone();
        }
        let image = read(&self.path(tile));
        self.keep(tile, image.clone());
        image
    }

    fn keep(&self, tile: TileId, image: Option<Image>) {
        self.decoded.borrow_mut().insert(tile, (image, self.drawing.get()));
    }

    /// A drawing of the map begins: what it does not ask for may be let go.
    pub fn begin_drawing(&self) {
        let now = self.drawing.get() + 1;
        self.drawing.set(now);
        let mut decoded = self.decoded.borrow_mut();
        if decoded.len() > Self::KEEP {
            // Longest unused first, and never what the last drawing showed,
            // however large the screen it filled.
            let mut idle: Vec<(u64, TileId)> = decoded.iter().filter(|(_, (_, used))| used + 1 < now).map(|(t, (_, used))| (*used, *t)).collect();
            idle.sort_unstable_by_key(|(used, t)| (*used, t.z, t.x, t.y));
            let extra = decoded.len() - Self::KEEP;
            for (_, tile) in idle.into_iter().take(extra) {
                decoded.remove(&tile);
            }
        }
    }

    /// The tile as a picture, if it is decoded; if not, that is started, and
    /// [`Self::land`] says when it is done.
    #[must_use]
    pub fn ready(&self, tile: TileId) -> Option<Image> {
        if let Some((known, used)) = self.decoded.borrow_mut().get_mut(&tile) {
            *used = self.drawing.get();
            return known.clone();
        }
        if self.decoding.borrow().iter().any(|(t, _)| *t == tile) {
            return None;
        }
        let path = self.path(tile);
        let mut work = Task::spawn(&*self.workers, Arc::new(NoWaker), move || read(&path).ok_or(()));
        if work.poll() {
            let image = work.value().ready().cloned();
            self.keep(tile, image.clone());
            return image;
        }
        self.decoding.borrow_mut().push((tile, work));
        None
    }

    /// The nearest decoded tile from further out that covers `tile`: what to
    /// show, larger and softer, until the tile itself is ready.
    #[must_use]
    pub fn stand_in(&self, tile: TileId) -> Option<(TileId, Image)> {
        let mut decoded = self.decoded.borrow_mut();
        let mut at = tile;
        for _ in 0..4 {
            if at.z == 0 {
                break;
            }
            at = TileId { z: at.z - 1, x: at.x / 2, y: at.y / 2 };
            if let Some((Some(image), used)) = decoded.get_mut(&at) {
                *used = self.drawing.get();
                return Some((at, image.clone()));
            }
        }
        None
    }

    /// Take in what has been decoded. `true` if there is something new to draw.
    pub fn land(&self) -> bool {
        let mut landed = Vec::new();
        self.decoding.borrow_mut().retain_mut(|(tile, work)| {
            let done = work.poll();
            if done {
                landed.push((*tile, work.value().ready().cloned()));
            }
            !done
        });
        let drawable = landed.iter().any(|(_, image)| image.is_some());
        for (tile, image) in landed {
            self.keep(tile, image);
        }
        drawable
    }

    /// Whether anything is being decoded.
    #[must_use]
    pub fn is_decoding(&self) -> bool {
        !self.decoding.borrow().is_empty()
    }

    /// Forget what was looked up, so tiles that have arrived since are seen.
    pub fn refresh(&self) {
        self.decoded.borrow_mut().retain(|_, (image, _)| image.is_some());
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

/// How far along a tile is.
enum Leg {
    /// On its way from the server.
    Fetching(Fetch),
    /// Here, and being written down.
    Filing(Task<(), ()>),
}

/// One region on its way to the phone.
///
/// Call [`Download::step`] each frame: it keeps a few requests in the air,
/// files what has landed, and skips what is already there — so a download
/// that was interrupted picks up where it stopped.
pub struct Download {
    template: String,
    queue: VecDeque<TileId>,
    flying: Vec<(TileId, Leg)>,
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
        for (tile, mut leg) in self.flying.drain(..) {
            if let Leg::Fetching(fetch) = &mut leg {
                fetch.poll();
                leg = match fetch.value() {
                    AsyncValue::Pending => {
                        still.push((tile, leg));
                        continue;
                    }
                    AsyncValue::Ready(response) if response.is_success() => Leg::Filing(store.file(tile, response.body.clone())),
                    _ => Leg::Filing(Task::failed(())),
                };
            }
            let Leg::Filing(filing) = &mut leg else { continue };
            filing.poll();
            let landed = match filing.value() {
                AsyncValue::Pending => {
                    still.push((tile, leg));
                    continue;
                }
                AsyncValue::Ready(()) => true,
                _ => false,
            };
            if landed {
                store.arrived(tile);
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
                Ok(url) => self.flying.push((tile, Leg::Fetching(client.send(HttpRequest::get(url).header("User-Agent", Self::AGENT))))),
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

    /// Runs nothing until told to: a worker that has not got to it yet.
    #[derive(Default, Clone)]
    struct Later(Arc<std::sync::Mutex<Vec<Box<dyn FnOnce() + Send>>>>);

    impl Spawn for Later {
        fn spawn(&self, work: Box<dyn FnOnce() + Send + 'static>) {
            self.0.lock().unwrap().push(work);
        }
    }

    impl Later {
        fn run(&self) -> usize {
            let work = std::mem::take(&mut *self.0.lock().unwrap());
            work.into_iter().map(|w| w()).count()
        }
    }

    #[test]
    fn a_frame_never_waits_for_a_tile() {
        let later = Later::default();
        let store = TileStore::with_workers(temp("later"), Arc::new(later.clone()));
        let near = TileId { z: 7, x: 91, y: 57 };
        let far = TileId { z: 6, x: 45, y: 28 };
        write(&store.path(near), &png()).unwrap();
        write(&store.path(far), &png()).unwrap();

        store.begin_drawing();
        assert!(store.ready(far).is_none(), "asked for, not waited for");
        assert!(store.ready(far).is_none() && store.is_decoding());
        assert_eq!(later.run(), 1, "and asked for once");
        assert!(store.land() && !store.is_decoding());
        assert!(store.ready(far).is_some());

        // Closer in, the tile further out stands in until this one is ready.
        assert!(store.ready(near).is_none());
        assert_eq!(store.stand_in(near).map(|(t, _)| t), Some(far));
        later.run();
        assert!(store.land() && store.ready(near).is_some());

        // Fetched: written down by the workers too, and then seen, even by a
        // look that began before it was there.
        let new = TileId { z: 7, x: 92, y: 57 };
        let client = MemoryClient::new().route("/7/92/57.png", |_| HttpResponse::ok(png()));
        let mut download = Download::new("http://tiles.test/{z}/{x}/{y}.png", vec![new]);
        assert!(store.ready(new).is_none());
        download.step(&client, &store);
        download.step(&client, &store);
        assert!(!download.finished() && !store.has(new), "not written yet");
        later.run();
        download.step(&client, &store);
        assert!(download.finished() && store.has(new));
        store.land();
        assert!(store.ready(new).is_none(), "read again, now that it is there");
        later.run();
        assert!(store.land() && store.ready(new).is_some());
        let _ = std::fs::remove_dir_all(store.dir());
    }

    #[test]
    fn what_is_on_screen_is_kept_and_the_longest_unused_goes_first() {
        let store = TileStore::new(temp("keep"));
        let tile = |x: u32| TileId { z: 9, x, y: 1 };
        for x in 0..90 {
            write(&store.path(tile(x)), &png()).unwrap();
        }
        // A wide screen shows more than are otherwise kept, twice over.
        for _ in 0..2 {
            store.begin_drawing();
            assert!((0..80).all(|x| store.ready(tile(x)).is_some()));
        }
        assert_eq!(store.decoded.borrow().len(), 80, "none was let go while showing");
        // It moves on to the last twenty; the oldest go, those stay.
        for _ in 0..3 {
            store.begin_drawing();
            assert!((70..90).all(|x| store.ready(tile(x)).is_some()));
        }
        assert_eq!(store.decoded.borrow().len(), TileStore::KEEP);
        assert!((70..90).all(|x| store.decoded.borrow().contains_key(&tile(x))));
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
