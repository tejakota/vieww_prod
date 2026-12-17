//! The question deck: what the Interviewer asks you, as cards to tap.
//!
//! ```text
//!        ┌───────────┐ ┌──────────────────────┐
//!        │ answered  │ │ WRIGHT ASKS      2/2 │   the open card, front and
//!        │ When?     │ │ Which list?          │   centre; the ones answered
//!        │ You: 8am  │ │ (1) Top stories      │   before wait to its left,
//!        └───────────┘ │ (2) Newest           │   the way sessions wait
//!                      │ or type your own ↓   │   beside each other
//!                      └──────────────────────┘
//! ```
//!
//! It moves like the session pages do: drag it sideways and the cards
//! follow your finger; let go and they spring to the nearest one, carrying
//! the speed you let go at. A tap on a choice answers (or, on a card that
//! takes several, ticks it); the card then slides left into the deck and
//! the next question springs up from below. Typing in the composer answers
//! the open card too.

use std::rc::Rc;

use vieww::foundation::DragDetails;
use vieww::prelude::*;

use super::kit::*;
use super::session::Session;
use super::theme::Pal;
use super::Ui;

/// Widest a card gets; narrower windows get the column's width.
const CARD_W: f32 = 520.0;
/// How far apart neighbouring cards sit, as a share of a card's width.
const PITCH: f32 = 0.88;

/// The deck, or nothing when no question is open.
pub fn deck(ui: &Ui, s: &Session) -> WidgetNode {
    let Some(q) = s.question.get() else {
        return SizedBox::shrink().into();
    };
    let p = ui.pal();
    let asked = s.asked.get();
    let n = asked.len() + 1;
    let at = s.deck_at.get().clamp(0.0, (n - 1) as f32);
    let (dragging, fling, seq) = s.deck_drag.get();
    let width = (ui.size.get().width - 2.0 * space::XL).clamp(280.0, CARD_W);
    // (distance from the centre, card): drawn farthest first, so the card
    // you are looking at is always on top.
    let mut cards: Vec<(f32, WidgetNode)> = Vec::new();
    // Back to front: the oldest answered card first, the open card last
    // (on top). Rank 0 is the open card.
    for (j, a) in asked.iter().enumerate() {
        let rank = (n - 1 - j) as f32;
        cards.push((
            (rank - at).abs(),
            placed(
                format!("deck-{j}"),
                rank - at,
                dragging,
                fling,
                seq,
                width,
                answered_card(&p, &a.question.text, &a.answer, j + 1),
            ),
        ));
    }
    cards.push((
        at.abs(),
        placed(
            format!("deck-{}", n - 1),
            -at,
            dragging,
            fling,
            seq,
            width,
            open_card(ui, &p, s, &q, n),
        ),
    ));
    cards.sort_by(|a, b| b.0.total_cmp(&a.0));
    let cards: Vec<WidgetNode> = cards.into_iter().map(|(_, c)| c).collect();
    let (start, update, end) = (s.clone(), s.clone(), s.clone());
    let surface = GestureDetector::new()
        .on_drag_start(move |_: DragDetails| {
            let (_, v, k) = start.deck_drag.get();
            start.deck_drag.set((true, v, k));
        })
        .on_drag_update(move |d: DragDetails| {
            // Right reveals the earlier cards, as a page row does.
            let step = d.delta.dx / (width * PITCH);
            let max = update.asked.get().len() as f32;
            update
                .deck_at
                .set((update.deck_at.get() + step).clamp(-0.15, max + 0.15));
        })
        .on_drag_end(move |d: DragDetails| {
            let v = d.velocity.dx / (width * PITCH);
            let max = end.asked.get().len() as f32;
            // A flick goes one further; a slow drag lands where it is.
            let landing = (end.deck_at.get() + v * 0.18).round().clamp(0.0, max);
            let (_, _, k) = end.deck_drag.get();
            end.deck_drag.set((false, v, k + 1));
            end.deck_at.set(landing);
        })
        .child(
            Stack::new()
                .alignment(Alignment::BOTTOM_CENTER)
                .children(cards),
        );
    let centred = |w: WidgetNode| -> WidgetNode {
        Flex::row()
            .main_axis_alignment(MainAxisAlignment::Center)
            .children(vec![w])
            .into()
    };
    let mut col = vec![centred(surface.into())];
    if n > 1 {
        col.push(centred(dots(&p, s, n, at)));
    }
    stretch(space::S, col)
}

/// One card at its place in the row: `offset` cards from the centre
/// (negative = left). The spring follows the finger exactly while it
/// drags, and carries the release speed after.
fn placed(
    key: String,
    offset: f32,
    dragging: bool,
    fling: f32,
    seq: u64,
    width: f32,
    card: WidgetNode,
) -> WidgetNode {
    // Left of centre = earlier: answered cards have positive rank.
    let target = -offset;
    let card = sized_w(width, card);
    Spring::new(target)
        .held(dragging)
        .kick(seq, fling)
        .key(key)
        .build(move |x| {
            let d = x.abs();
            if d > 2.6 {
                return SizedBox::shrink().into();
            }
            let scale = 1.0 - 0.07 * d.min(2.0);
            let alpha = (1.0 - 0.42 * d.min(1.6)).max(0.0);
            let dx = x * width * PITCH;
            // Cards behind sit a little lower, like a fanned hand.
            let dy = 10.0 * d.min(2.0);
            fade(
                alpha,
                Transformed::new(Transform::scale_around(
                    Offset::new(width / 2.0, 120.0),
                    scale,
                    scale,
                ))
                .child(shift(dx, dy, inert(d > 0.5, card.clone()))),
            )
        })
        .into()
}

fn sized_w(w: f32, child: WidgetNode) -> WidgetNode {
    SizedBox::width(w).child(child).into()
}

fn card_frame(p: &Pal, front: bool, child: WidgetNode) -> WidgetNode {
    Container::new()
        .color(p.surface)
        .radius(corner::PANEL)
        .border(Border::new(
            if front { p.accent } else { p.line },
            if front { 1.5 } else { 1.0 },
        ))
        .shadow(Shadow::new(
            Color::rgba(0, 0, 0, if front { 70 } else { 35 }),
            Offset::new(0.0, 10.0),
            28.0,
        ))
        .padding(EdgeInsets::all(space::L))
        .child(child)
        .into()
}

fn answered_card(p: &Pal, question: &str, answer: &str, n: usize) -> WidgetNode {
    card_frame(
        p,
        false,
        stretch(
            space::S,
            vec![
                row(
                    space::S,
                    vec![
                        pill("answered", p.good, p.good_soft),
                        gap(),
                        t(format!("Question {n}"), size::CAPTION, p.muted),
                    ],
                ),
                para(question.to_string(), size::BODY, p.muted),
                b(format!("You: {answer}"), size::BODY, p.ink),
            ],
        ),
    )
}

fn open_card(
    ui: &Ui,
    p: &Pal,
    s: &Session,
    q: &wright_engine::interview::Question,
    n: usize,
) -> WidgetNode {
    let picks = s.picks.get();
    let mut rows = vec![
        row(
            space::S,
            vec![
                pill("Wright asks", p.on_accent, p.accent),
                gap(),
                t(
                    if n > 1 {
                        format!("Question {n}")
                    } else {
                        String::new()
                    },
                    size::CAPTION,
                    p.muted,
                ),
            ],
        ),
        para(q.text.clone(), size::LEAD, p.ink),
    ];
    let key = q.text.len() as u64 * 31 + n as u64;
    for (i, o) in q.options.iter().enumerate() {
        let picked = picks.contains(&i);
        let s2 = s.clone();
        rows.push(arrive(
            format!("opt-{key}-{i}"),
            option(p, i, o, q.multiple, picked, move || s2.pick(i)),
        ));
    }
    if q.multiple {
        let send = s.clone();
        let count = picks.len();
        rows.push(row(
            space::M,
            vec![
                button(
                    p,
                    &match count {
                        0 => "Pick one or more".to_string(),
                        1 => "Send 1 choice".to_string(),
                        k => format!("Send {k} choices"),
                    },
                    Look::Primary,
                    count > 0,
                    move || send.send_picks(),
                ),
                gap(),
            ],
        ));
    }
    rows.push(t(
        if q.options.is_empty() {
            "Type your answer below."
        } else {
            "Or type your own answer below."
        },
        size::SMALL,
        p.muted,
    ));
    let _ = ui;
    arrive(
        format!("card-{key}"),
        card_frame(p, true, stretch(space::S, rows)),
    )
}

/// One choice: a wide row with its number, lit on hover, ticked if picked.
fn option(
    p: &Pal,
    i: usize,
    text: &str,
    multiple: bool,
    picked: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    let p = *p;
    let text = text.to_string();
    let tap: Rc<dyn Fn()> = Rc::new(on_tap);
    let t2 = tap.clone();
    Semantics::new()
        .label(text.clone())
        .child(
            Pressable::sensed(move |sense: Sense| {
                let on = picked;
                let bg = if on {
                    p.accent_soft
                } else {
                    p.surface2.lerp(p.accent_soft, 0.7 * sense.hover)
                };
                let edge = if on || sense.hover > 0.5 {
                    p.accent
                } else {
                    p.line
                };
                let badge: WidgetNode = if multiple {
                    Container::new()
                        .width(20.0)
                        .height(20.0)
                        .radius(6.0)
                        .color(if on { p.accent } else { p.surface })
                        .border(Border::new(if on { p.accent } else { p.line_strong }, 1.5))
                        .alignment(Alignment::CENTER)
                        .child(if on {
                            Glyph::Done.draw(14.0, p.on_accent)
                        } else {
                            SizedBox::shrink().into()
                        })
                        .into()
                } else {
                    Container::new()
                        .width(22.0)
                        .height(22.0)
                        .radius(11.0)
                        .color(p.surface)
                        .border(Border::new(p.line_strong, 1.0))
                        .alignment(Alignment::CENTER)
                        .child(t((i + 1).to_string(), size::CAPTION, p.accent_ink))
                        .into()
                };
                // A press pushes the row in a touch; it springs back.
                let press = sense.press;
                Spring::new(1.0 - 0.025 * press)
                    .build({
                        let (bg, edge, badge, text) = (bg, edge, badge.clone(), text.clone());
                        move |k| {
                            Transformed::new(Transform::scale_around(
                                Offset::new(200.0, 20.0),
                                k,
                                k,
                            ))
                            .child(
                                Container::new()
                                    .color(bg)
                                    .radius(corner::FIELD)
                                    .border(Border::new(edge, 1.0))
                                    .padding(EdgeInsets::symmetric(space::M, 9.0))
                                    .child(row(
                                        space::M,
                                        vec![
                                            badge.clone(),
                                            grow(t(text.clone(), size::BODY, p.ink)),
                                        ],
                                    )),
                            )
                            .into()
                        }
                    })
                    .into()
            })
            .on_tap(move || t2()),
        )
        .into()
}

/// Where you are in the deck: one dot per card, the open one long.
fn dots(p: &Pal, s: &Session, n: usize, at: f32) -> WidgetNode {
    let mut items = Vec::new();
    for i in 0..n {
        let rank = (n - 1 - i) as f32;
        let near = (1.0 - (rank - at).abs()).clamp(0.0, 1.0);
        let s2 = s.clone();
        let dot: WidgetNode = Container::new()
            .width(6.0 + 12.0 * near)
            .height(6.0)
            .radius(3.0)
            .color(p.line_strong.lerp(p.accent, near))
            .into();
        items.push(tap(dot, move || s2.deck_at.set(rank)));
    }
    row(5.0, items)
}
