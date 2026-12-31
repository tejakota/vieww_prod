//! Home — the screen the app opens on.
//!
//! The screen is the persona's room, and everything in it answers one of two
//! questions: *who lives here* — the companion at the centre, the greeting,
//! the caption — and *what do I do* — the one primary action, **New
//! decision**, the three shortcuts the plan's §2.2 names (history, saved
//! decisions, settings), the last thing U noted, and the little nudge that
//! offers a question when one is due. The question itself is not on this
//! screen: it arrives as the ask sheet, pushed by the recent strip or the
//! nudge.
//!
//! # The layout answers the screen
//!
//! The [`crate::stage`] hands this screen a canvas 420 points wide and as
//! tall as the phone is, and the [`Plan`] places the room in it: the mark and
//! the greeting hang from the top, the strip and the nudge stand on the
//! bottom, and the companion — with its caption, the action and the three
//! shortcuts under it — takes what is left between them, growing to 276
//! across when there is room and giving ground when there is not. A short
//! phone sees a smaller companion; it never sees smaller words.
//!
//! The words are set at sizes that read on the glass: nothing on this screen
//! is under 10.5 points, and nothing a thumb is meant to press is under 44.
//!
//! # The opening
//!
//! The app opens on a splash that is this same screen assembling: the eye
//! appears, the letter grows out from under it, the atmosphere arrives, the
//! wordmark rises under it — and then the wordmark hands its place over to
//! the home content while **the companion never moves**. That is the whole
//! trick of the handoff: splash and home are one layout, the icon is painted
//! by the same painter at the same size in the same slot, so what changes
//! around it is everything except the thing you were looking at. A tap
//! anywhere while it plays finishes it at once.
//!
//! # The way out
//!
//! Settings opens from the ALIVE chip at the top right — the pulse is
//! tappable, because the one thing a status that glows invites is a look
//! inside — and from a right-to-left swipe anywhere on the screen, because a
//! gesture that opens a drawer from its edge is how a phone says "there is
//! more over here".

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;

use vieww::prelude::*;
use vieww_foundation::{Axis, Color, FontWeight, Offset, Path, Rect, Size, TextStyle, Transform};
use vieww_widget::prelude::{PaintWith, Painting};

use crate::neurons::{self, Reveal};
use crate::palette::{self, AXON, CHIP_DOT, CHIP_EDGE, EDGE, INK, INK_GREET, MUTED, SYNAPSE};
use crate::stage;
use crate::{
    ask, ask_route, history_route, settings_route, take, workspace_route, AppState, Shared,
};

// ---- the opening's timeline, in seconds since the app opened --------------

/// The eye scales in.
const EYE_AT: f32 = 0.12;
const EYE_DUR: f32 = 0.62;
/// The strands grow, one after another, out of the eye.
const STRAND_AT: f32 = 0.80;
const STRAND_STEP: f32 = 0.08;
const STRAND_DUR: f32 = 0.62;
/// The rings, the aura and the float arrive.
const ATMOS_AT: f32 = 1.70;
const ATMOS_DUR: f32 = 0.55;
/// The wordmark, the tagline, the footer and its dots.
const WORD_AT: f32 = 2.05;
const WORD_DUR: f32 = 0.45;
const TAG_AT: f32 = 2.35;
const TAG_DUR: f32 = 0.40;
const FOOT_AT: f32 = 2.65;
const FOOT_DUR: f32 = 0.40;
/// The splash's text leaves; the home content arrives.
const EXIT_AT: f32 = 3.35;
const EXIT_DUR: f32 = 0.40;
const HOME_AT: f32 = 3.60;
const HOME_DUR: f32 = 0.55;
const HOME_STEP: f32 = 0.07;
/// The last moment a tap still counts as skipping the opening.
const SKIP_END: f32 = EXIT_AT;

/// Where a glyph's baseline sits below its line box's top, as a fraction of
/// the font size: Inter's own ascent, which the framework top-aligns the
/// line box against. Measured against the rasterizer rather than assumed —
/// placing a box is only placing a baseline if this number is true.
const ASCENT: f32 = 0.969;

/// A left-aligned text box top for a baseline at `baseline`.
fn top_of(baseline: f32, size: f32) -> f32 {
    baseline - ASCENT * size
}

#[derive(Debug)]
pub struct HomeScreen {
    pub state: AppState,
    pub shared: Shared,
}

#[widget]
impl HomeScreen {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn build(&self, ctx: &BuildContext) -> impl Into<WidgetNode> {
        let state = self.state.clone();
        let t = state.time.get();
        let burst = state.burst.get();
        let calm = state.calm.get();
        let intro = Intro::at(t, state.skip_at.get());

        let answers = state.answers.get();
        let noted = state.noted.get();
        let nudge_up = state.nudge.get();

        // The room's ambient life arrives with the splash's atmosphere stage
        // and stays; calm keeps a third of it.
        let amb = if calm { 0.3 } else { 1.0 } * intro.amb;

        // -- the tail: the last decision in memory, else the last thing
        // noted, and the nudge ------------------------------------------
        // Reading the count subscribes this build to the engine's memory,
        // so the strip is honest the moment a decision lands — and reading
        // the words through the engine, not a signal, keeps exactly one
        // copy of them in the app: the store's own.
        let decision = if state.decisions.get() > 0 {
            state.latest_decision_words()
        } else {
            None
        };
        let strip = decision
            .map(|words| (words, true))
            .or_else(|| noted.map(|answer| (answer.to_owned(), false)));

        let plan = Plan::of(stage::canvas(ctx).height, strip.is_some(), nudge_up);

        // The atmosphere is drawn around the companion, so it goes where
        // the companion goes.
        let mut screen = Stack::new().fit(StackFit::Expand).push(
            Positioned::fill().child(
                Transformed::translate(Offset::new(0.0, plan.companion_centre() - 373.0))
                    .child(neurons::atmosphere(t, amb)),
            ),
        );

        // -- the room ----------------------------------------------------
        screen = screen
            .push(arrive(
                intro.blocks[0],
                -12.0,
                top_bar(&self.shared, ctx, t),
            ))
            .push(place(24.0, top_of(DAYPART_BASE, 13.0)).child(arrive(
                intro.blocks[1],
                -8.0,
                daypart_text(),
            )))
            .push(place(24.0, top_of(NAME_BASE, 36.0)).child(arrive(
                intro.blocks[1],
                -8.0,
                name_text(&state, t),
            )))
            .push(
                place(25.0, top_of(READY_BASE, 15.0)).child(arrive(
                    intro.blocks[1],
                    -8.0,
                    Text::new("Ready when you are.")
                        .size(15.0)
                        .color(MUTED)
                        .into(),
                )),
            )
            // The companion — the mark the splash assembles, in the slot it
            // never leaves. It leans with the phone, eight points at full
            // tilt: the one thing in the room that knows which way the hand
            // is holding it.
            .push(
                place((stage::WIDTH - plan.companion) / 2.0, plan.companion_top).child(
                    vieww_ui_kit::sense::Lean::new(
                        &state.tilt,
                        8.0,
                        neurons::companion(
                            plan.companion,
                            t,
                            burst,
                            if calm { 1.0 } else { 0.0 },
                            intro.reveal,
                            stage::pixel(ctx),
                        ),
                    ),
                ),
            )
            .push(below_slot(&intro, &plan, t))
            .push(arrive(
                intro.blocks[3],
                14.0,
                action(&self.shared, ctx, &plan, t),
            ))
            .push(arrive(
                intro.blocks[4],
                16.0,
                shortcuts(&self.shared, ctx, &plan),
            ));

        if let (Some((words, to_workspace)), Some(top)) = (strip, plan.strip_top) {
            screen = screen.push(place(24.0, top).child(arrive(
                intro.blocks[4],
                10.0,
                recent(&self.shared, ctx, &words, to_workspace),
            )));
        }
        if let Some(top) = plan.nudge_top {
            screen = screen.push(place(24.0, top).child(arrive(
                intro.blocks[4],
                10.0,
                nudge(&state, &self.shared, ctx, answers),
            )));
        }

        // While the opening plays, a tap anywhere finishes it: the layer sits
        // above the content, so the tap cannot fall through to a control that
        // is not there yet.
        if intro.splashing {
            let state_for_skip = state.clone();
            screen = screen.push(
                Positioned::fill().child(
                    GestureDetector::new()
                        .on_tap(move |_tap| {
                            let now = state_for_skip.time.peek();
                            state_for_skip.skip_at.set(now.min(SKIP_END));
                        })
                        .child(SizedBox::expand()),
                ),
            );
        }

        // The way out: a swipe from right to left opens settings — a fling,
        // or a firm pull. Anything gentler was a scroll that went sideways,
        // and home has nothing to scroll.
        let travel = Rc::new(Cell::new(0.0_f32));
        let travel_start = travel.clone();
        let travel_update = travel.clone();
        let shared_for_swipe = self.shared.clone();
        WidgetNode::new(
            GestureDetector::new()
                .drag_axis(Axis::Horizontal)
                .on_drag_start(move |_details| travel_start.set(0.0))
                .on_drag_update(move |details| {
                    travel_update.set(travel_update.get() + details.delta.dx);
                })
                .on_drag_end(move |details| {
                    let state = take(&shared_for_swipe);
                    let now = state.time.peek();
                    let opened = now >= EXIT_AT + EXIT_DUR || now >= state.skip_at.peek() + 0.35;
                    if opened && (travel.get() <= -48.0 || details.velocity.dx <= -420.0) {
                        state.nav.push(settings_route(shared_for_swipe.clone()));
                    }
                })
                .child(stage::screen(ctx, screen)),
        )
    }
}

/// A `Positioned` at the reference's own coordinates.
fn place(left: f32, top: f32) -> Positioned {
    Positioned::new().left(left).top(top)
}

// ---- where things go --------------------------------------------------------

/// The greeting's three baselines, measured from the canvas's top.
const DAYPART_BASE: f32 = 106.0;
const NAME_BASE: f32 = 146.0;
const READY_BASE: f32 = 170.0;
/// Where the greeting ends and the companion's room begins.
const GREETING_END: f32 = 178.0;

/// The companion at its fullest, and the smallest it is asked to be.
const COMPANION_MAX: f32 = 276.0;
const COMPANION_MIN: f32 = 196.0;
/// What hangs under the companion, measured from its bottom edge: the
/// caption's baseline, the action's top, the shortcuts' top, their labels'
/// baseline, and where the whole group ends.
const CAPTION_BELOW: f32 = 26.0;
const ACTION_BELOW: f32 = 42.0;
const SHORTCUTS_BELOW: f32 = 122.0;
const LABELS_BELOW: f32 = 196.0;
const GROUP_BELOW: f32 = 202.0;

/// The action's pill, the shortcut's disc, the strip and the nudge.
const ACTION_SIZE: Size = Size::new(280.0, 58.0);
const SHORTCUT: f32 = 52.0;
const STRIP_HEIGHT: f32 = 58.0;
const NUDGE_HEIGHT: f32 = 44.0;
/// The room's floor: what stays clear under the last block.
const FLOOR: f32 = 16.0;

/// Where home's blocks sit in a canvas of a given height.
///
/// The top hangs, the bottom stands, and the companion's group takes the
/// room between — so the same screen is right on a short phone and a tall
/// one, with the strip up or down, without anything being drawn smaller
/// than it reads.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    /// The companion's box: its top edge and its side.
    companion_top: f32,
    companion: f32,
    /// The strip's top edge, when there is something to pick back up.
    strip_top: Option<f32>,
    /// The nudge's top edge, when a question is on offer.
    nudge_top: Option<f32>,
}

impl Plan {
    fn of(height: f32, strip: bool, nudge: bool) -> Self {
        let mut floor = height - FLOOR;
        let nudge_top = nudge.then(|| {
            floor -= NUDGE_HEIGHT;
            let top = floor;
            floor -= 10.0;
            top
        });
        let strip_top = strip.then(|| {
            floor -= STRIP_HEIGHT;
            let top = floor;
            floor -= 10.0;
            top
        });
        // What the companion's group may have, with air under it.
        let room = floor - 4.0 - GREETING_END;
        let companion = (room - GROUP_BELOW).clamp(COMPANION_MIN, COMPANION_MAX);
        // Spare room goes mostly below: the companion belongs to the
        // greeting above it, not to the middle of an empty screen.
        let spare = (room - GROUP_BELOW - companion).max(0.0);
        Self {
            companion_top: GREETING_END + spare * 0.4,
            companion,
            strip_top,
            nudge_top,
        }
    }

    /// The companion's bottom edge — what its caption, the action and the
    /// shortcuts hang from, and the splash's wordmark with them.
    fn under(&self) -> f32 {
        self.companion_top + self.companion
    }

    fn companion_centre(&self) -> f32 {
        self.companion_top + self.companion / 2.0
    }
}

// ---- the opening, as numbers ----------------------------------------------

/// Where in the opening this frame is. Everything is a pure function of
/// `(t, skip_at)`, so any frame of it is reproducible from the clock alone.
#[derive(Debug)]
struct Intro {
    /// The companion's assembly.
    reveal: Reveal,
    /// The splash text's departure, `0..1`.
    exit: f32,
    /// The wordmark, tagline and footer alphas — already including the exit.
    word: f32,
    tagline: f32,
    footer: f32,
    /// The home blocks, staggered: bar, greeting, caption, action, tail.
    blocks: [f32; 5],
    /// The background atmosphere's presence — it arrives with the splash's
    /// atmosphere stage, and a skip fades it in from the moment of the tap.
    amb: f32,
    /// Still in the opening: the skip layer is up.
    splashing: bool,
}

/// A clamp-to-zero ramp.
fn ramp(t: f32, at: f32, dur: f32) -> f32 {
    ((t - at) / dur).clamp(0.0, 1.0)
}

/// The ease of things that arrive: quick, then settling.
fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x).powi(3)
}

impl Intro {
    #[allow(clippy::cast_precision_loss)]
    fn at(t: f32, skip_at: f32) -> Self {
        let skipped = t >= skip_at;
        let (reveal, exit, word, tagline, footer, blocks, amb) = if skipped {
            // A skip resolves the assembly at once and fades the room in
            // over a third of a second from the moment of the tap.
            let fade = ease_out(ramp(t, skip_at, 0.30));
            (Reveal::complete(), 1.0, 0.0, 0.0, 0.0, [fade; 5], fade)
        } else {
            let eye = ease_out(ramp(t, EYE_AT, EYE_DUR));
            let mut strands = [0.0_f32; 6];
            for (i, grown) in strands.iter_mut().enumerate() {
                let at = STRAND_AT + i as f32 * STRAND_STEP;
                *grown = ramp(t, at, STRAND_DUR);
            }
            let exit = ramp(t, EXIT_AT, EXIT_DUR);
            let blocks = [
                ease_out(ramp(t, HOME_AT, HOME_DUR)),
                ease_out(ramp(t, HOME_AT + HOME_STEP, HOME_DUR)),
                ease_out(ramp(t, HOME_AT + 2.0 * HOME_STEP, HOME_DUR)),
                ease_out(ramp(t, HOME_AT + 3.0 * HOME_STEP, HOME_DUR)),
                ease_out(ramp(t, HOME_AT + 4.0 * HOME_STEP, HOME_DUR)),
            ];
            let atmosphere = ramp(t, ATMOS_AT, ATMOS_DUR);
            (
                Reveal {
                    eye,
                    strands,
                    atmosphere,
                },
                exit,
                ramp(t, WORD_AT, WORD_DUR) * (1.0 - exit),
                ramp(t, TAG_AT, TAG_DUR) * (1.0 - exit),
                ramp(t, FOOT_AT, FOOT_DUR) * (1.0 - exit),
                blocks,
                atmosphere,
            )
        };
        Self {
            reveal,
            exit,
            word,
            tagline,
            footer,
            blocks,
            amb,
            splashing: !skipped && t < SKIP_END,
        }
    }
}

/// One block of the room arriving: fading in, and rising from `rise` pixels
/// below where it lives. The movement is paint-time — the flight costs no
/// layout.
fn arrive(alpha: f32, rise: f32, child: WidgetNode) -> WidgetNode {
    Opacity::new(alpha)
        .child(
            Transformed::new(Transform::translate(Offset::new(0.0, rise * (1.0 - alpha))))
                .child(child),
        )
        .into()
}

// ---- the room --------------------------------------------------------------

/// The mark's signature, the name it stands beside, and the ALIVE chip —
/// the room's one exit besides the swipe. All at the reference's own marks:
/// the sigil's eye at (37, 44), the wordmark's baseline at y = 51, the chip
/// at (320, 36).
fn top_bar(shared: &Shared, ctx: &BuildContext, t: f32) -> WidgetNode {
    let shared_for_chip = shared.clone();
    let chip = Pressable::themed(ctx, move |press| {
        Container::new()
            .decoration(
                BoxDecoration::new()
                    .color(Color::rgba(20, 35, 56, 255))
                    .radius(18.0)
                    .border(Border::new(
                        CHIP_EDGE.with_alpha((71.0 + press * 120.0) as u8),
                        1.0,
                    )),
            )
            .height(36.0)
            .padding(EdgeInsets::symmetric(15.0, 0.0))
            .child(
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Center)
                    .spacing(8.0)
                    .children(children![
                        alive_dot(t),
                        Text::new("ALIVE").style(
                            TextStyle::new(12.0)
                                .weight(FontWeight::Medium)
                                .letter_spacing(0.6)
                                .color(Color::rgb(156, 233, 220)),
                        ),
                    ]),
            )
            .into()
    })
    .on_tap(move || {
        let state = take(&shared_for_chip);
        state.nav.push(settings_route(shared_for_chip.clone()));
    });

    Positioned::fill()
        .child(
            Stack::new()
                .fit(StackFit::Expand)
                // The mark is the letter, so no second "U" is set beside it:
                // the sign, and under the name it stands for, what it is.
                .push(place(10.0, 10.0).child(crate::mark::mark(58.0, t)))
                .push(
                    place(72.0, top_of(43.5, 11.5)).child(
                        Text::new("PERSONA").style(
                            TextStyle::new(11.5)
                                .weight(FontWeight::Medium)
                                .letter_spacing(2.2)
                                .color(Color::rgb(150, 163, 188)),
                        ),
                    ),
                )
                .push(Positioned::new().right(24.0).top(21.0).child(chip)),
        )
        .into()
}

/// The chip's pulse: a small synapse dot, slowly twinkling — the reference's
/// own (334, 51) r = 3.
fn alive_dot(t: f32) -> Painting {
    Painting::sized(
        Size::square(9.0),
        PaintWith::new(move |book, s| {
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let twinkle = 0.5 + 0.5 * (t * TAU / 3.0).sin();
            book.circle(
                c,
                2.1 + twinkle * 0.6,
                CHIP_DOT.with_alpha((150.0 + 90.0 * twinkle) as u8),
            );
        }),
    )
}

/// The greeting's first line — the part of the day, in caps.
fn daypart_text() -> WidgetNode {
    Text::new(daypart())
        .style(
            TextStyle::new(13.0)
                .weight(FontWeight::Medium)
                .letter_spacing(1.9)
                .color(Color::rgb(141, 155, 177)),
        )
        .into()
}

/// The name, and the spark that rides its last letter — a row, so the
/// spark follows the name however long the name is.
fn name_text(state: &AppState, t: f32) -> WidgetNode {
    Flex::row()
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .spacing(3.0)
        .children(children![
            Text::new(state.display_name()).style(
                TextStyle::new(36.0)
                    .weight(FontWeight::Bold)
                    .letter_spacing(-1.4)
                    .color(INK_GREET),
            ),
            Padding::new(EdgeInsets::only(0.0, 9.0, 0.0, 0.0)).child(name_spark(t)),
        ])
        .into()
}

/// The small spark that rides the name — a charm, not a status.
fn name_spark(t: f32) -> Painting {
    Painting::sized(
        Size::square(8.0),
        PaintWith::new(move |book, s| {
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let twinkle = 0.5 + 0.5 * (t * TAU / 3.0 + 0.9).sin();
            book.circle(
                c,
                1.9 + twinkle * 0.7,
                AXON.with_alpha((90.0 + 140.0 * twinkle) as u8),
            );
        }),
    )
}

/// The part of the day for the greeting.
///
/// UTC + 5:30: the prototype greets in the one timezone its one user is in,
/// the same compromise the day counter already owns — `std` can produce the
/// instant but not the zone, and the store that replaces the log owns time
/// properly. In London this greets five and a half hours early; it greets
/// honestly.
fn daypart() -> &'static str {
    let hours = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(12.0, |since| since.as_secs_f32() / 3600.0);
    let local = (hours + 5.5).rem_euclid(24.0);
    if local < 5.0 {
        "GOOD NIGHT"
    } else if local < 12.0 {
        "GOOD MORNING"
    } else if local < 17.0 {
        "GOOD AFTERNOON"
    } else if local < 22.0 {
        "GOOD EVENING"
    } else {
        "GOOD NIGHT"
    }
}

/// The slot under the companion: the splash's wordmark lives here until the
/// room arrives, then the caption does — a crossfade between two absolutely
/// placed stacks, so nothing around either ever shifts.
///
/// The caption is the reference's own — `YOUR U` at y = 525, its line at
/// y = 544, both centred on the mark. The splash's text is the opening's own:
/// the landing rings the mark settles onto, the wordmark, its subtitle, the
/// tagline, the loader and the privacy line.
fn below_slot(intro: &Intro, plan: &Plan, t: f32) -> WidgetNode {
    let under = plan.under();
    Positioned::fill()
        .child(
            Stack::new()
                .fit(StackFit::Expand)
                .push(
                    Positioned::fill().child(
                        Opacity::new(1.0 - intro.exit).child(
                            Stack::new()
                                .fit(StackFit::Expand)
                                .push(place(130.0, under - 16.0).child(
                                    Opacity::new(intro.word).child(
                                        Align::new(Alignment::CENTER).child(landing_rings()),
                                    ),
                                ))
                                .push(
                                    place(0.0, top_of(under + 25.0, 40.0)).width(420.0).child(
                                        Opacity::new(intro.word).child(
                                            Text::new("U")
                                                .style(
                                                    TextStyle::new(40.0)
                                                        .weight(FontWeight::Bold)
                                                        .letter_spacing(-2.5)
                                                        .color(Color::rgb(241, 239, 255)),
                                                )
                                                .align(TextAlign::Center),
                                        ),
                                    ),
                                )
                                .push(
                                    place(0.0, top_of(under + 45.0, 11.0)).width(420.0).child(
                                        Opacity::new(intro.word).child(
                                            Text::new("PERSONA COMPANION")
                                                .style(
                                                    TextStyle::new(11.0)
                                                        .weight(FontWeight::Medium)
                                                        .letter_spacing(2.6)
                                                        .color(Color::rgb(155, 139, 220)),
                                                )
                                                .align(TextAlign::Center),
                                        ),
                                    ),
                                )
                                .push(
                                    place(0.0, top_of(under + 70.0, 14.0)).width(420.0).child(
                                        Opacity::new(intro.tagline).child(
                                            Text::new("A little more you, every day.")
                                                .size(14.0)
                                                .color(MUTED)
                                                .align(TextAlign::Center),
                                        ),
                                    ),
                                )
                                .push(place(187.0, under + 86.0).child(
                                    Opacity::new(intro.footer).child(
                                        Align::new(Alignment::CENTER).child(loading_dots(t)),
                                    ),
                                ))
                                .push(
                                    place(0.0, top_of(under + 122.0, 10.5)).width(420.0).child(
                                        Opacity::new(intro.footer).child(
                                            Text::new("PRIVATE BY DESIGN")
                                                .style(
                                                    TextStyle::new(10.5)
                                                        .weight(FontWeight::Medium)
                                                        .letter_spacing(2.0)
                                                        .color(Color::rgb(110, 125, 150)),
                                                )
                                                .align(TextAlign::Center),
                                        ),
                                    ),
                                ),
                        ),
                    ),
                )
                .push(
                    Positioned::fill().child(
                        Opacity::new(intro.blocks[2]).child(
                            Stack::new().fit(StackFit::Expand).push(
                                place(0.0, top_of(under + CAPTION_BELOW, 13.5))
                                    .width(420.0)
                                    .child(
                                        Text::new("A little more you, every day")
                                            .style(
                                                TextStyle::new(13.5)
                                                    .letter_spacing(0.3)
                                                    .color(Color::rgb(150, 163, 188)),
                                            )
                                            .align(TextAlign::Center),
                                    ),
                            ),
                        ),
                    ),
                ),
        )
        .into()
}

/// The splash's landing rings: two flat ellipses the icon settles onto, the
/// reference's own closing chord.
fn landing_rings() -> Painting {
    Painting::sized(
        Size::new(160.0, 20.0),
        PaintWith::new(move |book, s| {
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            book.stroke(
                neurons::flat_ellipse(c, 70.0, 8.0),
                AXON.with_alpha(64),
                1.1,
            );
            book.stroke(
                neurons::flat_ellipse(c, 48.0, 5.0),
                SYNAPSE.with_alpha(56),
                1.0,
            );
        }),
    )
}

/// The splash's three dots, breathing in sequence.
#[allow(clippy::cast_precision_loss)]
fn loading_dots(time: f32) -> Painting {
    Painting::sized(
        Size::new(46.0, 10.0),
        PaintWith::new(move |book, s| {
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let colors = [AXON, palette::mix(AXON, SYNAPSE, 0.5), SYNAPSE];
            for (i, color) in colors.iter().enumerate() {
                let breathe = (time * TAU / 1.7 + i as f32 * 0.8).sin();
                let (radius, alpha) = (2.6 + breathe * 0.7, 130.0 + breathe * 90.0);
                book.circle(
                    Offset::new(c.dx + (i as f32 - 1.0) * 16.0, c.dy),
                    (radius).max(1.0),
                    color.with_alpha(alpha.clamp(40.0, 235.0) as u8),
                );
            }
        }),
    )
}

/// The one primary action: bring U a decision. A pill the width of a
/// thumb's reach, with the words on it — the action says what it does in
/// the place it is pressed, at a size that reads. It opens the workspace,
/// the room a decision is brought into; the asking is a different door,
/// kept for the strip and the nudge below.
fn action(shared: &Shared, ctx: &BuildContext, plan: &Plan, t: f32) -> WidgetNode {
    let shared_for_work = shared.clone();
    // The pill breathes: its rim brightens and dims, once every four
    // seconds — alive, and nothing a layout has to answer.
    let breath = 0.5 + 0.5 * (t * TAU / 4.0).sin();
    let button = Pressable::themed(ctx, move |press| {
        let sink = 1.0 - press * 0.03;
        Transformed::new(Transform::scale_around(
            Offset::new(ACTION_SIZE.width / 2.0, ACTION_SIZE.height / 2.0),
            sink,
            sink,
        ))
        .child(
            Container::new()
                .decoration(
                    BoxDecoration::new()
                        .gradient(palette::action_gradient())
                        .radius(ACTION_SIZE.height / 2.0)
                        .border(Border::new(
                            Color::rgb(214, 202, 255)
                                .with_alpha((56.0 + 46.0 * breath + press * 90.0) as u8),
                            1.2,
                        ))
                        .shadow(Shadow::new(
                            Color::rgba(0, 0, 0, 122),
                            Offset::new(0.0, 6.0),
                            9.0,
                        )),
                )
                .size(ACTION_SIZE.width, ACTION_SIZE.height)
                .alignment(Alignment::CENTER)
                .child(
                    Flex::row()
                        .main_axis_size(MainAxisSize::Min)
                        .cross_axis_alignment(CrossAxisAlignment::Center)
                        .spacing(12.0)
                        .children(children![
                            plus_glyph(9.0, 2.6, Color::rgb(255, 255, 255)),
                            Text::new("New decision").style(
                                TextStyle::new(18.0)
                                    .weight(FontWeight::Bold)
                                    .letter_spacing(-0.2)
                                    .color(Color::rgb(255, 255, 255)),
                            ),
                        ]),
                ),
        )
        .into()
    })
    .on_tap(move || {
        let state = take(&shared_for_work);
        state.nav.push(workspace_route(shared_for_work.clone()));
    });

    Positioned::fill()
        .child(
            Stack::new().fit(StackFit::Expand).push(
                place(
                    (stage::WIDTH - ACTION_SIZE.width) / 2.0,
                    plan.under() + ACTION_BELOW,
                )
                .child(button),
            ),
        )
        .into()
}

/// A plus, as the reference draws both of its own: two round-capped strokes
/// `arm` long, `width` thick, crossing at the centre of a box that holds
/// them. The action's is nine and 2.6; the nudge's is six and 1.5.
fn plus_glyph(arm: f32, width: f32, color: Color) -> Painting {
    let span = arm * 2.0 + width + 2.0;
    Painting::sized(
        Size::square(span),
        PaintWith::new(move |book, s| {
            use vieww_foundation::StrokeStyle;
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let mut path = Path::new();
            path.move_to(Offset::new(c.dx, c.dy - arm));
            path.line_to(Offset::new(c.dx, c.dy + arm));
            path.move_to(Offset::new(c.dx - arm, c.dy));
            path.line_to(Offset::new(c.dx + arm, c.dy));
            book.stroke_styled(path, color, width, StrokeStyle::rounded());
        }),
    )
}

/// The three ways out of the room: a row of discs, each with its name
/// under it in words a glance can read. History opens the full list; Saved
/// opens the decisions the person marked kept; Settings is the studio the
/// ALIVE chip also opens.
fn shortcuts(shared: &Shared, ctx: &BuildContext, plan: &Plan) -> WidgetNode {
    let top = plan.under();
    Positioned::fill()
        .child(Stack::new().fit(StackFit::Expand).children(children![
            shortcut(
                shared,
                ctx,
                (98.0, top),
                "History",
                AXON,
                Glyph::History,
                false
            ),
            shortcut(
                shared,
                ctx,
                (210.0, top),
                "Saved",
                SYNAPSE,
                Glyph::Saved,
                true
            ),
            shortcut(
                shared,
                ctx,
                (322.0, top),
                "Settings",
                Color::rgb(240, 199, 127),
                Glyph::Settings,
                false,
            ),
        ]))
        .into()
}

/// One shortcut: its disc centred on `at.0`, hanging [`SHORTCUTS_BELOW`]
/// under the companion at `at.1`, and its name under the disc. The name is
/// part of the button — a thumb that lands on the word opens the same door.
fn shortcut(
    shared: &Shared,
    ctx: &BuildContext,
    at: (f32, f32),
    label: &'static str,
    tint: Color,
    glyph: Glyph,
    to_saved: bool,
) -> WidgetNode {
    let (x, under) = at;
    let shared_for_pick = shared.clone();
    let pressable = Pressable::themed(ctx, move |press| {
        Flex::column()
            .cross_axis_alignment(CrossAxisAlignment::Center)
            .children(children![
                Container::new()
                    .decoration(
                        BoxDecoration::new()
                            .color(Color::rgba(21, 31, 49, (235.0 + press * 20.0) as u8))
                            .radius(SHORTCUT / 2.0)
                            .border(Border::new(
                                tint.with_alpha((64.0 + press * 120.0) as u8),
                                1.0,
                            )),
                    )
                    .size(SHORTCUT, SHORTCUT)
                    .alignment(Alignment::CENTER)
                    .child(glyph.paint(tint)),
                SizedBox::height(LABELS_BELOW - SHORTCUTS_BELOW - SHORTCUT - ASCENT * 12.5),
                SizedBox::width(100.0).child(
                    Text::new(label)
                        .style(
                            TextStyle::new(12.5)
                                .weight(FontWeight::Medium)
                                .letter_spacing(0.2)
                                .color(palette::mix(Color::rgb(176, 188, 208), INK, press)),
                        )
                        .align(TextAlign::Center),
                ),
            ])
            .into()
    })
    .on_tap(move || {
        let state = take(&shared_for_pick);
        match (to_saved, glyph) {
            (true, Glyph::Saved) => state.nav.push(history_route(shared_for_pick.clone(), true)),
            (false, Glyph::History) => state
                .nav
                .push(history_route(shared_for_pick.clone(), false)),
            _ => state.nav.push(settings_route(shared_for_pick.clone())),
        }
    });

    place(x - 50.0, under + SHORTCUTS_BELOW)
        .child(pressable)
        .into()
}

/// A shortcut's glyph, drawn rather than stocked — the same stroke language
/// as the reference's own paths, at their own measures.
#[derive(Debug, Clone, Copy)]
enum Glyph {
    History,
    Saved,
    Settings,
}

impl Glyph {
    fn paint(self, color: Color) -> Painting {
        Painting::sized(
            Size::square(32.0),
            PaintWith::new(move |book, s| {
                use vieww_foundation::StrokeStyle;
                let c = Offset::new(s.width / 2.0, s.height / 2.0);
                let style = StrokeStyle::rounded();
                match self {
                    Glyph::History => {
                        // A clock: the ring, and the two hands at ten past.
                        book.ring(c, 10.0, 1.65, color);
                        let mut hands = Path::new();
                        hands.move_to(Offset::new(c.dx, c.dy - 7.0));
                        hands.line_to(Offset::new(c.dx, c.dy));
                        hands.line_to(Offset::new(c.dx + 6.0, c.dy + 1.0));
                        book.stroke_styled(hands, color, 1.65, style.clone());
                    }
                    Glyph::Saved => {
                        // A bookmark: the loop and the fold, one path.
                        let mut path = Path::new();
                        path.move_to(Offset::new(c.dx - 4.5, c.dy + 10.0));
                        path.line_to(Offset::new(c.dx - 4.5, c.dy - 8.0));
                        path.line_to(Offset::new(c.dx + 4.5, c.dy - 8.0));
                        path.line_to(Offset::new(c.dx + 4.5, c.dy + 10.0));
                        path.line_to(Offset::new(c.dx, c.dy + 4.0));
                        path.close();
                        book.stroke_styled(path, color, 1.65, style.clone());
                    }
                    Glyph::Settings => {
                        // A gear: the ring, the hub, and the eight teeth.
                        book.ring(c, 7.0, 1.65, color);
                        book.ring(c, 2.5, 1.3, color);
                        for step in 0..8 {
                            let angle = step as f32 * std::f32::consts::TAU / 8.0;
                            let (sin, cos) = angle.sin_cos();
                            book.line(
                                Offset::new(c.dx + cos * 9.5, c.dy + sin * 9.5),
                                Offset::new(c.dx + cos * 12.5, c.dy + sin * 12.5),
                                color,
                                1.5,
                            );
                        }
                    }
                }
            }),
        )
    }
}

/// The last thing worth picking back up — the latest decision's own
/// words when the memory holds one, else the last thing U noted — and the
/// way back into it. One card, two lines: what it is, over the words
/// themselves, cut with an ellipsis where the card ends — the rest is in
/// the record, not gone.
fn recent(shared: &Shared, ctx: &BuildContext, words: &str, to_workspace: bool) -> WidgetNode {
    let shown = words.to_owned();
    let shared_for_open = shared.clone();
    let card = Pressable::themed(ctx, move |press| {
        Container::new()
            .decoration(
                BoxDecoration::new()
                    .color(Color::rgba(17, 27, 45, (228.0 + press * 27.0) as u8))
                    .radius(17.0)
                    .border(Border::new(
                        EDGE.with_alpha((19.0 + press * 110.0) as u8),
                        1.0,
                    )),
            )
            .height(STRIP_HEIGHT)
            .width(372.0)
            .padding(EdgeInsets::symmetric(13.0, 0.0))
            .child(
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Center)
                    .children(children![
                        Container::new()
                            .decoration(
                                BoxDecoration::new()
                                    .color(Color::rgb(48, 38, 74))
                                    .radius(16.0),
                            )
                            .size(32.0, 32.0)
                            .alignment(Alignment::CENTER)
                            .child(strip_briefcase()),
                        SizedBox::width(12.0),
                        Flexible::expanded(1).child(
                            Flex::column()
                                .main_axis_size(MainAxisSize::Min)
                                .cross_axis_alignment(CrossAxisAlignment::Start)
                                .spacing(3.0)
                                .children(children![
                                    Text::new("PICK UP WHERE YOU LEFT OFF").style(
                                        TextStyle::new(10.5)
                                            .weight(FontWeight::Bold)
                                            .letter_spacing(1.3)
                                            .color(Color::rgb(131, 146, 170)),
                                    ),
                                    Text::new(shown.clone())
                                        .style(
                                            TextStyle::new(14.5)
                                                .weight(FontWeight::Medium)
                                                .color(Color::rgb(226, 232, 244)),
                                        )
                                        .max_lines(1)
                                        .overflow(vieww_text::TextOverflow::Ellipsis),
                                ]),
                        ),
                        SizedBox::width(8.0),
                        Icon::new(icons::chevron_right()).size(20.0).color(MUTED),
                    ]),
            )
            .into()
    })
    .on_tap(move || {
        let state = take(&shared_for_open);
        // A decision's way back is the room it was brought to; the
        // asking's is the sheet it was asked in.
        if to_workspace {
            state.nav.push(workspace_route(shared_for_open.clone()));
        } else {
            state.nav.push(ask_route(shared_for_open.clone()));
        }
    });

    card.into()
}

/// The strip's briefcase: a 14 × 9 case, a stubby handle, a four-point
/// clasp.
fn strip_briefcase() -> Painting {
    Painting::sized(
        Size::square(26.0),
        PaintWith::new(move |book, s| {
            use vieww_foundation::StrokeStyle;
            let c = Offset::new(s.width / 2.0, s.height / 2.0);
            let color = Color::rgb(185, 167, 250);
            let style = StrokeStyle::rounded();
            // The case sits two below the circle's centre, as drawn.
            book.stroke_rrect(
                Rect::new(c.dx - 7.0, c.dy - 2.0, c.dx + 7.0, c.dy + 7.0),
                2.0,
                color,
                1.3,
            );
            let mut handle = Path::new();
            handle.move_to(Offset::new(c.dx - 4.0, c.dy - 2.0));
            handle.line_to(Offset::new(c.dx - 4.0, c.dy - 5.0));
            handle.line_to(Offset::new(c.dx + 4.0, c.dy - 5.0));
            handle.line_to(Offset::new(c.dx + 4.0, c.dy - 2.0));
            book.stroke_styled(handle, color, 1.3, style.clone());
            let mut clasp = Path::new();
            clasp.move_to(Offset::new(c.dx - 2.0, c.dy + 2.0));
            clasp.line_to(Offset::new(c.dx + 2.0, c.dy + 2.0));
            book.stroke_styled(clasp, color, 1.3, style.clone());
        }),
    )
}

/// The nudge: U's offer of a question, dismissible for this session — a bar
/// a thumb can hit, with a close button that is one too. What it says is
/// where the two of you stand — the sketch and its progress, or the portrait
/// it has become.
fn nudge(state: &AppState, shared: &Shared, ctx: &BuildContext, answers: u32) -> WidgetNode {
    let text = if answers == 0 {
        "A first sketch — twelve questions".to_owned()
    } else if answers < ask::SKETCH {
        format!("The sketch is {answers} of {}", ask::SKETCH)
    } else if !state.seen_sketch.get() {
        "Twelve answers — the portrait begins".to_owned()
    } else {
        "A little question?".to_owned()
    };

    let state_for_later = state.clone();
    let later = Pressable::themed(ctx, move |press| {
        Text::new("LATER")
            .style(
                TextStyle::new(12.0)
                    .weight(FontWeight::Medium)
                    .letter_spacing(0.6)
                    .color(palette::mix(Color::rgb(147, 137, 176), INK, press)),
            )
            .into()
    })
    .on_tap(move || state_for_later.dismiss_nudge());

    let state_for_close = state.clone();
    let close = Pressable::themed(ctx, move |press| {
        Container::new()
            .decoration(
                BoxDecoration::new()
                    .color(Color::rgba(41, 35, 61, (220.0 + press * 35.0) as u8))
                    .radius(14.0),
            )
            .size(28.0, 28.0)
            .alignment(Alignment::CENTER)
            .child(
                Icon::new(icons::close())
                    .size(12.0)
                    .color(Color::rgb(184, 175, 202)),
            )
            .into()
    })
    .on_tap(move || state_for_close.dismiss_nudge());

    let shared_for_ask = shared.clone();
    Pressable::themed(ctx, move |press| {
        Container::new()
            .decoration(
                BoxDecoration::new()
                    .color(Color::rgba(23, 22, 42, (226.0 + press * 29.0) as u8))
                    .radius(15.0)
                    .border(Border::new(AXON.with_alpha(56), 1.0)),
            )
            .height(NUDGE_HEIGHT)
            .width(372.0)
            .padding(EdgeInsets::symmetric(8.0, 0.0))
            .child(
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Center)
                    .children(children![
                        Container::new()
                            .decoration(
                                BoxDecoration::new()
                                    .color(Color::rgb(48, 36, 73))
                                    .radius(12.0),
                            )
                            .size(24.0, 24.0)
                            .alignment(Alignment::CENTER)
                            .child(plus_glyph(6.0, 1.5, Color::rgb(187, 168, 255))),
                        SizedBox::width(10.0),
                        Flexible::expanded(1).child(
                            Text::new(text.clone())
                                .size(13.5)
                                .color(Color::rgb(214, 208, 232))
                                .max_lines(1)
                                .overflow(vieww_text::TextOverflow::Ellipsis),
                        ),
                        SizedBox::width(8.0),
                        later.clone(),
                        SizedBox::width(12.0),
                        close.clone(),
                    ]),
            )
            .into()
    })
    .on_tap(move || {
        let state = take(&shared_for_ask);
        state.nav.push(ask_route(shared_for_ask.clone()));
    })
    .into()
}
