//! Depth 1 — the plan. One screen, one decision.
//!
//! The figure sits on the photographs it is about; the choice that changes it
//! sits directly under; then the photographs themselves, full size and every
//! one of them tappable.
//!
//! **The mosaic is inline and not a rail, deliberately.** Excluding a photo is
//! *the* task here, and a rail showing four of a hundred puts the task behind a
//! scroll — that was a real regression in an earlier pass of this design.
//! Rails survive on this screen only for "Never re-encoded", where a two-item
//! list is the whole content.

use std::rc::Rc;

use vavlt_core::Tier;
use vieww::element::ScrollController;
use vieww::prelude::*;

use crate::state::VavltState;
use crate::theme::VavltTheme;
use crate::ui;

pub fn plan(theme: &VavltTheme, state: &Rc<VavltState>, scroll: &ScrollController) -> WidgetNode {
    let colors = theme.colors;
    let m = theme.metrics;
    let tier = state.tier.get();
    let deep = tier != Tier::Move;
    let estimate = state.estimate.get();
    let included = state.included_count();
    let excluded = state.excluded_count();

    let ratio = estimate.selected_ratio;

    let hero = state.photos.with(|photos| {
        let art = state
            .billboard_pick
            .get()
            .and_then(|i| photos.get(i))
            .cloned();
        ui::billboard(
            theme,
            ui::Height::Plan.for_form(theme.form),
            art.as_ref(),
            deep,
            children![
                ui::eyebrow(
                    theme,
                    if deep {
                        "irreversible after 14 days"
                    } else {
                        "you would get back"
                    },
                    deep.then_some(colors.destructive_txt)
                ),
                ui::figure(
                    theme,
                    // Before there is an estimate — no photos yet — the figure
                    // is nothing saved, said as a number, not a blank.
                    if estimate.selected_label.is_empty() { "0 B".to_string() } else { estimate.selected_label.clone() },
                    50.0,
                    if deep {
                        colors.destructive_txt
                    } else {
                        colors.fg
                    }
                ),
                ui::meter(theme, ratio, deep),
                ui::lede(
                    theme,
                    format!(
                        "{included} photos · {} handed over{}",
                        state.total_label(),
                        if excluded > 0 {
                            format!(" · {excluded} left out")
                        } else {
                            String::new()
                        }
                    )
                ),
            ],
        )
    });

    let set_tier = state.clone();
    let mut body = children![
        hero,
        ui::inset(
            theme,
            16.0,
            ui::tier_control(
                theme,
                tier,
                &estimate.move_label,
                &estimate.deep_label,
                move |t| { set_tier.set_tier(t) }
            )
        ),
    ];

    if deep {
        body.push(ui::inset(
            theme,
            14.0,
            ui::tinted_card(
                theme,
                colors.destructive_tint,
                "This build cannot score a lossy photo yet, so Deep Move keeps every photo \
                 losslessly — the same result as Move, and just as reversible.",
                colors.destructive_txt,
            ),
        ));
    } else {
        body.push(ui::inset(
            theme,
            14.0,
            ui::caption(
                theme,
                "A JPEG comes back byte for byte; a PNG comes back with every pixel, in a \
                 smaller file. Each copy is read back from the disk and checked before it counts.",
            ),
        ));
    }

    let toggle = state.clone();
    body.push(state.photos.with(|photos| {
        ui::section(
            theme,
            "In this plan",
            Some(format!("{included} photos")),
            Some("Tap a photo to leave it out. Excluded photos leave the manifest, so the plan hash changes."),
            ui::inset(theme, 0.0, ui::mosaic(theme, photos, Some(Rc::new(move |i| toggle.toggle_photo(i))))),
        )
    }));

    body.push(ui::section(
        theme,
        "Permissions",
        None,
        None,
        ui::inset(
            theme,
            0.0,
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .main_axis_size(MainAxisSize::Min)
                .children(children![
                    ui::row(
                        theme,
                        ui::Row::new("Reading these files — granted by the picker")
                            .subtitle(format!(
                                "These {} files and nothing else. vavlt declares no media permission.",
                                included + excluded
                            ))
                            .icon(ui::icons::check(), colors.success_txt),
                        None,
                    ),
                    ui::divider(theme),
                    ui::row(
                        theme,
                        ui::Row::new("Deleting originals — never, by vavlt")
                            .subtitle(
                                "This makes checked copies. You delete the originals yourself, in \
                                 your gallery, when you are ready.",
                            )
                            .icon(ui::icons::shield(), colors.success_txt),
                        None,
                    ),
                ]),
        ),
    ));

    body.push(ui::inset(
        theme,
        20.0,
        Text::new(format!("plan {}", state.manifest.get()))
            .style(theme.meta().weight(FontWeight::Regular)),
    ));
    body.push(ui::gap(150.0));

    let start = state.clone();
    let action = ui::action_bar(
        theme,
        children![
            // The deep tier's button carries the warning glyph as well as the
            // destructive colour: colour alone is a channel not every eye
            // gets, and "Deep Move" without a mark is a label, not a caution.
            // The Move tier stays glyph-free — its button is a suggestion,
            // and suggestions do not warn.
            ui::button_with(
                theme,
                if included == 0 {
                    "Nothing selected".to_string()
                } else if deep {
                    format!("Deep Move {included} photos")
                } else {
                    format!("Move {included} photos")
                },
                deep.then(ui::icons::warn),
                if deep {
                    ui::ButtonKind::Destructive
                } else {
                    ui::ButtonKind::Suggested
                },
                included > 0,
                move || start.start_run(),
            ),
            ui::caption(
                theme,
                "Encodes each photo, keeps a checked copy, and leaves your originals alone.",
            ),
        ],
    );

    let _ = m;
    Stack::new()
        .fit(StackFit::Expand)
        .children(children![
            ui::bleed_body(theme, scroll, body),
            Positioned::new()
                .left(0.0)
                .right(0.0)
                .bottom(0.0)
                .child(action),
        ])
        .into()
}
