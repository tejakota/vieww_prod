//! What the hand says, and how it moves from saying one thing to the next.
//!
//! A pose is a short row of angles (`crate::flesh` bends a model of a real
//! hand by them) and each angle is on its own spring, so any gesture flows
//! into any other from wherever it had got to, and a still hand asks for no
//! frames.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use vieww::element::Signal;
use vieww::foundation::task::{NoWaker, Task, Threads};
use vieww::foundation::{Image as Pixels, Offset};
use vieww::Ticker;
use vieww_ui_kit::sense::Tilt;

use crate::flesh::{self, Skin, N, PITCH, ROLL, SCALE, THUMB, YAW};

/// What the hand can say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Open,
    Fist,
    Like,
    Dislike,
    /// Thumb and first finger in a ring.
    Super,
    Peace,
    Point,
    /// Thumb, first and little finger: love.
    Love,
    /// Thumb and little finger: a phone at the ear.
    Call,
    /// Opening and closing, slowly, to breathe along with.
    Breathe,
    /// This many fingers up, as one counts on a hand.
    Count(usize),
    /// Hi: side to side.
    Wave,
    /// Bye: the fingers folding, over and over.
    Bye,
    /// Back a little, then up against yours.
    HighFive,
    /// The same, with a fist.
    Bump,
    /// First and little finger.
    Rock,
    /// Little finger: a promise.
    Promise,
    /// Fingers crossed.
    Luck,
    /// One to five, a finger at a time.
    CountUp,
    /// The other side of an open hand.
    Back,
    /// Two fingers and two, parted.
    Parted,
    /// All five together, pointing up: but what do you mean?
    Pinched,
    /// This much.
    Little,
    /// Thumb and first finger crossed: a small heart.
    Heart,
    PointLeft,
    PointRight,
    PointDown,
    /// Held out flat, to put something in.
    Offer,
    /// Palms together.
    Namaste,
    Clap,
    /// A heart made of two hands.
    HeartHands,
    /// Both up in the air.
    Hooray,
    /// Both held out, little fingers together.
    Cupped,
    /// Come here.
    Hug,
    /// Your right hand and mine.
    Shake,
    /// Closing round your finger, for as long as it takes to feel it.
    Hold,
}

/// Which finger goes up first, second, third… A middle finger is never up
/// without the first beside it, whatever is left to do.
pub const ORDER: [usize; 5] = [1, 2, 3, 4, 0];

/// The hands of a phone's keyboard, with
/// the names people know them by. The rude one is not here.
pub const KEYS: [(char, Gesture, &str); 30] = [
    ('\u{1F44B}', Gesture::Wave, "Hi"),
    ('\u{270B}', Gesture::HighFive, "High five"),
    ('\u{1F91A}', Gesture::Back, "Stop"),
    ('\u{1F590}', Gesture::Open, "Five"),
    ('\u{1F44D}', Gesture::Like, "Like"),
    ('\u{1F44E}', Gesture::Dislike, "Dislike"),
    ('\u{1F44C}', Gesture::Super, "Super"),
    ('\u{270C}', Gesture::Peace, "Peace"),
    ('\u{1F91E}', Gesture::Luck, "Luck"),
    ('\u{1F91F}', Gesture::Love, "Love you"),
    ('\u{1F918}', Gesture::Rock, "Rock on"),
    ('\u{1F919}', Gesture::Call, "Call me"),
    ('\u{1FAF0}', Gesture::Heart, "Heart"),
    ('\u{1F90C}', Gesture::Pinched, "But why?"),
    ('\u{1F90F}', Gesture::Little, "A little"),
    ('\u{1F596}', Gesture::Parted, "Live long"),
    ('\u{1F44A}', Gesture::Bump, "Bump"),
    ('\u{270A}', Gesture::Fist, "Strong"),
    ('\u{261D}', Gesture::Point, "Up"),
    ('\u{1F447}', Gesture::PointDown, "Down"),
    ('\u{1F448}', Gesture::PointLeft, "Left"),
    ('\u{1F449}', Gesture::PointRight, "Right"),
    ('\u{1FAF4}', Gesture::Offer, "Here"),
    ('\u{1F91D}', Gesture::Shake, "Shake"),
    ('\u{1F64F}', Gesture::Namaste, "Namaste"),
    ('\u{1F44F}', Gesture::Clap, "Clap"),
    ('\u{1FAF6}', Gesture::HeartHands, "With love"),
    ('\u{1F64C}', Gesture::Hooray, "Hooray"),
    ('\u{1F932}', Gesture::Cupped, "Please"),
    ('\u{1F450}', Gesture::Hug, "Hug"),
];

/// The gesture somebody typed from their keyboard, whatever its skin tone.
#[must_use]
pub fn typed(text: &str) -> Option<(Gesture, &'static str)> {
    let mut only = text.chars().filter(|c| !matches!(*c, '\u{1F3FB}'..='\u{1F3FF}' | '\u{FE0E}' | '\u{FE0F}' | ' '));
    let first = only.next()?;
    // The same one again is only meaning it more.
    if only.any(|c| c != first) {
        return None;
    }
    let first = match first {
        // A finger up seen from behind, and fists from either side.
        '\u{1F446}' => '\u{261D}',
        '\u{1F91B}' | '\u{1F91C}' => '\u{1F44A}',
        c => c,
    };
    KEYS.iter().find(|k| k.0 == first).map(|k| (k.1, k.2))
}

/// How a hand is bent: see [`flesh::N`].
///
/// And what one hand's angles do not say: how much of a second hand is there,
/// how the two meet ([`flesh::Other`]), and how far one alone is moved across,
/// so that a hand lying on its side is still in the middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose([f32; ALL]);

const ALL: usize = N + 8;
const PAIR: usize = N;
const APART: usize = N + 1;
const NEAR: usize = N + 2;
const TURN: usize = N + 3;
const TIP: usize = N + 4;
const ROUND: usize = N + 5;
const ACROSS: usize = N + 6;
const BACK: usize = N + 7;

/// A finger down in the fist, first to little: knuckle, the rest, sideways.
const DOWN: [[f32; 3]; 4] = [[80.0, 98.0, 0.0], [84.0, 100.0, 0.0], [86.0, 100.0, 0.0], [86.0, 98.0, 0.0]];
/// And one up, held as easily as a hand holds it.
const UP: [[f32; 3]; 4] = [[4.0, 7.0, 4.0], [3.0, 5.0, 0.0], [5.0, 7.0, -4.0], [6.0, 10.0, -9.0]];
/// Where the thumb goes with this many fingers up beside it, from none to
/// four: found by `examples/fit.rs`, so that it lies on what it lies on.
const TUCK: [[f32; 5]; 5] = [
    [3.0, 35.0, 9.0, 55.0, 67.0],
    [13.0, 22.0, -6.0, 55.0, 75.0],
    [25.0, 28.0, -4.0, 54.0, 52.0],
    [42.0, 35.0, -10.0, 46.0, 30.0],
    [55.0, 16.0, -2.0, 55.0, 75.0],
];
/// Straight up with their sides touching, every pad in one plane, to lie
/// against another's: fitted, as a finger grows out at its own angle.
const FLAT: [[f32; 3]; 4] = [[-3.1, 4.1, -4.4], [1.3, 0.0, 4.4], [-1.7, 0.0, 14.6], [-10.3, 9.9, 21.6]];
/// The thumb up beside the first finger, in line with it.
const BESIDE: [f32; 5] = [18.9, -27.8, 11.1, 4.5, 17.8];
/// How the other hand takes hold in a handshake: round the back of this one,
/// whose own fingers lie along its palm.
const GRIP: [f32; YAW] = [18.0, 32.0, -1.0, 23.0, 43.0, 0.0, 30.0, 51.0, 1.0, 35.0, 55.0, 2.0, 14.0, 14.0, 0.0, 14.0, 12.0];
/// How palms meet: at the fingers, and open a little towards the wrist, for
/// nobody's are glued together. Degrees, and from the middle in metres.
const LEAN: f32 = 5.5;
const PALM: f32 = 0.0241;
const OUT: [f32; 5] = [-4.0, 0.0, 0.0, 2.0, 6.0];

impl Pose {
    fn made(fingers: [[f32; 3]; 4], thumb: [f32; 5], [yaw, pitch, roll]: [f32; 3]) -> Self {
        let mut p = [0.0; ALL];
        for (f, bent) in fingers.iter().enumerate() {
            p[f * 3..f * 3 + 3].copy_from_slice(bent);
        }
        p[THUMB..THUMB + 5].copy_from_slice(&thumb);
        (p[YAW], p[PITCH], p[ROLL], p[SCALE]) = (yaw, pitch, roll, 1.0);
        p[APART] = 0.05;
        Self(p)
    }

    /// Both hands: each `apart` from the middle and `near` the eye, in metres,
    /// and the two together turned by `turn` and tipped by `tip` degrees.
    #[must_use]
    const fn both(mut self, scale: f32, apart: f32, near: f32, turn: f32, tip: f32) -> Self {
        self.0[SCALE] = scale;
        self.0[PAIR] = 1.0;
        self.0[APART] = apart;
        self.0[NEAR] = near;
        self.0[TURN] = turn;
        self.0[TIP] = tip;
        self
    }

    /// The wrists bent back by `by` degrees, so that the arms open downwards.
    #[must_use]
    const fn bent(mut self, by: f32) -> Self {
        self.0[BACK] = -by;
        self
    }

    /// The other is somebody else's right hand, and not one's own left.
    #[must_use]
    const fn somebodys(mut self) -> Self {
        self.0[ROUND] = 1.0;
        self
    }

    fn other(&self) -> Option<flesh::Other> {
        let p = &self.0;
        let turned = p[ROUND] > 0.5;
        (p[PAIR] >= 0.01).then(|| flesh::Other {
            there: p[PAIR],
            apart: p[APART],
            near: p[NEAR],
            yaw: p[TURN],
            pitch: p[TIP],
            turned,
            wrist: if turned { -24.0 } else { 0.0 },
            back: p[BACK],
            fingers: turned.then_some(GRIP),
        })
    }

    /// Two hands coming together, `t` (`0..=1`) of the way through: they
    /// meet, bow, and come up again.
    #[must_use]
    pub fn meeting(t: f32) -> Self {
        let ease = |from: f32, to: f32| {
            let u = ((t - from) / (to - from)).clamp(0.0, 1.0);
            u * u * (3.0 - 2.0 * u)
        };
        let (met, bow) = (ease(0.0, 0.5), ease(0.5, 0.75) - ease(0.78, 1.0) * 0.8);
        let mut pose = Self::of(Gesture::Namaste);
        pose.0[SCALE] = 0.9;
        pose.0[APART] = 0.066 + (PALM - 0.066) * met;
        pose.0[YAW] = 62.0 + 28.0 * met;
        pose.0[ROLL] = 16.0 + (LEAN - 16.0) * met;
        pose.0[TURN] = 18.0 * met;
        pose.0[BACK] = -20.0 - 23.0 * met;
        pose.0[TIP] = 5.0 + 20.0 * bow;
        pose
    }

    /// Moved `across` of the picture to the right.
    #[must_use]
    const fn moved(mut self, across: f32) -> Self {
        self.0[ACROSS] = across;
        self
    }

    fn hand(&self) -> &[f32; N] {
        self.0.first_chunk().expect("a pose holds a hand")
    }

    #[must_use]
    pub fn of(gesture: Gesture) -> Self {
        let easy = [-7.0, -4.0, 2.0];
        match gesture {
            Gesture::Open | Gesture::Breathe | Gesture::Wave | Gesture::Bye | Gesture::HighFive | Gesture::CountUp | Gesture::Count(5..) => Self::made(UP, OUT, easy),
            Gesture::Fist | Gesture::Bump | Gesture::Count(0) => Self::made(DOWN, TUCK[0], [-10.0, 0.0, 0.0]),
            // The thumb up, seen a little from its own side.
            Gesture::Like => Self::made(DOWN, [-12.0, 0.0, 0.0, 0.0, -8.0], [24.0, 0.0, -62.0]).moved(-0.16),
            Gesture::Dislike => Self::made(DOWN, [-12.0, 0.0, 0.0, 0.0, -8.0], [24.0, 0.0, 118.0]).moved(0.16),
            Gesture::Super => Self::made([[52.0, 56.0, 3.0], [14.0, 18.0, 0.0], [8.0, 12.0, -5.0], [5.0, 8.0, -13.0]], [35.0, 32.0, 22.0, 11.0, 0.0], [33.0, 5.0, 3.0]),
            Gesture::Peace => Self::made([[4.0, 6.0, 10.0], [4.0, 6.0, -9.0], DOWN[2], DOWN[3]], TUCK[2], easy),
            Gesture::Point => Self::made([UP[0], DOWN[1], DOWN[2], DOWN[3]], TUCK[1], easy),
            Gesture::Love => Self::made([UP[0], DOWN[1], DOWN[2], [4.0, 8.0, -7.0]], [-20.0, 0.0, 0.0, 0.0, 0.0], easy),
            Gesture::Call => Self::made([DOWN[0], DOWN[1], DOWN[2], [2.0, 6.0, -14.0]], [-25.0, 0.0, 0.0, 0.0, 0.0], [-6.0, 0.0, -14.0]),
            Gesture::Rock => Self::made([UP[0], DOWN[1], DOWN[2], [4.0, 8.0, -7.0]], TUCK[2], easy),
            Gesture::Promise => Self::made([DOWN[0], DOWN[1], DOWN[2], [3.0, 7.0, -8.0]], TUCK[0], [-4.0, 0.0, 6.0]),
            Gesture::Luck => Self::made([[14.0, 10.0, -9.0], [1.0, 8.0, 8.0], DOWN[2], DOWN[3]], TUCK[2], [10.0, 0.0, 0.0]),
            Gesture::Back => Self::made(UP, OUT, [180.0, 0.0, 0.0]),
            Gesture::Parted => Self::made([[4.0, 6.0, 3.0], [3.0, 5.0, 9.0], [4.0, 6.0, -10.0], [5.0, 8.0, -8.0]], [-10.0, 0.0, 0.0, 0.0, 0.0], easy),
            Gesture::Pinched => Self::made([[56.0, 30.0, -6.0], [60.0, 24.0, 0.0], [60.0, 26.0, 6.0], [60.0, 32.0, 12.0]], [40.0, 34.0, 24.0, 8.0, 0.0], [38.0, -42.0, 14.0]),
            Gesture::Little => Self::made([[44.0, 44.0, 3.0], DOWN[1], DOWN[2], DOWN[3]], [24.0, 26.0, 18.0, 4.0, 0.0], [38.0, 4.0, 0.0]),
            Gesture::Heart => Self::made([[52.0, 40.0, 0.0], DOWN[1], DOWN[2], DOWN[3]], [38.0, 36.0, 22.0, 14.0, 18.0], [30.0, 0.0, -8.0]),
            Gesture::PointLeft => Self::made([UP[0], DOWN[1], DOWN[2], DOWN[3]], TUCK[1], [0.0, 0.0, -90.0]),
            Gesture::PointRight => Self::made([UP[0], DOWN[1], DOWN[2], DOWN[3]], TUCK[1], [0.0, 0.0, 90.0]),
            Gesture::PointDown => Self::made([UP[0], DOWN[1], DOWN[2], DOWN[3]], TUCK[1], [0.0, 0.0, 180.0]),
            Gesture::Offer => Self::made([[14.0, 12.0, 3.0], [14.0, 12.0, 0.0], [16.0, 13.0, -3.0], [18.0, 15.0, -7.0]], OUT, [0.0, -58.0, 0.0]),
            Gesture::Namaste => Self::made(FLAT, BESIDE, [90.0, 0.0, LEAN]).both(0.95, PALM, 0.0, 18.0, 5.0).bent(43.0),
            Gesture::Clap => Self::made(FLAT, BESIDE, [86.0, 0.0, 9.0]).both(0.88, 0.031, 0.0, 32.0, 8.0).bent(38.0),
            Gesture::HeartHands => Self::made([[40.0, 46.0, 2.0], [42.0, 46.0, 0.0], [44.0, 46.0, 0.0], [46.0, 46.0, 0.0]], [-34.0, 6.0, 0.0, 0.0, -6.0], [38.0, 0.0, 44.0]).both(0.69, 0.07, 0.0, 0.0, 0.0),
            Gesture::Hooray => Self::made(UP, OUT, [-4.0, -4.0, -6.0]).both(0.67, 0.086, 0.0, 0.0, 0.0),
            Gesture::Cupped => Self::made([[16.0, 14.0, 1.0], [18.0, 15.0, 0.0], [20.0, 16.0, 0.0], [22.0, 18.0, 0.0]], [4.0, 4.0, 0.0, 6.0, 8.0], [0.0, -44.0, 0.0]).both(0.72, -0.0485, 0.0, 0.0, 0.0),
            Gesture::Hug => Self::made(UP, OUT, [22.0, 0.0, -30.0]).both(0.56, 0.088, 0.0, 0.0, 0.0),
            Gesture::Shake => Self::made([[0.0, 13.0, -1.0], [2.0, 19.0, 0.0], [7.0, 33.0, 1.0], [13.0, 48.0, 2.0]], [14.0, 14.0, 0.0, 14.0, 12.0], [180.0, 0.0, 118.0]).both(0.92, 0.011, 0.0185, -10.0, 0.0).somebodys(),
            Gesture::Hold => Self::made([[34.0, 40.0, 1.0], [36.0, 42.0, 0.0], [38.0, 42.0, -1.0], [38.0, 40.0, -3.0]], [8.0, 16.0, 4.0, 18.0, 16.0], [-10.0, -6.0, 2.0]),
            Gesture::Count(n) => {
                let mut fingers = DOWN;
                fingers[..n].copy_from_slice(&UP[..n]);
                Self::made(fingers, TUCK[n], easy)
            }
        }
    }

    #[must_use]
    pub const fn scaled(mut self, scale: f32) -> Self {
        self.0[SCALE] = scale;
        self
    }

    /// The fingers spread wider by `by` degrees each.
    #[must_use]
    pub fn spread(mut self, by: f32) -> Self {
        for (f, way) in [1.0, 0.25, -0.5, -1.2].into_iter().enumerate() {
            self.0[f * 3 + 2] += by * way;
        }
        self.0[THUMB] -= by * 1.2;
        self
    }

    /// Turned as the phone is: `x` and `y` in -1..=1.
    #[must_use]
    pub fn leaned(mut self, (x, y): (f32, f32)) -> Self {
        self.0[YAW] += x * 24.0;
        self.0[PITCH] += y * 16.0;
        self
    }

    /// How far finger `f` (thumb first) is folded, `0..=1`.
    #[must_use]
    pub fn fold(&self, f: usize) -> f32 {
        let bent = if f == 0 { self.0[THUMB + 3] / 45.0 } else { self.0[(f - 1) * 3] / 80.0 };
        bent.clamp(0.0, 1.0)
    }

    /// The pad of finger `f`, in a square of `side`.
    #[must_use]
    pub fn tip(&self, f: usize, side: f32, mirror: bool) -> Offset {
        let (x, y) = flesh::tip(self.hand(), f);
        let x = x + self.0[ACROSS];
        Offset::new(if mirror { 1.0 - x } else { x } * side, y * side)
    }
}

/// `pose`, `side` pixels square, now, however long it takes.
#[must_use]
pub fn picture(pose: Pose, side: usize, mirror: bool, skin: &Skin) -> Pixels {
    drawn(pose, side, mirror, skin, false)
}

#[doc(hidden)]
#[must_use]
pub fn drawn(pose: Pose, side: usize, mirror: bool, skin: &Skin, quick: bool) -> Pixels {
    let size = u32::try_from(side).unwrap_or(1);
    let across = pose.0[ACROSS];
    Pixels::from_rgba8(flesh::draw(pose.hand(), pose.other().as_ref(), across, side, mirror, skin, quick), size, size)
}

// ---- drawing it live ------------------------------------------------------------

type Wanted = (Pose, usize, bool, Skin);

/// Draws the hand as fast as this phone can while it moves, and as sharply
/// as its screen can show once it stops, and never on the thread that shows
/// it: a phone that needs longer than a frame for a hand shows the hand a
/// little less often, and everything else as smoothly as ever.
///
/// A moving hand is drawn at one of a few sizes, the largest that fits in
/// [`Studio::BUDGET`] by its own timing. A still one is drawn once more, at
/// the screen's own pixels, and takes its place.
pub struct Studio {
    /// `false` draws everything at once and sharp: tests and pictures.
    live: bool,
    most: Cell<usize>,
    /// Which of [`Studio::SIDES`] a moving hand is drawn at.
    size: Cell<usize>,
    /// What there is to show, and whether it is the sharp one.
    last: RefCell<Option<(Wanted, Pixels, bool)>>,
    wanted: RefCell<Option<Wanted>>,
    #[allow(clippy::type_complexity)]
    quick: RefCell<Option<(Wanted, Task<(Pixels, Duration), ()>)>>,
    fine: RefCell<Option<(Wanted, Task<Pixels, ()>)>>,
    /// Bumped when there is a new one to be looked at.
    shown: Signal<u64>,
    /// Since when it has been still, and when to look at the sharp one again.
    still: Cell<Duration>,
    next: Cell<Duration>,
}

impl std::fmt::Debug for Studio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Studio").field("side", &Self::SIDES[self.size.get()]).finish_non_exhaustive()
    }
}

impl Studio {
    /// Under two frames at 60 a second, for one hand.
    const BUDGET: Duration = Duration::from_millis(13);
    /// A few sizes and not any: a picture as large as the last one takes its
    /// place on the graphics chip.
    const SIDES: [usize; 5] = [232, 296, 360, 424, 488];
    const SHARPEST: usize = 760;

    #[must_use]
    pub fn new(shown: Signal<u64>, live: bool) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            live,
            most: Cell::new(if live { Self::SHARPEST } else { 1100 }),
            size: Cell::new(1),
            last: RefCell::new(None),
            wanted: RefCell::new(None),
            quick: RefCell::new(None),
            fine: RefCell::new(None),
            shown,
            still: Cell::new(Duration::ZERO),
            next: Cell::new(Duration::ZERO),
        }))
    }

    /// Never draw it larger than `side`: a test that is not about the hand.
    pub fn at_most(&self, side: usize) {
        self.most.set(side);
    }

    /// `pose` for a square of `side` real pixels, or the one before it while
    /// that is being drawn. `None` until there has been one.
    pub fn draw(&self, pose: Pose, side: usize, mirror: bool, skin: Skin) -> Option<Pixels> {
        let _ = self.shown.get();
        let want = (pose, side.clamp(1, self.most.get()), mirror, skin);
        if !self.live {
            if let Some((had, image, _)) = &*self.last.borrow() {
                if *had == want {
                    return Some(image.clone());
                }
            }
            let image = picture(pose, want.1, mirror, &skin);
            *self.last.borrow_mut() = Some((want, image.clone(), true));
            return Some(image);
        }
        let done = matches!(&*self.last.borrow(), Some((had, _, true)) if *had == want);
        *self.wanted.borrow_mut() = (!done).then_some(want);
        if !done {
            self.begin(want);
        }
        self.last.borrow().as_ref().map(|(_, image, _)| image.clone())
    }

    /// Start on `want`, if nothing is being drawn and it is not there yet.
    fn begin(&self, want: Wanted) {
        let there = matches!(&*self.last.borrow(), Some((had, ..)) if *had == want);
        if there || self.quick.borrow().is_some() || !flesh::is_ready(want.3.build) {
            return;
        }
        let (pose, most, mirror, skin) = want;
        let side = Self::SIDES[self.size.get()].min(most);
        let draw = move || {
            let began = Instant::now();
            let image = drawn(pose, side, mirror, &skin, true);
            Ok((image, began.elapsed()))
        };
        *self.quick.borrow_mut() = Some((want, Task::spawn(&Threads, Arc::new(NoWaker), draw)));
    }

    /// One size up or down, by how long the last one took.
    fn learn(&self, took: Duration) {
        let at = self.size.get();
        if took > Self::BUDGET {
            self.size.set(at.saturating_sub(1));
        } else if at + 1 < Self::SIDES.len() && took.mul_f32(1.9) < Self::BUDGET {
            self.size.set(at + 1);
        }
    }
}

impl Ticker for Studio {
    fn tick(&mut self, now: Duration) -> bool {
        let Some(want) = *self.wanted.borrow() else { return false };
        if !self.live {
            return false;
        }
        let mut new = false;
        let done = self.quick.borrow_mut().as_mut().and_then(|(what, task)| {
            task.poll();
            (!task.is_pending()).then(|| (*what, task.value().ready().cloned()))
        });
        if let Some((what, image)) = done {
            *self.quick.borrow_mut() = None;
            if let Some((image, took)) = image {
                self.learn(took);
                *self.last.borrow_mut() = Some((what, image, false));
                self.still.set(now);
                new = true;
            }
        }
        self.begin(want);
        // Still, and not only between two frames: now sharply.
        let there = matches!(&*self.last.borrow(), Some((had, ..)) if *had == want);
        let read = flesh::is_ready(want.3.build);
        if self.fine.borrow().is_none() && (!read || (there && now >= self.still.get() + Duration::from_millis(90))) {
            let (pose, side, mirror, skin) = want;
            *self.fine.borrow_mut() = Some((want, Task::spawn(&Threads, Arc::new(NoWaker), move || Ok(picture(pose, side, mirror, &skin)))));
            self.next.set(now + Duration::from_millis(24));
        } else if now >= self.next.get() {
            self.next.set(now + Duration::from_millis(24));
            let done = self.fine.borrow_mut().as_mut().and_then(|(what, task)| {
                task.poll();
                (!task.is_pending()).then(|| (*what, task.value().ready().cloned()))
            });
            if let Some((what, image)) = done {
                *self.fine.borrow_mut() = None;
                // Moved on since: that one is of no use.
                if let Some(image) = image.filter(|_| what == want) {
                    *self.last.borrow_mut() = Some((what, image, true));
                    *self.wanted.borrow_mut() = None;
                    new = true;
                }
            }
        }
        if new {
            self.shown.update(|n| *n += 1);
        }
        new
    }

    fn is_animating(&self) -> bool {
        self.live && self.wanted.borrow().is_some()
    }

    fn next_deadline(&self, now: Duration) -> Option<Duration> {
        // Moving: every frame. Waiting for the sharp one: now and then.
        self.quick.borrow().is_none().then(|| self.next.get().max(now + Duration::from_millis(8)))
    }

    fn settle(&mut self, now: Duration) -> bool {
        self.tick(now)
    }
}

// ---- moving -----------------------------------------------------------------

/// The hand in motion: where it rests, and what it has been asked to show
/// before it goes back there.
#[derive(Debug)]
pub struct Hand {
    shown: Signal<Pose>,
    at: Pose,
    speed: [f32; ALL],
    rest: Pose,
    /// Poses to hold, and for how long.
    queue: VecDeque<(Pose, Duration)>,
    until: Option<Duration>,
    last: Option<Duration>,
    moving: bool,
    /// How fast it goes: 1 for a gesture, far less for a breath.
    pace: f32,
}

impl Hand {
    /// Four seconds in, six out, five times.
    const IN: Duration = Duration::from_secs(4);
    const OUT: Duration = Duration::from_secs(6);

    /// Quick, with a little give: ζ ≈ 0.7.
    const PULL: f32 = 230.0;
    const DRAG: f32 = 21.0;
    const HOLD: Duration = Duration::from_millis(1500);

    #[must_use]
    pub fn new(shown: Signal<Pose>) -> Rc<RefCell<Self>> {
        let at = shown.peek();
        Rc::new(RefCell::new(Self {
            shown,
            at,
            speed: [0.0; ALL],
            rest: at,
            queue: VecDeque::new(),
            until: None,
            last: None,
            moving: false,
            pace: 1.0,
        }))
    }

    /// Where it goes when it has nothing to say.
    pub fn rest(&mut self, pose: Pose) {
        if self.rest != pose {
            self.rest = pose;
            self.moving = true;
        }
    }

    /// Say something, then go back to rest.
    pub fn show(&mut self, gesture: Gesture) {
        self.queue.clear();
        self.until = None;
        self.moving = true;
        if gesture == Gesture::Breathe {
            for _ in 0..5 {
                self.queue.push_back((Pose::of(Gesture::Open).scaled(1.05), Self::IN));
                self.queue.push_back((Pose::of(Gesture::Fist).scaled(0.92), Self::OUT));
            }
            self.pace = 0.16;
            return;
        }
        self.pace = 1.0;
        let ms = Duration::from_millis;
        match gesture {
            Gesture::Wave => return self.wave(),
            Gesture::Bye => {
                let mut down = Pose::of(Gesture::Open);
                for f in 0..4 {
                    (down.0[f * 3], down.0[f * 3 + 1]) = (62.0, 34.0);
                }
                for _ in 0..3 {
                    self.queue.push_back((down, ms(170)));
                    self.queue.push_back((Pose::of(Gesture::Open), ms(190)));
                }
            }
            Gesture::HighFive | Gesture::Bump => {
                let mut back = Pose::of(gesture).scaled(0.82);
                back.0[PITCH] -= 14.0;
                self.queue.push_back((back, ms(190)));
                self.queue.push_back((Pose::of(gesture).scaled(1.06), ms(260)));
                self.queue.push_back((Pose::of(gesture), ms(900)));
            }
            Gesture::Clap => {
                let mut open = Pose::of(gesture);
                (open.0[APART], open.0[YAW]) = (0.055, 74.0);
                for _ in 0..4 {
                    self.queue.push_back((open, ms(130)));
                    self.queue.push_back((Pose::of(gesture), ms(150)));
                }
            }
            Gesture::Shake => {
                self.queue.push_back((Pose::of(gesture), ms(420)));
                for by in [7.0, -5.0, 6.0, -4.0] {
                    let mut pose = Pose::of(gesture);
                    pose.0[ROLL] += by;
                    self.queue.push_back((pose, ms(150)));
                }
                self.queue.push_back((Pose::of(gesture), ms(900)));
            }
            Gesture::CountUp => self.queue.extend((1..=5).map(|n| (Pose::of(Gesture::Count(n)), ms(650)))),
            _ => {}
        }
        if !self.queue.is_empty() {
            return;
        }
        self.queue.push_back((Pose::of(gesture), Self::HOLD));
        self.moving = true;
    }

    /// Stop saying it, and go to rest.
    pub fn hush(&mut self) {
        self.queue.clear();
        self.until = None;
        self.pace = 1.0;
        self.moving = true;
    }

    /// Hello: an open hand, side to side.
    pub fn wave(&mut self) {
        self.wave_after(Duration::ZERO);
    }

    /// The same, once it has been there to be seen for `wait`.
    pub fn wave_after(&mut self, wait: Duration) {
        self.pace = 1.0;
        self.queue.clear();
        self.until = None;
        if !wait.is_zero() {
            self.queue.push_back((Pose::of(Gesture::Open), wait));
        }
        for (turn, ms) in [(17.0, 180), (-15.0, 210), (17.0, 210), (-15.0, 210), (9.0, 190)] {
            let mut pose = Pose::of(Gesture::Open);
            pose.0[ROLL] += turn;
            pose.0[YAW] += turn * 0.5;
            self.queue.push_back((pose, Duration::from_millis(ms)));
        }
        self.moving = true;
    }

    fn target(&self) -> Pose {
        self.queue.front().map_or(self.rest, |(pose, _)| *pose)
    }

    /// Move on from a pose that has been held long enough.
    fn turn_over(&mut self, now: Duration) {
        if let Some((_, hold)) = self.queue.front() {
            let until = *self.until.get_or_insert(now + *hold);
            if now >= until {
                self.queue.pop_front();
                self.until = None;
                self.moving = true;
                if let Some((_, hold)) = self.queue.front() {
                    self.until = Some(now + *hold);
                } else {
                    self.pace = 1.0;
                }
            }
        }
    }

    fn publish(&self) -> bool {
        let changed = self.shown.peek() != self.at;
        if changed {
            self.shown.set(self.at);
        }
        changed
    }
}

impl Ticker for Hand {
    fn tick(&mut self, now: Duration) -> bool {
        self.turn_over(now);
        if !self.moving {
            self.last = None;
            return false;
        }
        let dt = self.last.map_or(1.0 / 60.0, |last| now.saturating_sub(last).as_secs_f32()).min(0.05) * self.pace;
        self.last = Some(now);
        let target = self.target();
        // Small steps, so a dropped frame moves it as far and no further.
        let steps = (dt / 0.004).ceil().max(1.0);
        let h = dt / steps;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..steps as usize {
            for i in 0..ALL {
                self.speed[i] += ((target.0[i] - self.at.0[i]) * Self::PULL - self.speed[i] * Self::DRAG) * h;
                self.at.0[i] += self.speed[i] * h;
            }
        }
        // Angles are in degrees, the scale is not.
        let near = |i: usize| match i {
            APART | NEAR => 0.0004,
            SCALE | PAIR | ROUND | ACROSS => 0.002,
            _ => 0.2,
        };
        if (0..ALL).all(|i| (self.at.0[i] - target.0[i]).abs() < near(i) && self.speed[i].abs() < near(i) * 12.0) {
            self.at = target;
            self.speed = [0.0; ALL];
            self.moving = false;
            self.last = None;
        }
        self.publish()
    }

    fn is_animating(&self) -> bool {
        self.moving || !self.queue.is_empty()
    }

    fn next_deadline(&self, now: Duration) -> Option<Duration> {
        // Holding still: asleep until the hold is over.
        if self.moving { None } else { Some(self.until.unwrap_or(now)) }
    }

    /// Less motion: each gesture is simply there, for as long.
    fn settle(&mut self, now: Duration) -> bool {
        self.turn_over(now);
        self.at = self.target();
        self.speed = [0.0; ALL];
        self.moving = false;
        self.publish()
    }
}

/// Where the hand is on the screen, and what sways it: all of it eased, so
/// that nothing around the hand can make it jump or tremble.
///
/// While it is listening it does not lean with the phone, for the hand that
/// holds a phone is never still; and a voice shows as [`Steady::glow`] behind
/// it rather than in its fingers.
pub struct Steady {
    tilt: Tilt,
    /// The lean, as it is to be drawn.
    pub lean: Signal<(f32, f32)>,
    /// The voice being heard, `0..=1`.
    pub glow: Signal<f32>,
    /// Its side, and how far down its middle is.
    pub place: Signal<(f32, f32)>,
    /// Where there is room for it now: set as the screen is laid out.
    room: Cell<Option<(f32, f32)>>,
    settled: Cell<bool>,
    loud: Cell<f32>,
    held: Cell<bool>,
    /// A finger on it, pushing it this way.
    pushed: Cell<Option<(f32, f32)>>,
    turning: Cell<bool>,
    last: Cell<Option<Duration>>,
}

impl std::fmt::Debug for Steady {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Steady").field("held", &self.held.get()).finish_non_exhaustive()
    }
}

impl Steady {
    /// A lean smaller than this is a tremor, not a turn.
    const TREMOR: f32 = 0.2;

    #[must_use]
    pub fn new(tilt: Tilt, lean: Signal<(f32, f32)>, glow: Signal<f32>, place: Signal<(f32, f32)>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            tilt,
            lean,
            glow,
            place,
            room: Cell::new(None),
            settled: Cell::new(false),
            loud: Cell::new(0.0),
            held: Cell::new(false),
            pushed: Cell::new(None),
            turning: Cell::new(false),
            last: Cell::new(None),
        }))
    }

    /// There is room for a hand this large, this far down. Returns where to
    /// draw it meanwhile; the first time, that is there.
    pub fn make_room(&self, side: f32, middle: f32) -> (f32, f32) {
        self.room.set(Some((side, middle)));
        if self.settled.get() { self.place.get() } else { (side, middle) }
    }

    /// Listening, to a voice this loud (`0..=1`); or no longer.
    pub fn hear(&self, loud: Option<f32>) {
        self.held.set(loud.is_some());
        self.loud.set(loud.unwrap_or(0.0).clamp(0.0, 1.0));
    }

    /// A finger is pushing it (`-1..=1` each way), or has let go.
    pub fn push(&self, by: Option<(f32, f32)>) {
        self.pushed.set(by);
    }

    fn lean_to(&self) -> (f32, f32) {
        if let Some(by) = self.pushed.get() {
            return by;
        }
        let (at, to) = (self.lean.peek(), self.tilt.peek());
        let off = (to.0 - at.0).abs().max((to.1 - at.1).abs());
        if off > Self::TREMOR {
            self.turning.set(true);
        } else if off < 0.04 {
            self.turning.set(false);
        }
        if self.held.get() || !self.turning.get() { at } else { to }
    }

    /// Move everything `by` of the way (each its own), and say if any did.
    fn go(&self, [lean, glow, place]: [f32; 3]) -> bool {
        let mut any = false;
        let (at, to) = (self.lean.peek(), self.lean_to());
        if at != to {
            let near = (at.0 - to.0).abs().max((at.1 - to.1).abs()) < 0.002;
            self.lean.set(if near { to } else { (at.0 + (to.0 - at.0) * lean, at.1 + (to.1 - at.1) * lean) });
            any = true;
        }
        let (at, to) = (self.glow.peek(), self.loud.get());
        if (at - to).abs() > 0.0 {
            self.glow.set(if (at - to).abs() < 0.004 { to } else { at + (to - at) * glow });
            any = true;
        }
        if let Some(to) = self.room.get() {
            let at = self.place.peek();
            if !self.settled.replace(true) {
                self.place.set(to);
                any = true;
            } else if at != to {
                let near = (at.0 - to.0).abs().max((at.1 - to.1).abs()) < 0.25;
                self.place.set(if near { to } else { (at.0 + (to.0 - at.0) * place, at.1 + (to.1 - at.1) * place) });
                any = true;
            }
        }
        any
    }
}

impl Ticker for Steady {
    fn tick(&mut self, now: Duration) -> bool {
        let dt = self.last.get().map_or(1.0 / 60.0, |last| now.saturating_sub(last).as_secs_f32()).min(0.05);
        let part = |seconds: f32| 1.0 - (-dt / seconds).exp();
        // A glow comes up with a word and goes down with the breath after.
        let glow = if self.loud.get() > self.glow.peek() { 0.12 } else { 0.45 };
        let moved = self.go([part(0.16), part(glow), part(0.11)]);
        self.last.set(self.is_animating().then_some(now));
        moved
    }

    fn is_animating(&self) -> bool {
        self.lean.peek() != self.lean_to()
            || (self.glow.peek() - self.loud.get()).abs() > 0.0
            || self.room.get().is_some_and(|to| !self.settled.get() || self.place.peek() != to)
    }

    fn settle(&mut self, _: Duration) -> bool {
        self.go([1.0; 3])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_raises_that_many_and_the_middle_one_never_alone() {
        for n in 0..=5 {
            let pose = Pose::of(Gesture::Count(n));
            let up: Vec<_> = (0..5).filter(|f| pose.fold(*f) < 0.5).collect();
            assert_eq!(up.len(), n);
            assert!(!up.contains(&2) || up.contains(&1), "{up:?}");
        }
    }

    #[test]
    fn a_tip_is_in_the_picture_and_the_other_hand_is_its_mirror() {
        let pose = Pose::of(Gesture::Open);
        for f in 0..5 {
            let (here, there) = (pose.tip(f, 300.0, false), pose.tip(f, 300.0, true));
            assert!((0.0..300.0).contains(&here.dx) && (0.0..300.0).contains(&here.dy), "{f}: {here:?}");
            assert!((here.dx + there.dx - 300.0).abs() < 0.01);
        }
        // Thumb on the right of a right hand held up to you, little finger left.
        assert!(pose.tip(0, 300.0, false).dx > pose.tip(4, 300.0, false).dx);
    }

    #[test]
    fn every_gesture_is_inside_its_picture_on_both_hands() {
        for build in [flesh::Build::Woman, flesh::Build::Man] {
            let skin = Skin { build, tone: flesh::TONES[2], henna: true };
            for g in [Gesture::Open, Gesture::Fist, Gesture::Like, Gesture::Dislike, Gesture::Super, Gesture::Peace, Gesture::Love, Gesture::Call, Gesture::Count(3), Gesture::Rock, Gesture::Promise, Gesture::Luck, Gesture::Hold] {
                let picture = flesh::render(Pose::of(g).hand(), 96, false, &skin);
                let on = |x: usize, y: usize| picture[(y * 96 + x) * 4 + 3] > 200;
                let inked = (0..96 * 96).filter(|i| picture[i * 4 + 3] > 200).count();
                assert!((900..5500).contains(&inked), "{g:?}: {inked}");
                assert!(!(0..96).any(|x| on(x, 0)), "{g:?} is cut off at the top");
            }
        }
    }

    #[test]
    fn it_never_waits_for_a_picture_and_once_still_gets_a_sharp_one() {
        let rt = vieww::element::Runtime::new();
        let skin = Skin { build: flesh::Build::Woman, tone: flesh::TONES[2], henna: true };
        flesh::prepare(skin.build);
        let studio = Studio::new(rt.signal(0), true);
        let pose = Pose::of(Gesture::Open);
        assert!(studio.borrow().draw(pose, 700, false, skin).is_none(), "nothing yet, and no waiting for it");
        let mut now = Duration::ZERO;
        let mut sides = Vec::new();
        while studio.borrow().is_animating() {
            std::thread::sleep(Duration::from_millis(5));
            now += Duration::from_millis(16);
            if studio.borrow_mut().tick(now) {
                sides.extend(studio.borrow().draw(pose, 700, false, skin).map(|p| p.width()));
            }
            assert!(now < Duration::from_secs(200), "never came");
        }
        assert_eq!(sides, [Studio::SIDES[1] as u32, 700], "a quick one, then a sharp one");
        // Moving again: what there is stays on the screen until there is more.
        let there = studio.borrow().draw(Pose::of(Gesture::Fist), 700, false, skin).unwrap();
        assert_eq!(there.width(), 700);
        assert!(studio.borrow().is_animating());
    }

    #[test]
    fn it_says_its_piece_goes_back_and_goes_to_sleep() {
        let rt = vieww::element::Runtime::new();
        let shown = rt.signal(Pose::of(Gesture::Count(3)));
        let hand = Hand::new(shown.clone());
        let mut hand = hand.borrow_mut();
        assert!(!hand.is_animating());
        hand.show(Gesture::Like);
        let (mut now, mut liked, mut frames) = (Duration::ZERO, false, 0);
        while hand.is_animating() {
            now = match hand.next_deadline(now) {
                Some(at) => at.max(now + Duration::from_millis(1)),
                None => now + Duration::from_millis(16),
            };
            hand.tick(now);
            frames += 1;
            liked |= shown.peek() == Pose::of(Gesture::Like);
            assert!(frames < 400, "never came to rest");
        }
        assert!(liked);
        assert_eq!(shown.peek(), Pose::of(Gesture::Count(3)));
        assert!(frames < 200, "{frames} frames for a two-second gesture is not sleeping through the hold");
    }
}
