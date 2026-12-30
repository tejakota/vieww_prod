//! Tab 0 — the vavlt tab. A billboard, then rails for what you might do next.
//!
//! Before a pick the billboard has no photograph to show and must not invent
//! one: the app declares no media permission on any platform, so it genuinely
//! cannot see a picture it was not handed. `ui::billboard` renders its ghost
//! state — outlined slots — and the headline sits on those.

use std::rc::Rc;

use vieww::element::ScrollController;
use vieww::prelude::*;

use vavlt_engine::fmt_bytes;

use crate::model::Screen;
use crate::state::VavltState;
use crate::theme::VavltTheme;
use crate::ui;

pub fn vault(theme: &VavltTheme, state: &Rc<VavltState>, scroll: &ScrollController) -> WidgetNode {
    let colors = theme.colors;
    let has_run = state.has_run.get();
    let picking = state.picking.get();
    let held = state.holdings.get();
    let height = ui::Height::Home.for_form(theme.form);

    let hero = state.photos.with(|photos| {
        let art = state.billboard_pick.get().and_then(|i| photos.get(i)).cloned();
        let lower = if held.files > 0 {
            let share = held.saved() as f32 / held.before.max(1) as f32;
            children![
                ui::eyebrow(theme, "smaller, and checked", None),
                ui::figure(theme, fmt_bytes(held.saved()), 58.0, colors.fg),
                ui::meter(theme, share, false),
                ui::lede(
                    theme,
                    format!(
                        "{} {} that took {} now take {} here. The space is yours when you \
                         delete the originals from your gallery.",
                        held.files,
                        if held.files == 1 { "file" } else { "files" },
                        fmt_bytes(held.before),
                        fmt_bytes(held.stored),
                    )
                ),
            ]
        } else {
            children![
                ui::eyebrow(theme, "local · no network", None),
                ui::figure(theme, "Get space back", 38.0, colors.fg),
                ui::figure(theme, "without losing anything", 38.0, colors.fg.with_alpha(128)),
                ui::gap(10.0),
                ui::lede(
                    theme,
                    "Hand vavlt some photos. It shows you exactly what it can save on those \
                     files, proves every claim, and does nothing until you say so."
                ),
            ]
        };
        ui::billboard(theme, height, art.as_ref(), false, lower)
    });

    let picker = state.clone();
    let mut body = children![
        hero,
        Padding::new(EdgeInsets::only(
            theme.metrics.gutter,
            16.0,
            theme.metrics.gutter,
            0.0
        ))
        .child(ui::button_with(
            theme,
            if picking {
                "Waiting for the picker…"
            } else {
                "Choose photos"
            },
            // Dropped while the picker is open: a photo glyph beside
            // "Waiting for the picker…" invites the tap already in flight.
            (!picking).then(ui::icons::photo),
            ui::ButtonKind::Solid,
            !picking,
            move || picker.pick(),
        )),
    ];

    let error = state.pick_error.get();
    if !error.is_empty() {
        body.push(
            Padding::new(EdgeInsets::only(
                theme.metrics.gutter,
                14.0,
                theme.metrics.gutter,
                0.0,
            ))
            .child(ui::tinted_card(
                theme,
                colors.destructive_tint,
                error,
                colors.destructive_txt,
            ))
            .into(),
        );
    }

    // A rail per thing you might do next, and each is a *group* rather than a
    // page of the same set — which is the one shape a rail is right for.
    let waiting = state
        .photos
        .with(|p| p.iter().filter(|x| x.included).cloned().collect::<Vec<_>>());
    if !waiting.is_empty() {
        let go = state.clone();
        body.push(ui::section(
            theme,
            "Waiting to be planned",
            Some(format!("{} photos", waiting.len())),
            None,
            ui::rail(
                theme,
                &waiting,
                scroll,
                Some(Rc::new(move |_| go.go(Screen::Plan))),
            ),
        ));
    }

    if has_run {
        let proven = state.photos.with(|p| {
            p.iter()
                .filter(|x| x.state.has_result())
                .cloned()
                .collect::<Vec<_>>()
        });
        if !proven.is_empty() {
            let go = state.clone();
            body.push(ui::section(
                theme,
                "The last run",
                Some(format!("{} files", proven.len())),
                None,
                ui::rail(
                    theme,
                    &proven,
                    scroll,
                    Some(Rc::new(move |_| go.go(Screen::Outcome))),
                ),
            ));
        }
    }

    body.push(promise(
        theme,
        state,
        0,
        ui::icons::shield(),
        "Sees only what you hand it",
        "vavlt declares no media permission and no network permission, on any platform. It \
         cannot see a photo you did not hand it, and it cannot send one anywhere.",
    ));
    if held.files > 0 {
        let restore = state.clone();
        let restoring = state.restoring.get();
        body.push(note(
            theme,
            ui::icons::warn(),
            "The copies live inside this app. Uninstalling vavlt deletes them — put everything \
             back first. Until you have tried that once, keep your originals.",
        ));
        body.push(
            Padding::new(EdgeInsets::only(theme.metrics.gutter, 12.0, theme.metrics.gutter, 0.0))
                .child(ui::button_with(
                    theme,
                    if restoring { "Putting them back…" } else { "Put everything back" },
                    (!restoring).then(ui::icons::restore),
                    ui::ButtonKind::Regular,
                    !restoring,
                    move || restore.restore_all(),
                ))
                .into(),
        );
    } else {
        body.push(promise(
            theme,
            state,
            1,
            ui::icons::info(),
            "Never deletes an original",
            "vavlt makes smaller copies and checks each one by undoing it. It never deletes an \
             original: you do that, in your gallery, once you trust it.",
        ));
    }
    body.push(ui::gap(110.0));

    ui::bleed_body(theme, scroll, body)
}

/// A promise: a glyph in a tinted disc and the promise in five words —
/// and, at a tap, the paragraph that backs it.
///
/// The two promises used to stand on the landing screen as two paragraphs,
/// eleven lines between them on a phone, under the fold and behind the tab
/// bar: more words than the space had room for, so most of them were never
/// on screen. A phone's screen holds the claim; the proof is one tap away,
/// in place. (A warning is not a promise: [`note`] stays open, always.)
pub fn promise(
    theme: &VavltTheme,
    state: &Rc<VavltState>,
    index: u8,
    icon: IconData,
    title: &str,
    text: &str,
) -> WidgetNode {
    let bit = 1u8 << index;
    let open = state.promises_open.get() & bit != 0;
    let flip = state.clone();
    let colors = theme.colors;
    let head = Flex::row()
        .cross_axis_alignment(CrossAxisAlignment::Center)
        .spacing(12.0)
        .children(children![
            Container::new()
                .size(34.0, 34.0)
                .radius(f32::MAX)
                .color(colors.accent_tint)
                .alignment(Alignment::CENTER)
                .child(Icon::new(icon).size(17.0).color(colors.accent_txt)),
            Flexible::expanded(1).child(
                Text::new(title.to_owned()).style(
                    TextStyle::new(15.0)
                        .weight(FontWeight::Medium)
                        .color(colors.fg),
                ),
            ),
            Icon::new(if open {
                vieww::widget::icons::chevron_up()
            } else {
                vieww::widget::icons::chevron_down()
            })
            .size(20.0)
            .color(colors.dim),
        ]);
    let mut column = Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .spacing(10.0)
        .push(head);
    if open {
        column = column.push(
            Padding::new(EdgeInsets::only(46.0, 0.0, 0.0, 0.0))
                .child(ui::caption(theme, text.to_string())),
        );
    }
    let card: WidgetNode = Container::new()
        .color(colors.card)
        .radius(12.0)
        .padding(EdgeInsets::all(14.0))
        .child(column)
        .into();
    Padding::new(EdgeInsets::only(
        theme.metrics.gutter,
        12.0,
        theme.metrics.gutter,
        0.0,
    ))
    .child(
        Pressable::new(move |_press| card.clone()).on_tap(move || {
            let now = flip.promises_open.peek();
            flip.promises_open.set(now ^ bit);
        }),
    )
    .into()
}

/// An assurance: a glyph in a tinted disc, and the paragraph beside it.
///
/// The first pass was a dim icon and a caption — a footnote. But these two
/// paragraphs are the app's *pitch* (no permissions, no network; nothing
/// written without consent), and the audit's verdict on the landing screen was
/// "reads as a legal document". A card with a coloured disc says "a promise"
/// before a word is read, which is what these are.
pub fn note(theme: &VavltTheme, icon: IconData, text: &str) -> WidgetNode {
    Padding::new(EdgeInsets::only(
        theme.metrics.gutter,
        12.0,
        theme.metrics.gutter,
        0.0,
    ))
    .child(
        Container::new()
            .color(theme.colors.card)
            .radius(12.0)
            .padding(EdgeInsets::all(14.0))
            .child(
                Flex::row()
                    .cross_axis_alignment(CrossAxisAlignment::Start)
                    .spacing(12.0)
                    .children(children![
                        // The disc: the accent tint under the accent ink, the
                        // same pairing the tier control and the meter use — so
                        // "a thing vavlt guarantees" has one look everywhere.
                        Container::new()
                            .size(34.0, 34.0)
                            .radius(f32::MAX)
                            .color(theme.colors.accent_tint)
                            .alignment(Alignment::CENTER)
                            .child(
                                Icon::new(icon).size(17.0).color(theme.colors.accent_txt),
                            ),
                        Flexible::expanded(1).child(ui::caption(theme, text.to_string())),
                    ]),
            ),
    )
    .into()
}
