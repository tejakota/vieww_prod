//! Getting a pointer event to the render objects under it.
//!
//! # Why the route is captured once, on the down
//!
//! Only [`PointerPhase::Down`] hit tests. Every event after it goes to whatever
//! that hit test found, even once the finger has moved somewhere else entirely —
//! which is what makes dragging a scrollbar work after the finger has left it,
//! and what stops a button firing because a drag happened to end over it.
//!
//! Re-hit-testing each move is the intuitive implementation and it is wrong in
//! both directions at once: gestures start in the middle of themselves, and end
//! on whatever the finger drifted over.
//!
//! # One arena, not one per widget
//!
//! Every recogniser on the route contests the *same* arena, because that is the
//! entire point — a button and the list it sits in have to be compared against
//! each other. A dispatcher per render object would give each one its own arena,
//! each with one member, each of which always wins. Which is a way of writing
//! this that passes tests and disambiguates nothing.

use std::fmt;
use std::time::Duration;

use vieww_foundation::{Offset, PointerEvent, PointerId, PointerPhase};
use vieww_gestures::{
    drive, drive_tick, GestureArena, GestureRecognizer, Member, MemberId, Recognized,
};

use crate::{RenderId, RenderTree};
use vieww_foundation::FastMap;

/// A gesture, and the render object it belongs to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dispatched {
    /// The render object whose recogniser produced this.
    pub target: RenderId,
    pub gesture: Recognized,
    /// Where the pointer is in that object's own coordinates.
    pub local: Offset,
}

/// One recogniser on a live pointer's route.
struct Contestant {
    target: RenderId,
    /// The target's origin when the pointer went down, for converting global
    /// positions to local ones. Captured rather than looked up per event: the
    /// tree may have relaid out since, and a gesture in progress belongs to where
    /// it started.
    origin: Offset,
    member: MemberId,
    recognizer: Box<dyn GestureRecognizer>,
}

impl fmt::Debug for Contestant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Contestant")
            .field("target", &self.target)
            .field("member", &self.member)
            .field("recognizer", &self.recognizer.debug_name())
            .finish()
    }
}

/// Two fingers on one object that wants them both.
///
/// Every other gesture belongs to one pointer, and each pointer's route has
/// recognisers of its own. A pinch cannot be made that way: a recogniser on
/// one finger's route never hears of the other finger. So when a second finger
/// lands on an object whose first finger is still free, or is dragging that
/// same object, both leave their routes and this has them until one lifts.
struct Pinch {
    contestant: Contestant,
    /// The fingers still to be heard from.
    pointers: Vec<PointerId>,
}

impl Pinch {
    /// One of the two has lifted: the gesture is over, and the finger left
    /// behind is not a new press of anything.
    fn is_over(&self) -> bool {
        self.pointers.len() < 2
    }
}

impl fmt::Debug for Pinch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pinch")
            .field("contestant", &self.contestant)
            .field("pointers", &self.pointers)
            .finish()
    }
}

/// Routes pointer events to the render objects that hit-tested under them.
#[derive(Debug, Default)]
pub struct PointerRouter {
    /// Live pointers and the recognisers contesting them.
    routes: FastMap<PointerId, Vec<Contestant>>,
    arena: GestureArena,
    next_member: u64,
    pinches: Vec<Pinch>,
    /// The last event of each routed pointer, for the pinch it may join.
    last: FastMap<PointerId, PointerEvent>,
}

impl PointerRouter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// How many pointers are currently down.
    #[must_use]
    pub fn live_pointers(&self) -> usize {
        let pinching: usize = self.pinches.iter().map(|p| p.pointers.len()).sum();
        self.routes.len() + pinching
    }

    /// The render objects on a live pointer's route, innermost first.
    #[must_use]
    pub fn route(&self, pointer: PointerId) -> Vec<RenderId> {
        self.routes
            .get(&pointer)
            .map(|route| {
                let mut targets: Vec<RenderId> =
                    route.iter().map(|contestant| contestant.target).collect();
                targets.dedup();
                targets
            })
            .unwrap_or_default()
    }

    /// `true` while some recogniser on some live route is waiting on a deadline.
    ///
    /// The reason a frame is worth asking for when nothing is animating and
    /// nothing has moved: a finger held still sends no events, so a long press —
    /// or the moment a press becomes visible — can only be reached by a frame
    /// going past. See [`GestureRecognizer::wants_tick`].
    #[must_use]
    pub fn wants_tick(&self) -> bool {
        self.routes.values().flatten().any(|contestant| {
            let recognizer: &dyn GestureRecognizer = contestant.recognizer.as_ref();
            recognizer.wants_tick()
        })
    }

    /// The arena, for inspection.
    #[must_use]
    pub const fn arena(&self) -> &GestureArena {
        &self.arena
    }

    /// Route one event, returning the gestures it produced.
    ///
    /// Delivering them is the caller's job — see
    /// [`FrameDriver::handle_pointer`](crate::FrameDriver::handle_pointer) — so
    /// that this stays a pure function of the tree and the event, and can be
    /// tested by reading what comes back.
    pub fn handle(&mut self, tree: &RenderTree, event: &PointerEvent) -> Vec<Dispatched> {
        if let Some(dispatched) = self.handle_pinch(event) {
            return dispatched;
        }
        if event.phase == PointerPhase::Down {
            self.open_route(tree, event);
            if let Some(dispatched) = self.start_pinch(event) {
                return dispatched;
            }
        }

        let Some(route) = self.routes.get_mut(&event.pointer) else {
            // A move or an up for a pointer that hit nothing interested.
            return Vec::new();
        };

        let mut members: Vec<Member<'_>> = route
            .iter_mut()
            .map(|contestant| Member {
                id: contestant.member,
                recognizer: contestant.recognizer.as_mut(),
            })
            .collect();
        let mut sink = Vec::new();
        drive(&mut self.arena, &mut members, event, &mut sink);
        drop(members);

        let dispatched = attribute(route, &sink, event.position);
        if event.phase.is_terminal() {
            self.routes.remove(&event.pointer);
            self.last.remove(&event.pointer);
        } else {
            self.last.insert(event.pointer, *event);
        }
        dispatched
    }

    /// A second finger has just landed: if it and one already down are both on
    /// an object that wants two, take them off their routes and give them to
    /// one recogniser. `None` if this is an ordinary press.
    fn start_pinch(&mut self, event: &PointerEvent) -> Option<Vec<Dispatched>> {
        // Innermost first, as the route is.
        let landed = self.routes.get(&event.pointer)?;
        let (index, first) = landed.iter().enumerate().find_map(|(index, mine)| {
            if !mine.recognizer.is_multi_pointer() || !mine.recognizer.wants(event) {
                return None;
            }
            let first = self.routes.iter().find_map(|(&pointer, route)| {
                let shares = pointer != event.pointer
                    && route
                        .iter()
                        .any(|c| c.target == mine.target && c.recognizer.is_multi_pointer());
                // A finger another object has already won — a slider's thumb, a
                // page being swiped — is that object's until it lifts.
                let free = self.arena.winner(pointer).is_none_or(|winner| {
                    route
                        .iter()
                        .any(|c| c.member == winner && c.target == mine.target)
                });
                (shares && free).then_some(pointer)
            })?;
            Some((index, first))
        })?;
        let held = *self.last.get(&first)?;

        // The first finger's own gestures end: a drag is told so, a press in
        // progress is let go of, and nothing is left to turn into a tap.
        let mut dispatched = Vec::new();
        if let Some(mut route) = self.routes.remove(&first) {
            let cancel = PointerEvent::cancel(first, held.position, event.timestamp);
            let mut members: Vec<Member<'_>> = route
                .iter_mut()
                .map(|contestant| Member {
                    id: contestant.member,
                    recognizer: contestant.recognizer.as_mut(),
                })
                .collect();
            let mut sink = Vec::new();
            drive(&mut self.arena, &mut members, &cancel, &mut sink);
            drop(members);
            dispatched.extend(attribute(&route, &sink, held.position));
        }
        self.last.remove(&first);

        let mut contestant = self.routes.remove(&event.pointer)?.swap_remove(index);
        let mut out = Vec::new();
        let down = PointerEvent::down(first, held.position, event.timestamp).with_kind(held.kind);
        for press in [&down, event] {
            let _ = contestant.recognizer.handle(press, &mut out);
        }
        // Nothing contests these two any more, so there is no arena to ask.
        contestant.recognizer.drain_claims(&mut Vec::new());
        for pointer in [first, event.pointer] {
            contestant.recognizer.win(pointer, &mut out);
        }
        dispatched.extend(from_one(&contestant, out, event.position));
        self.pinches.push(Pinch {
            contestant,
            pointers: vec![first, event.pointer],
        });
        Some(dispatched)
    }

    /// An event for a finger that is in a pinch; `None` for any other.
    fn handle_pinch(&mut self, event: &PointerEvent) -> Option<Vec<Dispatched>> {
        let index = self
            .pinches
            .iter()
            .position(|pinch| pinch.pointers.contains(&event.pointer))?;
        if event.phase == PointerPhase::Down {
            // A finger already down cannot land: its release was lost. Whatever
            // the pinch was, it is not this press.
            self.pinches.remove(index);
            return None;
        }
        let pinch = &mut self.pinches[index];
        let mut out = Vec::new();
        if !pinch.is_over() {
            let _ = pinch.contestant.recognizer.handle(event, &mut out);
        }
        let dispatched = from_one(&pinch.contestant, out, event.position);
        if event.phase.is_terminal() {
            pinch.pointers.retain(|p| *p != event.pointer);
            if pinch.pointers.is_empty() {
                self.pinches.remove(index);
            }
        }
        Some(dispatched)
    }

    /// Let time pass, for the recognisers that need it.
    ///
    /// Call once a frame with the frame's timestamp. A long press fires from here
    /// and from nowhere else.
    pub fn tick(&mut self, now: Duration) -> Vec<Dispatched> {
        let mut dispatched = Vec::new();
        for route in self.routes.values_mut() {
            let mut members: Vec<Member<'_>> = route
                .iter_mut()
                .map(|contestant| Member {
                    id: contestant.member,
                    recognizer: contestant.recognizer.as_mut(),
                })
                .collect();
            let mut sink = Vec::new();
            drive_tick(&mut self.arena, &mut members, now, &mut sink);
            drop(members);
            dispatched.extend(attribute(route, &sink, Offset::ZERO));
        }
        dispatched
    }

    /// Forget every live pointer.
    ///
    /// For a tree that was torn down under a finger: the `RenderId`s on the route
    /// are stale, and delivering to them would panic on a dead node.
    pub fn clear(&mut self) {
        for pointer in self.routes.keys().copied().collect::<Vec<_>>() {
            let _ = self.arena.cancel(pointer);
        }
        self.routes.clear();
        self.pinches.clear();
        self.last.clear();
    }

    /// Hit test, and build the contest for what was found.
    fn open_route(&mut self, tree: &RenderTree, event: &PointerEvent) {
        let hits = if event.kind == vieww_foundation::PointerDeviceKind::Mouse {
            tree.hit_test(event.position)
        } else {
            tree.hit_test_reaching(event.position)
        };
        let mut contestants = Vec::new();

        // `bubble` runs from the target outwards, which is also the order members
        // must join in: a sweep awards the pointer to the first still waiting, and
        // that has to be the innermost.
        for entry in hits.bubble() {
            let Some(object) = tree.object(entry.id) else {
                continue;
            };
            let origin = tree.global_offset(entry.id);
            for recognizer in object.gesture_recognizers() {
                let member = MemberId(self.next_member);
                self.next_member += 1;
                contestants.push(Contestant {
                    target: entry.id,
                    origin,
                    member,
                    recognizer,
                });
            }
        }

        if !contestants.is_empty() {
            self.routes.insert(event.pointer, contestants);
        }
    }
}

/// Attach each gesture to the render object whose recogniser produced it.
fn attribute(
    route: &[Contestant],
    sink: &[(MemberId, Recognized)],
    position: Offset,
) -> Vec<Dispatched> {
    sink.iter()
        .filter_map(|&(member, gesture)| {
            let contestant = route.iter().find(|c| c.member == member)?;
            Some(Dispatched {
                target: contestant.target,
                gesture: localise(gesture, contestant.origin),
                local: position - contestant.origin,
            })
        })
        .collect()
}

/// Attach what one recogniser produced to its render object.
fn from_one(contestant: &Contestant, out: Vec<Recognized>, position: Offset) -> Vec<Dispatched> {
    out.into_iter()
        .map(|gesture| Dispatched {
            target: contestant.target,
            gesture: localise(gesture, contestant.origin),
            local: position - contestant.origin,
        })
        .collect()
}

/// Rewrite a gesture's `local` fields, which the gesture layer left as globals.
///
/// `vieww-gestures` has no tree and cannot know where a widget is, so it reports
/// global coordinates in both fields and this fills the local one in. A widget
/// that reads `local` and gets a global is a bug that only shows up once the
/// widget is not at the origin — which is to say, not in the first test anyone
/// writes.
fn localise(gesture: Recognized, origin: Offset) -> Recognized {
    match gesture {
        Recognized::TapDown(mut details) => {
            details.local = details.position - origin;
            Recognized::TapDown(details)
        }
        Recognized::Tap(mut details) => {
            details.local = details.position - origin;
            Recognized::Tap(details)
        }
        Recognized::DragStart(mut details) => {
            details.local = details.position - origin;
            Recognized::DragStart(details)
        }
        Recognized::DragUpdate(mut details) => {
            details.local = details.position - origin;
            Recognized::DragUpdate(details)
        }
        Recognized::DragEnd(mut details) => {
            details.local = details.position - origin;
            Recognized::DragEnd(details)
        }
        Recognized::LongPress(mut details) => {
            details.local = details.position - origin;
            Recognized::LongPress(details)
        }
        Recognized::HoldStart(mut details) => {
            details.local = details.position - origin;
            Recognized::HoldStart(details)
        }
        Recognized::HoldUpdate(mut details) => {
            details.local = details.position - origin;
            Recognized::HoldUpdate(details)
        }
        Recognized::HoldEnd(mut details) => {
            details.local = details.position - origin;
            Recognized::HoldEnd(details)
        }
        // Tap cancellations carry no position, and a scale's focal point is
        // deliberately global: a pinch spans two widgets as often as one.
        other => other,
    }
}
