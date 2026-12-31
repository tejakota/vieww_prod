//! The companion — the mark that is U — and the quiet atmosphere every
//! screen floats in.
//!
//! # The companion
//!
//! [`companion`] is U's mark, alive: **the letter, holding an eye**, and two
//! elliptical rings about it. The letter is [`crate::mark`]'s own — the
//! launcher icon's stroke, violet at one stem and mint at the other — so the
//! icon on the phone's home screen, the sign in the top bar, the [`sigil`]
//! in the sheets and this, the creature at the centre of the room, are one
//! drawing at four sizes and cannot disagree. A light runs along the stroke,
//! the two stem ends twinkle, the eye blinks. The rings rotate *in place*,
//! about the mark's exact centre and about nothing else: an ellipse tumbling
//! about its own centre while its rider dot revolves is the whole of their
//! motion.
//!
//! `Reveal` is the splash's choreography — the eye scales in, the letter
//! grows out from under it, both ways round the bowl and up the stems, the
//! atmosphere (rings, aura, float) fades in last — and `Reveal::complete()`
//! is the steady state home keeps for the rest of the app's life.
//!
//! # One additive layer for all the light
//!
//! Every glow — the aura, the pulse halos, the luminous strokes — goes into
//! a single `BlendMode::Plus` layer. That is the pricing rule from
//! `Sketchbook::layer`'s own documentation: a blurred or blended layer costs
//! one offscreen buffer *per layer*, and the expensive version of this file
//! is the one that wraps each glow separately. Group early, blend once.
//!
//! # The atmosphere
//!
//! [`atmosphere`] is the background the reference screens share: a wide
//! ambient bloom where the companion sits, one mint wash low in a corner,
//! a few hand-set filaments bowing in from the frame's edges, and a handful
//! of twinkling sparks. Everything is a *function of the clock* — nothing
//! accumulates, nothing steps — so any frame is reproducible from `time`
//! alone, and the screenshot tool can photograph a frame without having
//! lived through the ones before it.

use std::f32::consts::{PI, TAU};

use vieww_foundation::{
    Color, Dash, Gradient, Offset, Path, Size, Sketchbook, StrokeStyle, Transform,
};
use vieww_widget::prelude::{PaintWith, Painter, Painting, Positioned, Stack, StackFit};
use vieww_widget::WidgetNode;

use crate::palette::{AXON, SYNAPSE};

// ---------------------------------------------------------------------------
// The companion: the mark that is U.
// ---------------------------------------------------------------------------

/// The eye's own colours — the one place the palette serves specific tints
/// rather than roles, because an iris is not a button.
const SCLERA: Color = Color::rgb(18, 26, 43);
const RIM: Color = Color::rgb(185, 165, 255);
const IRIS_RIM: Color = Color::rgb(85, 221, 204);
const IRIS_DEEP: Color = Color::rgb(39, 108, 136);
const PUPIL: Color = Color::rgb(7, 17, 31);
/// One point, in a drawing's own units.
type Pt = (f32, f32);

/// How assembled the companion is — the splash's whole choreography, handed
/// to the painter as numbers rather than replayed through it.
#[derive(Clone, Copy, Debug)]
pub struct Reveal {
    /// The eye's scale-in, `0..1`.
    pub eye: f32,
    /// How far the letter has grown, `0..1`, as six stages the splash runs
    /// one after another: the letter is as grown as their mean, from the
    /// foot of the bowl under the eye, both ways round and up the stems.
    pub strands: [f32; 6],
    /// The atmosphere — rings, aura pulse, sparks, the float — fading in,
    /// `0..1`.
    pub atmosphere: f32,
}

impl Reveal {
    /// The steady state: everything grown, everything lit. What home keeps
    /// for the rest of the app's life, and what the settings portrait and
    /// the splash both resolve to.
    #[must_use]
    pub const fn complete() -> Self {
        Self {
            eye: 1.0,
            strands: [1.0; 6],
            atmosphere: 1.0,
        }
    }
}

/// Rotate a point about the origin by `phi` radians (screen convention:
/// positive turns clockwise on screen).
fn turned(p: Offset, phi: f32) -> Offset {
    let (sin, cos) = phi.sin_cos();
    Offset::new(p.dx * cos - p.dy * sin, p.dx * sin + p.dy * cos)
}

/// An ellipse centred on `c`, tilted by `tiltr` radians, as a path of four
/// Bézier arcs — the canvas approximation, exact enough at these sizes.
fn tilted_ellipse(c: Offset, rx: f32, ry: f32, tiltr: f32) -> Path {
    const K: f32 = 0.552_284_7;
    let at = |x: f32, y: f32| c + turned(Offset::new(x, y), tiltr);
    let mut path = Path::new();
    path.move_to(at(rx, 0.0));
    path.cubic_to(at(rx, -K * ry), at(K * rx, -ry), at(0.0, -ry));
    path.cubic_to(at(-K * rx, -ry), at(-rx, -K * ry), at(-rx, 0.0));
    path.cubic_to(at(-rx, K * ry), at(-K * rx, ry), at(0.0, ry));
    path.cubic_to(at(K * rx, ry), at(rx, K * ry), at(rx, 0.0));
    path
}

/// A flat (untilted) ellipse — the splash's landing rings.
#[must_use]
pub fn flat_ellipse(c: Offset, rx: f32, ry: f32) -> Path {
    tilted_ellipse(c, rx, ry, 0.0)
}

/// The eye's blink: `1` open, dipping toward `0` for a moment once every
/// `period` seconds. A sine dip rather than a snap, because an eyelid that
/// closes in one frame reads as a flicker.
fn blink(time: f32, period: f32) -> f32 {
    let x = (time / period).fract();
    if (0.88..0.95).contains(&x) {
        let u = (x - 0.88) / 0.07;
        1.0 - 0.94 * (u * PI).sin().min(1.0)
    } else {
        1.0
    }
}

/// A slow twinkle for the sparks: `0..1`, each dot on its own phase.
fn twinkle(time: f32, period: f32, phase: f32) -> f32 {
    0.5 + 0.5 * (time * TAU / period + phase).sin()
}

/// The companion: the organism that is U, at whatever `size` box it is given.
///
/// `reveal` is the splash's staging ([`Reveal::complete`] for the steady
/// state); `burst` is the training afterglow — the letter flares and the
/// aura brightens when a choice lands; `calm` is the app's own reduced-motion
/// switch, dimming the additive light to a third and stilling the travelling
/// sparks.
///
/// **The rings only rotate.** Each is drawn centred on the mark's exact
/// centre and turned about that centre and nothing else, so an ellipse tumbles
/// in place while its rider dot revolves — no offset drift, no wobble.
#[must_use]
pub fn companion(
    size: f32,
    time: f32,
    burst: f32,
    calm: f32,
    reveal: Reveal,
    pixel: f32,
) -> Painting {
    Painting::sized(
        Size::square(size),
        PaintWith::new(move |book, s| {
            paint_companion(book, s, time, burst, calm, reveal, pixel);
        }),
    )
}

/// `v`, to the nearest whole device pixel when the screen's pixel is known
/// (`pixel`, in the painter's own units; zero when it is not).
///
/// Everything here that drifts — the float, the lean of a landing choice —
/// drifts by whole pixels. A shape that has moved by a third of a pixel is,
/// to the GPU path, a new shape: its coverage is drawn again and sent again,
/// every frame, for a difference nobody can see. One that has moved by a
/// whole pixel is the same shape somewhere else, and costs nothing.
fn snapped(v: f32, pixel: f32) -> f32 {
    if pixel > 0.0 {
        (v / pixel).round() * pixel
    } else {
        v
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn paint_companion(
    book: &mut Sketchbook,
    s: Size,
    time: f32,
    burst: f32,
    calm: f32,
    reveal: Reveal,
    pixel: f32,
) {
    let r = s.width * 0.5;
    let c = Offset::new(s.width / 2.0, s.height / 2.0);
    let dim = if calm > 0.5 { 0.34 } else { 1.0 };
    let breathe = (time * TAU / 4.4).sin();
    // The float belongs to the organism, not the rings: the eye and its
    // letter ride it, the rings stay put.
    let bob = snapped(
        (time * TAU / 5.8).sin() * 0.047 * r * reveal.atmosphere,
        pixel,
    );
    // A choice landing: the organism leans out a sixteenth, and settles.
    let flare = 1.0 + burst * 0.06;
    // The letter, with its eye on the mark's exact centre: the bowl is
    // 0.46 of the radius, which leaves the eye clear water all round.
    #[allow(clippy::cast_precision_loss)]
    let grown = reveal.strands.iter().sum::<f32>() / reveal.strands.len() as f32;
    let letter = crate::mark::Letter::about(c, 0.46 * r / crate::mark::BOWL_RADIUS, grown);

    // ---- the rings: they stand, and their dots travel them -----------------
    //
    // The ellipses used to turn — once in 26 seconds, and in 34 — carrying a
    // dot each. An ellipse at a new angle is a new shape, so the two largest
    // outlines on the screen were drawn from nothing sixty times a second to
    // move by a fifth of a degree: three quarters of what this screen cost
    // the GPU path to plan. Now each ellipse is drawn once and its dot goes
    // round it, at the pace the ellipse used to turn: the same slow orbit,
    // from two circles the shader draws for nothing.

    if reveal.atmosphere > 0.01 {
        let a = reveal.atmosphere * dim;
        let (rx, ry, tilt) = (0.84 * r, 0.327 * r, (-26.0_f32).to_radians());
        book.stroke(
            tilted_ellipse(c, rx, ry, tilt),
            RIM.with_alpha((97.0 * a) as u8),
            0.008 * r,
        );
        let at = 0.32 + time * TAU / 26.0;
        let dot = c + turned(Offset::new(rx * at.cos(), ry * at.sin()), tilt);
        let twinkle = 0.8 + 0.2 * (time * TAU / 3.0).sin();
        book.circle(dot, 0.021 * r, RIM.with_alpha((215.0 * a * twinkle) as u8));

        // Ring B: mint, dashed, its dot going the other way and slower.
        let (rx, ry, tilt) = (0.627 * r, 0.867 * r, 33.0_f32.to_radians());
        let mut dashed = StrokeStyle::rounded();
        dashed.dash = Some(Dash {
            pattern: vec![0.02 * r, 0.06 * r],
            offset: 0.0,
        });
        book.stroke_styled(
            tilted_ellipse(c, rx, ry, tilt),
            SYNAPSE.with_alpha((64.0 * a) as u8),
            0.007 * r,
            dashed,
        );
        let at = 4.08 - time * TAU / 34.0;
        let dot = c + turned(Offset::new(rx * at.cos(), ry * at.sin()), tilt);
        let twinkle = 0.8 + 0.2 * (time * TAU / 3.7).sin();
        book.circle(
            dot,
            0.019 * r,
            SYNAPSE.with_alpha((200.0 * a * twinkle) as u8),
        );
    }

    // ---- all the light ---------------------------------------------------
    //
    // Drawn straight onto the room, not into an additive layer of its own:
    // over a ground this dark the two differ by a level or two, and the
    // layer was a second full pass over the companion's box every frame —
    // a fifth of the frame on the CPU path, a render pass on the GPU's. The
    // blooms keep one radius and breathe by their strength alone, so their
    // coverage is drawn once.
    {
        let light = &mut *book;
        // The aura: a breathing violet bloom, the eye's own halo arriving
        // with the eye and the wider atmosphere behind it.
        let halo = (0.5 + 0.5 * reveal.eye) * (0.30 + 0.05 * breathe + burst * 0.45);
        light.circle(
            c,
            0.67 * r,
            Gradient::radial_fill().with_stops(&[
                (0.0, AXON.with_alpha((115.0 * halo * dim) as u8)),
                (0.55, AXON.with_alpha((36.0 * halo * dim) as u8)),
                (1.0, Color::TRANSPARENT),
            ]),
        );
        if reveal.atmosphere > 0.01 {
            light.circle(
                c,
                r,
                Gradient::radial_fill().with_stops(&[
                    (0.0, AXON.with_alpha((38.0 * reveal.atmosphere * dim) as u8)),
                    (
                        0.55,
                        SYNAPSE.with_alpha((14.0 * reveal.atmosphere * dim) as u8),
                    ),
                    (1.0, Color::TRANSPARENT),
                ]),
            );
            // Two pulse rings, expanding out through the rings and fading.
            for k in 0..2 {
                let phase = ((time + 1.8 * k as f32) / 3.6).fract();
                let alpha = (1.0 - phase) * 26.0 * reveal.atmosphere * dim;
                if alpha > 0.5 {
                    light.ring(
                        c,
                        0.62 * r + phase * 0.52 * r,
                        0.008 * r,
                        RIM.with_alpha(alpha as u8),
                    );
                }
            }
        }

        // The organism floats; the light it gives off floats with it.
        light.transformed(Transform::translate(Offset::new(0.0, bob)), |g| {
            let eye_scale = 0.25 + 0.75 * reveal.eye;

            // The core glow behind the eye.
            let core = (0.34 + burst * 0.5) * (0.5 + 0.5 * reveal.eye);
            g.transformed(Transform::scale_around(c, eye_scale, eye_scale), |eye| {
                eye.circle(
                    c,
                    0.32 * r,
                    Gradient::radial_fill().with_stops(&[
                        (
                            0.0,
                            Color::rgb(201, 250, 255).with_alpha((120.0 * core * dim) as u8),
                        ),
                        (0.5, AXON.with_alpha((60.0 * core * dim) as u8)),
                        (1.0, Color::TRANSPARENT),
                    ]),
                );
            });

            // The letter's light, at the flare scale: a soft bloom along
            // the stroke, and one glint running its length.
            g.transformed(Transform::scale_around(c, flare, flare), |g| {
                letter.glow(g, time, dim, calm);
            });
        });
    }

    // ---- the organism itself: the letter and its eye ----------------------

    book.transformed(Transform::translate(Offset::new(0.0, bob)), |g| {
        // The letter, under the eye it holds.
        g.transformed(Transform::scale_around(c, flare, flare), |g| {
            letter.stroke(g, dim);
            letter.tips(g, time, dim);
        });
        let eye_scale = 0.25 + 0.75 * reveal.eye;
        let eye_alpha = (reveal.eye * 1.6).min(1.0);
        g.transformed(Transform::scale_around(c, eye_scale, eye_scale), |eye| {
            // The dark sclera and its lit rim — the one part that does not
            // take part in the blink.
            eye.circle(c, 0.193 * r, SCLERA.with_alpha((255.0 * eye_alpha) as u8));
            eye.ring(
                c,
                0.193 * r,
                0.010 * r,
                RIM.with_alpha((184.0 * eye_alpha) as u8),
            );
            // The eyeball, blinking: squashed about its own centre.
            let lid = blink(time, 5.1);
            eye.transformed(Transform::scale_around(c, 1.0, lid), |ball| {
                ball.circle(
                    c,
                    0.143 * r,
                    Gradient::radial_fill().with_stops(&[
                        (
                            0.0,
                            Color::rgb(255, 255, 255).with_alpha((255.0 * eye_alpha) as u8),
                        ),
                        (
                            0.62,
                            Color::rgb(220, 232, 255).with_alpha((245.0 * eye_alpha) as u8),
                        ),
                        (
                            1.0,
                            Color::rgb(139, 164, 210).with_alpha((235.0 * eye_alpha) as u8),
                        ),
                    ]),
                );
                // The iris: violet into teal, deep water at the rim — a
                // hair off-centre, as the reference draws it.
                let iris_at = c + Offset::new(0.010 * r, 0.007 * r);
                ball.circle(
                    iris_at,
                    0.081 * r,
                    Gradient::radial_fill().with_stops(&[
                        (
                            0.0,
                            Color::rgb(228, 215, 255).with_alpha((255.0 * eye_alpha) as u8),
                        ),
                        (0.35, AXON.with_alpha((250.0 * eye_alpha) as u8)),
                        (0.72, IRIS_RIM.with_alpha((240.0 * eye_alpha) as u8)),
                        (1.0, IRIS_DEEP.with_alpha((230.0 * eye_alpha) as u8)),
                    ]),
                );
                ball.circle(
                    iris_at,
                    0.045 * r,
                    PUPIL.with_alpha((255.0 * eye_alpha) as u8),
                );
                // The catchlights.
                ball.circle(
                    c + Offset::new(-0.034 * r, -0.043 * r),
                    0.026 * r,
                    Color::rgba(255, 255, 255, (244.0 * eye_alpha) as u8),
                );
                ball.circle(
                    c + Offset::new(0.046 * r, 0.046 * r),
                    0.012 * r,
                    Color::rgb(217, 255, 248).with_alpha((200.0 * eye_alpha) as u8),
                );
            });
        });

        // The flare: a ring racing out when a choice is recorded.
        if burst > 0.02 {
            g.ring(
                c,
                0.22 * r + burst * 0.34 * r,
                0.010 * r,
                SYNAPSE.with_alpha(((1.0 - burst) * 190.0) as u8),
            );
        }
    });
}

/// The sigil: the companion's signature, small — the mark in the sheets and
/// on the lock. The same letter and eye as [`crate::mark::mark`], leaning
/// out a little when a choice lands.
#[must_use]
pub fn sigil(size: f32, time: f32, burst: f32) -> Painting {
    Painting::sized(
        Size::square(size),
        PaintWith::new(move |book, s| {
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let lift = 1.0 + burst * 0.15;
            book.transformed(Transform::scale_around(c, lift, lift), |g| {
                crate::mark::paint(g, s, time);
            });
        }),
    )
}

// ---------------------------------------------------------------------------
// The atmosphere: the quiet room every screen floats in.
// ---------------------------------------------------------------------------

/// The home screen's background life, at the reference's own coordinates:
/// a wide elliptical ambient bloom where the companion sits, a mint wash low
/// in the corner, eight filament strokes bowing in from the frame, and four
/// twinkling sparks. `intensity` is how present it is — the splash fades it
/// in, calm dims it — and at `1.0` every alpha is the reference's own.
#[must_use]
pub fn atmosphere(time: f32, intensity: f32) -> WidgetNode {
    room(time, intensity, &HOME_SPARKS, |book, s, intensity| {
        paint_room(book, s, intensity);
    })
}

/// A room: its washes and filaments, which do not move, and its sparks,
/// which twinkle.
///
/// The two are separate drawings because they change at different rates. As
/// one, a spark's twinkle redrew the blooms behind it — half the screen, in
/// gradients — on every frame. Apart, the room is drawn when its strength
/// changes and never otherwise, and a twinkle redraws a spark.
fn room(
    time: f32,
    intensity: f32,
    sparks: &'static [(Pt, f32, f32)],
    paint: fn(&mut Sketchbook, Size, f32),
) -> WidgetNode {
    // In steps of a 255th: finer is no different on the glass.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let level = (intensity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut stack = Stack::new()
        .fit(StackFit::Expand)
        .push(Positioned::fill().child(Painting::new(Room { level, paint })));
    if level > 1 {
        for &((x, y), radius, phase) in sparks {
            let t = twinkle(time, 3.0 + phase * 0.4, phase);
            stack = stack.push(
                Positioned::new()
                    .left(x - SPARK_BOX / 2.0)
                    .top(y - SPARK_BOX / 2.0)
                    .child(Painting::sized(
                        Size::square(SPARK_BOX),
                        PaintWith::new(move |book, s| {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            book.circle(
                                Offset::new(s.width / 2.0, s.height / 2.0),
                                radius * (0.7 + 0.35 * t),
                                Color::rgb(143, 123, 228)
                                    .with_alpha(((26.0 + 66.0 * t) * intensity) as u8),
                            );
                        }),
                    )),
            );
        }
    }
    stack.into()
}

/// The box a spark is drawn in: its widest radius, with room.
const SPARK_BOX: f32 = 8.0;

/// The home room's four sparks: where, how large, and the phase of each
/// one's slow twinkle.
const HOME_SPARKS: [(Pt, f32, f32); 4] = [
    ((48.0, 230.0), 2.0, 0.0),
    ((365.0, 264.0), 2.2, 1.4),
    ((72.0, 700.0), 1.8, 2.2),
    ((348.0, 740.0), 2.0, 0.7),
];

/// The part of a room that stands still.
struct Room {
    level: u8,
    paint: fn(&mut Sketchbook, Size, f32),
}

impl std::fmt::Debug for Room {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Room").field("level", &self.level).finish()
    }
}

impl Painter for Room {
    fn paint(&self, book: &mut Sketchbook, size: Size) {
        (self.paint)(book, size, f32::from(self.level) / 255.0);
    }

    fn should_repaint(&self, previous: &dyn Painter) -> bool {
        previous.as_any().downcast_ref::<Self>().is_none_or(|was| {
            was.level != self.level || !std::ptr::fn_addr_eq(was.paint, self.paint)
        })
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// The settings screen's background: one elliptical bloom over the form's
/// shoulder and the two filaments the reference gives it, at the reference's
/// authored opacities. Painted in the 420 × 1040 space the form scrolls in.
#[must_use]
pub fn studio(time: f32, intensity: f32) -> WidgetNode {
    room(time, intensity, &[], |book, s, intensity| {
        paint_studio(book, s, intensity);
    })
}

/// One bowing filament, from `a` to `b` through its two controls.
fn filament(book: &mut Sketchbook, a: Pt, c1: Pt, c2: Pt, b: Pt, color: Color, width: f32) {
    let mut path = Path::new();
    path.move_to(Offset::new(a.0, a.1));
    path.cubic_to(
        Offset::new(c1.0, c1.1),
        Offset::new(c2.0, c2.1),
        Offset::new(b.0, b.1),
    );
    book.stroke(path, color, width);
}

/// An elliptical radial bloom centred on `c`: the gradient circle `rx`, drawn
/// through a vertical scale so it lands as `rx × ry`. The reference's own
/// radial gradients are object-bounding-box, which is exactly this.
fn bloom(book: &mut Sketchbook, c: Pt, rx: f32, ry: f32, center: Color, mid: Color) {
    book.transformed(
        Transform::scale_around(Offset::new(c.0, c.1), 1.0, ry / rx),
        |g| {
            g.circle(
                Offset::new(c.0, c.1),
                rx,
                Gradient::radial_fill().with_stops(&[
                    (0.0, center),
                    (0.55, mid),
                    (1.0, Color::TRANSPARENT),
                ]),
            );
        },
    );
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn paint_room(book: &mut Sketchbook, s: Size, intensity: f32) {
    if intensity <= 0.005 {
        return;
    }
    let _ = s; // the design box is 420 × 920; coordinates are the reference's own.

    // The wide ambient bloom behind the companion: ellipse (210, 350) at
    // 210 × 245, the reference gradient at the reference's 85% presence.
    bloom(
        book,
        (210.0, 350.0),
        210.0,
        245.0,
        Color::rgb(156, 123, 247).with_alpha((76.0 * intensity) as u8),
        Color::rgb(101, 223, 208).with_alpha((22.0 * intensity) as u8),
    );
    // The mint wash low in the left corner: ellipse (40, 765) at 110 × 165.
    bloom(
        book,
        (40.0, 765.0),
        110.0,
        165.0,
        SYNAPSE.with_alpha((12.0 * intensity) as u8),
        SYNAPSE.with_alpha(((12.0 * 0.45) * intensity) as u8),
    );

    // Eight filament strokes — the reference's four paths, each split at its
    // smooth join so the bow renders as drawn — at the reference's 16%.
    let a = (41.0 * intensity) as u8;
    filament(
        book,
        (-20.0, 230.0),
        (42.0, 207.0),
        (47.0, 153.0),
        (99.0, 138.0),
        AXON.with_alpha(a),
        1.3,
    );
    filament(
        book,
        (99.0, 138.0),
        (151.0, 123.0),
        (164.0, 113.0),
        (185.0, 65.0),
        AXON.with_alpha(a),
        1.3,
    );
    filament(
        book,
        (439.0, 186.0),
        (394.0, 204.0),
        (373.0, 235.0),
        (376.0, 275.0),
        SYNAPSE.with_alpha(a),
        1.3,
    );
    filament(
        book,
        (376.0, 275.0),
        (379.0, 315.0),
        (364.0, 329.0),
        (344.0, 348.0),
        SYNAPSE.with_alpha(a),
        1.3,
    );
    let low = (35.0 * intensity) as u8;
    filament(
        book,
        (-16.0, 735.0),
        (32.0, 710.0),
        (58.0, 723.0),
        (89.0, 759.0),
        AXON.with_alpha(low),
        1.1,
    );
    filament(
        book,
        (89.0, 759.0),
        (120.0, 795.0),
        (141.0, 799.0),
        (181.0, 801.0),
        AXON.with_alpha(low),
        1.1,
    );
    filament(
        book,
        (438.0, 694.0),
        (401.0, 672.0),
        (368.0, 693.0),
        (342.0, 725.0),
        SYNAPSE.with_alpha(low),
        1.1,
    );
    filament(
        book,
        (342.0, 725.0),
        (316.0, 757.0),
        (294.0, 759.0),
        (262.0, 764.0),
        SYNAPSE.with_alpha(low),
        1.1,
    );
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn paint_studio(book: &mut Sketchbook, s: Size, intensity: f32) {
    if intensity <= 0.005 {
        return;
    }
    let _ = s; // the design box is 420 × 1040; coordinates are the reference's own.

    // The studio: one bloom over the form's shoulder — ellipse (330, 155) at
    // 150 × 165, the reference gradient at the reference's 55% presence —
    // and the two filaments, at the reference's 12%.
    bloom(
        book,
        (330.0, 155.0),
        150.0,
        165.0,
        Color::rgb(156, 123, 247).with_alpha((49.0 * intensity) as u8),
        Color::rgb(101, 223, 208).with_alpha((14.0 * intensity) as u8),
    );
    let a = (31.0 * intensity) as u8;
    filament(
        book,
        (-30.0, 190.0),
        (22.0, 165.0),
        (42.0, 184.0),
        (68.0, 213.0),
        AXON.with_alpha(a),
        1.2,
    );
    filament(
        book,
        (68.0, 213.0),
        (94.0, 242.0),
        (111.0, 246.0),
        (138.0, 238.0),
        AXON.with_alpha(a),
        1.2,
    );
    filament(
        book,
        (433.0, 408.0),
        (389.0, 383.0),
        (360.0, 401.0),
        (339.0, 431.0),
        SYNAPSE.with_alpha(a),
        1.2,
    );
    filament(
        book,
        (339.0, 431.0),
        (318.0, 461.0),
        (300.0, 470.0),
        (266.0, 472.0),
        SYNAPSE.with_alpha(a),
        1.2,
    );
}
