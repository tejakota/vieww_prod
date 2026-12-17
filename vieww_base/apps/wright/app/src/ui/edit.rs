//! Editing the plan by hand, in the Engine view.
//!
//! ```text
//!  [Edit plan] [+ Agent] [From library ▾]               header
//!  ┌ graph of the (draft) plan ┐ ┌ agent editor ───────┐  slides in from
//!  │  tap a card to edit it    │ │ name, goal          │  the right
//!  │                           │ │ cheap | quality     │
//!  │                           │ │ tools  (tap = on)   │
//!  │                           │ │ your commands       │
//!  │                           │ │ feeds into          │
//!  │                           │ │ save to library     │
//!  └───────────────────────────┘ └─────────────────────┘
//!  ── 3 changes, not saved · Review & save · Discard ──    rises when
//!                                                          there is a draft
//! ```
//!
//! Every tap is one [`Edit`] through `wright_engine::edit`: the result is
//! validated and compiled before it shows, and a refused edit says why in
//! the bar. Nothing reaches the project until the Confirm Gate's "Save the
//! plan" — the same gate the Interviewer's plans pass.

use std::rc::Rc;

use vieww::prelude::*;
use wright_engine::edit::Edit;
use wright_engine::guided::Draft;

use super::kit::*;
use super::session::Session;
use super::theme::Pal;
use super::Ui;

/// The header's edit controls.
pub fn header(ui: &Ui, p: &Pal, s: &Session) -> Vec<WidgetNode> {
    let editing = ui.editing_plan.get();
    let mut out = Vec::new();
    if editing {
        let add = (ui.clone(), s.clone());
        out.push(tool_button(
            p,
            Glyph::Plus,
            "Agent",
            None,
            false,
            move || {
                let (ui, s) = (&add.0, &add.1);
                if s.edit(Edit::AddAgent {
                    name: "New agent".into(),
                    goal: String::new(),
                }) {
                    // Open the newcomer: the last project card of the draft.
                    if let Some(d) = s.draft.get() {
                        if let Some(a) = d.agents.last() {
                            ui.selected.set(Some(a.name.clone()));
                        }
                    }
                }
            },
        ));
        let lib = ui.library_open.clone();
        out.push(tool_button(
            p,
            Glyph::Folder,
            "From library",
            None,
            lib.get(),
            move || lib.set(!lib.get()),
        ));
    }
    let (u, s2) = (ui.clone(), s.clone());
    out.push(tool_button(
        p,
        Glyph::Theme,
        if editing { "Done editing" } else { "Edit plan" },
        None,
        editing,
        move || {
            if let Err(why) = s2.can_edit() {
                s2.edit_note.set(Some(Err(why.into())));
                u.editing_plan.set(false);
                return;
            }
            u.editing_plan.set(!u.editing_plan.get());
            u.library_open.set(false);
        },
    ));
    out
}

/// The library menu, under the header (or nothing).
pub fn library_menu(ui: &Ui, p: &Pal, s: &Session) -> WidgetNode {
    if !(ui.editing_plan.get() && ui.library_open.get()) {
        return SizedBox::shrink().into();
    }
    let home = wright_runtime::config::wright_home();
    let (agents, bad) = wright_engine::edit::library(&home);
    let mut rows = vec![row(
        space::S,
        vec![
            b("Your library", size::BODY, p.ink),
            gap(),
            t("Agents you saved from other plans", size::SMALL, p.muted),
        ],
    )];
    if agents.is_empty() {
        rows.push(para(
            "Nothing saved yet. Open an agent and choose \"Save to library\" to keep it for other projects.",
            size::SMALL,
            p.muted,
        ));
    }
    for (i, a) in agents.into_iter().enumerate() {
        let (add, ui2, del, ui4) = (s.clone(), ui.clone(), a.name.clone(), ui.clone());
        let name = a.name.clone();
        let goal = a.goal.clone();
        let tools = if a.tools.is_empty() {
            "no tools".to_string()
        } else {
            a.tools.join(", ")
        };
        let def = Rc::new(a);
        rows.push(arrive(
            format!("lib-{name}-{i}"),
            row(
                space::M,
                vec![
                    grow(stretch(
                        2.0,
                        vec![
                            b(name.clone(), size::BODY, p.ink),
                            line(format!("{goal} · {tools}"), size::SMALL, p.muted),
                        ],
                    )),
                    button(p, "Add", Look::Primary, true, move || {
                        if add.edit(Edit::FromLibrary(Box::new((*def).clone()))) {
                            if let Some(d) = add.draft.get() {
                                if let Some(a) = d.agents.last() {
                                    ui2.selected.set(Some(a.name.clone()));
                                }
                            }
                            ui2.library_open.set(false);
                        }
                    }),
                    icon_button(p, Glyph::Close, "Remove from library", false, move || {
                        let _ = wright_engine::edit::remove_from_library(
                            &wright_runtime::config::wright_home(),
                            &del,
                        );
                        // Re-read on the next build.
                        let l = ui4.library_open.clone();
                        l.set(false);
                        l.set(true);
                    }),
                ],
            ),
        ));
    }
    if !bad.is_empty() {
        rows.push(t(
            format!("Could not read: {}", bad.join(", ")),
            size::SMALL,
            p.wait,
        ));
    }
    Container::new()
        .color(p.surface)
        .radius(corner::CARD)
        .border(Border::new(p.line_strong, 1.0))
        .padding(EdgeInsets::all(space::L))
        .child(stretch(space::S, rows))
        .into()
}

/// The editor for one project agent (in the side panel's place).
pub fn editor(ui: &Ui, p: &Pal, s: &Session, name: &str) -> WidgetNode {
    let Some(bp) = s.editable() else {
        return SizedBox::shrink().into();
    };
    let Some(a) = bp.agent(name).cloned() else {
        // A built-in agent: Wright's own, not editable here.
        return card_box(
            p,
            stretch(
                space::S,
                vec![
                    b(name.to_string(), size::LEAD, p.ink),
                    para(
                        "One of Wright's own agents. It joins the plan by itself; change how it works in Settings → Agents & tools.",
                        size::SMALL,
                        p.muted,
                    ),
                ],
            ),
        );
    };
    // The fields hold this agent's words once you type in one; until then
    // they show the card as it is.
    let mine = ui.fields_for.get().as_deref() == Some(name);
    let name_val = if mine {
        ui.name_field.get()
    } else {
        TextEditingValue::new(a.name.clone())
    };
    let goal_val = if mine {
        ui.goal_field.get()
    } else {
        TextEditingValue::new(a.goal.clone())
    };
    let claim: Rc<dyn Fn()> = {
        let (ui, n, nv, gv) = (
            ui.clone(),
            name.to_string(),
            name_val.clone(),
            goal_val.clone(),
        );
        Rc::new(move || {
            if ui.fields_for.get().as_deref() != Some(n.as_str()) {
                ui.name_field.set(nv.clone());
                ui.goal_field.set(gv.clone());
                ui.fields_for.set(Some(n.clone()));
            }
        })
    };
    let cfg = ui.machine_config();
    let mut rows: Vec<WidgetNode> = Vec::new();

    // Name and goal, applied on Enter or with the button that appears.
    let close = ui.selected.clone();
    rows.push(row(
        space::S,
        vec![
            fill(format!("Edit {}", a.name), size::LEAD, p.ink),
            icon_button(p, Glyph::Close, "Close", false, move || close.set(None)),
        ],
    ));
    let rename: Rc<dyn Fn()> = {
        let (s, ui, from) = (s.clone(), ui.clone(), a.name.clone());
        Rc::new(move || {
            if ui.fields_for.get().as_deref() != Some(from.as_str()) {
                return;
            }
            let to = ui.name_field.get().text.trim().to_string();
            if to.is_empty() || to == from {
                return;
            }
            if s.edit(Edit::Rename {
                from: from.clone(),
                to,
            }) {
                // Follow the card under its new name.
                let new = s.draft.get().and_then(|d| {
                    let old: Vec<String> = s
                        .confirmed()
                        .map(|b| b.agents.iter().map(|x| x.name.clone()).collect())
                        .unwrap_or_default();
                    d.agents
                        .iter()
                        .map(|x| x.name.clone())
                        .find(|n| !old.contains(n) && *n != from)
                });
                if let Some(n) = new {
                    ui.fields_for.set(Some(n.clone()));
                    ui.selected.set(Some(n));
                }
            }
        })
    };
    let name_changed = name_val.text.trim() != a.name;
    rows.push(text_box(
        ui,
        p,
        "Name",
        name_val,
        &ui.name_field,
        claim.clone(),
        "Agent name",
        true,
        Some(rename.clone()),
    ));
    if name_changed {
        let r = rename.clone();
        rows.push(arrive(
            "rename",
            button(p, "Rename", Look::Secondary, true, move || r()),
        ));
    }
    let goal_changed = goal_val.text.trim() != a.goal;
    rows.push(text_box(
        ui,
        p,
        "Its one job",
        goal_val,
        &ui.goal_field,
        claim,
        "One sentence: what this agent does",
        false,
        None,
    ));
    if goal_changed {
        let (s2, ui2, n) = (s.clone(), ui.clone(), a.name.clone());
        rows.push(arrive(
            "goal",
            button(p, "Save the goal", Look::Secondary, true, move || {
                s2.edit(Edit::Goal {
                    agent: n.clone(),
                    goal: ui2.goal_field.get().text,
                });
            }),
        ));
    }

    // The tier: two pills, one lit.
    let quality = a.model_tier == wright_core::blueprint::ModelTier::Quality;
    let tier = |label: &'static str, on: bool, q: bool| {
        let (s, n) = (s.clone(), a.name.clone());
        toggle_chip(p, label, on, move || {
            s.edit(Edit::Tier {
                agent: n.clone(),
                quality: q,
            });
        })
    };
    rows.push(caption(p, "Model"));
    rows.push(row(
        space::S,
        vec![
            tier("Cheap · fast", !quality, false),
            tier("Quality · careful", quality, true),
        ],
    ));

    // Tools: every one this machine offers, lit when given.
    rows.push(caption(p, "Tools · tap to give or take"));
    let offered = Draft::offered_tools(&cfg.tools_off);
    let mut chips = Vec::new();
    for tool in offered {
        let on = a.tools.iter().any(|t| t == tool);
        let (s2, n) = (s.clone(), a.name.clone());
        let spec = wright_core::palette::find(tool);
        let world = spec.is_some_and(|t| t.effect == wright_core::palette::Effect::World);
        chips.push((
            chip_w(tool),
            tool_chip(p, tool, on, world, move || {
                s2.edit(Edit::Tool {
                    agent: n.clone(),
                    tool: tool.to_string(),
                    on: !on,
                });
            }),
        ));
    }
    rows.push(flow(PANEL_ROOM, chips));
    let perms = a.permissions.names();
    rows.push(t(
        if perms.is_empty() {
            "May touch: nothing outside its own work.".to_string()
        } else {
            format!("May {} — set by its tools.", perms.join(", "))
        },
        size::SMALL,
        p.muted,
    ));

    // The person's own commands.
    rows.push(caption(p, "Your commands"));
    if cfg.commands.is_empty() {
        rows.push(t(
            "None yet — add your own in Settings → Agents & tools.",
            size::SMALL,
            p.muted,
        ));
    } else {
        let mut chips = Vec::new();
        for c in &cfg.commands {
            let on = a.commands.contains(&c.name);
            let (s2, n, cmd) = (s.clone(), a.name.clone(), c.name.clone());
            chips.push((
                chip_w(&c.name),
                tool_chip(p, &c.name, on, false, move || {
                    s2.edit(Edit::Command {
                        agent: n.clone(),
                        command: cmd.clone(),
                        on: !on,
                    });
                }),
            ));
        }
        rows.push(flow(PANEL_ROOM, chips));
    }

    // Who it feeds.
    let others: Vec<String> = bp
        .agents
        .iter()
        .filter(|x| x.name != a.name)
        .map(|x| x.name.clone())
        .collect();
    if !others.is_empty() {
        rows.push(caption(p, "Hands its result to"));
        let mut chips = Vec::new();
        for o in others {
            let on = bp.edges.iter().any(|e| e.from == a.name && e.to == o);
            let (s2, from, to) = (s.clone(), a.name.clone(), o.clone());
            chips.push((
                chip_w(&o),
                toggle_chip(p, &o, on, move || {
                    s2.edit(Edit::Feed {
                        from: from.clone(),
                        to: to.clone(),
                        on: !on,
                    });
                }),
            ));
        }
        rows.push(flow(PANEL_ROOM, chips));
    }

    // Keep it, or let it go.
    let (save, remove, ui3) = (a.clone(), s.clone(), ui.clone());
    let n = a.name.clone();
    rows.push(divider(p));
    rows.push(row(
        space::S,
        vec![
            button(p, "Save to library", Look::Secondary, true, move || {
                let msg = match wright_engine::edit::save_to_library(
                    &wright_runtime::config::wright_home(),
                    &save,
                ) {
                    Ok(_) => Ok(format!("{} is in your library.", save.name)),
                    Err(e) => Err(format!("Not saved: {e}")),
                };
                remove.edit_note.set(Some(msg));
            }),
            gap(),
            {
                let s3 = s.clone();
                button(p, "Remove agent", Look::Quiet, true, move || {
                    if s3.edit(Edit::RemoveAgent(n.clone())) {
                        ui3.selected.set(None);
                    }
                })
            },
        ],
    ));
    card_box(p, stretch(space::S, rows))
}

/// The bar that rises while there are unsaved edits (or an edit to explain).
pub fn edit_bar(ui: &Ui, s: &Session) -> WidgetNode {
    let p = ui.pal();
    let draft = s.draft.get().is_some();
    let note = s.edit_note.get();
    // Out of the way while the review sheet is up.
    let show = (draft || note.is_some()) && !s.confirm_edit.get();
    let content: WidgetNode = {
        let changes = s.draft_changes();
        let mut items: Vec<WidgetNode> = Vec::new();
        let mut words: Vec<WidgetNode> = Vec::new();
        if draft {
            items.push(pill(
                format!(
                    "{} change{}",
                    changes.len(),
                    if changes.len() == 1 { "" } else { "s" }
                ),
                p.on_accent,
                p.accent,
            ));
            words.push(line(
                changes.last().cloned().unwrap_or_default(),
                size::UI,
                p.ink,
            ));
        }
        match &note {
            Some(Err(why)) => words.push(arrive(
                format!("err-{}", why.len()),
                para(why.clone(), size::SMALL, p.wait),
            )),
            Some(Ok(ok)) if !draft => words.push(line(ok.clone(), size::UI, p.good)),
            _ => {}
        }
        items.push(grow(stretch(2.0, words)));
        if draft {
            let (rv, dc) = (s.clone(), s.clone());
            items.push(button(&p, "Discard", Look::Quiet, true, move || {
                dc.discard_edits()
            }));
            items.push(button(
                &p,
                "Review & save",
                Look::Primary,
                true,
                move || rv.review_edits(),
            ));
        } else {
            let n = s.edit_note.clone();
            items.push(icon_button(&p, Glyph::Close, "Dismiss", false, move || {
                n.set(None)
            }));
        }
        Container::new()
            .color(p.surface)
            .radius(corner::PANEL)
            .border(Border::new(
                if draft { p.accent } else { p.line_strong },
                1.0,
            ))
            .shadow(Shadow::new(
                Color::rgba(0, 0, 0, 80),
                Offset::new(0.0, 8.0),
                24.0,
            ))
            .padding(EdgeInsets::symmetric(space::L, 10.0))
            .child(row(space::M, items))
            .into()
    };
    let content: WidgetNode = Constrained::new(Constraints::new(0.0, 880.0, 0.0, f32::INFINITY))
        .child(content)
        .into();
    // Rises from below; sinks away when there is nothing to say.
    Spring::calm(if show { 0.0 } else { 1.0 })
        .from(1.0)
        .build(move |k| {
            if k > 0.99 {
                return SizedBox::shrink().into();
            }
            fade(1.0 - k, shift(0.0, k * 90.0, content.clone()))
        })
        .into()
}

/// The Confirm Gate for an edited plan, over the Engine view.
pub fn review(ui: &Ui, s: &Session) -> WidgetNode {
    let (Some(lines), true) = (s.confirm.get(), s.confirm_edit.get()) else {
        return SizedBox::shrink().into();
    };
    let p = ui.pal();
    let sheet = Constrained::new(Constraints::new(0.0, 760.0, 0.0, f32::INFINITY))
        .child(super::thread::confirm_card(&p, s, &lines));
    stack(vec![
        // The graph dims behind the sheet: one thing to read now.
        layer(Container::new().color(p.ground.with_alpha(170))),
        arrive(
            format!("review-{}", lines.len()),
            Align::new(Alignment::BOTTOM_CENTER).child(pad(EdgeInsets::all(space::XL), sheet)),
        ),
    ])
}

/// Room inside the side panel for a row of chips.
const PANEL_ROOM: f32 = 290.0;

/// About how wide a chip with this label is.
fn chip_w(label: &str) -> f32 {
    label.chars().count() as f32 * 6.8 + 36.0
}

/// Chips in rows, as many to a row as fit `room`.
fn flow(room: f32, items: Vec<(f32, WidgetNode)>) -> WidgetNode {
    let mut rows: Vec<WidgetNode> = Vec::new();
    let mut cur: Vec<WidgetNode> = Vec::new();
    let mut used = 0.0;
    for (w, node) in items {
        if !cur.is_empty() && used + w > room {
            rows.push(row(6.0, std::mem::take(&mut cur)));
            used = 0.0;
        }
        used += w + 6.0;
        cur.push(node);
    }
    if !cur.is_empty() {
        rows.push(row(6.0, cur));
    }
    column(6.0, rows)
}

fn caption(p: &Pal, text: &str) -> WidgetNode {
    pad(
        EdgeInsets::only(0.0, 6.0, 0.0, 0.0),
        t(text.to_string(), size::SMALL, p.muted),
    )
}

fn card_box(p: &Pal, child: WidgetNode) -> WidgetNode {
    Container::new()
        .color(p.surface)
        .radius(corner::CARD)
        .border(Border::new(p.accent, 1.0))
        .padding(EdgeInsets::all(space::L))
        .child(child)
        .into()
}

/// A text box. `submit` runs on Enter (single-line boxes only).
#[allow(clippy::too_many_arguments)]
fn text_box(
    ui: &Ui,
    p: &Pal,
    label: &str,
    shown: TextEditingValue,
    value: &Signal<TextEditingValue>,
    claim: Rc<dyn Fn()>,
    placeholder: &str,
    single: bool,
    submit: Option<Rc<dyn Fn()>>,
) -> WidgetNode {
    let v = value.clone();
    let mut field = TextField::new(shown)
        .show_cursor(ui.is_typing_in(placeholder))
        .placeholder(placeholder.to_string())
        .placeholder_color(p.muted)
        .size(size::BODY)
        .color(p.ink)
        .cursor(p.accent_ink, 2.0)
        .on_changed(Rc::new(move |x: TextEditingValue| {
            claim();
            v.set(x);
        }));
    if single {
        field = field.single_line();
        if let Some(f) = submit {
            field = field.on_submit(Rc::new(move |_: String| f()));
        }
    } else {
        field = field.wrap(true);
    }
    stretch(
        space::XS,
        vec![
            t(label.to_string(), size::SMALL, p.muted),
            Container::new()
                .color(p.surface2)
                .radius(corner::FIELD)
                .border(Border::new(
                    if ui.is_typing_in(placeholder) {
                        p.accent
                    } else {
                        p.line_strong
                    },
                    1.0,
                ))
                .padding(EdgeInsets::symmetric(space::M, 8.0))
                .child(field)
                .into(),
        ],
    )
}

/// A chip that is on or off; its colour springs between the two.
pub fn toggle_chip(p: &Pal, label: &str, on: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    chip(p, label, on, false, on_tap)
}

fn tool_chip(
    p: &Pal,
    label: &str,
    on: bool,
    world: bool,
    on_tap: impl Fn() + 'static,
) -> WidgetNode {
    chip(p, label, on, world, on_tap)
}

fn chip(p: &Pal, label: &str, on: bool, world: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let p = *p;
    let label = label.to_string();
    Pressable::sensed(move |sense: Sense| {
        let label = label.clone();
        Spring::calm(if on { 1.0 } else { 0.0 })
            .build(move |k| {
                let k = k.clamp(0.0, 1.0);
                let lit = if world { p.wait } else { p.accent };
                let bg = p
                    .surface2
                    .lerp(lit, k)
                    .lerp(p.line_strong, 0.25 * sense.hover * (1.0 - k));
                let fg = p.ink.lerp(p.on_accent, k);
                let mut kids = vec![];
                if k > 0.05 {
                    kids.push(fade(k, Glyph::Done.draw(12.0, fg)));
                }
                kids.push(t(label.clone(), size::SMALL, fg));
                Transformed::new(Transform::scale_around(
                    Offset::new(30.0, 12.0),
                    1.0 - 0.04 * sense.press,
                    1.0 - 0.04 * sense.press,
                ))
                .child(
                    Container::new()
                        .color(bg)
                        .radius(corner::CHIP)
                        .border(Border::new(p.line.lerp(lit, k), 1.0))
                        .padding(EdgeInsets::symmetric(9.0, 4.0))
                        .child(row(4.0, kids)),
                )
                .into()
            })
            .into()
    })
    .on_tap(on_tap)
    .into()
}
