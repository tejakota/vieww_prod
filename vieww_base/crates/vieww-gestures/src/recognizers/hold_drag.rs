use std::collections::HashMap;
use std::time::Duration;

use vieww_foundation::{
    DragDetails, LongPressDetails, Offset, PointerEvent, PointerId, PointerPhase,
    HOLD_DRAG_TIMEOUT,
};

use crate::arena::GestureDisposition;
use crate::recognizer::{GestureRecognizer, Recognized, Sink};
use crate::velocity::VelocityTracker;

// HOLD_DRAG_TIMEOUT lives in vieww-foundation (beside LONG_PRESS_TIMEOUT,
// and for the same reason: the widget layer's docs link it from there) and
// is re-exported through recognizers and the crate root.

/// Hold still, then drag: pick a thing up, then move it.
///
/// A long press and a drag cannot make this gesture between them, because
/// the arena gives the pointer to one or the other. A long press that wins
/// ends the drag, and a drag that wins never saw the hold. This
/// recognizer does both, in order:
///
/// 1. a press that **moves first** (past touch slop) is not this gesture: it
///    steps aside at once, so a scroll or a swipe underneath carries on
///    exactly as before;
/// 2. a press that has **rested** for [`HOLD_DRAG_TIMEOUT`] and then moves
///    past slop asks for the pointer, and once awarded reports
///    [`Recognized::HoldStart`] then a [`Recognized::HoldUpdate`] for the
///    travel so far;
/// 3. every later move is a `HoldUpdate`, and the release a
///    [`Recognized::HoldEnd`] carrying the velocity a fling is made from.
///
/// It claims on movement rather than on the timer, so it **yields**. The
/// arena hears from the innermost recognizers first, so anything under the
/// finger that wants that same movement takes it first: a list scrolling
/// along the axis the hand went, a card being dragged. The grab gets only
/// the movement nothing beneath wanted. A press that rests and lets go
/// without moving is never claimed, so a slow click is still a click.
#[derive(Debug)]
pub struct HoldDragRecognizer {
    timeout: Duration,
    pending: HashMap<PointerId, Pending>,
}

#[derive(Debug)]
struct Pending {
    down_at: Duration,
    origin: Offset,
    slop: f32,
    velocity: VelocityTracker,
    /// Where the pointer is now, so the travel before the award is reported.
    latest: Offset,
    /// The arena has been asked for the pointer (it rested, then moved).
    claimed: bool,
    /// The arena said yes: moves are updates now, not candidates.
    holding: bool,
}

impl Default for HoldDragRecognizer {
    fn default() -> Self {
        Self::new()
    }
}

impl HoldDragRecognizer {
    #[must_use]
    pub fn new() -> Self {
        Self::with_timeout(HOLD_DRAG_TIMEOUT)
    }

    /// A grab with a non-standard hold time.
    #[must_use]
    pub fn with_timeout(timeout: Duration) -> Self {
        Self {
            timeout,
            pending: HashMap::new(),
        }
    }
}

impl GestureRecognizer for HoldDragRecognizer {
    fn debug_name(&self) -> &'static str {
        "HoldDragRecognizer"
    }

    fn wants(&self, event: &PointerEvent) -> bool {
        event.is_primary()
    }

    fn handle(&mut self, event: &PointerEvent, sink: Sink<'_>) -> Option<GestureDisposition> {
        match event.phase {
            PointerPhase::Down => {
                let mut velocity = VelocityTracker::new();
                velocity.add(event.timestamp, event.position);
                self.pending.insert(
                    event.pointer,
                    Pending {
                        down_at: event.timestamp,
                        origin: event.position,
                        slop: event.kind.touch_slop(),
                        velocity,
                        latest: event.position,
                        claimed: false,
                        holding: false,
                    },
                );
                None
            }
            PointerPhase::Move => {
                let pending = self.pending.get_mut(&event.pointer)?;
                if pending.holding {
                    pending.velocity.add(event.timestamp, event.position);
                    sink.push(Recognized::HoldUpdate(DragDetails {
                        position: event.position,
                        local: event.position,
                        delta: event.delta,
                        velocity: Offset::ZERO,
                        timestamp: event.timestamp,
                        modifiers: event.modifiers,
                    }));
                    return None;
                }
                pending.velocity.add(event.timestamp, event.position);
                pending.latest = event.position;
                if pending.claimed {
                    // Asked for, not yet awarded: the trail is kept for the fling.
                    return None;
                }
                let strayed = (event.position - pending.origin).distance_squared()
                    > pending.slop * pending.slop;
                if !strayed {
                    return None;
                }
                if event.timestamp.saturating_sub(pending.down_at) < self.timeout {
                    // It moved before it rested: someone else's gesture.
                    self.pending.remove(&event.pointer);
                    return Some(GestureDisposition::Rejected);
                }
                pending.claimed = true;
                Some(GestureDisposition::Accepted)
            }
            PointerPhase::Up | PointerPhase::Cancel => {
                let pending = self.pending.remove(&event.pointer)?;
                if pending.holding {
                    let velocity = if event.phase == PointerPhase::Up {
                        pending.velocity.velocity()
                    } else {
                        Offset::ZERO
                    };
                    sink.push(Recognized::HoldEnd(DragDetails {
                        position: event.position,
                        local: event.position,
                        delta: Offset::ZERO,
                        velocity,
                        timestamp: event.timestamp,
                        modifiers: event.modifiers,
                    }));
                    return None;
                }
                (!pending.claimed).then_some(GestureDisposition::Rejected)
            }
        }
    }

    fn win(&mut self, pointer: PointerId, sink: Sink<'_>) {
        if let Some(p) = self.pending.get_mut(&pointer) {
            p.holding = true;
            sink.push(Recognized::HoldStart(LongPressDetails {
                position: p.origin,
                local: p.origin,
            }));
            // The slop it travelled before it could ask is part of the drag.
            let travelled = p.latest - p.origin;
            if travelled != Offset::ZERO {
                sink.push(Recognized::HoldUpdate(DragDetails {
                    position: p.latest,
                    local: p.latest,
                    delta: travelled,
                    velocity: Offset::ZERO,
                    timestamp: Duration::ZERO,
                    modifiers: Default::default(),
                }));
            }
        }
    }

    fn lose(&mut self, pointer: PointerId, _sink: Sink<'_>) {
        self.pending.remove(&pointer);
    }
}
