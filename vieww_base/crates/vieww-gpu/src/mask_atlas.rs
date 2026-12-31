//! Coverage masks for shaped clips and shadow silhouettes, packed into one
//! `R8` texture.
//!
//! # Why not the glyph atlas
//!
//! A glyph is small, lives for the whole session and is keyed by something
//! that repeats every frame. A clip mask is panel-sized and keyed by where the
//! panel *is* — a list that scrolls produces a new mask every frame. Putting
//! those into [`crate::Atlas`], which never evicts, would fill it in seconds
//! and turn every glyph after that into a coverage gap.
//!
//! So masks get their own texture with a frame-scoped lifetime:
//!
//! - [`MaskAtlas::begin_frame`] starts a frame. If the atlas is more than half
//!   full, it is **compacted**: rebuilt with only the entries the *previous*
//!   frame used. A steady screen keeps all of its masks and uploads nothing.
//! - Within a frame, entries are never moved — vertices already emitted hold
//!   their texel offsets — so a frame that runs out of room grows the texture
//!   (to [`MaskAtlas::MAX_SIDE`]) rather than evicting.
//! - A mask that cannot fit even then is a reported gap, never a dropped clip.
//!
//! # How a draw addresses a mask
//!
//! Masks are fetched with `textureLoad` at an integer texel, not sampled: a
//! fragment at device pixel `p` reads `p - offset`, where
//! `offset = device_origin - atlas_origin`. One fragment, one texel, no
//! filtering — the same exactness argument `crate::atlas` makes for glyphs.

use std::hash::{DefaultHasher, Hash, Hasher};
use vieww_foundation::FastMap;

/// How many recent frames' masks a compaction keeps: those used by any of
/// the last four frames, not only the last one.
///
/// A list scrolling by a fractional number of device pixels alternates
/// between pairs of sub-pixel phases for its cards' shadows (the quarter
/// pixels `vieww_paint`'s shadow cache keys by): what one frame uses, the
/// next does not, and the one after uses again. Keeping only the previous
/// frame's masks dropped half the cards' shadows at every compaction — and
/// an animated shadow beside them, a new mask every frame, made compactions
/// frequent.
const KEEP_FRAMES: u64 = 4;

/// How many recent frames' masks a compaction keeps of those that have been
/// used before: about two seconds' worth.
///
/// A mask drawn in several frames is one that comes back, though not in every
/// frame: a floating letter visits its four sub-pixel phases in turn, and
/// stays on one for longer than [`KEEP_FRAMES`] at the top of its rise. Beside
/// a shape that turns, which is a new mask every frame and fills the atlas
/// with ones never drawn again, a compaction came every sixteen frames and
/// threw the letter's away with them: 2 ms of planning, then 13.
const KEEP_REUSED_FRAMES: u64 = 120;

/// Where a mask was placed, and the device pixel its first texel covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskSlot {
    /// Device-space top-left of the patch.
    pub device_x: i32,
    pub device_y: i32,
    /// Texel top-left inside the atlas.
    pub atlas_x: u32,
    pub atlas_y: u32,
    pub width: u32,
    pub height: u32,
}

impl MaskSlot {
    /// `device - atlas`: what a fragment subtracts from its pixel position to
    /// find its texel.
    #[must_use]
    #[expect(clippy::cast_precision_loss, reason = "texel coordinates < 2^24")]
    pub fn fetch_offset(&self) -> [f32; 2] {
        [
            (self.device_x - self.atlas_x as i32) as f32,
            (self.device_y - self.atlas_y as i32) as f32,
        ]
    }
}

/// A content key: a hash of everything that determines the mask's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MaskKey(pub u64);

impl MaskKey {
    /// Hash anything hashable into a key.
    #[must_use]
    pub fn of(value: &impl Hash) -> Self {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        Self(hasher.finish())
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    device_x: i32,
    device_y: i32,
    last_used: u64,
    /// Drawn in more than one frame.
    reused: bool,
}

impl Entry {
    /// Marked drawn in `frame`.
    fn touch(&mut self, frame: u64) {
        self.reused |= self.last_used != frame;
        self.last_used = frame;
    }

    /// Whether a compaction after `previous` keeps it, `reused` ones for
    /// that many frames.
    const fn live(&self, previous: u64, reused: u64) -> bool {
        let keep = if self.reused || reused < KEEP_FRAMES {
            reused
        } else {
            KEEP_FRAMES
        };
        self.last_used + keep > previous
    }
}

/// A rectangle of the texture nothing has been put in.
#[derive(Debug, Clone, Copy)]
struct Free {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// See the module doc.
pub struct MaskAtlas {
    /// Time this frame has spent making and placing masks it did not have.
    spent: std::time::Duration,
    side: u32,
    texels: Vec<u8>,
    entries: FastMap<MaskKey, Entry>,
    /// What is left to pack into: see [`Self::place`].
    free: Vec<Free>,
    /// Texels handed out since the last compaction, padding included.
    claimed: u64,
    /// A mask did not fit, or the next frame's will not, and the texture can
    /// grow no further: the next frame compacts if that frees anything,
    /// however little has been packed.
    tight: bool,
    /// What this frame has taken so far: texels, and the widest and tallest
    /// mask. What the next frame is likely to ask for.
    taking: (u64, u32, u32),
    used_texels: u64,
    frame: u64,
    version: u64,
    /// Rectangles (`x, y, width, height`) blitted since [`Self::begin_frame`]
    /// — what a texture already holding `dirty_base` needs to catch up. See
    /// [`Self::changes_since`].
    dirty: Vec<[u32; 4]>,
    /// The version the texels had when `dirty` started recording.
    dirty_base: u64,
    /// Set when this frame rewrote the texture wholesale (a compaction or a
    /// grow): `dirty` no longer describes the difference.
    dirty_full: bool,
}

/// What a backend holding some earlier version of a [`MaskAtlas`] must upload
/// to match it — the answer to "which texels changed", so that a mask that is
/// new every frame costs its own bytes instead of the whole texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskChanges<'a> {
    /// Nothing: the texture is current.
    None,
    /// Only these rectangles (`x, y, width, height`, in texels) differ from
    /// the version the backend holds.
    Regions(&'a [[u32; 4]]),
    /// Upload everything — the texture was rebuilt, resized, or the backend's
    /// copy is from before this frame began.
    Full,
}

impl std::fmt::Debug for MaskAtlas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaskAtlas")
            .field("side", &self.side)
            .field("masks", &self.entries.len())
            .field("version", &self.version)
            .finish()
    }
}

impl Default for MaskAtlas {
    fn default() -> Self {
        Self::new()
    }
}

impl MaskAtlas {
    pub const INITIAL_SIDE: u32 = 256;
    pub const MAX_SIDE: u32 = 4096;
    const PAD: u32 = 1;

    #[must_use]
    pub fn new() -> Self {
        Self {
            spent: std::time::Duration::ZERO,
            side: Self::INITIAL_SIDE,
            texels: vec![0; (Self::INITIAL_SIDE * Self::INITIAL_SIDE) as usize],
            entries: FastMap::default(),
            free: vec![Free {
                x: 0,
                y: 0,
                width: Self::INITIAL_SIDE,
                height: Self::INITIAL_SIDE,
            }],
            claimed: 0,
            tight: false,
            taking: (0, 0, 0),
            used_texels: 0,
            frame: 1,
            version: 0,
            dirty: Vec::new(),
            dirty_base: 0,
            dirty_full: true,
        }
        .with_fresh_version()
    }

    fn with_fresh_version(mut self) -> Self {
        self.version = crate::generation::next();
        self.dirty_base = self.version;
        self
    }

    /// What a backend whose texture holds `held` (the [`Self::version`] it
    /// last uploaded, `None` if it has never uploaded) must send to match.
    ///
    /// # Why this is exact
    ///
    /// Texels change in exactly three places: a new mask's blit, a
    /// compaction, and a grow. `begin_frame` starts recording with the
    /// version the texels had at that moment; every blit after it appends its
    /// rectangle; a compaction or grow marks the frame as a full rewrite. So a
    /// texture that holds precisely the start-of-frame version differs from
    /// the current texels in the recorded rectangles and nowhere else.
    /// Anything else — a backend that skipped a frame, a first upload, a
    /// rebuilt texture — is [`MaskChanges::Full`], which is always correct.
    #[must_use]
    pub fn changes_since(&self, held: Option<u64>) -> MaskChanges<'_> {
        match held {
            Some(v) if v == self.version => MaskChanges::None,
            Some(v) if v == self.dirty_base && !self.dirty_full => {
                MaskChanges::Regions(&self.dirty)
            }
            _ => MaskChanges::Full,
        }
    }

    #[must_use]
    pub const fn side(&self) -> u32 {
        self.side
    }
    #[must_use]
    pub fn texels(&self) -> &[u8] {
        &self.texels
    }
    /// Changes whenever the texels do; a backend re-uploads on a change.
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }
    /// Time this frame has spent making masks it did not already hold.
    #[must_use]
    pub const fn spent(&self) -> std::time::Duration {
        self.spent
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    /// Texels packed since the last compaction, dead masks included.
    #[must_use]
    pub const fn used_texels(&self) -> u64 {
        self.used_texels
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Start a frame; compacts if more than half the texture is in use. See
    /// the module doc.
    pub fn begin_frame(&mut self) {
        self.spent = std::time::Duration::ZERO;
        let previous = self.frame;
        self.frame += 1;
        self.dirty.clear();
        self.dirty_base = self.version;
        self.dirty_full = false;
        // **Compact when packing has advanced far *and* most of it is dead.**
        //
        // Packing never reuses a dead mask's space, so what runs a churning
        // atlas out of room is what has been handed out, not the texels still
        // in use. This used to test only `used_texels * 2 > capacity`, and an
        // animated shape — a new mask every frame — never got there: the
        // packing ran out first, the atlas *grew* (keeping every dead mask),
        // and kept growing to `MAX_SIDE` with a few dozen masks in it, each
        // grow a full-texture upload. `examples/anim_paths` measured 4096^2
        // for three moving shapes.
        //
        // That alone is not enough either: right after a compaction the live
        // set can keep it past half on its own, and compacting every frame is
        // a full upload every frame. So the second condition is that at least
        // half of what has been packed belongs to masks the previous frame
        // did not use — a compaction then always frees at least half.
        //
        // Three quarters handed out rather than half: a compaction is a
        // whole-texture upload (`changes_since` reports `Full`), and waiting
        // longer halves how often one happens. `anim_paths`, 120 frames: one
        // rotating panel went from 39 full uploads to 20 and 1.62 MB a frame
        // to 1.02 MB on average; three moving shapes 30 -> 21, 2.50 -> 1.91 MB.
        //
        // Or a mask did not fit last frame ([`Self::tight`]): what is left is
        // in pieces too small for what is being asked for.
        //
        // Or there is not room for two more frames like the last one. A page
        // of moving shapes takes a megapixel a frame, and found the atlas
        // full in the middle of a frame, where nothing can be moved: that
        // frame was the CPU's. Asked here, a frame early, it is a compaction.
        let capacity = u64::from(self.side) * u64::from(self.side);
        let (took, widest, tallest) = std::mem::take(&mut self.taking);
        let room = capacity - self.claimed.min(capacity);
        // In one piece: a rectangle its widest and tallest would both fit,
        // with room for all of it twice.
        let fits = widest == 0
            || self.free.iter().any(|f| {
                f.width > widest
                    && f.height > tallest
                    && u64::from(f.width) * u64::from(f.height) >= took * 2
            });
        if self.side >= Self::MAX_SIDE && (room < took * 2 || !fits) {
            self.tight = true;
        }
        let pressed = self.claimed * 4 > capacity * 3;
        if !pressed && !self.tight {
            return;
        }
        // At the largest size there is no growing out of it: the next mask
        // that does not fit is a frame the GPU cannot draw at all, which
        // costs far more than an upload. There, a quarter dead is enough.
        let mostly_live = |reused: u64| {
            let live: u64 = self
                .entries
                .values()
                .filter(|e| e.live(previous, reused))
                .map(|e| u64::from(e.width) * u64::from(e.height))
                .sum();
            if self.side >= Self::MAX_SIDE {
                live * 4 > self.used_texels * 3
            } else {
                live * 2 > self.used_texels
            }
        };
        // Those that come back are kept for longer, unless they are what
        // fills the atlas: a long list leaves many behind it.
        // Out of room for what is being asked for, there is no waiting: the
        // ones that come back are kept if they leave half the texture free,
        // and otherwise go with the rest. SnapSearch closing a photo kept
        // five megatexels of them, three quarters of what was packed and so
        // "mostly live", and every shadow of the next fifteen frames was
        // refused: fifteen frames drawn by the CPU.
        let reused = if self.tight {
            let kept = |frames: u64| -> u64 {
                self.entries
                    .values()
                    .filter(|e| e.live(previous, frames))
                    .map(|e| u64::from(e.width) * u64::from(e.height))
                    .sum()
            };
            // The longest memory that, with two more frames like the last,
            // fills no more than half the texture; and when a few frames'
            // masks are more than that (a screen-sized clip that changes
            // shape every frame is two and a half megatexels a frame), only
            // the last frame's.
            [KEEP_REUSED_FRAMES, KEEP_FRAMES]
                .into_iter()
                .find(|&frames| (kept(frames) + took * 2) * 2 <= capacity)
                .unwrap_or(1)
        } else if !mostly_live(KEEP_REUSED_FRAMES) {
            KEEP_REUSED_FRAMES
        } else if !mostly_live(KEEP_FRAMES) {
            KEEP_FRAMES
        } else {
            return;
        };
        let live = self
            .entries
            .values()
            .filter(|e| e.live(previous, reused))
            .count();
        if live == self.entries.len() {
            // Everything is live: compaction would free nothing. Asked again
            // when something next does not fit.
            self.tight = false;
            return;
        }
        let mut keep: Vec<(MaskKey, Entry, Vec<u8>)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.live(previous, reused))
            .map(|(k, e)| (*k, *e, self.copy_out(e)))
            .collect();
        self.reset(self.side);
        self.dirty_full = true;
        // Tallest first, so masks of one height lie side by side. The key
        // only breaks ties, to keep the packing repeatable.
        keep.sort_by_key(|(key, e, _)| (std::cmp::Reverse((e.height, e.width)), key.0));
        for (key, entry, bytes) in keep {
            if let Some(placed) = self.place(entry.width, entry.height, &bytes) {
                self.entries.insert(
                    key,
                    Entry {
                        device_x: entry.device_x,
                        device_y: entry.device_y,
                        last_used: entry.last_used,
                        reused: entry.reused,
                        ..placed
                    },
                );
            }
        }
        // Putting them back is not this frame's asking.
        self.taking = (0, 0, 0);
        self.version = crate::generation::next();
    }

    /// Whether a mask was refused for want of room since the last compaction.
    #[must_use]
    pub const fn refused(&self) -> bool {
        self.tight
    }

    /// Throw out every mask this frame has not drawn, in the middle of the
    /// frame. `false` when there are none, and nothing was done.
    ///
    /// **Every slot handed out this frame is void after this**: whoever calls
    /// plans the frame again from its start. That is the one way out of a
    /// frame that asks for more than is left. A compaction a frame early
    /// ([`Self::begin_frame`]) can only guess at what the next frame wants,
    /// and a new screen wants everything at once: SnapSearch's wall coming
    /// back from a search asked for forty tiles' shadows in one frame of a
    /// texture three quarters full of the last screen's.
    pub fn make_room(&mut self) -> bool {
        let frame = self.frame;
        let stale = self.entries.values().any(|e| e.last_used != frame);
        if !stale {
            return false;
        }
        let mut keep: Vec<(MaskKey, Entry, Vec<u8>)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.last_used == frame)
            .map(|(k, e)| (*k, *e, self.copy_out(e)))
            .collect();
        self.reset(self.side);
        self.dirty_full = true;
        keep.sort_by_key(|(key, e, _)| (std::cmp::Reverse((e.height, e.width)), key.0));
        for (key, entry, bytes) in keep {
            if let Some(placed) = self.place(entry.width, entry.height, &bytes) {
                self.entries.insert(
                    key,
                    Entry {
                        device_x: entry.device_x,
                        device_y: entry.device_y,
                        last_used: entry.last_used,
                        reused: entry.reused,
                        ..placed
                    },
                );
            }
        }
        self.taking = (0, 0, 0);
        self.version = crate::generation::next();
        true
    }

    /// The mask for `key` if it is resident, marked used this frame —
    /// [`Self::get_or_insert`] without the build, for callers whose build
    /// needs to read this atlas.
    pub fn get(&mut self, key: MaskKey) -> Option<MaskSlot> {
        let frame = self.frame;
        let entry = self.entries.get_mut(&key)?;
        entry.touch(frame);
        Some(slot(entry))
    }

    /// The mask for `key`, building it with `build` on a miss.
    ///
    /// `build` returns `(device_x, device_y, width, height, alpha)`. `None`
    /// when the mask is empty or cannot fit.
    pub fn get_or_insert(
        &mut self,
        key: MaskKey,
        build: impl FnOnce() -> Option<(i32, i32, u32, u32, Vec<u8>)>,
    ) -> Option<MaskSlot> {
        let frame = self.frame;
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.touch(frame);
            return Some(slot(entry));
        }
        let making = std::time::Instant::now();
        let built = build();
        let placed = built.and_then(|(device_x, device_y, width, height, alpha)| {
            if width == 0 || height == 0 {
                return None;
            }
            debug_assert_eq!(alpha.len(), width as usize * height as usize);
            loop {
                if let Some(placed) = self.place(width, height, &alpha) {
                    break Some((device_x, device_y, placed));
                }
                if self.side >= Self::MAX_SIDE {
                    self.tight = true;
                    break None;
                }
                self.grow();
            }
        });
        self.spent += making.elapsed();
        let (device_x, device_y, placed) = placed?;
        let entry = Entry {
            device_x,
            device_y,
            last_used: frame,
            reused: false,
            ..placed
        };
        self.entries.insert(key, entry);
        self.version = crate::generation::next();
        Some(slot(&entry))
    }

    fn copy_out(&self, e: &Entry) -> Vec<u8> {
        let mut out = Vec::with_capacity(e.width as usize * e.height as usize);
        for row in 0..e.height {
            let from = ((e.y + row) * self.side + e.x) as usize;
            out.extend_from_slice(&self.texels[from..from + e.width as usize]);
        }
        out
    }

    fn reset(&mut self, side: u32) {
        if self.side == side {
            self.texels.fill(0);
        } else {
            self.side = side;
            self.texels = vec![0; (side * side) as usize];
        }
        self.entries.clear();
        self.free.clear();
        self.free.push(Free {
            x: 0,
            y: 0,
            width: side,
            height: side,
        });
        self.claimed = 0;
        self.tight = false;
        self.used_texels = 0;
    }

    fn grow(&mut self) {
        let old: Vec<(MaskKey, Entry, Vec<u8>)> = self
            .entries
            .iter()
            .map(|(k, e)| (*k, *e, self.copy_out(e)))
            .collect();
        let (was, side) = (self.side, (self.side * 2).min(Self::MAX_SIDE));
        let (free, claimed) = (std::mem::take(&mut self.free), self.claimed);
        self.reset(side);
        // What was free still is, and so is everything beside and below the
        // old texture. With nothing in it, it is one piece again: a first
        // mask the size of a screen grows the texture four times on its way
        // in, and the pieces of those left no room for a second.
        self.free = if old.is_empty() { Vec::new() } else { free };
        if old.is_empty() {
            self.free.push(Free {
                x: 0,
                y: 0,
                width: side,
                height: side,
            });
        } else {
            self.free.push(Free {
                x: was,
                y: 0,
                width: side - was,
                height: side,
            });
            self.free.push(Free {
                x: 0,
                y: was,
                width: was,
                height: side - was,
            });
        }
        self.claimed = claimed;
        // **The mask atlas' grow stays a full rewrite, unlike the other three
        // atlases' `grew`.** Two reasons, both specific to how this atlas
        // works: the grow re-blits every live entry (below), so the frame's
        // rectangles would balloon to the whole live set rather than the new
        // masks — more upload than the dirty-rect scheme exists to save — and
        // the `reset` zeroes texels the old texture still holds, so carrying
        // the old texture across would leave stale bytes where the atlas has
        // zeros: invisible to any draw (a dead mask is never sampled again)
        // but not the *exact* difference `changes_since` promises. The mask
        // atlas' pressure valve is compaction, not growth; the three atlases
        // that grow as their only resize are the ones that carry.
        self.dirty_full = true;
        // Slots handed out earlier this frame are already baked into vertices
        // as texel offsets, so a grow must not move them: every old entry is
        // copied to *its own* texel position in the larger texture.
        let mut old = old;
        old.sort_by_key(|(_, e, _)| (e.y, e.x));
        for (key, entry, bytes) in old {
            let placed = self.place_at(entry.x, entry.y, entry.width, entry.height, &bytes);
            self.entries.insert(
                key,
                Entry {
                    device_x: entry.device_x,
                    device_y: entry.device_y,
                    last_used: entry.last_used,
                    reused: entry.reused,
                    ..placed
                },
            );
        }
        self.version = crate::generation::next();
    }

    /// Put a patch back at its own position (used by `grow` to keep slots
    /// stable). Its room is already taken out of [`Self::free`].
    fn place_at(&mut self, x: u32, y: u32, width: u32, height: u32, alpha: &[u8]) -> Entry {
        self.blit(x, y, width, height, alpha);
        self.used_texels += u64::from(width) * u64::from(height);
        Entry {
            x,
            y,
            width,
            height,
            device_x: 0,
            device_y: 0,
            last_used: 0,
            reused: false,
        }
    }

    /// Room for `width` x `height` and its padding, taken out of what is
    /// free.
    ///
    /// # Why not rows
    ///
    /// This packed in rows across the whole texture, each as tall as its
    /// first mask and open to masks at least half as tall. The masks of a
    /// phone's screen are not of a few heights. A sheet's rounded clip is cut
    /// into its corners and two edge strips ([`crate::scene`]'s `clip_cells`):
    /// 43 by 590, 43 by 814, 80 by 1808. Each strip opened a row its own
    /// height and 4096 wide and sat alone in it. upxcale's photo picker on a
    /// Galaxy S23 Ultra (1080 by 2316) was refused room for a strip with
    /// 3691 of 4096 rows claimed and **an eighth of the texels used**; the
    /// frame went to the CPU, every frame of the sheet's slide (62 frames a
    /// second where the CPU alone drew 87; Firebase, 2026-12-30).
    ///
    /// So: the free rectangle it fits most snugly (least left over on its
    /// tighter side), cut in two — the guillotine packer, best short side
    /// fit. A strip takes a strip's width off one
    /// edge and the next one goes under it. Nothing is ever merged back; a
    /// compaction starts again from one rectangle.
    fn place(&mut self, width: u32, height: u32, alpha: &[u8]) -> Option<Entry> {
        let (w, h) = (width + Self::PAD, height + Self::PAD);
        let (index, at) = self
            .free
            .iter()
            .enumerate()
            .filter(|(_, f)| f.width >= w && f.height >= h)
            .min_by_key(|(_, f)| {
                let (over_w, over_h) = (f.width - w, f.height - h);
                (over_w.min(over_h), u64::from(f.width) * u64::from(f.height))
            })
            .map(|(index, f)| (index, *f))?;
        self.free.swap_remove(index);
        let (over_w, over_h) = (at.width - w, at.height - h);
        // The corner goes to whichever leftover is larger without it: the
        // piece under the mask, or the piece beside it. Of thirty pairings of
        // "which rectangle" and "which cut" tried on these sizes, this one
        // packed most before it failed (74% of 4096 squared arriving in turn,
        // 90% of small squarish masks; cutting along the shorter leftover,
        // the usual rule, 52%).
        let under = u64::from(w) * u64::from(over_h);
        let beside = u64::from(over_w) * u64::from(h);
        let (right, below) = if under >= beside {
            (
                Free {
                    x: at.x + w,
                    y: at.y,
                    width: over_w,
                    height: h,
                },
                Free {
                    x: at.x,
                    y: at.y + h,
                    width: at.width,
                    height: over_h,
                },
            )
        } else {
            (
                Free {
                    x: at.x + w,
                    y: at.y,
                    width: over_w,
                    height: at.height,
                },
                Free {
                    x: at.x,
                    y: at.y + h,
                    width: w,
                    height: over_h,
                },
            )
        };
        for piece in [right, below] {
            if piece.width > Self::PAD && piece.height > Self::PAD {
                self.free.push(piece);
            }
        }
        self.claimed += u64::from(w) * u64::from(h);
        self.taking.0 += u64::from(w) * u64::from(h);
        self.taking.1 = self.taking.1.max(width);
        self.taking.2 = self.taking.2.max(height);
        self.blit(at.x, at.y, width, height, alpha);
        self.used_texels += u64::from(width) * u64::from(height);
        Some(Entry {
            x: at.x,
            y: at.y,
            width,
            height,
            device_x: 0,
            device_y: 0,
            last_used: 0,
            reused: false,
        })
    }

    fn blit(&mut self, x: u32, y: u32, width: u32, height: u32, alpha: &[u8]) {
        if !self.dirty_full {
            self.dirty.push([x, y, width, height]);
        }
        for row in 0..height {
            let from = (row * width) as usize;
            let to = ((y + row) * self.side + x) as usize;
            self.texels[to..to + width as usize]
                .copy_from_slice(&alpha[from..from + width as usize]);
        }
    }
}

fn slot(e: &Entry) -> MaskSlot {
    MaskSlot {
        device_x: e.device_x,
        device_y: e.device_y,
        atlas_x: e.x,
        atlas_y: e.y,
        width: e.width,
        height: e.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insert(atlas: &mut MaskAtlas, id: u64, w: u32, h: u32, value: u8) -> Option<MaskSlot> {
        atlas.get_or_insert(MaskKey(id), || {
            Some((10, 20, w, h, vec![value; (w * h) as usize]))
        })
    }

    fn texel(atlas: &MaskAtlas, slot: MaskSlot, dx: u32, dy: u32) -> u8 {
        atlas.texels()[((slot.atlas_y + dy) * atlas.side() + slot.atlas_x + dx) as usize]
    }

    /// Replays `changes_since` onto a "texture" the way a backend would and
    /// checks it ends up equal to the atlas — over new masks, hits, frames
    /// that compact, a grow, and a backend that skips a frame.
    #[test]
    fn changes_since_brings_a_texture_exactly_up_to_date() {
        let mut atlas = MaskAtlas::new();
        let mut texture: Vec<u8> = Vec::new();
        let mut held: Option<u64> = None;
        let mut full_uploads = 0;
        let mut region_bytes = 0u64;
        let mut sync = |atlas: &MaskAtlas, texture: &mut Vec<u8>, held: &mut Option<u64>| {
            match atlas.changes_since(*held) {
                MaskChanges::None => {}
                MaskChanges::Full => {
                    *texture = atlas.texels().to_vec();
                    full_uploads += 1;
                }
                MaskChanges::Regions(rects) => {
                    assert_eq!(
                        texture.len(),
                        atlas.texels().len(),
                        "a region upload never resizes"
                    );
                    for &[x, y, w, h] in rects {
                        for row in y..y + h {
                            let i = (row * atlas.side() + x) as usize;
                            texture[i..i + w as usize]
                                .copy_from_slice(&atlas.texels()[i..i + w as usize]);
                            region_bytes += u64::from(w);
                        }
                    }
                }
            }
            *held = Some(atlas.version());
        };
        let mut id = 0;
        let mut compactions = 0;
        let mut last_side = atlas.side();
        for frame in 0..400u32 {
            let before = atlas.version();
            atlas.begin_frame();
            if atlas.version() != before && atlas.side() == last_side {
                compactions += 1;
            }
            last_side = atlas.side();
            // A steady mask every frame, plus one or two new ones (an animated
            // shape), sized so the atlas compacts and grows along the way.
            insert(&mut atlas, 1_000_000, 40, 30, 200).unwrap();
            for _ in 0..1 + frame % 2 {
                id += 1;
                let side = 20 + (id % 7) as u32 * 15;
                insert(&mut atlas, id, side, side + 3, (id % 251) as u8 + 1).unwrap();
            }
            if frame % 37 == 5 {
                continue; // the backend misses a frame
            }
            sync(&atlas, &mut texture, &mut held);
            assert!(
                texture == atlas.texels(),
                "frame {frame}: texture differs from atlas"
            );
        }
        assert!(
            compactions >= 3,
            "the test must cross compactions: {compactions}"
        );
        assert!(
            full_uploads < 80,
            "full uploads should be the exception: {full_uploads}"
        );
        assert!(region_bytes > 0, "region uploads should be the rule");
    }

    #[test]
    fn a_hit_does_not_change_the_version() {
        let mut atlas = MaskAtlas::new();
        let a = insert(&mut atlas, 1, 8, 8, 7).unwrap();
        let v = atlas.version();
        let b = insert(&mut atlas, 1, 8, 8, 7).unwrap();
        assert_eq!(a, b);
        assert_eq!(atlas.version(), v);
    }

    #[test]
    fn the_fetch_offset_maps_device_pixels_to_texels() {
        let mut atlas = MaskAtlas::new();
        insert(&mut atlas, 1, 3, 3, 1).unwrap();
        let slot = insert(&mut atlas, 2, 4, 4, 9).unwrap();
        let [ox, oy] = slot.fetch_offset();
        // Device (10, 20) is the patch's first texel.
        assert_eq!((10.0 - ox) as u32, slot.atlas_x);
        assert_eq!((20.0 - oy) as u32, slot.atlas_y);
    }

    #[test]
    fn growing_keeps_every_slot_in_place() {
        let mut atlas = MaskAtlas::new();
        let mut slots = Vec::new();
        for id in 0..200u64 {
            let value = (id % 250 + 1) as u8;
            let slot = insert(&mut atlas, id, 30, 20, value).unwrap();
            slots.push((slot, value));
        }
        assert!(atlas.side() > MaskAtlas::INITIAL_SIDE, "the test must grow");
        for (id, (slot, value)) in slots.iter().enumerate() {
            let again = atlas.get_or_insert(MaskKey(id as u64), || None).unwrap();
            assert_eq!(*slot, again, "slot {id} moved during a grow");
            assert_eq!(texel(&atlas, *slot, 29, 19), *value);
        }
    }

    #[test]
    fn compaction_keeps_recent_frames_masks_and_drops_the_rest() {
        let mut atlas = MaskAtlas::new();
        for id in 0..60u64 {
            insert(&mut atlas, id, 30, 30, 5).unwrap();
        }
        // Only mask 3 is used in the next four frames; the other 59 were last
        // used before them.
        for _ in 0..KEEP_FRAMES {
            atlas.begin_frame();
            insert(&mut atlas, 3, 30, 30, 5).unwrap();
        }
        assert_eq!(
            atlas.len(),
            60,
            "kept while used within {KEEP_FRAMES} frames"
        );
        atlas.begin_frame();
        assert_eq!(atlas.len(), 1, "only the mask used recently survives");
        let again = atlas.get_or_insert(MaskKey(3), || None).unwrap();
        assert_eq!(texel(&atlas, again, 0, 0), 5);
    }

    /// A mask that comes back is kept while ones drawn once fill the atlas
    /// around it, though many frames pass between its uses.
    #[test]
    fn a_mask_that_comes_back_outlives_a_churn_of_ones_that_do_not() {
        let mut atlas = MaskAtlas::new();
        for frame in 0..2 {
            atlas.begin_frame();
            insert(&mut atlas, 1, 30, 30, 5).unwrap();
            assert_eq!(atlas.len(), 1, "{frame}");
        }
        for id in 100..200u64 {
            atlas.begin_frame();
            insert(&mut atlas, id, 90, 90, 7).unwrap();
        }
        assert!(atlas.len() < 20, "the churn went: {}", atlas.len());
        let again = atlas.get_or_insert(MaskKey(1), || None).expect("kept");
        assert_eq!(texel(&atlas, again, 0, 0), 5);
    }

    /// A phone's screen of sheets and cards: the edge strips of rounded
    /// clips, tall and narrow, with corners and shadows among them. Rows as
    /// tall as each strip ran a 4096 texture out with an eighth of it used.
    #[test]
    fn tall_strips_and_small_corners_fill_the_texture_not_a_row_each() {
        let mut atlas = MaskAtlas::new();
        let sizes = [
            (43, 590),
            (43, 43),
            (421, 43),
            (43, 814),
            (80, 1808),
            (43, 216),
            (478, 1347),
            (43, 421),
            (56, 54),
            (820, 79),
        ];
        let mut texels = 0u64;
        let value = |id: u64| (id % 250 + 1) as u8;
        for id in 0..120u64 {
            let (w, h) = sizes[(id % 10) as usize];
            let placed = insert(&mut atlas, id, w, h, value(id));
            assert!(
                placed.is_some(),
                "mask {id} of {w}x{h} with {texels} texels in"
            );
            texels += u64::from(w * h);
        }
        let capacity = u64::from(atlas.side()) * u64::from(atlas.side());
        assert!(
            texels * 10 > capacity * 6,
            "{texels} of {capacity}: the test must fill most of it"
        );
        // No two overlap: every one still reads its own bytes, corner to corner.
        for id in 0..120u64 {
            let slot = atlas.get_or_insert(MaskKey(id), || None).unwrap();
            assert_eq!(texel(&atlas, slot, 0, 0), value(id));
            assert_eq!(
                texel(&atlas, slot, slot.width - 1, slot.height - 1),
                value(id)
            );
        }
    }

    /// Out of room with most of the texture held by masks that came back a
    /// while ago: they go, and what is asked for next fits.
    #[test]
    fn masks_that_came_back_do_not_hold_a_full_atlas() {
        let mut atlas = MaskAtlas::new();
        // Thirty large masks, each drawn in two frames: "ones that come back".
        for frame in 0..2 {
            atlas.begin_frame();
            for id in 0..30u64 {
                insert(&mut atlas, id, 600, 500, 3).unwrap_or_else(|| panic!("{frame} {id}"));
            }
        }
        // Then a new one every frame, as a card that changes size asks.
        let mut refused = 0;
        for id in 1000..1100u64 {
            atlas.begin_frame();
            refused += u32::from(insert(&mut atlas, id, 620, 250, 7).is_none());
        }
        assert!(refused <= 1, "{refused} frames went without their mask");
    }

    /// A clip the size of the screen that changes shape every frame: three
    /// fit, and the fourth frame is not refused for the last three's sake.
    #[test]
    fn a_screenful_of_mask_a_frame_is_never_refused() {
        let mut atlas = MaskAtlas::new();
        for id in 0..40u64 {
            atlas.begin_frame();
            assert!(
                insert(&mut atlas, id, 1080, 2316, 5).is_some(),
                "frame {id}"
            );
            // And the small ones a screen always has.
            assert!(insert(&mut atlas, 1_000_000, 43, 43, 9).is_some());
        }
    }

    /// A frame that asks for more than is left gets it once the masks no
    /// frame is using are out of the way.
    #[test]
    fn a_frame_refused_for_room_has_it_after_making_room() {
        let mut atlas = MaskAtlas::new();
        atlas.begin_frame();
        for id in 0..40u64 {
            insert(&mut atlas, id, 600, 400, 3).unwrap();
        }
        // The next frame: a new screen's worth, all at once.
        atlas.begin_frame();
        let screen = |atlas: &mut MaskAtlas| {
            (100..140u64)
                .filter(|&id| insert(atlas, id, 590, 410, 7).is_none())
                .count()
        };
        assert!(screen(&mut atlas) > 0, "the test must run out");
        assert!(atlas.refused());
        assert!(atlas.make_room());
        assert_eq!(
            screen(&mut atlas),
            0,
            "all of it fits once the last screen's are gone"
        );
        assert!(!atlas.refused());
        for id in 100..140u64 {
            let slot = atlas.get_or_insert(MaskKey(id), || None).unwrap();
            assert_eq!(texel(&atlas, slot, 589, 409), 7);
        }
        // With nothing but this frame's in it, there is no room to make.
        assert!(!atlas.make_room());
    }

    /// A scrolling list alternates between pairs of shadow phases: a mask
    /// used every other frame survives every compaction.
    #[test]
    fn a_mask_used_every_other_frame_survives_compaction() {
        let mut atlas = MaskAtlas::new();
        for id in 0..60u64 {
            insert(&mut atlas, id, 30, 30, 5).unwrap();
        }
        for frame in 0..12u64 {
            atlas.begin_frame();
            insert(&mut atlas, 1000 + frame % 2, 30, 30, 7).unwrap();
        }
        assert!(atlas.get_or_insert(MaskKey(1000), || None).is_some());
        assert!(atlas.get_or_insert(MaskKey(1001), || None).is_some());
        assert!(atlas.len() <= 2 + 1, "the stale ones went: {}", atlas.len());
    }
}
