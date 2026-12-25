//! The frame around the pages: splash, top bar, the stage (the row of
//! pages, the overview, the engine layer), the status bar, and overlays
//! (Settings, gestures help, the toast).

use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use vieww::foundation::{KeyEvent, ScrollEvent};
use vieww::prelude::*;
use vieww::render::FrameDriver;
use vieww::DragDetails;

use super::kit::*;
use super::logo::{self, Mark};
use super::session::Tone;
use super::theme::{Mode, Pal};
use super::thread::tone_color;
use super::{engine, home, settings, EngineView, Toast, Ui};

/// How far apart the pages sit in the overview (at full size).
const OVERVIEW_GAP: f32 = 120.0;

pub fn register(driver: &mut FrameDriver) {
    driver.register::<Keys, RenderKeys>(|w| RenderKeys {
        handle: Rc::clone(&w.handle),
    });
}

pub fn root(ui: &Ui) -> WidgetNode {
    let handle: Rc<dyn Fn(&KeyEvent) -> bool> = {
        let ui = ui.clone();
        Rc::new(move |e: &KeyEvent| ui.handle_key(e))
    };
    let app = app(ui);
    let ui2 = ui.clone();
    let body: WidgetNode = LayoutBuilder::new(move |c: Constraints| {
        ui2.size.set(Size::new(c.max_width, c.max_height));
        let (ui3, app) = (ui2.clone(), app.clone());
        Live::new("root", move || frame(&ui3, &app)).into()
    })
    .into();
    Keys {
        handle,
        child: body,
    }
    .into()
}

/// The watermark's side: the mark, large, behind everything.
fn watermark_side(size: Size) -> f32 {
    (size.width.min(size.height) * 1.25).min(1500.0)
}

fn frame(ui: &Ui, app: &WidgetNode) -> WidgetNode {
    let p = ui.pal();
    let size = ui.size.get();
    let side = watermark_side(size);
    let ground = layer(Container::new().color(p.ground));
    if ui.splash.get() {
        let app = app.clone();
        let skip = ui.clone();
        // A tap or click anywhere skips the opening too (WR-01).
        return GestureDetector::new()
            .on_tap(move |_| skip.splash.set(false))
            .child(
                Animated::new(1.0)
                    .from(0.0)
                    .duration(Duration::from_millis(ui.splash_len()))
                    .curve(Curve::Linear)
                    .build(move |t| splash_frame(&p, side, t, &app)),
            )
            .into();
    }
    let mark = Mark {
        color: p.accent.with_alpha(p.watermark),
        progress: 1.0,
        soft: 1.0,
    };
    // A repaint boundary: the blurred mark is recorded once and reused, so
    // nothing animating above it pays for the blur again.
    let watermark = RepaintBoundary::new().child(Center::new().child(mark.widget(side)));
    stack(vec![ground, layer(watermark), layer(app.clone())])
}

/// The opening, as a function of time `t` (0..1 over 3.2 s):
///
/// ```text
///  0.00-0.34  the W draws itself
///  0.34-0.60  "wright" fades in and out beneath it
///  0.58-1.00  the W grows to the watermark's size, softens and pales,
///             the veil lifts, and the app rises in front of it
/// ```
fn splash_frame(p: &Pal, side: f32, t: f32, app: &WidgetNode) -> WidgetNode {
    let draw = ease(phase(t, 0.02, 0.34));
    let word = phase(t, 0.34, 0.44) * (1.0 - phase(t, 0.54, 0.60));
    let z = ease(phase(t, 0.58, 1.0));
    let alpha = mix(255.0, p.watermark as f32, z) as u8;
    let mark = Mark {
        color: p.accent.with_alpha(alpha),
        progress: draw,
        soft: z,
    };
    stack(vec![
        layer(Container::new().color(p.ground)),
        layer(fade(phase(t, 0.72, 1.0), app.clone())),
        layer(fade(1.0 - z, Container::new().color(p.ground))),
        layer(Center::new().child(mark.widget(mix(112.0, side, z)))),
        layer(
            Center::new().child(shift(
                0.0,
                92.0,
                fade(
                    word,
                    Text::new("wright")
                        .size(24.0)
                        .color(p.ink)
                        .weight(FontWeight::Bold),
                ),
            )),
        ),
    ])
}

fn app(ui: &Ui) -> WidgetNode {
    let column: WidgetNode = Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(vec![
            top_bar(ui),
            stop_banner(ui),
            grow(stage(ui)),
            status_bar(ui),
        ])
        .into();
    let overlays: WidgetNode = {
        let ui = ui.clone();
        Live::new("overlays", move || overlays(&ui)).into()
    };
    stack(vec![layer(column), layer(overlays)])
}

// ── top bar ──────────────────────────────────────────────────────

/// The window width from which the top bar's toggles have room for their names
/// (and "12 live") beside the dots.
const NAMED_TOGGLES: f32 = 900.0;

/// How wide each session dot's place in the bar is: 24 points, the least a
/// finger can pick one of a row by, giving way only when there are more
/// sessions than the bar has room for.
fn dot_cell(room: f32, dots: usize) -> f32 {
    (room / dots.max(1) as f32).clamp(13.0, 24.0)
}

/// The bar under the window's title bar: the page title, the session dots,
/// the view toggles. The dots own the bar's exact middle — the title and the
/// toggles sit on symmetric flanks either side of them, so the pager reads
/// from the window's centre line. The brand is not on the bar — the name and
/// the mark live on the title bar itself, one strip up (the window's icon and
/// title text, beside the minimise and close buttons), and a second "wright"
/// directly under that read as a stutter. `pub(crate)` for the test that
/// holds this bar to it.
pub(crate) fn top_bar(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("top-bar", move || {
        let p = ui.pal();
        let sessions = ui.sessions.get();
        let page = ui.page.get();
        let title = match page {
            0 => "Home".to_string(),
            n if n <= sessions.len() => sessions[n - 1].title(),
            _ => "New session".to_string(),
        };
        // Narrow, the two named toggles are their icons (still named to a
        // screen reader), which is what leaves the dots a finger's width.
        let width = ui.size.get().width;
        let named = width >= NAMED_TOGGLES;
        let flank = if named { 360.0 } else { 170.0 };
        let cell = dot_cell(width - 2.0 * (space::L + flank), sessions.len() + 2);
        let dots: Vec<WidgetNode> = (0..sessions.len() + 2)
            .map(|i| {
                let go = ui.clone();
                let on = i == page;
                let fresh = i == sessions.len() + 1;
                let dot = Container::new()
                    .width(if on { 20.0 } else { 7.0 })
                    .height(7.0)
                    .radius(3.5)
                    .color(if on {
                        p.accent
                    } else if fresh {
                        Color::rgba(0, 0, 0, 0)
                    } else {
                        p.line_strong
                    })
                    .border(Border::new(
                        if fresh && !on {
                            p.line_strong
                        } else {
                            Color::rgba(0, 0, 0, 0)
                        },
                        1.5,
                    ));
                let label = if i == 0 {
                    "Home page".to_string()
                } else if fresh {
                    "New session".to_string()
                } else {
                    format!("Session {}: {}", i, sessions[i - 1].title())
                };
                Semantics::new()
                    .label(label)
                    .child(tap(
                        Container::new()
                            .padding(EdgeInsets::symmetric((cell - 7.0) / 2.0, 10.0))
                            .child(dot),
                        move || {
                            go.set_overview(false);
                            go.go(i);
                        },
                    ))
                    .into()
            })
            .collect();
        let live = ui.current_session().map(|s| s.live_agents()).unwrap_or(0);
        let engine_on = ui.engine.get() != EngineView::Hidden;
        let overview_on = ui.overview.get();
        let (a, b2, c, d) = (ui.clone(), ui.clone(), ui.clone(), ui.clone());
        let toggle =
            move |glyph: Glyph, name: &str, badge: Option<String>, on: bool, act: Rc<dyn Fn()>| {
                if named {
                    tool_button(&p, glyph, name, badge, on, move || act())
                } else {
                    let name = badge.map_or_else(|| name.to_owned(), |b| format!("{name}, {b}"));
                    icon_button(&p, glyph, &name, on, move || act())
                }
            };
        Container::new()
            .padding(EdgeInsets::symmetric(space::L, 10.0))
            .child(row(
                0.0,
                vec![
                    // Equal flanks: whatever the title weighs on the left and
                    // the toggles on the right, the dots keep the middle.
                    grow(SizedBox::width(300.0).child(
                        Align::new(Alignment::CENTER_LEFT).child(line(title, size::BODY, p.ink)),
                    )),
                    row(0.0, dots),
                    // The toggles hug the window's right edge, not the dots:
                    // the row fills its flank and packs from the end, so the
                    // centre belongs to the pager alone.
                    grow(
                        Flex::row()
                            .cross_axis_alignment(CrossAxisAlignment::Center)
                            .spacing(12.0)
                            .main_axis_alignment(MainAxisAlignment::End)
                            .children(vec![
                                toggle(Glyph::Sessions, "All sessions", None, overview_on, {
                                    Rc::new(move || a.set_overview(!a.overview.get()))
                                }),
                                toggle(
                                    Glyph::Engine,
                                    "Engine",
                                    (live > 0).then(|| format!("{live} live")),
                                    engine_on,
                                    Rc::new(move || {
                                        b2.set_engine(if b2.engine.get() == EngineView::Hidden {
                                            EngineView::Open
                                        } else {
                                            EngineView::Hidden
                                        })
                                    }),
                                ),
                                icon_button(&p, Glyph::Gear, "Settings", false, move || {
                                    c.open_settings()
                                }),
                                icon_button(
                                    &p,
                                    Glyph::Help,
                                    "Gestures and shortcuts",
                                    false,
                                    move || d.help.set(!d.help.get()),
                                ),
                            ]),
                    ),
                ],
            ))
            .into()
    })
    .into()
}

/// While the kill switch is pulled, a band across the window says so —
/// whoever pulled it, from wherever — with the one button that lifts it.
fn stop_banner(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("stop-banner", move || {
        let Some(reason) = ui.stopped.get() else {
            return SizedBox::shrink().into();
        };
        let p = ui.pal();
        let go = ui.clone();
        Container::new()
            .color(p.bad.with_alpha(40))
            .border(Border::new(p.bad, 1.0))
            .padding(EdgeInsets::symmetric(space::L, 8.0))
            .child(row(space::M, vec![
                Glyph::Stop.draw(16.0, p.bad),
                b("Everything is stopped", size::BODY, p.ink),
                fill(format!("{reason} · nothing runs, sends or fetches on this computer until you start again"), size::UI, p.muted),
                button(&p, "Start again", Look::Primary, true, move || go.start_again()),
            ]))
            .into()
    })
    .into()
}

// ── status bar ───────────────────────────────────────────────────

fn status_bar(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("status-bar", move || {
        let p = ui.pal();
        let (where_, status, tone, spent) = match ui.current_session() {
            Some(s) => {
                let (st, tone) = s.status();
                (s.title(), st, tone, Some(s.spent_today()))
            }
            None if ui.page.get() == 0 => (
                "Home".into(),
                format!(
                    "{} · {} saved",
                    plural(ui.sessions.get().len(), "session"),
                    ui.saved.get().len()
                ),
                Tone::Quiet,
                None,
            ),
            None => (
                "New session".into(),
                "Describe what should exist".into(),
                Tone::Quiet,
                None,
            ),
        };
        let dot: WidgetNode = {
            let u = ui.clone();
            Live::new("status-dot", move || {
                let p = u.pal();
                let pulse = if tone == Tone::Live {
                    (u.clock.get() * 3.2).sin() * 0.5 + 0.5
                } else {
                    1.0
                };
                Container::new()
                    .width(7.0)
                    .height(7.0)
                    .radius(3.5)
                    .color(tone_color(&p, tone).with_alpha((110.0 + 145.0 * pulse) as u8))
                    .into()
            })
            .into()
        };
        let mode = ui.mode.get();
        let (flip, gear) = (ui.clone(), ui.clone());
        let mut items = vec![Container::new()
            .color(p.accent)
            .padding(EdgeInsets::symmetric(space::M, 0.0))
            .child(Center::new().child(row(
                space::XS,
                vec![
                    Mark::solid(p.on_accent).widget(13.0),
                    b("wright", size::SMALL, p.on_accent),
                ],
            )))
            .into()];
        // Narrow, the bar keeps what nothing else says: the status and the
        // money. Where you are is the top bar's title, and the look and
        // Settings are their pictures.
        let named = ui.size.get().width >= NAMED_TOGGLES;
        if named {
            items.push(line(where_, size::SMALL, p.ink));
        }
        items.push(dot);
        items.push(line(status, size::SMALL, p.muted));
        if let Some(micro) = spent {
            items.push(t(
                format!("${:.4} today", micro as f64 / 1e6),
                size::SMALL,
                p.muted,
            ));
        }
        // Right-hand side: the look, Settings, then — set apart at the
        // far edge, in the alarm colour on hover — the kill switch. It used
        // to sit between the status and the theme toggle at the same
        // weight as both, one slip of the pointer from either.
        let mut right = vec![
            status_button(
                &p,
                Glyph::Theme,
                if mode == Mode::Dark { "Dark" } else { "Light" },
                named,
                false,
                move || flip.set_look(flip.mode.get().flip(), flip.accent.get()),
            ),
            status_button(&p, Glyph::Gear, "Settings", named, false, move || {
                gear.open_settings()
            }),
        ];
        if ui.stopped.get().is_none() {
            let stop = ui.clone();
            right.push(
                Container::new()
                    .width(1.0)
                    .height(14.0)
                    .color(p.line_strong)
                    .into(),
            );
            right.push(status_button(
                &p,
                Glyph::Stop,
                "Stop everything",
                true,
                true,
                move || stop.stop_everything("stopped from the window"),
            ));
        }
        let center =
            |w: WidgetNode| -> WidgetNode { Align::new(Alignment::CENTER_LEFT).child(w).into() };
        let mut children: Vec<WidgetNode> = items.into_iter().map(center).collect();
        // The status takes the slack, so the right group sits at the edge.
        let status_at = children.len() - if spent.is_some() { 2 } else { 1 };
        let status_node = children.remove(status_at);
        children.insert(status_at, grow(status_node));
        children.push(pad(
            EdgeInsets::only(0.0, 0.0, space::XS, 0.0),
            Align::new(Alignment::CENTER_RIGHT).child(row(space::XS, right)),
        ));
        Container::new()
            .height(26.0)
            .color(p.status)
            .border(Border::new(p.line, 1.0))
            .child(
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Stretch)
                    .spacing(space::M)
                    .children(children),
            )
            .into()
    })
    .into()
}

fn status_button(
    p: &Pal,
    glyph: Glyph,
    label: &str,
    named: bool,
    danger: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let p = *p;
    let label = label.to_string();
    let says = label.clone();
    let button: WidgetNode = Pressable::sensed(move |s: Sense| {
        let (fill, ink) = if danger {
            (
                p.status.lerp(p.bad, 0.85 * s.hover),
                p.muted.lerp(p.on_accent, s.hover),
            )
        } else {
            (p.status.lerp(p.surface2, s.hover), p.muted)
        };
        Container::new()
            .color(fill)
            .radius(corner::SMALL)
            // A picture alone is made a finger wide; the bar is not a finger
            // tall, and what is above it may be another layer.
            .padding(EdgeInsets::symmetric(
                if named { space::S } else { 15.0 },
                3.0,
            ))
            .child(row(
                space::XS,
                if named {
                    vec![glyph.draw(12.0, ink), t(label.clone(), size::SMALL, ink)]
                } else {
                    vec![glyph.draw(14.0, ink)]
                },
            ))
            .into()
    })
    .on_tap(on_tap)
    .into();
    if named {
        button
    } else {
        Semantics::new().label(says).child(button).into()
    }
}

// ── the stage ────────────────────────────────────────────────────

fn stage(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    let wheel = ui.clone();
    let (g1, g2, g3) = (ui.clone(), ui.clone(), ui.clone());
    let body: WidgetNode = LayoutBuilder::new(move |c: Constraints| {
        let ui = ui.clone();
        let (w, h) = (c.max_width, c.max_height);
        Live::new("stage", move || {
            let pages = ui.pages();
            let page = ui.page.get() as f32;
            let drag = ui.drag.get();
            let dragging = ui.dragging.get();
            let (seq, vel) = ui.swipe_kick.get();
            let overview = if ui.overview.get() { 1.0 } else { 0.0 };
            let engine_on = if ui.engine.get() == EngineView::Hidden {
                0.0
            } else {
                1.0
            };
            let track: WidgetNode = {
                let ui = ui.clone();
                glide(overview, 520, false, move |o| {
                    let (ui, pages) = (ui.clone(), pages.clone());
                    // A spring, not a curve: it follows the fingers while
                    // they swipe and keeps their speed after.
                    Spring::new(-page * w + drag)
                        .travel()
                        .held(dragging)
                        .kick(seq, vel)
                        .build(move |x| track(&ui, &pages, w, h, o, x))
                        .into()
                })
            };
            // The session is a postcard: the conversation on the front, its
            // engine on the back. E, Space (held) and the Engine button turn
            // it; so does picking it up — hold still, then drag either way.
            let lifted = ui.lifted.get();
            let turn = flip_progress(engine_on, ui.flip_drag.get(), w, lifted);
            let ui2 = ui.clone();
            glide(turn, FLIP_MS, lifted, move |e| {
                let lift = if lifted { LIFT } else { 1.0 };
                postcard(&ui2, track.clone(), w, h, e, lift)
            })
        })
        .into()
    })
    .into();
    GestureDetector::new()
        .on_scroll(move |e: ScrollEvent| wheel.on_wheel(e))
        // Hold still, then drag: pick the card up and turn it over. A press
        // that moves first is a selection, a scroll or a swipe, as before.
        .on_hold_start(move |_| g1.pick_up_card())
        .on_hold_update(move |d: DragDetails| g2.drag_card(d.delta.dx))
        .on_hold_end(move |d: DragDetails| g3.put_down_card(d.velocity.dx))
        .child(body)
        .into()
}

/// How long the card takes to turn over, ms.
pub(crate) const FLIP_MS: u64 = 420;
/// How much smaller a picked-up card is: enough to feel it lift.
pub(crate) const LIFT: f32 = 0.96;
/// The drag, as a share of the window's width, that turns the card a half
/// turn. Past half of that on release, it goes over; short of it, it
/// settles back.
pub(crate) const FLIP_REACH: f32 = 0.6;
/// A release this fast (px/s) turns the card over however far it went.
pub(crate) const FLIP_FLING: f32 = 900.0;

/// How far over the card is: 0 = the conversation, 1 = the engine. At rest
/// that is which side is up; while it is held, the drag carries it toward
/// the other side, either way the hand moves.
pub(crate) fn flip_progress(side: f32, dragged: f32, width: f32, held: bool) -> f32 {
    if !held {
        return side;
    }
    let pulled = (dragged.abs() / (width.max(1.0) * FLIP_REACH)).clamp(0.0, 1.0);
    if side < 0.5 {
        pulled
    } else {
        1.0 - pulled
    }
}

/// The session card at `e` of a half turn. The turn is drawn as a squeeze
/// about the card's centre — wide, to edge-on at the middle, to wide again
/// with the other face up — darkening toward edge-on, the way a card
/// catches less light as it turns. A flat transform, so every control on
/// either face stays exactly where hit testing expects it.
fn postcard(ui: &Ui, front: WidgetNode, w: f32, h: f32, e: f32, lift: f32) -> WidgetNode {
    let p = ui.pal();
    let angle = e * std::f32::consts::PI;
    let squeeze = angle.cos().abs().max(0.02);
    let turning = e > 0.001 && e < 0.999;
    let face: WidgetNode = if e < 0.5 {
        front
    } else {
        Container::new()
            .color(p.ground)
            .child(engine::layer(ui))
            .into()
    };
    let mut card = vec![layer(face)];
    let shade = angle.sin() * 0.35;
    if shade > 0.01 {
        card.push(layer(fade(
            shade,
            WidgetNode::from(Container::new().color(Color::rgba(0, 0, 0, 255))),
        )));
    }
    let card: WidgetNode = if turning || lift < 1.0 {
        // Off its edges, mid-turn, it reads as a card.
        Container::new()
            .border(Border::new(p.line_strong, 1.0))
            .radius(corner::CARD)
            .child(Clip::rounded(corner::CARD).child(stack(card)))
            .into()
    } else {
        stack(card)
    };
    let card: WidgetNode = Transformed::new(Transform::scale_around(
        Offset::new(w / 2.0, h / 2.0),
        squeeze * lift,
        lift,
    ))
    .child(card)
    .into();
    Clip::rect().child(card).into()
}

/// Every page at once, blended between the row (`o == 0`) and the
/// overview (`o == 1`); `x` is the row's offset.
///
/// The overview draws each page as a miniature card rather than shrinking
/// the live page: a vieww scroll view keeps its own layer, and layers do not
/// take a parent's scale yet, so a shrunk page would leave its scrolling
/// part drawn full size. The live row fades out as the cards fly in from it.
fn track(ui: &Ui, pages: &[WidgetNode], w: f32, h: f32, o: f32, x: f32) -> WidgetNode {
    let p = ui.pal();
    let n = pages.len();
    let current = ui.page.get();
    let sessions = ui.sessions.get();
    let mut layers = Vec::new();

    let live = (1.0 - o * 2.5).clamp(0.0, 1.0);
    if live > 0.0 {
        for (i, page) in pages.iter().enumerate() {
            let left = i as f32 * w + x;
            if left > w || left + w < 0.0 {
                continue; // off screen: nothing to draw
            }
            layers.push(at_keyed(
                format!("page-{i}"),
                left,
                0.0,
                w,
                h,
                fade(live, inert(o > 0.01 || i != current, page.clone())),
            ));
        }
    }
    if o <= 0.01 {
        return Stack::new().children(layers).into();
    }

    let total = n as f32 * w + (n as f32 - 1.0) * OVERVIEW_GAP;
    let s = (0.92 * w / total).min(0.30);
    let (tx, ty) = ((w - total * s) / 2.0, (h - h * s) / 2.0 - 30.0);
    for i in 0..n {
        // Each card flies from where its page is in the row to its place.
        let from = (i as f32 * w + x, 0.0, w, h);
        let to = (tx + i as f32 * (w + OVERVIEW_GAP) * s, ty, w * s, h * s);
        let k = ease(o);
        let (left, top, cw, ch) = (
            mix(from.0, to.0, k),
            mix(from.1, to.1, k),
            mix(from.2, to.2, k),
            mix(from.3, to.3, k),
        );
        let on = i == current;
        let card = Container::new()
            .color(p.ground)
            .radius(corner::PANEL)
            .border(Border::new(
                if on { p.accent } else { p.line_strong },
                if on { 2.5 } else { 1.0 },
            ))
            .child(Clip::rounded(corner::PANEL).child(mini(ui, &p, i, k > 0.85)));
        let go = ui.clone();
        // Sized explicitly: a tap target loosens its child's constraints,
        // and a card of only layered children would shrink to nothing.
        layers.push(at_keyed(
            format!("card-{i}"),
            left,
            top,
            cw,
            ch,
            fade(
                o.min(1.0),
                tap(sized(cw, ch, card), move || {
                    go.set_overview(false);
                    go.go(i);
                }),
            ),
        ));
        let title = match i {
            0 => "Home".to_string(),
            k if k <= sessions.len() => sessions[k - 1].title(),
            _ => "New session".to_string(),
        };
        let mut caption = vec![fill(title, size::UI, if on { p.ink } else { p.muted })];
        if i >= 1 && i <= sessions.len() {
            let close = ui.clone();
            caption.push(icon_button(
                &p,
                Glyph::Close,
                "Close into Saved",
                false,
                move || close.close_session(i - 1),
            ));
        }
        layers.push(at_keyed(
            format!("caption-{i}"),
            left,
            top + ch + 8.0,
            cw,
            30.0,
            fade(phase(o, 0.6, 1.0), row(space::S, caption)),
        ));
    }
    let saved = ui.saved.get();
    if !saved.is_empty() {
        let shelf = row(
            space::M,
            vec![
                b("SAVED", size::CAPTION, p.muted),
                home::saved_chips(ui, &saved),
            ],
        );
        layers.push(at_keyed(
            "saved",
            0.0,
            h - 70.0,
            w,
            60.0,
            fade(phase(o, 0.6, 1.0), Center::new().child(shelf)),
        ));
    }
    layers.push(at_keyed(
        "hint",
        0.0,
        18.0,
        w,
        24.0,
        fade(
            phase(o, 0.6, 1.0),
            Center::new().child(t(
                "Click a session to open it · × closes it into Saved · Esc goes back",
                size::SMALL,
                p.muted,
            )),
        ),
    ));
    Stack::new().children(layers).into()
}

/// A page in miniature: what it is and where it stands, at a glance.
fn mini(ui: &Ui, p: &Pal, i: usize, words: bool) -> WidgetNode {
    let sessions = ui.sessions.get();
    let mark = Mark {
        color: p.accent.with_alpha(p.watermark),
        progress: 1.0,
        soft: 0.6,
    };
    if !words {
        // In flight: just the mark, so nothing has to fit a moving box.
        return Center::new().child(mark.widget(150.0)).into();
    }
    let body: WidgetNode = match i {
        0 => column(
            space::S,
            vec![
                b("What should exist?", size::LEAD, p.ink),
                Container::new()
                    .height(26.0)
                    .color(p.surface)
                    .radius(13.0)
                    .border(Border::new(p.line_strong, 1.0))
                    .into(),
                t(
                    format!(
                        "{} · {} saved",
                        plural(sessions.len(), "session"),
                        ui.saved.get().len()
                    ),
                    size::CAPTION,
                    p.muted,
                ),
            ],
        ),
        k if k <= sessions.len() => {
            let s = &sessions[k - 1];
            let (status, tone) = s.status();
            let request = s.plan.get().map(|pl| pl.request).unwrap_or_else(|| {
                s.chat
                    .get()
                    .first()
                    .map(|c| c.1.clone())
                    .unwrap_or_default()
            });
            let share = s.done_share();
            column(
                space::S,
                // No title here: the caption under the card already
                // carries it (with the close button), and saying it twice
                // costs the miniature its most useful line.
                vec![
                    Container::new()
                        .color(p.bubble)
                        .radius(corner::FIELD)
                        .padding(EdgeInsets::symmetric(9.0, 5.0))
                        .child(
                            Text::new(request)
                                .size(size::CAPTION)
                                .color(p.ink)
                                .max_lines(2),
                        )
                        .into(),
                    line(status, size::CAPTION, tone_color(p, tone)),
                    meter_bar(p.surface2, tone_color(p, tone), share, 3.0),
                ],
            )
        }
        _ => column(
            space::S,
            vec![
                Glyph::Plus.draw(22.0, p.muted),
                t("Describe what should exist", size::SMALL, p.muted),
            ],
        ),
    };
    // The mark sits behind the text as a non-layered child, so the card's
    // size comes from its own constraints (a stack of only layered children
    // can be laid out at zero size for a frame, and its text overflows).
    Stack::new()
        .fit(StackFit::Expand)
        .children(vec![
            Center::new().child(mark.widget(150.0)).into(),
            pad(
                EdgeInsets::all(space::L),
                // **Drawn smaller where the card is too short for it.** A
                // miniature is thirty percent of its page, and in the
                // smallest window that is a card 84 points tall for three
                // lines that need 108: the last ran under the card's edge.
                // The words keep the card's width to wrap in and the whole
                // is scaled to the height there is — a miniature is the one
                // place where smaller is right.
                LayoutBuilder::new(move |c: Constraints| {
                    let body = body.clone();
                    if !c.max_width.is_finite() {
                        return Align::new(Alignment::TOP_LEFT).child(body).into();
                    }
                    Align::new(Alignment::TOP_LEFT)
                        .child(Fitted::new().child(SizedBox::width(c.max_width).child(body)))
                        .into()
                }),
            ),
        ])
        .into()
}

// ── overlays ─────────────────────────────────────────────────────

/// A sheet's size in this window: what it wants, or the window less a
/// margin where that is smaller. A window half a laptop screen wide still
/// shows the whole sheet.
pub(crate) fn sheet_size(window: Size, want: Size) -> Size {
    let (side, ends) = if window.width < 720.0 {
        (12.0, 16.0)
    } else {
        (40.0, 50.0)
    };
    Size::new(
        (window.width - 2.0 * side).min(want.width).max(240.0),
        (window.height - 2.0 * ends).min(want.height).max(200.0),
    )
}

/// Everything drawn over the app. Each layer is always here and decides for
/// itself whether it shows: that is what lets a sheet slide out after its
/// `open` has already gone false (`vieww::ui_kit::layer`).
fn overlays(ui: &Ui) -> WidgetNode {
    use vieww::ui_kit::layer::{Pop, Sheet};
    let size = ui.size.get();
    let mut layers: Vec<WidgetNode> = Vec::new();

    // Settings and Help are sheets: they slide up over a dimming scrim,
    // follow a drag downward, and leave when thrown, when the scrim is
    // tapped, or when anything clears their signal (Esc, the close button).
    {
        let (page, close) = (ui.clone(), ui.settings.clone());
        let fit = sheet_size(size, Size::new(1000.0, 720.0));
        layers.push(layer(
            Sheet::new(ui.settings.get(), move || {
                sized(fit.width, fit.height, settings::page(&page))
            })
            .on_close(move || close.set(false))
            .key("settings-sheet"),
        ));
    }
    {
        let (page, close) = (ui.clone(), ui.help.clone());
        let fit = sheet_size(size, Size::new(560.0, 640.0));
        layers.push(layer(
            Sheet::new(ui.help.get(), move || {
                sized(fit.width, fit.height, help(&page, &page.pal()))
            })
            .on_close(move || close.set(false))
            .key("help-sheet"),
        ));
    }

    // Last time ended in a crash: say so once, plainly, with the report a
    // click away. Nothing was sent anywhere. It eases down from the bar and
    // back up when dismissed.
    {
        let report = ui.crashed.get();
        let notice = ui.clone();
        let narrow = size.width < 900.0;
        layers.push(
            Positioned::new()
                .left(0.0)
                .right(0.0)
                .top(56.0)
                .child(
                    Center::new().child(
                        Pop::new(report.is_some(), move || {
                            crash_notice(&notice, report.clone(), narrow)
                        })
                        .from(Offset::new(0.0, -14.0))
                        .key("crash-notice"),
                    ),
                )
                .into(),
        );
    }

    // The toast rises from the status bar and sinks back. It is drawn from
    // the toast there is; once that is cleared the pop goes on showing the
    // last one it was given until it has sunk away (`Pop::showing`), so
    // nothing outside the pop has to remember what it said.
    {
        let toast = ui.toast.get().map(|toast| toast_bar(ui, &toast));
        layers.push(
            Positioned::new()
                .left(0.0)
                .right(0.0)
                .bottom(44.0)
                .child(
                    Center::new().child(
                        Pop::showing(toast)
                            .from(Offset::new(0.0, 14.0))
                            .key("toast"),
                    ),
                )
                .into(),
        );
    }
    stack(layers)
}

fn crash_notice(ui: &Ui, report: Option<std::path::PathBuf>, narrow: bool) -> WidgetNode {
    let p = ui.pal();
    let (open, dismiss) = (ui.clone(), ui.clone());
    let folder = report
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let words = if narrow {
        "Wright closed unexpectedly last time. A report was saved here; nothing was sent."
    } else {
        "Wright closed unexpectedly last time. A report was saved on this computer; nothing was sent."
    };
    let buttons = row(
        space::M,
        vec![
            button(&p, "Show report", Look::Secondary, true, move || {
                if let Some(dir) = &folder {
                    let _ = super::picker::reveal(dir);
                }
                open.dismiss_crash();
            }),
            button(&p, "Dismiss", Look::Quiet, true, move || {
                dismiss.dismiss_crash()
            }),
        ],
    );
    // One row where there is room; the words above the buttons where there
    // is not, so a narrow window wraps the sentence instead of clipping it.
    let body = if narrow {
        let width = (ui.size.get().width - 2.0 * space::XL).clamp(220.0, 520.0);
        column(
            space::S,
            vec![sized_width(width, para(words, size::UI, p.ink)), buttons],
        )
    } else {
        row(space::M, vec![t(words, size::UI, p.ink), buttons])
    };
    Container::new()
        .color(p.surface)
        .border(Border::new(p.line_strong, 1.0))
        .radius(corner::CARD)
        .padding(EdgeInsets::symmetric(space::L, space::S))
        .child(body)
        .into()
}

fn toast_bar(ui: &Ui, toast: &Toast) -> WidgetNode {
    let p = ui.pal();
    let mut items = vec![t(toast.text.clone(), size::UI, p.ground)];
    if let Some(path) = toast.undo.clone() {
        let u = ui.clone();
        items.push(button(&p, "Undo", Look::Primary, true, move || {
            u.reopen(&path)
        }));
    }
    let close = ui.toast.clone();
    items.push(tap(Glyph::Close.draw(14.0, p.ground), move || {
        close.set(None)
    }));
    Container::new()
        .color(p.ink)
        .radius(corner::PILL)
        .padding(EdgeInsets::only(space::L, 6.0, space::M, 6.0))
        .child(row(space::M, items))
        .into()
}

fn help(ui: &Ui, p: &Pal) -> WidgetNode {
    let close = ui.help.clone();
    let replay = ui.clone();
    let list = ui.clone();
    let entry = |k: &str, v: &str| -> WidgetNode {
        row(
            space::L,
            vec![
                SizedBox::width(150.0)
                    .child(b(k.to_string(), size::BODY, p.ink))
                    .into(),
                grow(para(v.to_string(), size::BODY, p.muted)),
            ],
        )
    };
    // The list scrolls inside the card: it is longer than a small window is
    // tall, and the title and the buttons should stay in reach while it moves.
    let entries = stretch(space::M, vec![
        entry("Two-finger swipe", "Swipe left or right to change page. Vertical scrolling stays in the conversation; arrow keys work too."),
        entry("Swipe past the last", "The final dot opens a fresh session. The highlighted dot always follows your page."),
        entry("Pinch (or O)", "Pinch in to see all sessions; pinch out to return to your page. × saves a session from the overview."),
        entry("Hold, then drag", "Press and hold still, then drag sideways: the session turns over like a postcard to its engine, and back. Let go past half way to keep it turned."),
        entry("Hold Space", "Peek at the live agents and tools. E keeps them open."),
        entry("Drag a sheet down", "Settings and this page slide away when you drag them down or flick them; a click outside closes them too."),
        entry("Hold to allow", "Allow fills while you hold it and allows when full; or press it twice (Enter works too). Don't allow is one press."),
        entry("Drag an approval", "Drag right to allow or left to refuse; the card previews the choice."),
        entry("Hold still on a reply", "The reply turns over to show how it was made: model, provider, time, and what it thought. How does the same."),
        entry("+ in the composer", "Attach files or a folder, or drop them on the window."),
        entry("Ctrl/Cmd + Shift + T", "Reopen the last closed session."),
        entry("Ctrl/Cmd + ,", "Open Settings. Esc backs out of an overlay; gestures resume when it closes."),
        entry("Agents & tools", "Wright's built-in agents and every tool a plan can grant, in Settings."),
    ]);
    card(
        p,
        stretch(
            space::M,
            vec![
                b("Gestures and shortcuts", size::TITLE, p.ink),
                grow(scroll_area(ui, &ui.help_scroll, entries)),
                row(
                    space::M,
                    vec![
                        button(p, "Agents & tools", Look::Secondary, true, move || {
                            list.open_agents_and_tools()
                        }),
                        button(p, "Replay the opening", Look::Secondary, true, move || {
                            replay.help.set(false);
                            replay.splash.set(true);
                        }),
                        gap(),
                        button(p, "Done", Look::Primary, true, move || close.set(false)),
                    ],
                ),
            ],
        ),
    )
}

// ── headless ─────────────────────────────────────────────────────

fn png(
    driver: &mut FrameDriver,
    renderer: &mut vieww::paint::native::NativeRenderer,
    size: Size,
    bg: Color,
    path: &Path,
) -> Result<(), String> {
    let (bytes, _) = renderer
        .render_to_png(driver.scene(), size.width as u32, size.height as u32, bg)
        .map_err(|e| format!("render: {e}"))?;
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The app icon the installers ship: the mark on a rounded tile.
/// `padded` leaves the margin macOS icons expect.
pub fn render_icon(path: &Path, side: u32, padded: bool) -> Result<(), String> {
    use vieww::paint::native::NativeRenderer;
    let size = Size::new(side as f32, side as f32);
    let mut driver = FrameDriver::new(size);
    let tile_side = if padded {
        side as f32 * 0.8
    } else {
        side as f32
    };
    driver.set_root(Center::new().child(logo::tile(tile_side, logo::ICON_GROUND, logo::ICON_INK)));
    driver.draw_frame_at(Duration::from_millis(16));
    png(
        &mut driver,
        &mut NativeRenderer::new(),
        size,
        Color::rgba(0, 0, 0, 0),
        path,
    )
}

/// The window's icon, in pixels the platform can draw beside the title:
/// the same tile the installers ship, rendered headlessly. This is the
/// brand's place on a desktop window — the title bar, where the minimise
/// and close buttons are — so the shell draws the mark nowhere else at the
/// top. Windows and X11 put it in that bar; macOS carries it to the Dock;
/// a compositor that takes neither has still the title text, "wright".
pub fn window_icon() -> Option<vieww_platform_winit::WindowIcon> {
    use vieww::paint::native::NativeRenderer;
    const SIDE: u32 = 32;
    let size = Size::new(SIDE as f32, SIDE as f32);
    let mut driver = FrameDriver::new(size);
    driver.set_root(Center::new().child(logo::tile(
        SIDE as f32,
        logo::ICON_GROUND,
        logo::ICON_INK,
    )));
    driver.draw_frame_at(Duration::from_millis(16));
    let (pixels, _) = NativeRenderer::new()
        .render_to_pixels(driver.scene(), SIDE, SIDE, Color::rgba(0, 0, 0, 0))
        .ok()?;
    Some(vieww_platform_winit::WindowIcon::new(
        SIDE,
        SIDE,
        pixels.data().to_vec(),
    ))
}

/// Every screen of the shell to PNG, headless. Uses `WRIGHT_HOME` like
/// everything else, so point it somewhere disposable.
pub fn snapshots(project: Option<&Path>, dir: &Path) -> Result<usize, String> {
    use vieww::paint::native::NativeRenderer;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let size = Size::new(1280.0, 800.0);
    let mut driver = FrameDriver::new(size);
    register(&mut driver);
    let ui = Ui::new(
        driver.elements().runtime(),
        project.map(Path::to_path_buf),
        Arc::new(AtomicBool::new(false)),
    );
    ui.go(0);
    driver.set_root(root(&ui));
    let mut renderer = NativeRenderer::new();
    // Layout that does not fit is a failure here, not a line in stderr.
    vieww::render::overflow::forget_reported();
    let mut clock = 0u64;
    let mut shot = |driver: &mut FrameDriver, name: &str, settle_ms: u64| -> Result<(), String> {
        for _ in 0..(settle_ms / 50).max(2) {
            clock += 50;
            driver.draw_frame_at(Duration::from_millis(clock));
        }
        // A picture is of a screen at rest: a sheet still sliding in is a
        // picture of a moment nobody chose. Bounded, because a live screen
        // (a spinner) never rests.
        let mut waited = 0;
        while driver.is_animating() && waited < 3000 {
            clock += 16;
            waited += 16;
            driver.draw_frame_at(Duration::from_millis(clock));
        }
        png(
            driver,
            &mut renderer,
            size,
            ui.pal().ground,
            &dir.join(format!("{name}.png")),
        )
    };
    let mut n = 0;
    shot(&mut driver, "1-splash", 1700)?;
    n += 1;
    ui.splash.set(false);
    shot(&mut driver, "2-home", 600)?;
    n += 1;
    if !ui.sessions.get().is_empty() {
        ui.go(1);
        shot(&mut driver, "3-session", 900)?;
        ui.set_engine(EngineView::Open);
        shot(&mut driver, "4-engine", 900)?;
        ui.set_engine(EngineView::Hidden);
        n += 2;
    }
    ui.set_overview(true);
    shot(&mut driver, "5-overview", 900)?;
    n += 1;
    ui.set_overview(false);
    ui.open_settings();
    shot(&mut driver, "6-settings", 400)?;
    n += 1;
    // A built-in model mid-download, as Settings shows it.
    ui.form.pulls.set(
        [(
            wright_runtime::local::TEXT_MODEL.to_string(),
            super::settings::Pull::Working {
                line: "Downloading the built-in model qwen3-1.7b (first use, once): 42% of 1.83 GB"
                    .into(),
                percent: 42,
            },
        )]
        .into_iter()
        .collect(),
    );
    shot(&mut driver, "6-settings-download", 200)?;
    n += 1;
    ui.form.pulls.set(Default::default());
    ui.open_agents_and_tools();
    shot(&mut driver, "6-settings-agents", 400)?;
    n += 1;
    // Changing how one of Wright's own agents works.
    let tw = wright_agents::spec(wright_core::compiler::SystemKind::Testwright);
    ui.form.agent_text.set(TextEditingValue::new(format!(
        "{}\n\nAlso check the empty input and one very long input.",
        tw.prompt
    )));
    ui.form.agent_open.set(Some(tw.name));
    ui.form.scroll.offset.set(260.0);
    shot(&mut driver, "6-settings-agent-edit", 500)?;
    ui.form.agent_open.set(None);
    // Small models, the tool switches, your own tools.
    ui.form.scroll.offset.set(1080.0);
    shot(&mut driver, "6-settings-tools", 500)?;
    ui.form.scroll.offset.set(2050.0);
    shot(&mut driver, "6-settings-own-tools", 500)?;
    ui.form.scroll.offset.set(0.0);
    n += 3;
    // Office machines: certificates and environment variables.
    ui.form.tab.set(super::settings::Tab::Network);
    ui.form.scroll.offset.set(0.0);
    shot(&mut driver, "6-settings-network", 400)?;
    ui.form.tab.set(super::settings::Tab::Fleet);
    shot(&mut driver, "6-settings-fleet", 400)?;
    ui.form.tab.set(super::settings::Tab::Organization);
    shot(&mut driver, "6-settings-organization", 400)?;
    n += 3;
    // Appearance: theme, the motion and effects choice, the accent.
    ui.form.tab.set(super::settings::Tab::Appearance);
    shot(&mut driver, "6-settings-appearance", 400)?;
    n += 1;
    // Help, which is a sheet of its own and scrolls inside it.
    ui.settings.set(false);
    ui.help.set(true);
    shot(&mut driver, "6-help", 400)?;
    ui.help.set(false);
    n += 1;
    ui.form.tab.set(super::settings::Tab::Models);
    ui.settings.set(false);
    ui.mode.set(Mode::Light);
    shot(&mut driver, "7-light", 600)?;
    n += 1;
    if let Some(s) = ui.sessions.get().first().cloned() {
        ui.mode.set(Mode::Dark);
        ui.go(1);
        s.export_menu.set(true);
        s.scroll.to_end();
        shot(&mut driver, "8-export", 600)?;
        s.export_menu.set(false);
        // A reply on its way: the words so far and what Wright is doing.
        s.pending.set(Some(super::session::Pending {
            what: "Drafting the plan".into(),
            text: "Got it: a weekly summary of the sales folder. I'll draft a plan with one reader and one writer".into(),
            thinking: String::new(),
            since: std::time::Instant::now() - std::time::Duration::from_secs(7),
        }));
        s.scroll.to_end();
        shot(&mut driver, "9-thinking", 600)?;
        // A model that thinks before it answers: its thinking, live.
        s.pending.set(Some(super::session::Pending {
            what: "Thinking".into(),
            text: String::new(),
            thinking: "The person wants current weather from OpenWeatherMap, shown as formatted markdown.\nThat is one reader (the API call, which needs the network and a key) and one writer (the markdown file).\nThe key should be a keychain reference, never a value in the plan.\nAcceptance: the markdown names the city, today's temperature and the next three days.\nNo schedule was asked for, so it runs when started.".into(),
            since: std::time::Instant::now() - std::time::Duration::from_secs(41),
        }));
        s.scroll.to_end();
        shot(&mut driver, "9b-thinking-model", 600)?;
        s.pending.set(None);
        // The kill switch, as the window shows it (drawn, not pulled).
        ui.stopped.set(Some("a test of the stop banner".into()));
        shot(&mut driver, "10-stopped", 300)?;
        ui.stopped.set(None);
        n += 4;
        // The receipt, as the window proves a run: every check in
        // verify's words, over the session page.
        if s.receipt.get().is_some() {
            s.receipt_open.set(true);
            shot(&mut driver, "11-receipt", 500)?;
            s.receipt_open.set(false);
            n += 1;
        }
        // The shell's light side, seen on the pages that carry a run —
        // the theme is one flip, and the evidence should hold in both.
        ui.mode.set(Mode::Light);
        shot(&mut driver, "12-light-session", 600)?;
        ui.set_engine(EngineView::Open);
        shot(&mut driver, "13-light-engine", 700)?;
        ui.set_engine(EngineView::Hidden);
        ui.mode.set(Mode::Dark);
        n += 2;
        // The question deck: two answered, one open that takes several.
        use wright_engine::interview::Question;
        let q = |text: &str, options: &[&str], multiple: bool| Question {
            text: text.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
            multiple,
            other: true,
        };
        s.asked.set(vec![
            super::session::Asked {
                question: q("What time should it arrive?", &["7am", "8am", "9am"], false),
                answer: "8am".into(),
            },
            super::session::Asked {
                question: q(
                    "Which stories?",
                    &["Top 30", "Newest", "Best of the week"],
                    false,
                ),
                answer: "Top 30".into(),
            },
        ]);
        s.question.set(Some(q(
            "What should each story in the email show?",
            &[
                "The title and link",
                "A two-sentence summary",
                "Points and comment count",
                "The top comment",
            ],
            true,
        )));
        s.picks.set(vec![0, 1]);
        s.scroll.to_end();
        shot(&mut driver, "14-question-deck", 900)?;
        // Swiped right to look back at the previous answer.
        s.deck_at.set(1.0);
        shot(&mut driver, "15-question-deck-back", 900)?;
        s.deck_at.set(0.0);
        s.question.set(None);
        s.asked.set(Vec::new());
        s.picks.set(Vec::new());
        n += 2;
        // Editing the plan by hand, in the Engine view.
        use wright_engine::edit::Edit;
        ui.set_engine(EngineView::Open);
        ui.editing_plan.set(true);
        s.edit(Edit::Tool {
            agent: "Fetcher".into(),
            tool: "files-read".into(),
            on: true,
        });
        s.edit(Edit::AddAgent {
            name: "Translator".into(),
            goal: "Translate each summary into Hindi, keeping names as they are".into(),
        });
        s.edit(Edit::Feed {
            from: "Summarizer".into(),
            to: "Translator".into(),
            on: true,
        });
        s.edit(Edit::Feed {
            from: "Translator".into(),
            to: "Mailer".into(),
            on: true,
        });
        s.edit(Edit::Tier {
            agent: "Translator".into(),
            quality: true,
        });
        ui.selected.set(Some("Translator".into()));
        shot(&mut driver, "16-edit-agent", 900)?;
        // A refused edit says why, and changes nothing.
        s.edit(Edit::Feed {
            from: "Mailer".into(),
            to: "Fetcher".into(),
            on: true,
        });
        shot(&mut driver, "17-edit-refused", 700)?;
        // The library, with one card saved from this plan.
        let home = wright_runtime::config::wright_home();
        let saved_here = s
            .draft
            .get()
            .and_then(|d| d.agent("Summarizer").cloned())
            .map(|a| wright_engine::edit::save_to_library(&home, &a).is_ok())
            .unwrap_or(false);
        ui.selected.set(None);
        ui.library_open.set(true);
        shot(&mut driver, "18-edit-library", 700)?;
        if saved_here {
            let _ = wright_engine::edit::remove_from_library(&home, "Summarizer");
        }
        ui.library_open.set(false);
        s.review_edits();
        shot(&mut driver, "19-edit-review", 900)?;
        s.discard_edits();
        ui.editing_plan.set(false);
        ui.set_engine(EngineView::Hidden);
        n += 4;
    }
    match vieww::render::overflow::reported() {
        0 => Ok(n),
        k => Err(format!("{k} layout overflow(s) while rendering (each is printed above as 'vieww: ... overflowed')")),
    }
}

/// "1 session", "2 sessions".
fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}
