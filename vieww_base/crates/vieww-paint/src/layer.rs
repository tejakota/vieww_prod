//! Repaint boundaries.
//!
//! A [`Layer`] is a subtree that keeps its own recording. When something inside
//! it changes, only that recording is redone; the surrounding layers keep the
//! commands they already had and the frame is reassembled by
//! [`LayerTree::composite`].
//!
//! # Why not a layer per render object
//!
//! A layer costs memory for its recording and a step in every composite. Most
//! render objects change only when their parent changes, so a layer for each
//! would pay that cost for nothing. The default is therefore to paint into the
//! parent's layer, and a render object **opts in** when it expects to repaint
//! independently — a scrolling viewport, an animating transform, a video frame.
//! The same line is drawn by `RepaintBoundary`, and the guidance is the
//! same: too many layers is as slow as too few.
//!
//! # What a boundary actually buys
//!
//! [`mark_needs_paint`](LayerTree::mark_needs_paint) does **not** propagate to
//! the parent. That single absence is the whole mechanism: a repaint deep in the
//! tree stops at the nearest boundary instead of walking to the root, so the
//! cost of a change is bounded by the layer containing it rather than by the size
//! of the screen.

use std::fmt;

use vieww_foundation::{BlendMode, Color, Offset, Rect, Transform};

use crate::damage::AA_BLEED;
use crate::{Canvas, Command, CopyRegion, Damage, Scene};
use vieww_foundation::FastSet;

/// A handle to a layer in a [`LayerTree`].
///
/// Generational for the same reason `RenderId` and `ElementId` are: slots are
/// reused when a subtree is torn down, so a stale handle must compare unequal
/// rather than silently address whatever landed there next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId {
    index: u32,
    generation: u32,
}

impl LayerId {
    const fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// The arena slot this id addresses.
    #[must_use]
    pub const fn index(self) -> u32 {
        self.index
    }

    /// How many times that slot had been reused when this id was issued.
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Display for LayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "l{}v{}", self.index, self.generation)
    }
}

/// How a layer's whole subtree is composited into its parent.
///
/// # Why this is a value and not a list of known widgets
///
/// A layer carries one of these because *something above it* asked for its
/// subtree to be composited as a group — an `Opacity` today, and a blur, a
/// colour filter or a mask later. Neither this crate nor the render tree knows
/// which: the effect is read through a defaulted `RenderObject` hook, so a
/// render object written outside this repository declares one exactly as the
/// ones inside it do.
///
/// That is the whole reason it is a struct rather than an `alpha: f32`
/// parameter. Growing it is additive for implementors, who construct it through
/// [`new`](Self::new) and the builders rather than by literal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayerEffect {
    /// Multiplied into the group as one, not into each primitive.
    pub alpha: f32,
    /// How the composited group mixes with what is beneath it.
    pub blend: BlendMode,
    /// What the group is confined to, in the **enclosing layer's** coordinate
    /// space — the same space [`Layer::transform`] maps out of.
    ///
    /// `None` is "not clipped", which is not the same as an empty rectangle:
    /// [`Rect::ZERO`] here means *nothing is visible*, and that distinction is
    /// what lets a clipped-away subtree cost nothing rather than everything.
    ///
    /// # Why a clip is part of how a subtree composites
    ///
    /// For exactly the reason `alpha` is. A clip recorded by an ancestor is
    /// folded into that ancestor's commands as they are recorded, so it cannot
    /// reach a descendant repaint boundary — the boundary records into a
    /// different scene, which the ancestor's `save`/`restore` never touches. A
    /// `Viewport` both clips *and* is a boundary, so without this every
    /// `RepaintBoundary` inside a scrollable painted outside it.
    pub clip: Option<Rect>,
}

impl LayerEffect {
    /// A group faded to `alpha`, mixed normally.
    #[must_use]
    pub fn new(alpha: f32) -> Self {
        Self {
            alpha: if alpha.is_nan() {
                // Same rule as `RenderOpacity`: a `NaN` from a division is an
                // invisible subtree, not a panic in a compositor.
                0.0
            } else {
                alpha.clamp(0.0, 1.0)
            },
            blend: BlendMode::Normal,
            clip: None,
        }
    }

    /// Mix the group with `blend` rather than normally.
    #[must_use]
    pub const fn blend(mut self, blend: BlendMode) -> Self {
        self.blend = blend;
        self
    }

    /// Confine the group to `rect`, intersected with whatever it is already
    /// confined to.
    ///
    /// Intersection rather than replacement, because two clips between the same
    /// pair of boundaries both apply — a list row inside a viewport is bounded
    /// by both, and taking the innermost would let content out of the outer one.
    #[must_use]
    pub fn clipped_to(mut self, rect: Rect) -> Self {
        self.clip = Some(match self.clip {
            Some(existing) => existing.intersect(rect),
            None => rect,
        });
        self
    }

    /// `true` if the group needs `PushLayer`/`PopLayer` around it.
    ///
    /// A clip deliberately does **not** count. It is a `save`/`clip`/`restore`,
    /// which costs no compositing target, so a clipped group that is otherwise
    /// untouched should not be given one.
    #[must_use]
    pub fn groups(self) -> bool {
        self.alpha < 1.0 || !self.blend.is_normal()
    }

    /// Nothing to do — full strength, mixed normally, unclipped.
    ///
    /// The case worth having a name for, because it is what lets `composite`
    /// skip every marker rather than emitting pairs that do nothing and that
    /// `Damage` would then have to reason about.
    #[must_use]
    pub fn is_a_no_op(self) -> bool {
        !self.groups() && self.clip.is_none()
    }

    /// Combine with an effect from further up, for a run of them between two
    /// boundaries.
    ///
    /// Alphas multiply, because two halves are a quarter. Blends do **not**
    /// compose — there is no meaningful product of two mix modes — so the
    /// innermost non-normal one wins and that is a documented limitation rather
    /// than an accident. Clips intersect, which is the one of the three that
    /// composes exactly.
    #[must_use]
    pub fn then(self, outer: Self) -> Self {
        Self {
            alpha: (self.alpha * outer.alpha).clamp(0.0, 1.0),
            blend: if self.blend.is_normal() {
                outer.blend
            } else {
                self.blend
            },
            clip: match (self.clip, outer.clip) {
                (Some(inner), Some(outer)) => Some(inner.intersect(outer)),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
        }
    }
}

impl Default for LayerEffect {
    fn default() -> Self {
        Self::new(1.0)
    }
}

/// One repaint boundary: a recording plus where it sits in its parent.
#[derive(Debug)]
pub struct Layer {
    /// Maps this layer's coordinate space into its parent's.
    transform: Transform,
    /// How this layer's subtree composites into its parent.
    ///
    /// Set from whatever encloses the boundary, which is how an `Opacity` above
    /// a boundary reaches content the boundary records separately. Without it
    /// the fade applies to everything except the one subtree that owns a layer,
    /// silently.
    effect: LayerEffect,
    scene: Scene,
    /// What this layer had recorded at the end of the last frame.
    ///
    /// Kept so damage can be the *difference* between two recordings rather than
    /// the layer's whole bounds. Without it, a boundary wrapping the screen —
    /// which the root always is — would report the screen as pending for a
    /// one-pixel change, and no amount of layering would help.
    previous: Scene,
    parent: Option<LayerId>,
    children: Vec<LayerId>,
    /// Where in the **parent's** recording this layer's content belongs.
    ///
    /// Recording a boundary's subtree leaves a hole in its parent's command
    /// list: the parent stops at the boundary and carries on afterwards. This is
    /// the index that hole was left at, so `composite` can put the child back
    /// where it was rather than on top of everything.
    ///
    /// Without it a boundary composites above its parent's *whole* recording,
    /// and anything the parent painted after reaching the boundary — a menu over
    /// a scrolled page, a snackbar over a list — goes underneath it.
    ///
    /// [`Self::AT_END`] is "nobody measured one", which is the old behaviour and
    /// the right answer for a layer whose hole was inside a group.
    slot: usize,
    needs_paint: bool,
    /// Where this layer's content sat on screen at the end of the last frame.
    ///
    /// Screen space, not local, so that a layer which *moved* still reports the
    /// pixels it vacated. Storing local bounds would lose exactly the case
    /// damage tracking most needs to get right.
    last_screen_bounds: Rect,
    /// The transform to the screen at the end of the last frame.
    ///
    /// A layer that moved is not diffable: its recording is unchanged, so a
    /// command diff reports nothing, while every pixel it covers moved. Comparing
    /// against this is how that case is told apart from a re-record in place. It
    /// is the transform to the *screen*, so an ancestor moving counts too.
    last_screen_transform: Transform,
    /// Set when something other than the recording changed the pixels — a
    /// reorder among siblings. The recording is identical, so the diff finds
    /// nothing, and the layer has to damage its bounds outright.
    bounds_damage: bool,
    /// How many times this layer had been re-recorded when the last frame
    /// settled.
    ///
    /// [`paint_count`](Self::paint_count) counting past this is how damage
    /// tells a layer that *only moved* (same recording, new transform) from one
    /// that moved **and** re-recorded — a carried re-record, whose recording
    /// diff has to be replayed at the new position on top of the pixels the
    /// copy just carried in.
    settled_paint_count: u32,
    /// How many times this layer has been re-recorded. Not used by the
    /// framework — it is what turns "only the necessary layers repaint" into
    /// something a test can measure.
    paint_count: u32,
}

impl Layer {
    /// A slot that no paint pass measured: composite after everything.
    ///
    /// The behaviour every layer had before slots existed, kept as the default
    /// rather than as a special case — see [`LayerTree::set_slot`] for the one
    /// situation that still wants it.
    pub const AT_END: usize = usize::MAX;

    /// Where in the parent's recording this layer's content belongs.
    #[must_use]
    pub const fn slot(&self) -> usize {
        self.slot
    }

    /// This layer's recording, in its own coordinate space.
    #[must_use]
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Where this layer sits in its parent's coordinate space.
    #[must_use]
    pub const fn transform(&self) -> Transform {
        self.transform
    }

    /// `true` if this layer's recording is stale.
    #[must_use]
    pub const fn needs_paint(&self) -> bool {
        self.needs_paint
    }

    /// How many times this layer has been re-recorded.
    #[must_use]
    pub const fn paint_count(&self) -> u32 {
        self.paint_count
    }

    /// This layer's children, painted on top of its own recording.
    #[must_use]
    pub fn children(&self) -> &[LayerId] {
        &self.children
    }
}

struct Slot {
    generation: u32,
    layer: Option<Layer>,
}

/// How many groups `commands` leaves open, negative if it closes more than it
/// opens.
///
/// Used by `composite` to know whether a child spliced in after this run lands
/// inside one of its parent's groups — which decides whether the child's own
/// effect is a second application of a fade already in force.
fn group_delta(commands: &[crate::Command]) -> isize {
    commands
        .iter()
        .map(|command| match command {
            crate::Command::PushLayer { .. } => 1,
            crate::Command::PopLayer => -1,
            _ => 0,
        })
        .sum()
}

/// The tree of repaint boundaries.
///
/// An arena rather than a tree of owned boxes, matching `RenderTree`, so that
/// compositing can walk into a child while holding the parent.
#[derive(Default)]
pub struct LayerTree {
    slots: Vec<Slot>,
    free: Vec<u32>,
    root: Option<LayerId>,
    /// Layers whose recordings are stale.
    ///
    /// A set rather than a flag walk, because a frame needs the pending layers
    /// without visiting the clean ones — which is the point of having
    /// boundaries at all.
    pending: FastSet<LayerId>,
    /// Screen-space bounds of layers removed since the last frame.
    ///
    /// A removed layer takes its `last_screen_bounds` with it, but the pixels it
    /// drew are still on the surface. Without this, deleting a subtree would
    /// leave it visible until something else happened to repaint over it.
    vacated: Vec<Rect>,
}

impl LayerTree {
    /// An empty tree.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A tree with a single root layer at the identity transform.
    #[must_use]
    pub fn with_root() -> Self {
        let mut tree = Self::new();
        tree.insert(None, Transform::IDENTITY);
        tree
    }

    /// The root, once something has been inserted.
    #[must_use]
    pub const fn root(&self) -> Option<LayerId> {
        self.root
    }

    /// Number of live layers.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots
            .iter()
            .filter(|slot| slot.layer.is_some())
            .count()
    }

    /// `true` if the tree holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `true` if the id still addresses a live layer.
    #[must_use]
    pub fn is_alive(&self, id: LayerId) -> bool {
        self.slots
            .get(id.index as usize)
            .is_some_and(|slot| slot.generation == id.generation && slot.layer.is_some())
    }

    /// The layer `id` addresses.
    ///
    /// # Panics
    ///
    /// If `id` is stale or was removed.
    #[must_use]
    pub fn layer(&self, id: LayerId) -> &Layer {
        let slot = &self.slots[id.index as usize];
        assert!(slot.generation == id.generation, "layer {id} is stale");
        slot.layer
            .as_ref()
            .unwrap_or_else(|| panic!("layer {id} is not live"))
    }

    fn layer_mut(&mut self, id: LayerId) -> &mut Layer {
        let slot = &mut self.slots[id.index as usize];
        assert!(slot.generation == id.generation, "layer {id} is stale");
        slot.layer
            .as_mut()
            .unwrap_or_else(|| panic!("layer {id} is not live"))
    }

    /// Add a layer under `parent`, or as the root when `parent` is `None`.
    ///
    /// `transform` maps the new layer's coordinate space into its parent's. The
    /// layer starts pending, since it has nothing recorded yet.
    pub fn insert(&mut self, parent: Option<LayerId>, transform: Transform) -> LayerId {
        let id = match self.free.pop() {
            Some(index) => LayerId::new(index, self.slots[index as usize].generation),
            None => {
                let index = u32::try_from(self.slots.len()).expect("layer arena overflowed u32");
                self.slots.push(Slot {
                    generation: 0,
                    layer: None,
                });
                LayerId::new(index, 0)
            }
        };

        self.slots[id.index as usize].layer = Some(Layer {
            transform,
            effect: LayerEffect::default(),
            scene: Scene::new(),
            previous: Scene::new(),
            parent,
            children: Vec::new(),
            slot: Layer::AT_END,
            needs_paint: true,
            last_screen_bounds: Rect::ZERO,
            last_screen_transform: Transform::IDENTITY,
            bounds_damage: false,
            settled_paint_count: 0,
            paint_count: 0,
        });

        match parent {
            Some(parent) => self.layer_mut(parent).children.push(id),
            None => self.root = Some(id),
        }
        self.pending.insert(id);
        id
    }

    /// Remove a layer and everything below it.
    ///
    /// The pixels the removed subtree drew are recorded as damage, so the next
    /// frame paints over them.
    pub fn remove(&mut self, id: LayerId) {
        if !self.is_alive(id) {
            return;
        }
        for child in self.layer(id).children.clone() {
            self.remove(child);
        }
        if let Some(parent) = self.layer(id).parent {
            if self.is_alive(parent) {
                self.layer_mut(parent).children.retain(|&c| c != id);
            }
        }
        if self.root == Some(id) {
            self.root = None;
        }

        // The pixels a removed subtree drew are recorded as damage, so the next
        // frame paints over them — but only the pixels its ancestors' clip
        // ever let reach the screen. A virtualised list's cache rows park
        // above and below the viewport, and an unclipped `last_screen_bounds`
        // (shadow fringe and all) made every row that scrolled out of the
        // cache repaint the header above it — a quarter of the phone's screen
        // for pixels the clip never showed. The clip is where it was only
        // while the ancestors are settled, the same condition a moved layer's
        // old bounds are held to; otherwise the conservative full bounds.
        let vacated = self.layer(id).last_screen_bounds;
        if !vacated.is_empty() {
            let held = if self.ancestors_settled(id) {
                self.ancestor_clip(id)
                    .map_or(vacated, |clip| vacated.intersect(clip))
            } else {
                vacated
            };
            if !held.is_empty() {
                self.vacated.push(held);
            }
        }
        self.pending.remove(&id);

        let slot = &mut self.slots[id.index as usize];
        slot.layer = None;
        slot.generation = slot.generation.wrapping_add(1);
        self.free.push(id.index);
    }

    /// Move a layer within its parent.
    ///
    /// Marks the layer pending only when the transform actually changed, so a
    /// sync that reassigns the same position costs nothing.
    pub fn set_transform(&mut self, id: LayerId, transform: Transform) {
        if self.layer(id).transform == transform {
            return;
        }
        self.layer_mut(id).transform = transform;
        // The recording is still valid — only where it lands changed — but the
        // composite and the damage are not, and `pending` drives both.
        //
        // The whole subtree, not just this layer: a child composites through its
        // parent's transform, so moving a parent moves every descendant's pixels
        // while touching none of their recordings. Marking only this layer reports
        // the pixels *it* drew, which for a parent that draws nothing itself is
        // no pixels at all — damage would come back clean while the screen was
        // wrong, which is the one direction that is never safe.
        self.pending_subtree(id);
    }

    /// How this layer's subtree composites into its parent.
    #[must_use]
    pub fn effect(&self, id: LayerId) -> LayerEffect {
        self.layer(id).effect
    }

    /// Set how a layer's subtree composites into its parent.
    ///
    /// Marks it pending only when the effect actually changed, so a sync that
    /// reassigns the same value costs nothing — the same rule as
    /// [`set_transform`](Self::set_transform).
    ///
    /// `bounds_damage`, not a re-record: the recording is untouched, so a
    /// command diff between the two scenes finds *nothing* while every pixel the
    /// layer covers has changed strength. This is the same trap a reorder falls
    /// into, and it is the direction that is never safe to get wrong — damage
    /// would come back clean while the screen was stale.
    pub fn set_effect(&mut self, id: LayerId, effect: LayerEffect) {
        if self.layer(id).effect == effect {
            return;
        }
        self.layer_mut(id).effect = effect;
        self.layer_mut(id).bounds_damage = true;
        // The whole subtree, because a child composites *through* this layer's
        // effect: fading a parent changes every descendant's pixels while
        // touching none of their recordings. Their bounds, outright, for the
        // same reason as this layer's: there is no recording diff to find.
        self.pending_subtree(id);
        self.bounds_damage_below(id);
    }

    /// Mark everything below `id` as having changed pixels its recording does
    /// not account for.
    fn bounds_damage_below(&mut self, id: LayerId) {
        for child in self.layer(id).children.clone() {
            self.layer_mut(child).bounds_damage = true;
            self.bounds_damage_below(child);
        }
    }

    /// Add a layer and everything below it to the pending set.
    fn pending_subtree(&mut self, id: LayerId) {
        self.pending.insert(id);
        for child in self.layer(id).children.clone() {
            self.pending_subtree(child);
        }
    }

    /// Reorder a layer's children.
    ///
    /// Composite order is paint order, so a tree that reorders two overlapping
    /// subtrees changes pixels without either subtree's *content* changing. New
    /// layers are appended as they are inserted, which is the right order only
    /// when every sibling is new; a caller syncing an existing tree has to say
    /// what the order should be.
    ///
    /// Every child joins the pending set when the order changes, and — when the
    /// children that were on screen changed order *among themselves* — damages
    /// its bounds, because the pixels that move are in the children's bounds and
    /// not in the parent's.
    ///
    /// # Panics
    ///
    /// If `order` is not a permutation of the layer's current children — a
    /// silently dropped child would vanish from the frame with nothing to explain
    /// it.
    pub fn set_child_order(&mut self, id: LayerId, order: Vec<LayerId>) {
        if self.layer(id).children == order {
            return;
        }
        assert!(
            order.len() == self.layer(id).children.len()
                && order
                    .iter()
                    .all(|child| self.layer(id).children.contains(child)),
            "layer {id}'s new child order is not a permutation of its children"
        );
        // **Children that only gained or lost neighbours have not moved.** A
        // virtualised grid mounts the tiles coming into view and drops the
        // ones that left, so its order changes on every such step — but the
        // tiles that were on screen keep the order they had among themselves,
        // and those are the only pixels a reorder can change. Damaging every
        // child's bounds for it repainted the whole of a scrolling library
        // each time a row arrived (SnapSearch, every tenth scrolled frame,
        // 2026-12-26). A layer that has never been on screen has no pixels to
        // reorder; what it draws is damaged as any new recording is.
        let shown = |tree: &Self, list: &[LayerId]| -> Vec<LayerId> {
            list.iter()
                .copied()
                .filter(|&child| !tree.layer(child).last_screen_bounds.is_empty())
                .collect()
        };
        let reordered = shown(self, &self.layer(id).children) != shown(self, &order);
        for &child in &order {
            self.pending.insert(child);
            if reordered {
                self.layer_mut(child).bounds_damage = true;
            }
        }
        self.pending.insert(id);
        self.layer_mut(id).children = order;
    }

    /// Record where in its parent's recording this layer's content belongs.
    ///
    /// # A slot is only meaningful for the recording it was measured in
    ///
    /// It is an index into the parent's command list, and that list is replaced
    /// wholesale every time the parent re-records. So this must be called by
    /// whatever *just* painted the parent, with the index it measured while
    /// painting — computing it anywhere else is a number about a previous frame,
    /// and the failure is an overlay that jumps behind its page one frame in
    /// four.
    ///
    /// # [`Layer::AT_END`] is a real answer, not a missing one
    ///
    /// A boundary reached while a group was open cannot be spliced into its
    /// parent's recording: the cut would fall between a `PushLayer` and its
    /// `PopLayer`. Such a layer keeps the placement it always had — after the
    /// parent's whole recording — which is also where the enclosing group's
    /// effect reaches it correctly.
    ///
    /// A layer's placement is not part of its recording, so a slot that changes
    /// damages the layer's bounds outright, the way a reorder does.
    pub fn set_slot(&mut self, id: LayerId, slot: usize) {
        let layer = self.layer_mut(id);
        if layer.slot == slot {
            return;
        }
        layer.slot = slot;
        layer.bounds_damage = true;
        self.pending.insert(id);
    }

    /// Clear a layer's recording and hand back the canvas to paint onto.
    ///
    /// Clearing is not optional: a paint pass records the layer's *whole*
    /// content, so keeping the previous commands would draw everything twice.
    ///
    /// Re-recording is itself a change, so the layer joins the pending set even if
    /// it was clean — otherwise a repaint that nobody asked for in advance would
    /// produce no damage, and the new content would never reach the screen.
    /// `needs_paint` clears because the recording is now current; `pending` stays
    /// until [`end_frame`](Self::end_frame).
    pub fn begin_paint(&mut self, id: LayerId) -> &mut Scene {
        self.pending.insert(id);
        let layer = self.layer_mut(id);
        // The recording about to be replaced becomes the one to diff against.
        // Swapping rather than cloning keeps both allocations alive across
        // frames, which matters when this runs sixty times a second.
        std::mem::swap(&mut layer.scene, &mut layer.previous);
        layer.scene.clear();
        layer.needs_paint = false;
        layer.paint_count += 1;
        &mut layer.scene
    }

    /// Mark a layer's recording stale.
    ///
    /// Deliberately does **not** propagate to the parent — see the module docs.
    /// An ancestor's commands do not change because a descendant's did, so
    /// walking upward here would throw away the entire benefit of the boundary.
    pub fn mark_needs_paint(&mut self, id: LayerId) {
        if !self.is_alive(id) {
            return;
        }
        self.layer_mut(id).needs_paint = true;
        self.pending.insert(id);
    }

    /// Every layer needing a repaint, in ascending id order.
    ///
    /// Sorted so a frame is deterministic; a `HashSet` iterates arbitrarily and
    /// that would make paint order — and test output — vary between runs.
    #[must_use]
    pub fn needs_paint(&self) -> Vec<LayerId> {
        let mut pending: Vec<LayerId> = self
            .pending
            .iter()
            .copied()
            .filter(|&id| self.is_alive(id) && self.layer(id).needs_paint)
            .collect();
        pending.sort_unstable();
        pending
    }

    /// `true` if nothing needs repainting or recompositing.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.pending.is_empty() && self.vacated.is_empty()
    }

    /// The transform mapping `id`'s space all the way to the screen.
    #[must_use]
    pub fn screen_transform(&self, id: LayerId) -> Transform {
        let mut transform = self.layer(id).transform;
        let mut current = self.layer(id).parent;
        while let Some(parent) = current {
            transform = transform.then(self.layer(parent).transform);
            current = self.layer(parent).parent;
        }
        transform
    }

    /// Where `id`'s own recording currently sits on screen.
    ///
    /// Excludes child layers; they are separate boundaries with their own
    /// bounds, and damage is accumulated per layer.
    #[must_use]
    pub fn screen_bounds(&self, id: LayerId) -> Rect {
        let bounds = self.layer(id).scene.bounds();
        if bounds.is_empty() {
            Rect::ZERO
        } else {
            self.screen_transform(id).apply_rect(bounds)
        }
    }

    /// Flatten the whole tree into one scene, in paint order.
    ///
    /// A child is spliced into its parent's recording at the index the paint
    /// pass left a hole for it ([`Layer::slot`]), so the result is the order the
    /// same drawing would have had in a single recording — including the case
    /// the parent painted something *after* reaching the boundary.
    ///
    /// Children with no measured slot go last, in child order, which is what
    /// every child did before slots existed.
    ///
    /// Backends that composite layers natively should walk the tree instead; this
    /// is for the ones that take a flat command list, and for tests.
    #[must_use]
    pub fn composite(&self) -> Scene {
        let mut scene = Scene::new();
        if let Some(root) = self.root {
            self.composite_into(&mut scene, root, Transform::IDENTITY, None, false);
        }
        scene
    }

    /// `clip` is the accumulated clip in **screen** space, or `None` for
    /// unclipped — see the body for why it is an argument rather than state.
    ///
    /// `enclosed` says this layer is being spliced into its parent's recording at
    /// a point where the parent still has a group open. That group's markers
    /// already fade what lands between them, and this layer's own effect is the
    /// *same declaration* reaching it a second way — see the note on
    /// [`Layer::effect`]. Emitting its markers too would fade it twice.
    fn composite_into(
        &self,
        scene: &mut Scene,
        id: LayerId,
        inherited: Transform,
        clip: Option<Rect>,
        enclosed: bool,
    ) {
        let layer = self.layer(id);
        let transform = layer.transform.then(inherited);

        // The markers enclose this layer's own recording *and* its children, so
        // the whole subtree fades as one group. Emitting them around only the
        // recording would fade a parent while leaving its nested boundaries at
        // full strength — which is the bug this exists to fix, one level down.
        //
        // No markers at all when there is nothing to do: a `PushLayer`/`PopLayer`
        // pair costs a compositing target in the backend and gives `Damage` a
        // layer to reason about, for an effect that changes no pixel.
        let effect = layer.effect;

        // The declared clip is in the *enclosing* layer's space — the space
        // `inherited` maps to the screen — so it goes through `inherited`, not
        // through `transform`, which has this layer's own placement folded in
        // already.
        //
        // It is carried down the recursion rather than set as scene state
        // because `Scene::append` deliberately ignores the state it appends
        // into: appended commands keep what they were recorded under. That is
        // the right contract — it is what makes a recording liftable into
        // another space without replaying it — so the clip travels as an
        // argument and is intersected into each command as it lands.
        let clip = match effect.clip {
            Some(declared) => {
                let declared = inherited.apply_rect(declared);
                Some(clip.map_or(declared, |outer| outer.intersect(declared)))
            }
            None => clip,
        };

        let grouped = effect.groups() && !enclosed;
        if grouped {
            // `Rect::ZERO` rather than a computed estimate, because
            // `Scene::pop_layer` replaces the declared bounds outright with the
            // union of what was recorded between the markers. Anything worked
            // out here would be discarded a few lines later — and a layer's own
            // bounds say nothing about where its *children* painted anyway.
            scene.push_layer(Rect::ZERO, effect.alpha, effect.blend);
        }

        // Clipping every primitive of a group is the same picture as clipping
        // the composited group, because a rectangular clip is a binary mask that
        // does not interact with the group's alpha. That equivalence is what
        // lets the clip go on the commands rather than around the markers.
        // Sorted rather than assumed ordered, because `set_child_order` orders
        // children by their position in the *render* tree while a slot is a
        // position in a command list, and the two agree only when every sibling
        // boundary was reached in the same order it is listed in. A stable sort
        // is what keeps child order as the tie-break for two boundaries reached
        // at the same index — which is every pair of adjacent boundaries, since
        // neither leaves a command behind.
        let mut children: Vec<LayerId> = layer.children.clone();
        children.sort_by_key(|&child| self.layer(child).slot);

        let total = layer.scene.len();
        let mut cut = 0usize;
        // How many of this layer's own groups are open at `cut`. Counted while
        // walking rather than asked of the scene, because the question is about
        // a *position* in a finished recording and `Scene` only knows about the
        // end of one.
        let mut open = 0usize;
        for &child in &children {
            // `min` rather than trusting the slot: it indexes a recording that
            // is replaced on every repaint of the parent, and a child re-slotted
            // against a longer previous recording would otherwise index past the
            // end on a frame where the parent got shorter. Clamping puts it at
            // the end, which is the same answer `AT_END` gives.
            let at = self.layer(child).slot.min(total).max(cut);
            if at > cut {
                scene.append_range_clipped(&layer.scene, cut..at, transform, clip);
                open = open.saturating_add_signed(group_delta(&layer.scene.commands()[cut..at]));
                cut = at;
            }
            let before = scene.len();
            self.composite_into(scene, child, transform, clip, open > 0);
            if open > 0 {
                // The groups still open here closed in the parent's own
                // recording, where `Scene::pop_layer` sized each to what the
                // parent drew inside it. The child was not there to be
                // measured — it records elsewhere — so the group has to grow
                // to hold it now. Left alone, a backend sizes the group's
                // target from a box the child is outside of, and the child is
                // cut off at it: a scrolling page under a fading `Opacity`
                // showed only where the button pinned over it happened to be.
                scene.grow_open_layers(before);
            }
        }
        if cut < total {
            scene.append_range_clipped(&layer.scene, cut..total, transform, clip);
        }

        if grouped {
            scene.pop_layer();
        }
    }

    /// The damage this frame's changes imply.
    ///
    /// Removed subtrees contribute the pixels they left behind. Every other pending
    /// layer contributes one of two things:
    ///
    /// - **It moved** — its transform to the screen changed, or an ancestor's
    ///   did. The recording is untouched, so a diff would report nothing while
    ///   every pixel under it changed. Both the old and the new bounds are
    ///   damaged: the first to erase, the second to draw — **unless** the move
    ///   qualifies as a copy, in which case the pixels themselves travel and
    ///   only the vacated and exposed strips repaint.
    /// - **It was re-recorded in place** — the difference between the two
    ///   recordings is the damage, which is very much smaller than the layer for
    ///   the changes that actually dominate. Taking the whole bounds here instead
    ///   would make the root layer report the whole screen for a blinking caret,
    ///   and no amount of layering below would recover it.
    ///
    /// # The grant-or-refuse test, in one paragraph
    ///
    /// A mover qualifies when its recording is untouched, its transform changed
    /// by a pure whole-pixel translation, and its carried pixels land inside the
    /// clip its ancestors declare. The grant then survives one test: **every ink
    /// reaching the swept rectangle either moves by the same delta — lockstep —
    /// or is a flat opaque fill spanning it.** Overlapping lockstep clusters copy
    /// together, and same-delta blocks bridge through interstices when the bridged
    /// union re-validates, which is what keeps a scrolling list to one memmove
    /// rather than one per row. Anything else — a static overlay, a shadow
    /// crossing the swept area, removed ink — refuses, and the refusal ladder
    /// falls back to both-bounds damage through the painted extent, shadow
    /// fringes included.
    #[must_use]
    pub fn damage(&self, surface: Rect) -> Damage {
        self.damage_at_ratio(surface, 1.0)
    }

    /// [`damage`](Self::damage) for a surface shown at `ratio` device pixels
    /// per logical one.
    ///
    /// A move can be carried when it is whole **device** pixels — on a
    /// 2.75x phone a scroll snapped to the device grid moves by `n / 2.75`
    /// logical px, which [`damage`](Self::damage) refused as fractional, so
    /// every scrolled row repainted instead of being carried. The copies this
    /// grants are in logical units; `Damage::scaled` turns them into the
    /// whole-pixel copies the device-resolution renderer applies.
    #[must_use]
    pub fn damage_at_ratio(&self, surface: Rect, ratio: f32) -> Damage {
        let ratio = if ratio.is_finite() && ratio > 0.0 {
            ratio
        } else {
            1.0
        };
        let mut damage = Damage::new(surface);
        for &rect in &self.vacated {
            damage.add(rect);
        }

        // Partition the pending layers into movers and everything else. A mover
        // is a pending layer whose recording is where it was and whose position
        // is not; everything else keeps the treatment above.
        let mut movers: Vec<Mover> = Vec::new();
        let mut repainted: Vec<LayerId> = Vec::new();
        for &id in &self.pending {
            if !self.is_alive(id) {
                continue;
            }
            let layer = self.layer(id);
            let transform = self.screen_transform(id);
            let re_recorded = layer.paint_count != layer.settled_paint_count;
            if !layer.bounds_damage {
                if let Some(delta) =
                    whole_pixel_delta(layer.last_screen_transform, transform, ratio)
                {
                    let old = self.painted_extent_at(id, re_recorded, &layer.last_screen_transform);
                    let new = self.painted_extent_at(id, false, &transform);
                    // The carried pixels have to land inside the clip the
                    // ancestors declare — the copy writes pixels directly, and
                    // no command's clip is going to hold it back. A row sliding
                    // out of the viewport refuses here and damages both bounds.
                    let lands_in_clip = match self.ancestor_clip(id) {
                        Some(clip) => {
                            clip.intersect(CopyRegion::new(old, delta).dst)
                                == CopyRegion::new(old, delta).dst
                        }
                        None => true,
                    };
                    if lands_in_clip {
                        movers.push(Mover {
                            id,
                            delta,
                            re_recorded,
                            old,
                            new,
                            window: None,
                        });
                        continue;
                    }
                    // **A page scrolling inside its window.** The content of a
                    // scroll view is one layer taller than the viewport that
                    // clips it, so it never lands inside the clip whole: some
                    // of it leaves at one edge as more arrives at the other.
                    // Refusing it here repainted the entire viewport on every
                    // scrolled frame — on a phone, 2.6 million pixels for a
                    // finger that moved eight. What can be carried is the part
                    // that stays in the window: everything showing before
                    // whose destination is still inside the clip. The band
                    // that arrives is exposed, and the grant below damages it
                    // as it does for a mover clipped by the surface's edge.
                    //
                    // Only while the clip is where it was: the one read here
                    // is this frame's, and it is also last frame's — the one
                    // `old` was drawn through — only then. That is a statement
                    // about the layers that *declare* a clip, not about every
                    // ancestor: a tile that is a layer of its own inside the
                    // page moves because the page did, under a viewport that
                    // has not stirred.
                    if let Some(clip) = self
                        .ancestor_clip(id)
                        .filter(|_| self.ancestor_clip_settled(id))
                    {
                        let stays =
                            old.intersect(clip.translate(Offset::new(-delta.dx, -delta.dy)));
                        if !stays.is_empty() {
                            movers.push(Mover {
                                id,
                                delta,
                                re_recorded,
                                old,
                                new,
                                window: Some(clip),
                            });
                            continue;
                        }
                    }
                }
            }
            repainted.push(id);
        }

        self.grant_or_refuse(&movers, &mut damage);

        for id in repainted {
            let layer = self.layer(id);
            let transform = self.screen_transform(id);
            if layer.bounds_damage {
                damage.add(layer.last_screen_bounds);
                damage.add(self.screen_bounds(id));
            } else if transform != layer.last_screen_transform {
                // A layer that moved without being carried shows only what
                // its ancestors' clip lets through, so that is all it can
                // have changed. Unclipped, a virtualised list's cache rows —
                // parked above and below the viewport, sliding with every
                // scroll step and never once visible — damaged the header
                // over them and the strip under the list on every frame of
                // a scroll: a quarter of the phone's screen redrawn for
                // pixels no row drew.
                //
                // Where it sits now is held to the clip as it is now. Where
                // it sat is held to it only while that clip is known to be
                // where it was (`ancestor_clip_settled`).
                let clip = self.ancestor_clip(id);
                let held = |rect: Rect| clip.map_or(rect, |clip| rect.intersect(clip));
                // **And where a copy took it.** A layer inside a page that
                // was carried has had its old pixels moved, with the page's,
                // to somewhere that is neither of its own two places when it
                // also moved a little by itself — a tile that takes a
                // third-of-a-pixel step of its own wander on a frame the wall
                // scrolls by forty. Its new bounds start a fraction below the
                // copied ones, and the row between kept the old edge: one
                // stale row across a tile, about one scroll in eight
                // (SnapSearch on a Pixel-sized screen, 2026-12-26).
                let was = layer.last_screen_bounds;
                let carried: Vec<Rect> = damage
                    .copies()
                    .iter()
                    .filter_map(|copy| {
                        let taken = was.intersect(copy.src);
                        (!taken.is_empty()).then(|| {
                            let landed = CopyRegion::new(taken, copy.delta()).dst;
                            Rect::new(
                                landed.left.floor() - 1.0,
                                landed.top.floor() - 1.0,
                                landed.right.ceil() + 1.0,
                                landed.bottom.ceil() + 1.0,
                            )
                        })
                    })
                    .collect();
                for rect in carried {
                    damage.add(held(rect));
                }
                if self.ancestor_clip_settled(id) {
                    damage.add(held(layer.last_screen_bounds));
                } else {
                    damage.add(layer.last_screen_bounds);
                }
                damage.add(held(self.screen_bounds(id)));
            } else if layer.paint_count != layer.settled_paint_count {
                damage.add_between(&layer.previous, &layer.scene, transform);
            }
            // Otherwise it is pending and nothing about it changed — a child
            // whose siblings came and went. `previous` is the recording before
            // the last re-record, whenever that was, so diffing against it
            // here would report a change from some earlier frame.
        }
        damage
    }

    /// Where `id`'s recording sits on screen under `to_screen`, fringe included.
    ///
    /// `old_recording` picks which recording to measure: the one the surface
    /// actually holds for a mover that re-recorded this frame, the current one
    /// for a layer that did not.
    ///
    /// The clip-aware bounds of the recording, grown by the antialiasing bleed —
    /// a whole-pixel translation moves the fringe exactly with the geometry, so
    /// carrying it is as cheap and as correct as carrying the interior — and
    /// confined to the clip the layer's ancestors declare, which is the box the
    /// copy is allowed to write inside. Shadow fringes are inside the command
    /// bounds already, which is why a refused mover damages the painted extent
    /// and not the geometric one.
    fn painted_extent_at(&self, id: LayerId, old_recording: bool, to_screen: &Transform) -> Rect {
        let layer = self.layer(id);
        let bounds = if old_recording {
            layer.previous.bounds()
        } else {
            layer.scene.bounds()
        };
        if bounds.is_empty() {
            return Rect::ZERO;
        }
        let extent = to_screen.apply_rect(bounds).inflate(AA_BLEED);
        match self.ancestor_clip(id) {
            Some(clip) => extent.intersect(clip),
            None => extent,
        }
    }

    /// Whether every ancestor of `id` is where the last frame left it, with
    /// the effect it had: the condition under which
    /// [`ancestor_clip`](Self::ancestor_clip) also describes the clip the
    /// *previous* frame drew `id` through.
    fn ancestors_settled(&self, id: LayerId) -> bool {
        let mut current = self.layer(id).parent;
        while let Some(parent) = current {
            let layer = self.layer(parent);
            if layer.bounds_damage || self.screen_transform(parent) != layer.last_screen_transform {
                return false;
            }
            current = layer.parent;
        }
        true
    }

    /// Whether [`ancestor_clip`](Self::ancestor_clip) is also the clip the
    /// *previous* frame drew `id` through, though ancestors may have moved.
    ///
    /// [`ancestors_settled`](Self::ancestors_settled) asks that nothing above
    /// `id` moved at all, which is more than the question needs and refuses
    /// the commonest case there is: a grid whose tiles are layers of their own
    /// (each keeps its recording) inside a scrolled page. The page moved, so
    /// no tile's ancestors are "settled" — and every tile the viewport's edge
    /// cut was repainted whole on every scrolled frame, a third to a half of a
    /// phone's screen (SnapSearch on a Galaxy A06, 72 ms a frame, 2026-12-26).
    ///
    /// A clip is declared in the space of the layer *enclosing* the one that
    /// declares it. So it is where it was exactly when, for every layer in the
    /// chain that declares one, the declaration is unchanged and the enclosing
    /// layer's transform to the screen is unchanged. A changed declaration, an
    /// effect that changed strength, or a reorder all set `bounds_damage`, and
    /// any of those on an ancestor refuses outright: the pixels `old` holds
    /// were composited through something that is no longer true.
    fn ancestor_clip_settled(&self, id: LayerId) -> bool {
        let mut current = Some(id);
        while let Some(layer_id) = current {
            let layer = self.layer(layer_id);
            if layer_id != id && layer.bounds_damage {
                return false;
            }
            if layer.effect.clip.is_some() {
                if let Some(enclosing) = layer.parent {
                    if self.screen_transform(enclosing)
                        != self.layer(enclosing).last_screen_transform
                    {
                        return false;
                    }
                }
            }
            current = layer.parent;
        }
        true
    }

    /// The clip `id`'s ancestors declare, in screen space, or `None` when none
    /// of them does.
    ///
    /// This is the clip that does **not** move when `id`'s own transform does —
    /// the viewport a scrolled list's rows travel inside. A copy has to stay
    /// inside it, because the copy writes pixels directly and no command's clip
    /// will hold it back.
    fn ancestor_clip(&self, id: LayerId) -> Option<Rect> {
        // The chain from the root down to `id`, so the fold can map each declared
        // clip out of the space it was declared in.
        let mut chain = vec![id];
        let mut current = self.layer(id).parent;
        while let Some(parent) = current {
            chain.push(parent);
            current = self.layer(parent).parent;
        }
        chain.reverse();

        let mut inherited = Transform::IDENTITY;
        let mut clip: Option<Rect> = None;
        for &layer_id in &chain {
            let layer = self.layer(layer_id);
            if let Some(declared) = layer.effect.clip {
                // Declared in the enclosing layer's space, which `inherited`
                // maps to the screen right now.
                let mapped = inherited.apply_rect(declared);
                clip = Some(clip.map_or(mapped, |outer| outer.intersect(mapped)));
            }
            inherited = layer.transform.then(inherited);
        }
        clip
    }

    /// Grant or refuse the copies the movers ask for.
    ///
    /// Movers of one delta first cluster by overlap — two overlapping copies
    /// read each other's half-written sources, so they carry as one — and the
    /// clusters then bridge through interstices whose ink the sweep test
    /// already approves. Each surviving cluster faces the grant test; a granted
    /// cluster emits one copy plus its exact strips, a refused one falls back to
    /// both-bounds damage for every mover in it.
    fn grant_or_refuse(&self, movers: &[Mover], damage: &mut Damage) {
        if movers.is_empty() {
            return;
        }
        // Every layer that qualified as a mover of *any* delta: their pixels
        // ride their own copies rather than any both-bounds fallback, so the
        // sweep has to treat a different delta's mover as staying ink.
        let qualified_all: Vec<LayerId> = movers.iter().map(|m| m.id).collect();

        // One pass per distinct delta: only movers of the same delta can cluster.
        let mut remaining: Vec<&Mover> = movers.iter().collect();
        while !remaining.is_empty() {
            let delta = remaining[0].delta;
            let group: Vec<&Mover> = remaining
                .iter()
                .copied()
                .filter(|m| m.delta == delta)
                .collect();
            remaining.retain(|m| m.delta != delta);
            let mover_ids: Vec<LayerId> = group.iter().map(|m| m.id).collect();
            let mover_extents: Vec<Rect> = group.iter().flat_map(|m| [m.old, m.new]).collect();

            // Cluster by overlap of what is carried. Extents that overlap —
            // shadow fringes reach into the neighbour below — must copy as one,
            // because two applied separately read each other's half-written
            // sources.
            let mut clusters: Vec<Vec<&Mover>> = Vec::new();
            for mover in &group {
                let mut joined: Vec<usize> = Vec::new();
                for (index, cluster) in clusters.iter().enumerate() {
                    if cluster.iter().any(|m| m.old.overlaps(mover.old)) {
                        joined.push(index);
                    }
                }
                // Removed from the back so the retained indices stay valid.
                let mut merged: Vec<&Mover> = vec![mover];
                for index in joined.into_iter().rev() {
                    merged.extend(clusters.swap_remove(index));
                }
                clusters.push(merged);
            }

            // Bridge through interstices: two clusters of one delta whose gap
            // contains nothing the sweep test disapproves of carry as one bigger
            // copy. Bridging is what keeps a scrolling list to one memmove rather
            // than one per row — the gaps between rows are background, and
            // background can be carried as surely as the rows above it.
            let mut bridged = true;
            while bridged && clusters.len() > 1 {
                bridged = false;
                'attempt: for i in 0..clusters.len() {
                    for j in (i + 1)..clusters.len() {
                        let src_i = carried_source(&clusters[i], delta);
                        let src_j = carried_source(&clusters[j], delta);
                        let bridged_src = src_i.union(src_j);
                        let swept = bridged_src.union(CopyRegion::new(bridged_src, delta).dst);
                        if self
                            .swept_rect_is_grantable(
                                swept,
                                &mover_ids,
                                &mover_extents,
                                &qualified_all,
                            )
                            .is_some()
                        {
                            let mut merged = clusters.swap_remove(j);
                            merged.extend(clusters.swap_remove(i));
                            clusters.push(merged);
                            bridged = true;
                            break 'attempt;
                        }
                    }
                }
            }

            for cluster in clusters {
                // What the surface showed of these movers, and the part of it
                // the copy reads: all of it, unless a window cuts some off.
                let shown: Rect = cluster.iter().fold(Rect::ZERO, |acc, m| acc.union(m.old));
                let src = carried_source(&cluster, delta);
                let dst = CopyRegion::new(src, delta).dst;
                let swept = src.union(dst);
                let granted = if src.is_empty() {
                    None
                } else {
                    self.swept_rect_is_grantable(swept, &mover_ids, &mover_extents, &qualified_all)
                };
                if let Some(over) = granted {
                    damage.add_copy(CopyRegion::new(src, delta));
                    // Ink drawn over the movers: repaint where it is — the
                    // copy put bare page there — and where the copy carried
                    // it to.
                    for ink in over {
                        damage.add(ink.intersect(swept));
                        damage.add(CopyRegion::new(ink.intersect(src), delta).dst);
                    }
                    // The strips a translation vacates and exposes, exact: the
                    // copy already carries the interior's pixels, fringes
                    // included, so growing the strips would only repaint what is
                    // already correct and merge a ring around every mover into
                    // its bounding box.
                    //
                    // What the copy *delivers* is its destination clipped to
                    // the surface — a row sliding past the bottom edge carries
                    // only the part of itself that lands somewhere — so the
                    // strips are measured against that, not against the
                    // unclipped rectangle: vacated, what the mover's old
                    // on-surface pixels covered and the copy does not write;
                    // exposed, what the new frame wants on-surface and the
                    // copy did not deliver — the band a clipped mover revealed,
                    // which is empty for a mover that moved wholly inside both
                    // its clip and the surface.
                    let surface = damage.surface();
                    let src_on = src.intersect(surface);
                    let delivered = CopyRegion::new(src_on, delta).dst.intersect(surface);
                    // Measured against everything the movers showed, not only
                    // what was read: what a window kept the copy from reading
                    // is vacated all the same.
                    for strip in rect_minus(shown.intersect(surface), delivered) {
                        damage.add_strip(strip);
                    }
                    let new_on: Rect = cluster
                        .iter()
                        .fold(Rect::ZERO, |acc, m| acc.union(m.new))
                        .intersect(surface);
                    for strip in rect_minus(new_on, delivered) {
                        damage.add_strip(strip);
                    }
                    // A carried re-record: the recording changed *and* moved, so
                    // the diff between the two recordings replays on top of the
                    // carried pixels, mapped where the recording sits now.
                    for mover in &cluster {
                        if mover.re_recorded {
                            let layer = self.layer(mover.id);
                            damage.add_between(
                                &layer.previous,
                                &layer.scene,
                                self.screen_transform(mover.id),
                            );
                        }
                    }
                } else {
                    for mover in &cluster {
                        damage.add(mover.old);
                        damage.add(mover.new);
                        if mover.re_recorded {
                            let layer = self.layer(mover.id);
                            damage.add_between(
                                &layer.previous,
                                &layer.scene,
                                self.screen_transform(mover.id),
                            );
                        }
                    }
                }
            }
        }
    }

    /// Whether every ink reaching `swept` either moves lockstep or is a flat
    /// opaque fill spanning it.
    ///
    /// The walk considers only ink that stays put *and* keeps its recording —
    /// a layer that moved by any delta is carried or fully repainted by its own
    /// damage, and either way the copy cannot strand it: lockstep pixels ride
    /// the copy, and a refused mover's both-bounds damage repaints exactly where
    /// it landed. What the copy must be judged against is the ink that did not
    /// change at all, from both directions: the recordings the surface holds at
    /// where they sat, and the current recordings at where they sit now — a
    /// command seen in only one of the two walks is ink that appeared or
    /// vanished, and either refuses.
    ///
    /// # Ink over the movers is repaired, not refused
    ///
    /// A button floating over a scrolling page, a header's shadow reaching
    /// down onto it, a bar of frosted glass: ink that stays put and is drawn
    /// *after* the movers. The copy carries it along with the page beneath —
    /// wrong where it lands, and where it was the page now shows without it.
    /// Both places are known exactly, so they are returned for the caller to
    /// repaint and the rest of the page is still carried. Refusing instead
    /// repainted the whole window on every scrolled frame of every app with a
    /// floating button, which on a phone is the difference between a list
    /// that follows the finger and one that does not.
    ///
    /// Ink *under* the movers still has to be one flat colour: what shows
    /// through the page's gaps travels with the copy, and only a flat ground
    /// looks the same wherever it lands.
    ///
    /// `None` refuses. `Some` grants, with the bounds of the ink over the
    /// movers that reaches `swept`.
    fn swept_rect_is_grantable(
        &self,
        swept: Rect,
        mover_ids: &[LayerId],
        mover_extents: &[Rect],
        qualified_all: &[LayerId],
    ) -> Option<Vec<Rect>> {
        // Ink that stays and is drawn over the movers, from either frame.
        let mut over: Vec<Rect> = Vec::new();
        // Ink the surface holds.
        let mut held_fills: Vec<(Rect, Color)> = Vec::new();
        for index in 0..self.slots.len() {
            let Some(id) = self.live_id(index) else {
                continue;
            };
            if mover_ids.contains(&id) {
                continue;
            }
            let layer = self.layer(id);
            // What the copy cannot strand: a layer that moved but failed to
            // qualify as a mover fell to the repainted path, whose both-bounds
            // damage repaints exactly where the copy lands. A mover of a
            // different delta is the one kind of moving ink that stays: its
            // pixels ride its own copy and nothing repaints them here, so its
            // ink reaching this swept rectangle is two copies disagreeing about
            // the same pixels, and it refuses.
            let transform_moved = self.screen_transform(id) != layer.last_screen_transform;
            if !qualified_all.contains(&id) && (layer.bounds_damage || transform_moved) {
                continue;
            }
            let old_bounds = layer.last_screen_transform.apply_rect(
                if layer.paint_count != layer.settled_paint_count {
                    &layer.previous
                } else {
                    &layer.scene
                }
                .bounds(),
            );
            if !old_bounds.overlaps(swept) {
                continue;
            }
            let old_recording = if layer.paint_count != layer.settled_paint_count {
                &layer.previous
            } else {
                &layer.scene
            };
            let transform = layer.last_screen_transform;
            for (at, command) in old_recording.commands().iter().enumerate() {
                let bounds = transform.apply_rect(command.bounds());
                if bounds.is_empty() || !bounds.overlaps(swept) {
                    continue;
                }
                if self.drawn_over_all(id, at, mover_ids) {
                    over.push(bounds);
                    continue;
                }
                held_fills.push((bounds, flat_opaque_fill(command)?));
            }
        }
        if !flat_fills_span(&held_fills, swept, mover_extents) {
            return None;
        }

        // Ink the new frame wants.
        let mut wanted_fills: Vec<(Rect, Color)> = Vec::new();
        for index in 0..self.slots.len() {
            let Some(id) = self.live_id(index) else {
                continue;
            };
            if mover_ids.contains(&id) {
                continue;
            }
            let layer = self.layer(id);
            let transform_moving =
                layer.bounds_damage || self.screen_transform(id) != layer.last_screen_transform;
            if !qualified_all.contains(&id) && transform_moving {
                continue;
            }
            let new_bounds = self.screen_transform(id).apply_rect(layer.scene.bounds());
            if !new_bounds.overlaps(swept) && !transform_moving {
                continue;
            }
            let transform = self.screen_transform(id);
            for (at, command) in layer.scene.commands().iter().enumerate() {
                let bounds = transform.apply_rect(command.bounds());
                if bounds.is_empty() || !bounds.overlaps(swept) {
                    continue;
                }
                if self.drawn_over_all(id, at, mover_ids) {
                    over.push(bounds);
                    continue;
                }
                wanted_fills.push((bounds, flat_opaque_fill(command)?));
            }
        }
        if !flat_fills_span(&wanted_fills, swept, mover_extents) {
            return None;
        }

        // Ink that left with a removed subtree: the surface holds it, the new
        // frame wants nothing there, and a copy would carry it somewhere it
        // should not be.
        if self.vacated.iter().any(|rect| rect.overlaps(swept)) {
            return None;
        }

        Some(over)
    }

    /// Whether command `at` of `layer`'s recording is drawn after everything
    /// each of `movers` draws: ink that lies *over* them.
    ///
    /// The composite splices a child into its parent's recording before the
    /// parent's command number `slot`, and children of one slot in the order
    /// they are held. So for a layer that is an ancestor of a mover the
    /// answer is whether the command comes at or after the slot of the child
    /// leading to the mover; for any other layer it is which of the two
    /// branches under their common ancestor is spliced later. A layer inside
    /// a mover is not over it, and neither is anything this cannot place.
    fn drawn_over_all(&self, layer: LayerId, at: usize, movers: &[LayerId]) -> bool {
        !movers.is_empty()
            && movers
                .iter()
                .all(|&mover| self.drawn_over(layer, at, mover))
    }

    fn drawn_over(&self, layer: LayerId, at: usize, mover: LayerId) -> bool {
        // The mover and its ancestors, nearest first.
        let mut up = vec![mover];
        while let Some(parent) = self.layer(*up.last().expect("the mover")).parent {
            up.push(parent);
        }
        if let Some(depth) = up.iter().position(|&id| id == layer) {
            // An ancestor: its own commands, either side of the branch.
            return depth > 0 && at >= self.layer(up[depth - 1]).slot;
        }
        // Climb from `layer` to the first ancestor the mover shares.
        let mut branch = layer;
        while let Some(parent) = self.layer(branch).parent {
            if let Some(depth) = up.iter().position(|&id| id == parent) {
                if depth == 0 {
                    // Inside the mover.
                    return false;
                }
                let toward_mover = up[depth - 1];
                let (mine, theirs) = (self.layer(branch).slot, self.layer(toward_mover).slot);
                if mine != theirs {
                    return mine > theirs;
                }
                let held = &self.layer(parent).children;
                let place = |id: LayerId| held.iter().position(|&child| child == id);
                return matches!((place(branch), place(toward_mover)), (Some(a), Some(b)) if a > b);
            }
            branch = parent;
        }
        false
    }

    /// The `LayerId` living in slot `index`, if any.
    fn live_id(&self, index: usize) -> Option<LayerId> {
        let slot = &self.slots[index];
        slot.layer.as_ref().map(|_| {
            LayerId::new(
                u32::try_from(index).expect("layer arena overflowed u32"),
                slot.generation,
            )
        })
    }

    /// Settle the tree after a frame is presented.
    ///
    /// Records where every layer ended up, so the next frame can damage the
    /// pixels this one leaves behind, and drops the pending and vacated sets.
    pub fn end_frame(&mut self) {
        // Walked by index rather than collected first: this runs on every
        // presented frame, and the list it used to build was a steady-state
        // allocation the Vieww standard counts.
        for index in 0..self.slots.len() {
            let slot = &self.slots[index];
            if slot.layer.is_none() {
                continue;
            }
            let id = LayerId::new(
                u32::try_from(index).expect("layer arena overflowed u32"),
                slot.generation,
            );
            let bounds = self.screen_bounds(id);
            let transform = self.screen_transform(id);
            let layer = self.layer_mut(id);
            layer.last_screen_bounds = bounds;
            layer.last_screen_transform = transform;
            layer.bounds_damage = false;
            layer.settled_paint_count = layer.paint_count;
        }
        self.pending.clear();
        self.vacated.clear();
    }
}

/// One pending layer whose position changed this frame and whose pixels, by
/// everything the tree knows, are entitled to travel rather than repaint.
///
/// Not a public type: this exists for one call of [`LayerTree::damage`] and
/// never leaves it.
struct Mover {
    id: LayerId,
    /// The whole-pixel translation the layer underwent.
    delta: Offset,
    /// The painted extent where the recording sat at the end of the last frame.
    old: Rect,
    /// The painted extent where the recording sits now.
    new: Rect,
    /// Whether the recording was replaced this frame too — a carried re-record.
    re_recorded: bool,
    /// The ancestors' clip, for a mover that does not land inside it whole: a
    /// scrolling page in its viewport. Only the part of `old` whose
    /// destination is still inside the window is carried.
    window: Option<Rect>,
}

/// What a cluster's copy reads: everything its movers showed, less what a
/// window would cut off at the destination.
fn carried_source(cluster: &[&Mover], delta: Offset) -> Rect {
    let src: Rect = cluster.iter().fold(Rect::ZERO, |acc, m| acc.union(m.old));
    if cluster.iter().all(|m| m.window.is_none()) {
        return src;
    }
    let cut = cluster
        .iter()
        .filter_map(|m| m.window)
        .fold(src, |src, window| {
            src.intersect(window.translate(Offset::new(-delta.dx, -delta.dy)))
        });
    // Whole pixels, inward. `Damage::add_copy` rounds a source *out* to whole
    // pixels, which is harmless for a mover with room around it and is not
    // here: this source ends exactly where the window does, and a fraction of
    // a pixel more is a row carried to the far side of the window's edge —
    // two device rows of a page drawn over the header above it, on a phone.
    // The sliver left out is repainted with the band that arrives.
    //
    // Only the edges the window cut. An edge that is still the movers' own
    // has the room it always had, and pulling it in as well leaves a sliver
    // the whole height of the page, which joins the band at the top to the
    // band at the bottom and repaints everything between.
    Rect::new(
        if cut.left > src.left {
            cut.left.ceil()
        } else {
            cut.left
        },
        if cut.top > src.top {
            cut.top.ceil()
        } else {
            cut.top
        },
        if cut.right < src.right {
            cut.right.floor()
        } else {
            cut.right
        },
        if cut.bottom < src.bottom {
            cut.bottom.floor()
        } else {
            cut.bottom
        },
    )
}

/// The translation between two transforms, when that is all that differs —
/// and something did.
///
/// A scaled or rotated move re-samples every pixel — there is nothing to carry
/// and no command diff to find, so the caller damages both bounds. A fractional
/// translation would resample too, and a hair off the pixel grid rejects it:
/// the epsilon covers the f32 representation of offsets that were computed to
/// land on whole pixels, and nothing wider than that.
///
/// An unchanged transform answers `None` too, deliberately: a layer that
/// re-recorded without moving has nothing to carry and a diff to report, which
/// is the `repainted` half of the partition — treating it as a mover of zero
/// would hand the grant a swept rectangle the size of the layer for a copy
/// that carries nothing anywhere.
fn whole_pixel_delta(old: Transform, new: Transform, ratio: f32) -> Option<Offset> {
    if old == new {
        return None;
    }
    if old.a != new.a || old.b != new.b || old.c != new.c || old.d != new.d {
        return None;
    }
    let dx = new.tx - old.tx;
    let dy = new.ty - old.ty;
    if dx == 0.0 && dy == 0.0 {
        return None;
    }
    let on_grid = |v: f32| (v * ratio - (v * ratio).round()).abs() <= 1e-3;
    if !on_grid(dx) || !on_grid(dy) {
        return None;
    }
    let snap = |v: f32| (v * ratio).round() / ratio;
    let delta = Offset::new(snap(dx), snap(dy));
    // A move too small to be a pixel is on the grid by the test above and
    // snaps to nothing: the last frames of a slide that is settling move a
    // layer by a thousandth of a pixel. That is not something to carry — a
    // copy of nothing onto itself — and granting it kept whatever the layer
    // showed last frame, while what was inside it had changed. It repaints.
    (delta.dx != 0.0 || delta.dy != 0.0).then_some(delta)
}

/// `a` minus `b`, as at most four disjoint rectangles.
///
/// Top and bottom bands first, then the left and right bands between them —
/// disjoint by construction, so a caller summing them cannot double-count a
/// corner.
fn rect_minus(a: Rect, b: Rect) -> Vec<Rect> {
    let inter = a.intersect(b);
    if inter.is_empty() {
        return vec![a];
    }
    let mut out = Vec::with_capacity(4);
    if inter.top > a.top {
        out.push(Rect::new(a.left, a.top, a.right, inter.top));
    }
    if inter.bottom < a.bottom {
        out.push(Rect::new(a.left, inter.bottom, a.right, a.bottom));
    }
    if inter.left > a.left {
        out.push(Rect::new(a.left, inter.top, inter.left, inter.bottom));
    }
    if inter.right < a.right {
        out.push(Rect::new(inter.right, inter.top, a.right, inter.bottom));
    }
    out.into_iter().filter(|r| !r.is_empty()).collect()
}

/// The flat, opaque colour a command paints with, when it is exactly that.
///
/// A gradient is not flat — its ramp resolves against the shape's own bounds,
/// which sit still while the copy's pixels move, and shifted ramp pixels are
/// wrong ones. A translucent fill is not opaque — the ink under it shows, and
/// if that ink does not travel with the copy the blend comes out different.
fn flat_opaque_fill(command: &Command) -> Option<Color> {
    match command {
        Command::FillRect { paint, .. } if paint.gradient.is_none() && paint.color.a == 255 => {
            Some(paint.color)
        }
        _ => None,
    }
}

/// Whether the flat fills, with the movers' own extents, cover `swept` in one
/// colour.
///
/// Every pixel of the swept rectangle has to hold either a mover's ink — which
/// travels — or one flat colour — which the copy moves onto itself and nothing
/// changes. Two colours cannot do that: a pixel of one colour would be carried
/// onto the other's ground wherever the delta crosses the seam, and a gap in
/// the coverage is the same fault with the base colour standing in for the
/// second ink. Coverage is measured by subtraction rather than by unions,
/// because a union's bounding box covers gaps its rectangles do not.
fn flat_fills_span(fills: &[(Rect, Color)], swept: Rect, movers: &[Rect]) -> bool {
    if let Some(color) = fills.first().map(|(_, color)| *color) {
        if fills.iter().any(|(_, other)| *other != color) {
            return false;
        }
    }
    let mut uncovered = vec![swept];
    for (rect, _) in fills {
        uncovered = uncovered
            .iter()
            .flat_map(|fragment| rect_minus(*fragment, *rect))
            .collect();
        if uncovered.is_empty() {
            return true;
        }
    }
    for rect in movers {
        uncovered = uncovered
            .iter()
            .flat_map(|fragment| rect_minus(*fragment, *rect))
            .collect();
        if uncovered.is_empty() {
            return true;
        }
    }
    uncovered.is_empty()
}

impl fmt::Debug for LayerTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LayerTree")
            .field("layers", &self.len())
            .field("root", &self.root)
            .field("pending", &self.pending.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use vieww_foundation::{Color, Offset};

    use super::*;
    use crate::Canvas;

    const SURFACE: Rect = Rect::new(0.0, 0.0, 1000.0, 1000.0);

    /// Paints one rectangle into `id`, filling the layer's local space.
    fn paint(tree: &mut LayerTree, id: LayerId, rect: Rect, color: Color) {
        tree.begin_paint(id).fill_rect(rect, color.into());
    }

    /// Every `PushLayer` alpha in `scene`, in order.
    fn layer_alphas(scene: &Scene) -> Vec<f32> {
        scene
            .commands()
            .iter()
            .filter_map(|command| match command {
                crate::Command::PushLayer { alpha, .. } => Some(*alpha),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_effect_on_a_layer_fades_its_own_recording() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        tree.set_effect(root, LayerEffect::new(0.5));

        let scene = tree.composite();
        assert_eq!(layer_alphas(&scene), vec![0.5]);
    }

    #[test]
    fn a_child_layers_pixels_are_inside_its_parents_effect() {
        // **The bug this whole mechanism exists for.** The paint walk stops at a
        // nested boundary, so a fade recorded above one never encloses its
        // commands. Here the fade lives on the layer instead, and `composite`
        // wraps the child's content in it along with the parent's own.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.set_effect(root, LayerEffect::new(0.5));

        let scene = tree.composite();
        let commands = scene.commands();
        let push = commands
            .iter()
            .position(|c| matches!(c, crate::Command::PushLayer { .. }))
            .expect("a layer was opened");
        let pop = commands
            .iter()
            .position(|c| matches!(c, crate::Command::PopLayer))
            .expect("and closed");
        let fills = commands
            .iter()
            .enumerate()
            .filter(|(_, c)| matches!(c, crate::Command::FillRect { .. }))
            .count();

        assert_eq!(fills, 2, "both layers recorded something");
        assert!(
            push < pop,
            "the child's fill is between the markers, not after them"
        );
        assert_eq!(pop, commands.len() - 1, "the group closes last");
    }

    #[test]
    fn a_layer_with_nothing_to_do_emits_no_markers() {
        // A pair of markers costs a compositing target in the backend and gives
        // `Damage` a layer to reason about, for an effect that changes no pixel.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        tree.set_effect(root, LayerEffect::new(1.0));

        assert!(layer_alphas(&tree.composite()).is_empty());
    }

    #[test]
    fn changing_an_effect_damages_the_layer_though_the_recording_is_identical() {
        // The trap: a command diff between the two scenes finds nothing, while
        // every pixel the layer covers changed strength. Clean damage over a
        // stale screen is the one direction that is never safe.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        tree.end_frame();
        assert!(tree.damage(SURFACE).regions().is_empty(), "settled");

        tree.set_effect(root, LayerEffect::new(0.5));
        assert!(
            !tree.damage(SURFACE).regions().is_empty(),
            "a fade that repaints nothing still changes pixels"
        );
    }

    #[test]
    fn re_declaring_the_same_effect_costs_nothing() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        tree.set_effect(root, LayerEffect::new(0.5));
        tree.end_frame();

        tree.set_effect(root, LayerEffect::new(0.5));
        assert!(
            tree.damage(SURFACE).regions().is_empty(),
            "a sync that reassigns the same value must not repaint"
        );
    }

    #[test]
    fn effects_multiply_rather_than_the_inner_one_winning() {
        let combined = LayerEffect::new(0.5).then(LayerEffect::new(0.5));
        assert!((combined.alpha - 0.25).abs() < f32::EPSILON);
    }

    #[test]
    fn a_nan_alpha_is_an_invisible_group_rather_than_a_panic() {
        // Progress is usually a division, and `0.0 / 0.0` should not take down a
        // compositor. Same rule `RenderOpacity` follows.
        assert_eq!(LayerEffect::new(f32::NAN).alpha, 0.0);
    }

    /// Every fill's clip bounds, in order.
    fn fill_clips(scene: &Scene) -> Vec<Option<Rect>> {
        scene
            .commands()
            .iter()
            .filter(|command| matches!(command, crate::Command::FillRect { .. }))
            .map(|command| command.clip().bounds())
            .collect()
    }

    #[test]
    fn a_clip_reaches_a_child_layer_the_recording_could_not() {
        // **The second instance of the bug `LayerEffect` exists for.** The paint
        // walk stops at a nested boundary, so an ancestor's `save`/`clip_rect`
        // is folded into a scene the child's commands never enter. A `Viewport`
        // both clips and is a boundary, so this is every scrollable.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        // The child paints well outside what the parent allows.
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        tree.set_effect(
            child,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0)),
        );

        assert_eq!(
            fill_clips(&tree.composite()),
            vec![Some(Rect::new(0.0, 0.0, 10.0, 10.0))],
            "the child's own commands carry the clip declared above it"
        );
    }

    #[test]
    fn a_clip_keeps_applying_to_layers_further_down() {
        // The clip is declared once, two levels above. A grandchild that owns a
        // layer is exactly as far outside the window as a child that does not,
        // so stopping the clip at one generation would be the same bug moved.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        let grandchild = tree.insert(Some(child), Transform::IDENTITY);
        paint(
            &mut tree,
            grandchild,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        tree.set_effect(
            child,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0)),
        );

        assert_eq!(
            fill_clips(&tree.composite()),
            vec![Some(Rect::new(0.0, 0.0, 10.0, 10.0))]
        );
    }

    #[test]
    fn a_clip_does_not_leak_onto_a_sibling_subtree() {
        // The direction a fix is most likely to break, and the one that is
        // invisible in the test above: a clip left in force would silently trim
        // everything composited after it.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let clipped = tree.insert(Some(root), Transform::IDENTITY);
        let sibling = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            clipped,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        paint(
            &mut tree,
            sibling,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::RED,
        );
        tree.set_effect(
            clipped,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0)),
        );

        assert_eq!(
            fill_clips(&tree.composite()),
            vec![Some(Rect::new(0.0, 0.0, 10.0, 10.0)), None],
            "the sibling is composited unclipped"
        );
    }

    #[test]
    fn a_group_grows_to_hold_the_boundary_spliced_into_it() {
        // A fading group whose own ink is one small bar, with a nested
        // boundary — a scrolling page — reached while the group is open.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let page = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            page,
            Rect::new(0.0, 0.0, 400.0, 800.0),
            Color::BLUE,
        );
        {
            let canvas = tree.begin_paint(root);
            canvas.push_layer(
                Rect::new(0.0, 0.0, 400.0, 800.0),
                0.5,
                crate::BlendMode::Normal,
            );
            canvas.fill_rect(Rect::new(0.0, 700.0, 400.0, 800.0), Color::RED.into());
            canvas.pop_layer();
        }
        // Reached straight after the group opened, before the bar.
        tree.set_slot(page, 1);

        let scene = tree.composite();
        let group = scene
            .commands()
            .iter()
            .find_map(|command| match command {
                crate::Command::PushLayer { bounds, .. } => Some(*bounds),
                _ => None,
            })
            .expect("the group");
        assert_eq!(
            group,
            Rect::new(0.0, 0.0, 400.0, 800.0),
            "the group holds the page, not only the bar"
        );
        assert_eq!(layer_alphas(&scene), vec![0.5], "and it is still one group");
    }

    #[test]
    fn the_clip_is_read_in_the_enclosing_layers_space() {
        // The clip is declared where it was *found* — between the enclosing
        // boundary and this one — so it goes through the inherited transform and
        // not through this layer's own. Getting that wrong offsets the window by
        // the child's placement, which looks right until the child moves.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(100.0, 0.0)));
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        tree.set_effect(
            child,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0)),
        );

        assert_eq!(
            fill_clips(&tree.composite()),
            vec![Some(Rect::new(0.0, 0.0, 10.0, 10.0))],
            "not shifted by the child's own 100pt offset"
        );
    }

    #[test]
    fn nested_clips_intersect() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        let grandchild = tree.insert(Some(child), Transform::IDENTITY);
        paint(
            &mut tree,
            grandchild,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        tree.set_effect(
            child,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 30.0, 30.0)),
        );
        tree.set_effect(
            grandchild,
            LayerEffect::default().clipped_to(Rect::new(20.0, 0.0, 100.0, 10.0)),
        );

        assert_eq!(
            fill_clips(&tree.composite()),
            vec![Some(Rect::new(20.0, 0.0, 30.0, 10.0))],
            "both apply, so the window is the overlap"
        );
    }

    #[test]
    fn a_clip_that_excludes_everything_records_nothing_at_all() {
        // Not "records commands that draw nothing": a `PushLayer` kept while its
        // `PopLayer` was dropped would unbalance the stack, so the whole
        // recording goes or none of it does.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 500.0, 500.0),
            Color::BLUE,
        );
        tree.set_effect(child, LayerEffect::new(0.5).clipped_to(Rect::ZERO));

        let scene = tree.composite();
        assert!(fill_clips(&scene).is_empty(), "nothing was recorded");
        assert_eq!(
            scene
                .commands()
                .iter()
                .filter(|c| matches!(c, crate::Command::PopLayer))
                .count(),
            scene
                .commands()
                .iter()
                .filter(|c| matches!(c, crate::Command::PushLayer { .. }))
                .count(),
            "and the markers are still balanced"
        );
    }

    #[test]
    fn changing_a_clip_damages_the_layer_though_the_recording_is_identical() {
        // The same trap the alpha falls into: the commands are untouched, so a
        // diff of the two recordings reports nothing while the window over them
        // moved. Clean damage over a stale screen is never safe.
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 50.0, 50.0), Color::RED);
        tree.end_frame();
        assert!(tree.damage(SURFACE).regions().is_empty(), "settled");

        tree.set_effect(
            root,
            LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0)),
        );
        assert!(!tree.damage(SURFACE).regions().is_empty());
    }

    #[test]
    fn a_clip_alone_opens_no_compositing_target() {
        // A clip is a mask on commands, not a group: giving it `PushLayer` would
        // cost a texture in the backend and a layer for `Damage` to reason about
        // for something that needs neither.
        let effect = LayerEffect::default().clipped_to(Rect::new(0.0, 0.0, 10.0, 10.0));
        assert!(!effect.groups(), "no markers");
        assert!(!effect.is_a_no_op(), "but not nothing, either");
    }

    #[test]
    fn a_new_tree_has_no_root_until_something_is_inserted() {
        let tree = LayerTree::new();
        assert!(tree.root().is_none());
        assert!(tree.is_empty());
        assert!(tree.composite().is_empty());
    }

    #[test]
    fn the_first_insert_becomes_the_root() {
        let tree = LayerTree::with_root();
        assert_eq!(tree.len(), 1);
        assert!(tree.root().is_some());
    }

    #[test]
    fn a_new_layer_starts_pending_because_it_has_nothing_recorded() {
        let tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        assert_eq!(tree.needs_paint(), vec![root]);
    }

    #[test]
    fn painting_clears_the_previous_recording_rather_than_appending() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");

        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        paint(
            &mut tree,
            root,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );

        assert_eq!(tree.layer(root).scene().len(), 1, "content would double up");
        assert_eq!(tree.layer(root).scene().fills()[0].1.color, Color::BLUE);
    }

    #[test]
    fn painting_clears_the_pending_flag() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");

        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        assert!(tree.needs_paint().is_empty());
        assert_eq!(tree.layer(root).paint_count(), 1);
    }

    #[test]
    fn marking_a_child_pending_does_not_pending_its_parent() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            root,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Color::RED,
        );
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        tree.mark_needs_paint(child);

        assert_eq!(
            tree.needs_paint(),
            vec![child],
            "a repaint must stop at the boundary, not walk to the root"
        );
        assert_eq!(
            tree.layer(root).paint_count(),
            1,
            "the root must not repaint"
        );
    }

    #[test]
    fn compositing_puts_children_over_their_parents_content() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            root,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Color::RED,
        );
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );

        let fills = tree.composite().fills();
        assert_eq!(fills.len(), 2);
        assert_eq!(fills[0].1.color, Color::RED, "parent content is underneath");
        assert_eq!(fills[1].1.color, Color::BLUE);
    }

    #[test]
    fn a_layers_transform_is_applied_when_compositing() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(50.0, 20.0)));

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );

        assert_eq!(
            tree.composite().fills()[0].0,
            Rect::new(50.0, 20.0, 60.0, 30.0),
            "a layer records in its own space and is placed at composite time"
        );
    }

    #[test]
    fn nested_transforms_accumulate_down_the_layer_tree() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let middle = tree.insert(Some(root), Transform::translate(Offset::new(10.0, 10.0)));
        let leaf = tree.insert(Some(middle), Transform::translate(Offset::new(5.0, 5.0)));

        paint(&mut tree, leaf, Rect::new(0.0, 0.0, 1.0, 1.0), Color::RED);

        assert_eq!(
            tree.composite().fills()[0].0,
            Rect::new(15.0, 15.0, 16.0, 16.0)
        );
        assert_eq!(
            tree.screen_transform(leaf),
            Transform::translate(Offset::new(15.0, 15.0))
        );
    }

    #[test]
    fn a_repainted_layer_composites_its_new_content_without_the_parent_repainting() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            root,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Color::RED,
        );
        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::GREEN,
        );

        let fills = tree.composite().fills();
        assert_eq!(fills[0].1.color, Color::RED, "reused, not re-recorded");
        assert_eq!(fills[1].1.color, Color::GREEN);
        assert_eq!(tree.layer(root).paint_count(), 1);
    }

    #[test]
    fn moving_a_layer_damages_both_the_old_and_the_new_position() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        tree.set_transform(child, Transform::translate(Offset::new(500.0, 500.0)));

        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(0.0, 0.0, 10.0, 10.0)),
            "the vacated pixels still hold the old content: {damage}"
        );
        assert!(
            damage.intersects(Rect::new(500.0, 500.0, 510.0, 510.0)),
            "{damage}"
        );
    }

    #[test]
    fn setting_the_same_transform_marks_nothing_pending() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(5.0, 5.0)));

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();
        assert!(tree.is_clean());

        tree.set_transform(child, Transform::translate(Offset::new(5.0, 5.0)));
        assert!(tree.is_clean(), "a no-op sync must not schedule work");
    }

    #[test]
    fn removing_a_layer_damages_the_pixels_it_leaves_behind() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(300.0, 300.0)));

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        tree.remove(child);

        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(300.0, 300.0, 310.0, 310.0)),
            "a deleted subtree stays on screen until something repaints over it: {damage}"
        );
        assert!(tree.composite().is_empty());
    }

    #[test]
    fn removing_a_layer_removes_its_descendants() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let middle = tree.insert(Some(root), Transform::IDENTITY);
        let leaf = tree.insert(Some(middle), Transform::IDENTITY);

        tree.remove(middle);

        assert!(!tree.is_alive(middle));
        assert!(!tree.is_alive(leaf));
        assert_eq!(tree.len(), 1);
        assert!(tree.layer(root).children().is_empty());
    }

    #[test]
    fn a_reused_slot_does_not_answer_to_the_old_id() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let first = tree.insert(Some(root), Transform::IDENTITY);
        tree.remove(first);
        let second = tree.insert(Some(root), Transform::IDENTITY);

        assert_eq!(first.index(), second.index(), "the slot is reused");
        assert_ne!(first, second);
        assert!(!tree.is_alive(first));
        assert!(tree.is_alive(second));
    }

    #[test]
    fn mark_needs_paint_on_a_dead_layer_is_ignored() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);
        tree.remove(child);

        tree.mark_needs_paint(child);
        assert!(
            !tree.needs_paint().contains(&child),
            "a stale handle must not resurrect a layer"
        );
    }

    #[test]
    fn end_frame_settles_the_tree() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);

        tree.end_frame();
        assert!(tree.is_clean());
        assert!(
            tree.damage(SURFACE).is_clean(),
            "a settled tree needs no repaint"
        );
    }

    #[test]
    fn damage_covers_a_repainted_layers_old_and_new_content() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");

        paint(&mut tree, root, Rect::new(0.0, 0.0, 10.0, 10.0), Color::RED);
        tree.end_frame();

        // Shrinks: the uncovered part of the old bounds must still be repainted.
        paint(&mut tree, root, Rect::new(0.0, 0.0, 4.0, 4.0), Color::RED);

        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(8.0, 8.0, 10.0, 10.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_never_painted_layer_contributes_no_spurious_damage() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");

        // The root has no previous bounds, so it reports `Rect::ZERO` for where it
        // used to be. That must contribute nothing — not a 1x1 region at the
        // origin, which is what inflating an empty rect by the AA bleed produces.
        paint(
            &mut tree,
            root,
            Rect::new(90.0, 90.0, 110.0, 110.0),
            Color::RED,
        );

        let damage = tree.damage(SURFACE);
        assert_eq!(damage.regions().len(), 1, "{damage}");
        assert!(
            !damage.intersects(Rect::new(0.0, 0.0, 2.0, 2.0)),
            "nothing was ever painted at the origin: {damage}"
        );
    }

    #[test]
    fn a_tree_of_empty_layers_is_clean() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(40.0, 40.0)));

        // Painted, but nothing drawn — both layers' bounds are empty.
        tree.begin_paint(root);
        tree.begin_paint(child);

        let damage = tree.damage(SURFACE);
        assert!(
            damage.is_clean(),
            "empty layers must not manufacture work: {damage}"
        );
    }

    #[test]
    fn damage_is_the_difference_between_two_recordings_not_the_whole_layer() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");

        // One layer covering the surface, holding two far-apart rectangles.
        {
            let scene = tree.begin_paint(root);
            scene.fill_rect(Rect::new(0.0, 0.0, 900.0, 900.0), Color::RED.into());
            scene.fill_rect(Rect::new(10.0, 10.0, 30.0, 30.0), Color::BLUE.into());
        }
        tree.end_frame();

        // Repaint with only the small rectangle changed.
        {
            let scene = tree.begin_paint(root);
            scene.fill_rect(Rect::new(0.0, 0.0, 900.0, 900.0), Color::RED.into());
            scene.fill_rect(Rect::new(10.0, 10.0, 30.0, 30.0), Color::GREEN.into());
        }

        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(10.0, 10.0, 30.0, 30.0)),
            "{damage}"
        );
        assert!(
            damage.covered_area() < SURFACE.area() * 0.05,
            "the root layer covers the surface, so taking its bounds would report \
             everything — a blinking caret would cost the screen: {damage}"
        );
    }

    #[test]
    fn a_layer_that_moved_damages_both_places_even_though_it_re_recorded_nothing() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            child,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        tree.set_transform(child, Transform::translate(Offset::new(500.0, 500.0)));

        // The recording is untouched, so the command diff finds nothing at all.
        // Only comparing the transform against last frame's catches this.
        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(0.0, 0.0, 10.0, 10.0)),
            "{damage}"
        );
        assert!(
            damage.intersects(Rect::new(500.0, 500.0, 510.0, 510.0)),
            "{damage}"
        );
        assert_eq!(tree.layer(child).paint_count(), 1, "and it did not repaint");
    }

    #[test]
    fn a_parent_moving_damages_its_children_old_and_new_positions() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let middle = tree.insert(Some(root), Transform::IDENTITY);
        let leaf = tree.insert(Some(middle), Transform::translate(Offset::new(5.0, 5.0)));

        paint(
            &mut tree,
            leaf,
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Color::BLUE,
        );
        tree.end_frame();

        tree.set_transform(middle, Transform::translate(Offset::new(300.0, 300.0)));

        // `middle` is what was marked; `leaf` is what has the pixels. Comparing
        // each layer's transform to the *screen* is what carries the change down.
        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(5.0, 5.0, 15.0, 15.0)),
            "{damage}"
        );
        assert!(
            damage.intersects(Rect::new(305.0, 305.0, 315.0, 315.0)),
            "{damage}"
        );
    }

    #[test]
    fn reordering_children_changes_the_composite_and_damages_them() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let first = tree.insert(Some(root), Transform::IDENTITY);
        let second = tree.insert(Some(root), Transform::IDENTITY);

        paint(
            &mut tree,
            first,
            Rect::new(0.0, 0.0, 40.0, 40.0),
            Color::RED,
        );
        paint(
            &mut tree,
            second,
            Rect::new(0.0, 0.0, 40.0, 40.0),
            Color::BLUE,
        );
        tree.end_frame();
        assert_eq!(tree.composite().fills()[1].1.color, Color::BLUE, "on top");

        tree.set_child_order(root, vec![second, first]);

        assert_eq!(
            tree.composite().fills()[1].1.color,
            Color::RED,
            "the order is the composite order"
        );
        assert!(
            tree.damage(SURFACE)
                .intersects(Rect::new(0.0, 0.0, 40.0, 40.0)),
            "neither recording changed, so the diff finds nothing — a reorder has \
             to damage its bounds outright"
        );
    }

    #[test]
    fn a_new_child_placed_among_the_others_damages_itself_and_not_them() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let a = tree.insert(Some(root), Transform::IDENTITY);
        let b = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            a,
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Color::rgb(200, 0, 0),
        );
        paint(
            &mut tree,
            b,
            Rect::new(0.0, 200.0, 100.0, 300.0),
            Color::rgb(0, 200, 0),
        );
        tree.end_frame();

        // A third arrives and is put first: the two that were there are still
        // one before the other.
        let c = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            c,
            Rect::new(0.0, 400.0, 100.0, 500.0),
            Color::rgb(0, 0, 200),
        );
        tree.set_child_order(root, vec![c, a, b]);
        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(0.0, 400.0, 100.0, 500.0)),
            "{damage}"
        );
        assert!(
            !damage.intersects(Rect::new(0.0, 0.0, 100.0, 100.0)),
            "{damage}"
        );
        assert!(
            !damage.intersects(Rect::new(0.0, 200.0, 100.0, 300.0)),
            "{damage}"
        );
        tree.end_frame();

        // Swapping two that are on screen is a reorder, and damages both.
        tree.set_child_order(root, vec![c, b, a]);
        let damage = tree.damage(SURFACE);
        assert!(
            damage.intersects(Rect::new(0.0, 0.0, 100.0, 100.0)),
            "{damage}"
        );
        assert!(
            damage.intersects(Rect::new(0.0, 200.0, 100.0, 300.0)),
            "{damage}"
        );
    }

    #[test]
    fn setting_the_same_child_order_marks_nothing_pending() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let first = tree.insert(Some(root), Transform::IDENTITY);
        let second = tree.insert(Some(root), Transform::IDENTITY);

        paint(&mut tree, root, Rect::new(0.0, 0.0, 1.0, 1.0), Color::RED);
        paint(&mut tree, first, Rect::new(0.0, 0.0, 1.0, 1.0), Color::RED);
        paint(&mut tree, second, Rect::new(0.0, 0.0, 1.0, 1.0), Color::RED);
        tree.end_frame();

        tree.set_child_order(root, vec![first, second]);
        assert!(tree.is_clean(), "a no-op sync must not schedule work");
    }

    #[test]
    #[should_panic(expected = "not a permutation")]
    fn a_child_order_that_drops_a_child_panics() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let first = tree.insert(Some(root), Transform::IDENTITY);
        let _second = tree.insert(Some(root), Transform::IDENTITY);

        // Silently dropping a child would make it vanish from the frame with
        // nothing anywhere to explain it.
        tree.set_child_order(root, vec![first]);
    }

    #[test]
    fn screen_bounds_of_an_empty_layer_is_zero_not_a_transformed_point() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        let child = tree.insert(Some(root), Transform::translate(Offset::new(90.0, 90.0)));

        assert_eq!(
            tree.screen_bounds(child),
            Rect::ZERO,
            "an empty layer must not damage the point its origin maps to"
        );
    }

    // ------------------------------------------------- the copy machinery

    /// One mover over a flat, opaque, spanning fill, moved by whole pixels:
    /// the frame every scroll of every list is.
    fn scrolled_tree() -> (LayerTree, LayerId) {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            child,
            Rect::new(20.0, 100.0, 280.0, 160.0),
            Color::rgb(230, 230, 230),
        );
        tree.end_frame();
        (tree, child)
    }

    /// A scroll view: a flat ground, a viewport that clips, and one page
    /// inside it taller than the window.
    fn page_in_a_window() -> (LayerTree, LayerId, LayerId) {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        let viewport = tree.insert(Some(root), Transform::IDENTITY);
        let page = tree.insert(Some(viewport), Transform::IDENTITY);
        tree.set_effect(
            page,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 100.0, 400.0, 700.0)),
        );
        // Rows from above the window to far below it.
        {
            let canvas = tree.begin_paint(page);
            for row in 0..40 {
                let top = 40.0 + row as f32 * 50.0;
                canvas.fill_rect(
                    Rect::new(20.0, top, 380.0, top + 40.0),
                    Color::rgb(230, 230, 230).into(),
                );
            }
        }
        tree.end_frame();
        (tree, viewport, page)
    }

    #[test]
    fn a_page_scrolling_inside_its_window_is_carried_and_only_the_arriving_band_repaints() {
        let (mut tree, _, page) = page_in_a_window();
        tree.set_transform(page, Transform::translate(Offset::new(0.0, -40.0)));
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        let copy = damage.copies()[0];
        assert_eq!(copy.delta(), Offset::new(0.0, -40.0));
        // Nothing is written outside the window, at either end.
        assert!(
            copy.dst.top >= 100.0 && copy.dst.bottom <= 700.0,
            "{damage}"
        );
        assert!(
            copy.src.top >= 100.0 && copy.src.bottom <= 700.0,
            "{damage}"
        );
        // What arrived at the bottom is repainted, and that is all: forty
        // of six hundred rows, not the window.
        assert!(
            damage.intersects(Rect::new(20.0, 665.0, 380.0, 695.0)),
            "{damage}"
        );
        assert!(
            damage.covered_area() <= 400.0 * 60.0,
            "more than the arriving band repaints: {damage}"
        );
    }

    /// A grid: the page of [`page_in_a_window`] with nothing of its own, and
    /// a layer per tile — two columns, the tiles cut by the window's top and
    /// bottom among them.
    fn tiles_in_a_window() -> (LayerTree, LayerId, LayerId) {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        let viewport = tree.insert(Some(root), Transform::IDENTITY);
        let page = tree.insert(Some(viewport), Transform::IDENTITY);
        tree.set_effect(
            page,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 100.0, 400.0, 700.0)),
        );
        for row in 0..8 {
            for column in 0..2 {
                let tile = tree.insert(
                    Some(page),
                    Transform::translate(Offset::new(
                        20.0 + column as f32 * 190.0,
                        row as f32 * 180.0,
                    )),
                );
                paint(
                    &mut tree,
                    tile,
                    Rect::new(0.0, 0.0, 170.0, 160.0),
                    Color::rgb(90, 140, 200),
                );
            }
        }
        tree.end_frame();
        (tree, viewport, page)
    }

    #[test]
    fn tiles_that_are_layers_of_their_own_ride_the_scrolling_page_even_where_the_window_cuts_them()
    {
        let (mut tree, viewport, page) = tiles_in_a_window();
        tree.set_transform(page, Transform::translate(Offset::new(0.0, -40.0)));
        let damage = tree.damage(SURFACE);
        assert!(!damage.copies().is_empty(), "{damage}");
        for copy in damage.copies() {
            assert_eq!(copy.delta(), Offset::new(0.0, -40.0));
            assert!(
                copy.dst.top >= 100.0 && copy.dst.bottom <= 700.0,
                "{damage}"
            );
            assert!(
                copy.src.top >= 100.0 && copy.src.bottom <= 700.0,
                "{damage}"
            );
        }
        // The band that arrived, and no tile besides: before, the four tiles
        // the window cut were each repainted whole.
        assert!(
            damage.covered_area() <= 400.0 * 60.0,
            "more than the arriving band repaints: {damage}"
        );

        // A window that itself moved is another matter: the clip the tiles
        // were drawn through is not the one they are read through now.
        let (mut tree, viewport_again, page) = tiles_in_a_window();
        let _ = viewport;
        tree.set_transform(viewport_again, Transform::translate(Offset::new(0.0, 8.0)));
        tree.set_transform(page, Transform::translate(Offset::new(0.0, -40.0)));
        let damage = tree.damage(SURFACE);
        for copy in damage.copies() {
            assert!(
                copy.src.top >= 179.0,
                "a cut tile was carried through a clip that moved: {copy:?} in {damage}"
            );
        }
    }

    #[test]
    fn a_tile_that_also_moved_by_itself_is_repainted_where_the_pages_copy_left_it() {
        let (mut tree, _, page) = tiles_in_a_window();
        // The second row's left tile: 20..190 across, 180..340 down the page.
        let tile = tree.layer(page).children()[2];
        // It has wandered to just above a row boundary…
        tree.set_transform(tile, Transform::translate(Offset::new(20.0, 180.9)));
        let _ = tree.damage(SURFACE);
        tree.end_frame();
        // …and takes a step across it on a frame the page scrolls.
        tree.set_transform(page, Transform::translate(Offset::new(0.0, -40.0)));
        tree.set_transform(tile, Transform::translate(Offset::new(20.0, 181.1)));
        let damage = tree.damage(SURFACE);
        assert!(!damage.copies().is_empty(), "{damage}");
        // The copy put the tile's old pixels at 140.9, in row 140; the tile
        // now starts at 141.1. Row 140 is in neither of its own two places.
        assert!(
            damage.intersects(Rect::new(30.0, 140.1, 180.0, 140.8)),
            "the row the copy left behind is not repainted: {damage}"
        );
    }

    #[test]
    fn a_move_smaller_than_a_pixel_is_repainted_not_carried() {
        let (mut tree, child) = scrolled_tree();
        // The tail of a slide that is settling.
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 0.0002)));
        let damage = tree.damage(SURFACE);
        assert!(damage.copies().is_empty(), "{damage}");
        assert!(
            damage.intersects(Rect::new(20.0, 100.0, 280.0, 160.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_scroll_further_than_the_window_is_tall_carries_nothing() {
        let (mut tree, _, page) = page_in_a_window();
        tree.set_transform(page, Transform::translate(Offset::new(0.0, -640.0)));
        let damage = tree.damage(SURFACE);
        assert!(damage.copies().is_empty(), "{damage}");
        assert!(
            damage.intersects(Rect::new(20.0, 100.0, 380.0, 700.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_button_floating_over_a_scrolling_page_is_repaired_where_it_is_and_where_it_went() {
        let (mut tree, _, page) = page_in_a_window();
        let root = tree.root().expect("root");
        // Painted after the page: over it. Not a flat fill the copy could
        // pass off as ground — and it would not matter if it were.
        let button = tree.insert(Some(root), Transform::IDENTITY);
        tree.begin_paint(button).fill_rect(
            Rect::new(150.0, 600.0, 250.0, 650.0),
            Color::rgba(90, 120, 255, 200).into(),
        );
        tree.end_frame();

        tree.set_transform(page, Transform::translate(Offset::new(0.0, -40.0)));
        let damage = tree.damage(SURFACE);
        assert_eq!(
            damage.copies().len(),
            1,
            "the page is still carried: {damage}"
        );
        let repainted = |rect: Rect| {
            damage
                .repaint_regions()
                .iter()
                .any(|r| r.intersect(rect) == rect)
        };
        assert!(
            repainted(Rect::new(150.0, 600.0, 250.0, 650.0)),
            "where the button is: {damage}"
        );
        assert!(
            repainted(Rect::new(150.0, 560.0, 250.0, 610.0)),
            "where its pixels were carried: {damage}"
        );
        assert!(damage.covered_area() < 400.0 * 600.0 * 0.3, "{damage}");
    }

    #[test]
    fn ink_under_a_scrolling_page_that_is_not_flat_still_refuses() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        // A translucent wash under the page: it shows through the gaps
        // between the rows, and carried with them it lands in the wrong place.
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        tree.begin_paint(root).fill_rect(
            Rect::new(0.0, 100.0, 400.0, 700.0),
            Color::rgba(40, 60, 90, 120).into(),
        );
        let page = tree.insert(Some(root), Transform::IDENTITY);
        tree.set_slot(page, 1);
        tree.set_effect(
            page,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 100.0, 400.0, 700.0)),
        );
        paint(
            &mut tree,
            page,
            Rect::new(20.0, 140.0, 380.0, 180.0),
            Color::rgb(230, 230, 230),
        );
        tree.end_frame();

        tree.set_transform(page, Transform::translate(Offset::new(0.0, -8.0)));
        let damage = tree.damage(SURFACE);
        assert!(damage.copies().is_empty(), "{damage}");
    }

    #[test]
    fn a_whole_pixel_move_over_a_flat_fill_is_granted_as_a_copy() {
        let (mut tree, child) = scrolled_tree();
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        assert_eq!(damage.copies()[0].delta(), Offset::new(0.0, 8.0));
        // The carried extent is the mover's old painted extent, fringe
        // included: one pixel of bleed either side of a 260x60 card.
        let src = damage.copies()[0].src;
        assert!(src.left <= 19.0 && src.right >= 281.0, "{src}");
        assert!(src.top <= 99.0 && src.bottom >= 161.0, "{src}");
        // The vacated strip is the eight pixels the card left behind, exact —
        // not a bled ring, and nowhere near the whole surface.
        assert!(damage.covered_area() < SURFACE.area() * 0.2, "{damage}");
    }

    #[test]
    fn a_fractional_move_refuses_and_damages_both_bounds() {
        let (mut tree, child) = scrolled_tree();
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.5)));
        let damage = tree.damage(SURFACE);

        assert!(damage.copies().is_empty(), "{damage}");
        // Both where it sat and where it sits: the diff finds nothing in an
        // untouched recording, so the extents are the only honest report.
        assert!(
            damage.intersects(Rect::new(20.0, 100.0, 280.0, 160.0)),
            "{damage}"
        );
        assert!(
            damage.intersects(Rect::new(20.0, 108.5, 280.0, 168.5)),
            "{damage}"
        );
    }

    #[test]
    fn a_scaled_move_refuses() {
        let (mut tree, child) = scrolled_tree();
        tree.set_transform(child, Transform::new(2.0, 0.0, 0.0, 2.0, 0.0, 8.0));
        let damage = tree.damage(SURFACE);

        assert!(damage.copies().is_empty(), "{damage}");
        assert!(
            damage.intersects(Rect::new(40.0, 200.0, 560.0, 320.0)),
            "{damage}"
        );
    }

    #[test]
    fn static_ink_over_the_mover_is_repaired_and_the_rest_is_carried() {
        let (mut tree, child) = scrolled_tree();
        let root = tree.root().expect("root");
        // An overlay above the mover: static ink reaching the swept rectangle.
        // Appended after the first frame settled, so nothing about the
        // mover's own state — `bounds_damage`, a re-record — refuses it; the
        // ink has to be what does.
        let overlay = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            overlay,
            Rect::new(0.0, 120.0, 90.0, 140.0),
            Color::rgb(200, 60, 60),
        );
        tree.end_frame();

        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        // The copy reads the overlay's pixels as if they belonged to the
        // mover and lands them eight pixels from where the overlay still is.
        // So the mover is carried, and both places are repainted: where the
        // overlay is, and where its pixels were carried to.
        assert_eq!(damage.copies().len(), 1, "{damage}");
        let repainted = |rect: Rect| {
            damage
                .repaint_regions()
                .iter()
                .any(|r| r.intersect(rect) == rect)
        };
        assert!(
            repainted(Rect::new(20.0, 120.0, 90.0, 140.0)),
            "where the overlay is: {damage}"
        );
        assert!(
            repainted(Rect::new(20.0, 128.0, 90.0, 148.0)),
            "where it was carried to: {damage}"
        );
        assert!(
            damage.covered_area() < SURFACE.area() * 0.02,
            "and little else: {damage}"
        );
        assert!(
            damage.intersects(Rect::new(20.0, 100.0, 280.0, 160.0)),
            "{damage}"
        );
    }

    #[test]
    fn lockstep_movers_with_a_gap_bridge_into_one_copy() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        let a = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            a,
            Rect::new(20.0, 100.0, 280.0, 160.0),
            Color::rgb(230, 230, 230),
        );
        let b = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            b,
            Rect::new(20.0, 220.0, 280.0, 280.0),
            Color::rgb(210, 210, 210),
        );
        tree.end_frame();

        tree.set_transform(a, Transform::translate(Offset::new(0.0, 8.0)));
        tree.set_transform(b, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        // Two movers, one delta, a gap of flat fill between them: the bridged
        // union re-validates, and the frame carries one block, not two.
        assert_eq!(damage.copies().len(), 1, "{damage}");
        let src = damage.copies()[0].src;
        assert!(
            src.top <= 99.0 && src.bottom >= 281.0,
            "{src}: the bridge spanned the gap"
        );
    }

    #[test]
    fn a_carried_rerecord_rides_the_copy_and_pays_only_its_diff() {
        let (mut tree, child) = scrolled_tree();
        // The move AND a repaint: the recording changed while it travelled.
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        paint(
            &mut tree,
            child,
            Rect::new(20.0, 100.0, 280.0, 160.0),
            Color::rgb(120, 200, 120),
        );
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        // The diff between the two recordings is repainted on top of the
        // carried pixels: the whole card is not.
        assert!(
            damage.intersects(Rect::new(20.0, 108.0, 280.0, 168.0)),
            "{damage}"
        );
        assert!(damage.covered_area() < SURFACE.area() * 0.2, "{damage}");
    }

    #[test]
    fn a_move_whose_landing_leaves_the_clip_carries_only_what_stays_inside() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        // The viewport the rows scroll inside.
        tree.set_effect(
            root,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 0.0, 1000.0, 500.0)),
        );
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            child,
            Rect::new(20.0, 460.0, 280.0, 520.0),
            Color::rgb(230, 230, 230),
        );
        tree.end_frame();

        // Down by eight: carried whole, the pixels would land past the clip's
        // floor, and a copy writes pixels directly — no command's clip holds
        // it back. So only the part that lands inside is read.
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        let copy = damage.copies()[0];
        assert!(
            copy.dst.bottom <= 500.0,
            "the copy writes below the clip: {damage}"
        );
        assert!(copy.src.bottom <= 492.0, "{damage}");
        assert!(
            damage.intersects(Rect::new(20.0, 460.0, 280.0, 520.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_move_whose_landing_stays_inside_the_clip_is_granted() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        tree.set_effect(
            root,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 0.0, 1000.0, 500.0)),
        );
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            child,
            Rect::new(20.0, 380.0, 280.0, 440.0),
            Color::rgb(230, 230, 230),
        );
        tree.end_frame();

        // Up by eight, wholly inside the clip: the row slid into view.
        tree.set_transform(child, Transform::translate(Offset::new(0.0, -8.0)));
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        // The vacated strip: the eight pixels at the bottom the mover left
        // behind, exact — the move itself exposed nothing new, because the
        // copy's destination is exactly the new extent.
        assert!(
            damage.intersects(Rect::new(20.0, 432.0, 280.0, 440.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_reshaped_clip_refuses_the_movers_it_now_cuts() {
        let (mut tree, child) = scrolled_tree();
        let root = tree.root().expect("root");
        // The clip narrows to end above the mover's landing: same move, but the
        // pixels it would carry now belong to a clip that refuses them.
        tree.set_effect(
            root,
            LayerEffect::new(1.0).clipped_to(Rect::new(0.0, 0.0, 1000.0, 120.0)),
        );
        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        assert!(damage.copies().is_empty(), "{damage}");
        assert!(
            damage.intersects(Rect::new(20.0, 100.0, 280.0, 160.0)),
            "{damage}"
        );
    }

    #[test]
    fn a_copy_that_runs_off_the_surface_is_clipped_to_what_is_there() {
        let mut tree = LayerTree::with_root();
        let root = tree.root().expect("root");
        paint(&mut tree, root, SURFACE, Color::rgb(18, 18, 18));
        let child = tree.insert(Some(root), Transform::IDENTITY);
        paint(
            &mut tree,
            child,
            Rect::new(20.0, 960.0, 280.0, 1020.0),
            Color::rgb(230, 230, 230),
        );
        tree.end_frame();

        tree.set_transform(child, Transform::translate(Offset::new(0.0, 8.0)));
        let damage = tree.damage(SURFACE);

        assert_eq!(damage.copies().len(), 1, "{damage}");
        // The source is clipped to what is on the surface; the destination is
        // derived from that clipped source plus the delta, so it may run off
        // the surface — the backends carry only the rows that land somewhere,
        // and a copy that slid by its own clipping would smear instead.
        let copy = damage.copies()[0];
        assert!(copy.src.bottom <= 1000.0, "{copy:?}");
        assert_eq!(copy.delta(), Offset::new(0.0, 8.0), "{copy:?}");
        assert_eq!(copy.src.bottom + 8.0, copy.dst.bottom, "{copy:?}");
    }
}
