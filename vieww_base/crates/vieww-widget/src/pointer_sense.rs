//! Where the pointer is, for widgets that respond to its approach.
//!
//! # Why this exists
//!
//! Hover is a yes or a no: the pointer is over a control or it is not
//! (`FrameDriver::handle_hover` delivers exactly that change, once). That is
//! the right shape for a highlight and the wrong one for everything a hand
//! does *on the way* to a control. A four-pixel seam between two panes is
//! invisible until the pointer is exactly on it; a button gives no sign it
//! is a button until it is already under the arrow. A person reaching for
//! something watches it the whole way there, and an interface that only
//! notices at the last pixel feels like one that was not paying attention.
//!
//! So the window's owner publishes the pointer's position here, and a widget
//! that cares registers a **zone**: a rectangle and a reach. It is told how
//! near the pointer is — `0` beyond the reach, `1` on the rectangle — and
//! where, and nothing else in the tree is told anything.
//!
//! # What it costs
//!
//! A pointer move is a subtraction and a comparison per zone; a zone the
//! pointer is nowhere near is not notified, so a mouse crossing an empty part
//! of the window rebuilds nothing. There is no pointer on a phone, so nothing
//! is ever published there and every zone reads `0`.
//!
//! This is the plumbing. The widget an application uses is
//! `vieww_ui_kit::near::Near`.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use vieww_foundation::{Offset, Rect};

/// How near the pointer is to one zone.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Proximity {
    /// `0.0` at or beyond the zone's reach, rising to `1.0` on the zone
    /// itself.
    pub nearness: f32,
    /// The pointer, relative to the zone's top-left corner, while it is
    /// within reach. Outside the zone this is outside `0..size`.
    pub at: Option<Offset>,
    /// The pointer is on the zone itself.
    pub inside: bool,
}

/// One registered zone's name, for [`PointerSense::place`] and
/// [`PointerSense::forget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ZoneId(u64);

struct Zone {
    id: ZoneId,
    /// In the window's coordinates. `None` until it has been painted once.
    rect: Option<Rect>,
    reach: f32,
    last: Proximity,
    notify: Rc<dyn Fn(Proximity)>,
}

#[derive(Default)]
struct Inner {
    at: Cell<Option<Offset>>,
    zones: RefCell<Vec<Zone>>,
    next: Cell<u64>,
}

/// The pointer's position, shared between the window's owner (which writes
/// it) and the zones that watch it. Cheap to clone; every clone is the same
/// sense.
#[derive(Clone, Default)]
pub struct PointerSense {
    inner: Rc<Inner>,
}

impl fmt::Debug for PointerSense {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PointerSense")
            .field("at", &self.inner.at.get())
            .field("zones", &self.inner.zones.borrow().len())
            .finish()
    }
}

/// Two handles are equal when they are the same sense, so publishing it
/// again through `Inherited` is not a change.
impl PartialEq for PointerSense {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

/// How near `at` is to `rect` for a zone that reaches `reach` pixels.
fn proximity(rect: Rect, reach: f32, at: Option<Offset>) -> Proximity {
    let Some(at) = at else {
        return Proximity::default();
    };
    let dx = (rect.left - at.dx).max(at.dx - rect.right).max(0.0);
    let dy = (rect.top - at.dy).max(at.dy - rect.bottom).max(0.0);
    let distance = dx.hypot(dy);
    let inside = distance <= 0.0;
    if !inside && distance >= reach {
        return Proximity::default();
    }
    Proximity {
        nearness: if inside {
            1.0
        } else {
            (1.0 - distance / reach).clamp(0.0, 1.0)
        },
        at: Some(Offset::new(at.dx - rect.left, at.dy - rect.top)),
        inside,
    }
}

impl PointerSense {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the pointer is, in the window's coordinates; `None` when it is
    /// not over the window (or there is no pointer at all).
    #[must_use]
    pub fn position(&self) -> Option<Offset> {
        self.inner.at.get()
    }

    /// How many zones are watching.
    #[must_use]
    pub fn zones(&self) -> usize {
        self.inner.zones.borrow().len()
    }

    /// The pointer moved to `at`, or left (`None`). For the window's owner.
    ///
    /// Returns whether any zone's answer changed, so the caller can skip a
    /// frame when none did.
    pub fn moved(&self, at: Option<Offset>) -> bool {
        self.inner.at.set(at);
        let mut changed = Vec::new();
        for zone in self.inner.zones.borrow_mut().iter_mut() {
            let Some(rect) = zone.rect else { continue };
            let now = proximity(rect, zone.reach, at);
            if now != zone.last {
                zone.last = now;
                changed.push((Rc::clone(&zone.notify), now));
            }
        }
        // Told after the list is released: a zone may place or forget itself
        // from inside its own notification.
        let any = !changed.is_empty();
        for (notify, now) in changed {
            notify(now);
        }
        any
    }

    /// Watch a zone that reaches `reach` pixels beyond its rectangle. `notify`
    /// is called whenever its [`Proximity`] changes. The zone answers nothing
    /// until it has been [`place`](Self::place)d.
    pub fn watch(&self, reach: f32, notify: impl Fn(Proximity) + 'static) -> ZoneId {
        let id = ZoneId(self.inner.next.get());
        self.inner.next.set(id.0 + 1);
        self.inner.zones.borrow_mut().push(Zone {
            id,
            rect: None,
            reach: reach.max(0.0),
            last: Proximity::default(),
            notify: Rc::new(notify),
        });
        id
    }

    /// The zone is at `rect` now, with this `reach`. Re-asks the question
    /// against where the pointer already is: content that scrolls under a
    /// still pointer changes what is near it.
    pub fn place(&self, id: ZoneId, rect: Rect, reach: f32) {
        let told = {
            let mut zones = self.inner.zones.borrow_mut();
            let Some(zone) = zones.iter_mut().find(|zone| zone.id == id) else {
                return;
            };
            zone.rect = Some(rect);
            zone.reach = reach.max(0.0);
            let now = proximity(rect, zone.reach, self.inner.at.get());
            if now == zone.last {
                None
            } else {
                zone.last = now;
                Some((Rc::clone(&zone.notify), now))
            }
        };
        if let Some((notify, now)) = told {
            notify(now);
        }
    }

    /// Stop watching. A zone that is not forgotten is a leak and a handler
    /// called for a widget that is gone.
    pub fn forget(&self, id: ZoneId) {
        self.inner.zones.borrow_mut().retain(|zone| zone.id != id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn watched(sense: &PointerSense, reach: f32) -> (ZoneId, Rc<RefCell<Vec<Proximity>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let id = sense.watch(reach, move |near| log.borrow_mut().push(near));
        (id, seen)
    }

    const BOX: Rect = Rect::new(100.0, 100.0, 200.0, 140.0);

    #[test]
    fn nearness_rises_from_the_reach_to_the_edge() {
        let sense = PointerSense::new();
        let (id, seen) = watched(&sense, 50.0);
        sense.place(id, BOX, 50.0);
        assert!(seen.borrow().is_empty(), "no pointer yet: nothing to say");

        // Far away: nothing.
        assert!(!sense.moved(Some(Offset::new(400.0, 400.0))));
        assert!(seen.borrow().is_empty());

        // 25 px left of the box: half way in.
        assert!(sense.moved(Some(Offset::new(75.0, 120.0))));
        let near = *seen.borrow().last().unwrap();
        assert!((near.nearness - 0.5).abs() < 1e-6);
        assert!(!near.inside);
        assert_eq!(near.at, Some(Offset::new(-25.0, 20.0)));

        // On it.
        assert!(sense.moved(Some(Offset::new(150.0, 120.0))));
        let near = *seen.borrow().last().unwrap();
        assert_eq!(near.nearness, 1.0);
        assert!(near.inside);
        assert_eq!(near.at, Some(Offset::new(50.0, 20.0)));

        // A corner is measured along the diagonal: 30 and 40 away is 50.
        sense.moved(Some(Offset::new(230.0, 180.0)));
        assert_eq!(*seen.borrow().last().unwrap(), Proximity::default());
    }

    #[test]
    fn leaving_the_window_ends_it_and_is_said_once() {
        let sense = PointerSense::new();
        let (id, seen) = watched(&sense, 50.0);
        sense.place(id, BOX, 50.0);
        sense.moved(Some(Offset::new(150.0, 120.0)));
        assert!(sense.moved(None));
        assert_eq!(*seen.borrow().last().unwrap(), Proximity::default());
        let said = seen.borrow().len();
        assert!(!sense.moved(None), "nothing changed: nothing said");
        assert!(!sense.moved(Some(Offset::new(900.0, 900.0))));
        assert_eq!(seen.borrow().len(), said);
    }

    #[test]
    fn content_that_moves_under_a_still_pointer_is_noticed() {
        let sense = PointerSense::new();
        let (id, seen) = watched(&sense, 20.0);
        sense.moved(Some(Offset::new(150.0, 300.0)));
        sense.place(id, BOX, 20.0);
        assert!(seen.borrow().is_empty(), "the box is far above the pointer");
        // The list scrolls: the box arrives under the pointer.
        sense.place(id, Rect::new(100.0, 290.0, 200.0, 330.0), 20.0);
        assert!(seen.borrow().last().unwrap().inside);
    }

    #[test]
    fn a_forgotten_zone_hears_nothing_and_a_zone_may_forget_itself() {
        let sense = PointerSense::new();
        let (id, seen) = watched(&sense, 50.0);
        sense.place(id, BOX, 50.0);
        sense.forget(id);
        assert!(!sense.moved(Some(Offset::new(150.0, 120.0))));
        assert!(seen.borrow().is_empty());
        assert_eq!(sense.zones(), 0);

        // From inside its own notification, without a double borrow.
        let own = Rc::new(Cell::new(None::<ZoneId>));
        let (inner, handle) = (sense.clone(), Rc::clone(&own));
        let id = sense.watch(10.0, move |_| {
            if let Some(id) = handle.get() {
                inner.forget(id);
            }
        });
        own.set(Some(id));
        sense.place(id, BOX, 10.0);
        assert_eq!(sense.zones(), 0, "it was under the pointer, and left");
    }

    #[test]
    fn only_the_zones_in_reach_are_told() {
        let sense = PointerSense::new();
        let (near, near_seen) = watched(&sense, 30.0);
        let (far, far_seen) = watched(&sense, 30.0);
        sense.place(near, BOX, 30.0);
        sense.place(far, Rect::new(600.0, 600.0, 700.0, 640.0), 30.0);
        for x in 0..40 {
            #[expect(clippy::cast_precision_loss, reason = "a few pixels")]
            sense.moved(Some(Offset::new(90.0 + x as f32, 120.0)));
        }
        assert!(near_seen.borrow().len() >= 30);
        assert!(far_seen.borrow().is_empty());
    }
}
