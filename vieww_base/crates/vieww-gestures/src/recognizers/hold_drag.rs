use std::collections::HashMap;
use std::time::Duration;

use vieww_foundation::{DragDetails, LongPressDetails, Offset, PointerEvent, PointerId, PointerPhase};

use crate::arena::GestureDisposition;
use crate::recognizer::{GestureRecognizer, Recognized, Sink};
use crate::velocity::VelocityTracker;

/// How long a press must rest before it becomes a grab: shorter than a long
/// press (nothing pops up, the thing under the finger just lifts), long
/// enough that a hand starting a text selection or a scroll is already
/// moving and never gets here.
pub const HOLD_DRAG_TIMEOUT: Duration = Duration::from_millis(300);

/// Hold still, then drag: pick a thing up, then move it.
///
/// The gesture a long press and a drag cannot make between them, because
/// the arena awards the pointer to one or the other — a long press that
/// wins ends the drag, and a drag that wins never saw the hold. This one is
/// both, in order:
///
/// 1. a press that **moves first** (past touch slop) is not this gesture: it
///    steps aside at once, so a selection, a scroll or a swipe underneath
///    carries on exactly as before;
/// 2. a press that **rests** for [`HOLD_DRAG_TIMEOUT`] claims the pointer and
///    reports [`Recognized::HoldStart`] — the moment to lift the thing;
/// 3. every move after that is a [`Recognized::HoldUpdate`], and the release
///    a [`Recognized::HoldEnd`] carrying the velocity a fling is made from.
///
/// A grab that is released without moving still ends with `HoldEnd`, so a
/// lifted thing is always put down.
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
    /// The arena has been asked for the pointer (the hold was long enough).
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
                if pending.claimed {
                    // Asked for, not yet awarded: keep the trail for the fling.
                    pending.velocity.add(event.timestamp, event.position);
                    return None;
                }
                let strayed = (event.position - pending.origin).distance_squared()
                    > pending.slop * pending.slop;
                if strayed {
                    // It moved before it rested: someone else's gesture.
                    self.pending.remove(&event.pointer);
                    return Some(GestureDisposition::Rejected);
                }
                None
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

    fn tick(&mut self, now: Duration, _sink: Sink<'_>) -> Option<(PointerId, GestureDisposition)> {
        let ready = self.pending.iter().find_map(|(&pointer, p)| {
            (!p.claimed && now.saturating_sub(p.down_at) >= self.timeout).then_some(pointer)
        })?;
        self.pending.get_mut(&ready).expect("just found").claimed = true;
        Some((ready, GestureDisposition::Accepted))
    }

    fn wants_tick(&self) -> bool {
        self.pending.values().any(|p| !p.claimed)
    }

    fn win(&mut self, pointer: PointerId, sink: Sink<'_>) {
        if let Some(p) = self.pending.get_mut(&pointer) {
            p.holding = true;
            sink.push(Recognized::HoldStart(LongPressDetails {
                position: p.origin,
                local: p.origin,
            }));
        }
    }

    fn lose(&mut self, pointer: PointerId, _sink: Sink<'_>) {
        self.pending.remove(&pointer);
    }
}
