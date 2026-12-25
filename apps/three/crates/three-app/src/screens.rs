//! Every screen of the app.

use std::rc::Rc;

use three_capture::{Phase, Prompt};
use three_core::CaptureMode;
use three_social::{Notice, Op, PostId, PostView, UserId};
use vieww::foundation::{DragDetails, ScaleDetails, ScrollEvent, TapDetails, TextEditingValue};
use vieww::prelude::*;

use crate::kit::*;
use crate::state::*;

// ── chrome ───────────────────────────────────────────────────────

/// The "3" wordmark: a bold numeral with the cube.
pub fn wordmark() -> WidgetNode {
    row(
        6.0,
        vec![ic(icon::cube(), 22.0, pal::ACCENT), b("3", 26.0, pal::INK)],
    )
}

fn top_bar(ui: &Ui, title: Option<&str>, back: bool, right: Vec<WidgetNode>) -> WidgetNode {
    let ui2 = ui.clone();
    let left: WidgetNode = if back {
        tap(ic(icon::back(), 26.0, pal::INK), move || ui2.pop())
    } else {
        wordmark()
    };
    let mut kids = vec![left];
    if let Some(t) = title {
        kids.push(gap(6.0, 0.0));
        kids.push(b(t.to_string(), size::TITLE, pal::INK));
    }
    kids.push(expanded(gap(0.0, 0.0)));
    kids.extend(right);
    Container::new()
        .height(top() + 52.0)
        .color(pal::GROUND)
        .padding(EdgeInsets::only(16.0, top() + 8.0, 16.0, 8.0))
        .child(row(14.0, kids))
        .into()
}

pub fn tab_bar(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("tabs", move || {
        let cur = ui.tab.get();
        let unread = ui.social(|s| s.unread(ui.me));
        let me = ui.social(|s| s.user(ui.me).cloned());
        let item = |t: Tab, data: IconData| {
            let ui = ui.clone();
            let on = cur == t;
            let color = if on { pal::INK } else { pal::MUTED };
            let mut glyph: WidgetNode = ic(data, 26.0, color);
            if t == Tab::Activity && unread > 0 {
                glyph = Stack::new()
                    .children(vec![
                        glyph,
                        Positioned::new()
                            .right(-2.0)
                            .top(-2.0)
                            .child(
                                Container::new()
                                    .width(9.0)
                                    .height(9.0)
                                    .radius(5.0)
                                    .color(pal::LIKE),
                            )
                            .into(),
                    ])
                    .into();
            }
            if t == Tab::Profile {
                if let Some(u) = &me {
                    glyph = Container::new()
                        .radius(15.0)
                        .border(Border::new(
                            if on {
                                pal::INK
                            } else {
                                Color::rgba(0, 0, 0, 0)
                            },
                            2.0,
                        ))
                        .padding(EdgeInsets::all(1.5))
                        .child(avatar(&u.handle, &u.name, 24.0))
                        .into();
                }
            }
            if t == Tab::Create {
                glyph = Container::new()
                    .width(44.0)
                    .height(32.0)
                    .radius(10.0)
                    .gradient(
                        Gradient::horizontal().with_stops(&[(0.0, pal::ACCENT), (1.0, pal::LIKE)]),
                    )
                    .alignment(Alignment::CENTER)
                    .child(ic(icon::plus(), 22.0, Color::WHITE))
                    .into();
            }
            expanded(tap(
                Container::new()
                    .height(TAB_BAR)
                    .alignment(Alignment::CENTER)
                    .child(glyph),
                move || ui.go_tab(t),
            ))
        };
        // Above the gesture bar, on a phone that has one.
        Container::new()
            .height(TAB_BAR + surface().bottom)
            .padding(EdgeInsets::only(0.0, 0.0, 0.0, surface().bottom))
            .color(pal::GROUND)
            .border(Border::new(pal::LINE, 0.5))
            .child(row(
                0.0,
                vec![
                    item(Tab::Home, icon::home()),
                    item(Tab::Explore, icon::search()),
                    item(Tab::Create, icon::plus()),
                    item(Tab::Activity, icon::bell()),
                    item(Tab::Profile, icon::person()),
                ],
            ))
            .into()
    })
    .into()
}

pub fn toast(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("toast", move || {
        let Some(msg) = ui.toast.get() else {
            return gap(0.0, 0.0);
        };
        let ui2 = ui.clone();
        tap(
            Container::new()
                .color(pal::SURFACE2)
                .radius(14.0)
                .padding(EdgeInsets::symmetric(16.0, 12.0))
                .border(Border::new(pal::LINE, 1.0))
                .child(t(msg, size::BODY, pal::INK)),
            move || ui2.toast.set(None),
        )
    })
    .into()
}

// ── feed ─────────────────────────────────────────────────────────

pub fn home(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    let bell_ui = ui.clone();
    let header = top_bar(
        &ui,
        None,
        false,
        vec![tap(ic(icon::bell(), 24.0, pal::INK), move || {
            bell_ui.go_tab(Tab::Activity)
        })],
    );
    let list_ui = ui.clone();
    let list: WidgetNode = Live::new("feed", move || {
        let ui = list_ui.clone();
        let _ = ui.version.get();
        let posts = ui.social(|s| s.feed(ui.me, None, 30));
        if posts.is_empty() {
            if let Some(done) = ui.sample_progress() {
                return pad(
                    EdgeInsets::all(32.0),
                    column(
                        10.0,
                        vec![
                            b("Making a sample post", size::HEAD, pal::INK),
                            t(
                                format!(
                                    "{}% · A 3D post is being made on this phone so there is something to try. It takes a minute or two, once.",
                                    (done * 100.0).round().clamp(0.0, 99.0)
                                ),
                                size::UI,
                                pal::MUTED,
                            ),
                        ],
                    ),
                );
            }
            return pad(
                EdgeInsets::all(32.0),
                column(
                    10.0,
                    vec![
                        b("Nothing here yet", size::HEAD, pal::INK),
                        t(
                            "Follow people from Explore, or tap + to capture your first 3D post.",
                            size::UI,
                            pal::MUTED,
                        ),
                    ],
                ),
            );
        }
        // The post nearest the top of the screen is the live one. Which that
        // is, is followed per frame (`Ui::pump`), not read here: a scroll
        // offset read in this build would rebuild every card on every frame
        // of a scroll.
        let focus = ui.inner.focus.get();
        if let Some(p) = posts.get(focus.min(posts.len() - 1)) {
            ui.focus_inline(p.post.id);
        }
        let cards: Vec<WidgetNode> = posts.iter().map(|v| post_card(&ui, v)).collect();
        scroll(&ui.feed_scroll, stretch_column(0.0, cards))
    })
    .into();
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(vec![header, expanded(list)])
        .into()
}

fn mode_words(m: CaptureMode) -> &'static str {
    match m {
        CaptureMode::WalkAround => "walk-around",
        CaptureMode::TurnInPlace => "turn-in-place",
    }
}

/// One post: who, the live 3D, actions, caption.
pub fn post_card(ui: &Ui, v: &PostView) -> WidgetNode {
    let author = v.author.clone();
    let now = ui.now();
    let head_ui = ui.clone();
    let author_id = author.id;
    let mut meta = format!("3D · {}", mode_words(v.post.mode));
    if v.post.synthetic {
        meta.push_str(" · test subject");
    }
    let head = pad(
        EdgeInsets::symmetric(14.0, 10.0),
        row(
            10.0,
            vec![
                tap(avatar(&author.handle, &author.name, 34.0), {
                    let ui = head_ui.clone();
                    move || ui.push(Screen::Profile(author_id))
                }),
                expanded(column(
                    1.0,
                    vec![
                        row(
                            6.0,
                            vec![
                                b(author.handle.clone(), size::UI, pal::INK),
                                t(ago(v.post.created, now), size::BODY, pal::MUTED),
                            ],
                        ),
                        t(meta, size::SMALL, pal::MUTED),
                    ],
                )),
                ic(icon::orbit(), 20.0, pal::MUTED),
            ],
        ),
    );
    let media = post_media(ui, v);
    let actions = actions_row(ui, v);
    let caption = caption_block(ui, v);
    Container::new()
        .padding(EdgeInsets::only(0.0, 0.0, 0.0, 14.0))
        .child(stretch_column(0.0, vec![head, media, actions, caption]))
        .into()
}

fn post_media(ui: &Ui, v: &PostView) -> WidgetNode {
    let id = v.post.id;
    let media = v.post.media.clone();
    let ui = ui.clone();
    Live::new("post-media", move || {
        let live = ui
            .inline_img
            .get()
            .filter(|(p, _)| *p == id)
            .map(|(_, img)| img);
        let img = live.or_else(|| ui.poster(&media, post_w() as u32, post_h() as u32));
        let pic: WidgetNode = match img {
            Some(i) => picture(i, post_w(), post_h()),
            None => Container::new()
                .width(post_w())
                .height(post_h())
                .color(pal::SURFACE)
                .into(),
        };
        let mut layers = vec![pic];
        // A hint that this is not a photo.
        layers.push(
            Positioned::new()
                .left(12.0)
                .bottom(12.0)
                .child(chip(
                    "3D · drag to turn",
                    pal::INK,
                    Color::rgba(0, 0, 0, 150),
                ))
                .into(),
        );
        if ui.heart.get() == Some(id) {
            layers.push(
                Positioned::fill()
                    .child(Center::new().child(ic(
                        icon::heart(),
                        110.0,
                        Color::rgba(255, 255, 255, 230),
                    )))
                    .into(),
            );
        }
        let (u1, u2, u3) = (ui.clone(), ui.clone(), ui.clone());
        GestureDetector::new()
            .on_tap(move |_: TapDetails| u1.tap_post(id))
            .on_drag_start(move |_: DragDetails| u3.focus_inline(id))
            .on_drag_update(move |d: DragDetails| {
                // Sideways turns the model; the feed keeps vertical drags.
                u2.with_inline(|v| v.orbit.orbit(d.delta.dx, 0.0, post_h()));
            })
            .child(Stack::new().children(layers))
            .into()
    })
    .into()
}

fn actions_row(ui: &Ui, v: &PostView) -> WidgetNode {
    let id = v.post.id;
    let (u1, u2, u3) = (ui.clone(), ui.clone(), ui.clone());
    let heart = ic(
        icon::heart(),
        27.0,
        if v.liked { pal::LIKE } else { pal::INK },
    );
    let save = ic(
        icon::bookmark(),
        25.0,
        if v.saved { pal::WARN } else { pal::INK },
    );
    pad(
        EdgeInsets::only(12.0, 10.0, 12.0, 4.0),
        row(
            16.0,
            vec![
                tap(heart, move || u1.toggle_like(id)),
                tap(ic(icon::bubble(), 25.0, pal::INK), move || {
                    u2.push(Screen::Comments(id))
                }),
                expanded(gap(0.0, 0.0)),
                tap(save, move || u3.toggle_save(id)),
            ],
        ),
    )
}

fn caption_block(ui: &Ui, v: &PostView) -> WidgetNode {
    let id = v.post.id;
    let ui2 = ui.clone();
    let mut kids = vec![b(count(v.likes, "like", "likes"), size::BODY, pal::INK)];
    if !v.post.caption.is_empty() {
        kids.push(
            RichText::new(vec![
                Span::new(format!("{}  ", v.author.handle))
                    .weight(FontWeight::Bold)
                    .color(pal::INK),
                Span::new(v.post.caption.clone()).color(pal::INK),
            ])
            .style(TextStyle::new(size::BODY))
            .into(),
        );
    }
    if v.comments > 0 {
        let words = if v.comments == 1 {
            "View 1 comment".to_string()
        } else {
            format!("View all {} comments", v.comments)
        };
        kids.push(tap(t(words, size::BODY, pal::MUTED), move || {
            ui2.push(Screen::Comments(id))
        }));
    }
    pad(EdgeInsets::symmetric(14.0, 2.0), column(4.0, kids))
}

// ── the full-screen viewer ───────────────────────────────────────

pub fn viewer(ui: &Ui, post: PostId) -> WidgetNode {
    let ui = ui.clone();
    Live::new("viewer", move || {
        let img = ui.full_img.get();
        let pic: WidgetNode = match img {
            Some(i) => picture(i, sw(), sh()),
            None => Container::new()
                .width(sw())
                .height(sh())
                .color(pal::GROUND)
                .into(),
        };
        let v = ui.social(|s| s.post_view(ui.me, post).ok());
        let (u1, u2, u3, u4, u5) = (ui.clone(), ui.clone(), ui.clone(), ui.clone(), ui.clone());
        let last_scale = Rc::new(std::cell::Cell::new(1.0f32));
        let ls1 = Rc::clone(&last_scale);
        let ls2 = Rc::clone(&last_scale);
        let surface: WidgetNode = GestureDetector::new()
            .on_drag_update(move |d: DragDetails| {
                u1.with_full(|v| v.orbit.orbit(d.delta.dx, d.delta.dy, sh()))
            })
            .on_drag_end(move |d: DragDetails| {
                u2.with_full(|v| v.orbit.flick(d.velocity.dx, d.velocity.dy, sh()))
            })
            .on_scale_start(move |_: ScaleDetails| ls1.set(1.0))
            .on_scale_update(move |s: ScaleDetails| {
                let step = s.scale / ls2.get().max(1e-3);
                ls2.set(s.scale);
                u3.with_full(|v| {
                    v.orbit.zoom(step, (s.focal.dx, s.focal.dy), sw(), sh());
                    v.orbit.pan(s.focal_delta.dx, s.focal_delta.dy, sh());
                });
            })
            .on_scroll(move |e: ScrollEvent| {
                let k = (-e.delta.dy * 0.002).exp();
                u4.with_full(|v| v.orbit.zoom(k, (sw() * 0.5, sh() * 0.5), sw(), sh()));
            })
            .on_tap(move |_: TapDetails| {
                // Double tap: fly home.
                let now = std::time::Instant::now();
                let last = u5.inner.last_tap.get();
                if last.is_some_and(|(t, p)| p == post && now.duration_since(t).as_millis() < 320) {
                    u5.inner.last_tap.set(None);
                    u5.with_full(|v| v.orbit.go_home(0.45));
                } else {
                    u5.inner.last_tap.set(Some((now, post)));
                }
            })
            .child(pic)
            .into();
        let back_ui = ui.clone();
        let mut overlay = vec![
            Positioned::new()
                .left(14.0)
                .top(top() + 6.0)
                .child(tap(
                    Container::new()
                        .width(40.0)
                        .height(40.0)
                        .radius(20.0)
                        .color(Color::rgba(0, 0, 0, 140))
                        .alignment(Alignment::CENTER)
                        .child(ic(icon::back(), 24.0, pal::INK)),
                    move || back_ui.pop(),
                ))
                .into(),
            Positioned::new()
                .left(0.0)
                .right(0.0)
                .bottom(28.0)
                .child(Center::new().child(chip(
                    "Drag to turn · pinch to zoom · two fingers to move · double-tap to reset",
                    pal::INK,
                    Color::rgba(0, 0, 0, 150),
                )))
                .into(),
        ];
        if let Some(v) = v {
            let mut tag = format!("{} · 3D {}", v.author.handle, mode_words(v.post.mode));
            if v.post.synthetic {
                tag.push_str(" · synthetic test subject");
            }
            overlay.push(
                Positioned::new()
                    .left(64.0)
                    .top(top() + 14.0)
                    .child(chip(tag, pal::INK, Color::rgba(0, 0, 0, 140)))
                    .into(),
            );
            let near_front = ui
                .inner
                .full
                .borrow()
                .as_ref()
                .and_then(|(_, view)| {
                    let m = ui.moment(&v.post.media)?;
                    let l = m.front_loop.as_ref()?;
                    Some(three_viewer::loop_weight(
                        &view.orbit.pose(),
                        l,
                        view.orbit.target,
                    ))
                })
                .unwrap_or(0.0);
            if near_front > 0.05 {
                overlay.push(
                    Positioned::new()
                        .left(64.0)
                        .top(top() + 48.0)
                        .child(chip(
                            "● the moment is playing",
                            pal::LIKE,
                            Color::rgba(0, 0, 0, 140),
                        ))
                        .into(),
                );
            }
        }
        let mut layers = vec![surface];
        layers.extend(overlay);
        Stack::new().children(layers).into()
    })
    .into()
}

// ── comments ─────────────────────────────────────────────────────

pub fn comments(ui: &Ui, post: PostId) -> WidgetNode {
    let ui = ui.clone();
    let head = top_bar(&ui, Some("Comments"), true, vec![]);
    let list_ui = ui.clone();
    let list: WidgetNode = Live::new("comments", move || {
        let ui = list_ui.clone();
        let _ = ui.version.get();
        let now = ui.now();
        let Ok(cs) = ui.social(|s| s.comments(ui.me, post)) else {
            return pad(
                EdgeInsets::all(24.0),
                t("This post is gone.", size::UI, pal::MUTED),
            );
        };
        let pv = ui.social(|s| s.post_view(ui.me, post).ok());
        let mut rows = Vec::new();
        if let Some(v) = pv {
            if !v.post.caption.is_empty() {
                rows.push(comment_row(
                    &v.author.handle,
                    &v.author.name,
                    &v.post.caption,
                    &ago(v.post.created, now),
                ));
                rows.push(Container::new().height(0.5).color(pal::LINE).into());
            }
        }
        if cs.is_empty() {
            rows.push(pad(
                EdgeInsets::all(20.0),
                t(
                    "No comments yet. Say what you see from the side.",
                    size::UI,
                    pal::MUTED,
                ),
            ));
        }
        for (c, u) in cs {
            rows.push(comment_row(
                &u.handle,
                &u.name,
                &c.text,
                &ago(c.created, now),
            ));
        }
        scroll(&ui.page_scroll, stretch_column(0.0, rows))
    })
    .into();
    let send_ui = ui.clone();
    let field_ui = ui.clone();
    let me = ui.social(|s| s.user(ui.me).cloned());
    let input: WidgetNode = Live::new("comment-input", move || {
        let ui = field_ui.clone();
        let v = ui.comment.get();
        let send = send_ui.clone();
        let c = ui.comment.clone();
        Container::new()
            .color(pal::SURFACE)
            .padding(EdgeInsets::symmetric(14.0, 10.0))
            .child(row(
                10.0,
                vec![
                    me.as_ref()
                        .map(|u| avatar(&u.handle, &u.name, 32.0))
                        .unwrap_or_else(|| gap(32.0, 32.0)),
                    expanded(
                        Container::new()
                            .color(pal::SURFACE2)
                            .radius(18.0)
                            .padding(EdgeInsets::symmetric(14.0, 9.0))
                            .child(
                                TextField::new(v.clone())
                                    .single_line()
                                    .placeholder("Add a comment…".to_string())
                                    .placeholder_color(pal::MUTED)
                                    .size(size::UI)
                                    .color(pal::INK)
                                    .cursor(pal::ACCENT_INK, 2.0)
                                    .on_changed(Rc::new(move |x: TextEditingValue| c.set(x))),
                            ),
                    ),
                    tap(
                        b(
                            "Post",
                            size::UI,
                            if v.text.trim().is_empty() {
                                pal::MUTED
                            } else {
                                pal::ACCENT_INK
                            },
                        ),
                        move || send.send_comment(post),
                    ),
                ],
            ))
            .into()
    })
    .into();
    Container::new()
        .color(pal::GROUND)
        .child(
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(vec![
                    head,
                    expanded(list),
                    input,
                    // On the keyboard while one is up, else on the gesture bar.
                    gap(0.0, surface().keyboard.max(surface().bottom + 8.0).max(18.0)),
                ]),
        )
        .into()
}

fn comment_row(handle: &str, name: &str, text: &str, when: &str) -> WidgetNode {
    pad(
        EdgeInsets::symmetric(16.0, 10.0),
        Flex::row()
            .spacing(12.0)
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .children(vec![
                avatar(handle, name, 32.0),
                expanded(column(
                    3.0,
                    vec![
                        RichText::new(vec![
                            Span::new(format!("{handle}  "))
                                .weight(FontWeight::Bold)
                                .color(pal::INK),
                            Span::new(text.to_string()).color(pal::INK),
                        ])
                        .style(TextStyle::new(size::BODY))
                        .into(),
                        t(when.to_string(), size::SMALL, pal::MUTED),
                    ],
                )),
            ]),
    )
}

// ── explore ──────────────────────────────────────────────────────

pub fn explore(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    let search_ui = ui.clone();
    let search: WidgetNode = Live::new("search", move || {
        let ui = search_ui.clone();
        let v = ui.search.get();
        let s = ui.search.clone();
        Container::new()
            .padding(EdgeInsets::only(16.0, top() + 8.0, 16.0, 10.0))
            .child(
                Container::new()
                    .color(pal::SURFACE2)
                    .radius(12.0)
                    .padding(EdgeInsets::symmetric(12.0, 10.0))
                    .child(row(
                        10.0,
                        vec![
                            ic(icon::search(), 18.0, pal::MUTED),
                            expanded(
                                TextField::new(v)
                                    .single_line()
                                    .placeholder("Search people and #tags".to_string())
                                    .placeholder_color(pal::MUTED)
                                    .size(size::UI)
                                    .color(pal::INK)
                                    .cursor(pal::ACCENT_INK, 2.0)
                                    .on_changed(Rc::new(move |x: TextEditingValue| s.set(x))),
                            ),
                        ],
                    )),
            )
            .into()
    })
    .into();
    let body_ui = ui.clone();
    let body: WidgetNode = Live::new("explore", move || {
        let ui = body_ui.clone();
        let _ = ui.version.get();
        let q = ui.search.get().text.trim().to_string();
        if let Some(tag) = q.strip_prefix('#') {
            let posts = ui.social(|s| s.tagged(ui.me, tag));
            return scroll(&ui.page_scroll, grid(&ui, &posts, 2));
        }
        if !q.is_empty() {
            let people = ui.social(|s| s.search(ui.me, &q));
            let rows: Vec<WidgetNode> = people
                .iter()
                .map(|u| {
                    let (ui, id) = (ui.clone(), u.id);
                    tap(
                        pad(
                            EdgeInsets::symmetric(16.0, 8.0),
                            row(
                                12.0,
                                vec![
                                    avatar(&u.handle, &u.name, 44.0),
                                    column(
                                        2.0,
                                        vec![
                                            b(u.handle.clone(), size::UI, pal::INK),
                                            t(u.name.clone(), size::BODY, pal::MUTED),
                                        ],
                                    ),
                                ],
                            ),
                        ),
                        move || ui.push(Screen::Profile(id)),
                    )
                })
                .collect();
            return stretch_column(0.0, rows);
        }
        let posts = ui.social(|s| s.explore(ui.me, ui.now(), 60));
        let intro = pad(
            EdgeInsets::only(16.0, 4.0, 16.0, 12.0),
            column(
                4.0,
                vec![
                    b("Explore", size::HEAD, pal::INK),
                    t(
                        "Every post here is a real 3D capture — tap one and walk round it.",
                        size::BODY,
                        pal::MUTED,
                    ),
                ],
            ),
        );
        scroll(
            &ui.page_scroll,
            stretch_column(0.0, vec![intro, grid(&ui, &posts, 2)]),
        )
    })
    .into();
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(vec![search, expanded(body)])
        .into()
}

/// A grid of post stills; each opens the viewer.
fn grid(ui: &Ui, posts: &[PostView], cols: u32) -> WidgetNode {
    let gapw = 2.0;
    let cell_w = ((sw() - gapw * (cols - 1) as f32) / cols as f32).floor();
    let cell_h = (cell_w * if cols == 2 { 1.333 } else { 1.25 }).floor();
    let mut rows = Vec::new();
    for chunk in posts.chunks(cols as usize) {
        let mut cells = Vec::new();
        for v in chunk {
            let (ui2, id) = (ui.clone(), v.post.id);
            let img = ui.poster(&v.post.media, cell_w as u32, cell_h as u32);
            let pic: WidgetNode = match img {
                Some(i) => picture(i, cell_w, cell_h),
                None => Container::new()
                    .width(cell_w)
                    .height(cell_h)
                    .color(pal::SURFACE)
                    .into(),
            };
            let cell = Stack::new().children(vec![
                pic,
                Positioned::new()
                    .right(8.0)
                    .top(8.0)
                    .child(ic(icon::cube(), 18.0, Color::rgba(255, 255, 255, 220)))
                    .into(),
                Positioned::new()
                    .left(8.0)
                    .bottom(8.0)
                    .child(
                        Container::new()
                            .color(Color::rgba(0, 0, 0, 140))
                            .radius(10.0)
                            .padding(EdgeInsets::symmetric(8.0, 4.0))
                            .child(row(
                                4.0,
                                vec![
                                    ic(icon::heart(), 13.0, pal::INK),
                                    b(v.likes.to_string(), size::SMALL, pal::INK),
                                ],
                            )),
                    )
                    .into(),
            ]);
            cells.push(tap(cell, move || ui2.open_viewer(id)));
        }
        rows.push(Flex::row().spacing(gapw).children(cells).into());
    }
    Flex::column()
        .spacing(gapw)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(rows)
        .into()
}

// ── profile ──────────────────────────────────────────────────────

pub fn profile(ui: &Ui, user: UserId, own_tab: bool) -> WidgetNode {
    let ui = ui.clone();
    let handle = ui
        .social(|s| s.user(user).map(|u| u.handle.clone()))
        .unwrap_or_default();
    let head = top_bar(&ui, Some(&handle), !own_tab, vec![]);
    let body_ui = ui.clone();
    let body: WidgetNode = Live::new("profile", move || {
        let ui = body_ui.clone();
        let _ = ui.version.get();
        let Ok(p) = ui.social(|s| s.profile(ui.me, user)) else {
            return pad(
                EdgeInsets::all(24.0),
                t("This account isn't available.", size::UI, pal::MUTED),
            );
        };
        // A narrow phone gets a smaller picture and smaller labels, so the
        // three counts still sit beside it on one line.
        let narrow = sw() < 340.0;
        let (side, between, label_size) = if narrow {
            (60.0, 12.0, size::SMALL)
        } else {
            (84.0, 24.0, size::BODY)
        };
        let stat = |n: usize, label: &str| {
            expanded(
                Flex::column()
                    .cross_axis_alignment(CrossAxisAlignment::Center)
                    .children(vec![
                        b(n.to_string(), size::TITLE, pal::INK),
                        t(label.to_string(), label_size, pal::MUTED),
                    ]),
            )
        };
        let mut kids = vec![pad(
            EdgeInsets::only(16.0, 8.0, 16.0, 8.0),
            row(
                between,
                vec![
                    avatar(&p.user.handle, &p.user.name, side),
                    expanded(Flex::row().children(vec![
                        stat(p.posts, "posts"),
                        stat(p.followers, "followers"),
                        stat(p.following, "following"),
                    ])),
                ],
            ),
        )];
        let mut about = vec![b(p.user.name.clone(), size::UI, pal::INK)];
        if !p.user.bio.is_empty() {
            about.push(t(p.user.bio.clone(), size::BODY, pal::INK));
        }
        kids.push(pad(EdgeInsets::symmetric(16.0, 2.0), column(3.0, about)));
        // Follow / edit button.
        let action: WidgetNode = if user == ui.me {
            button("Edit profile", false, true, || {})
        } else {
            let ui2 = ui.clone();
            let me = ui.me;
            let (label, primary) = if p.you_follow {
                ("Following", false)
            } else if p.requested {
                ("Requested", false)
            } else if p.follows_you {
                ("Follow back", true)
            } else {
                ("Follow", true)
            };
            let following = p.you_follow || p.requested;
            button(label, primary, true, move || {
                let at = ui2.now();
                ui2.act(if following {
                    Op::Unfollow { by: me, who: user }
                } else {
                    Op::Follow {
                        by: me,
                        who: user,
                        at,
                    }
                });
            })
        };
        kids.push(pad(
            EdgeInsets::only(16.0, 12.0, 16.0, 14.0),
            stretch_column(0.0, vec![action]),
        ));
        if p.visible {
            let posts = ui.social(|s| s.posts_by(ui.me, user));
            if posts.is_empty() {
                kids.push(pad(
                    EdgeInsets::all(32.0),
                    column(
                        6.0,
                        vec![
                            b("No posts yet", size::TITLE, pal::INK),
                            t("3D captures will show up here.", size::BODY, pal::MUTED),
                        ],
                    ),
                ));
            } else {
                kids.push(grid(&ui, &posts, 3));
            }
        } else {
            kids.push(pad(
                EdgeInsets::all(32.0),
                column(
                    6.0,
                    vec![
                        b("This account is private", size::TITLE, pal::INK),
                        t("Follow to see their 3D posts.", size::BODY, pal::MUTED),
                    ],
                ),
            ));
        }
        scroll(&ui.page_scroll, stretch_column(0.0, kids))
    })
    .into();
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(vec![head, expanded(body)])
        .into()
}

// ── activity ─────────────────────────────────────────────────────

pub fn activity(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    let head = top_bar(&ui, Some("Activity"), false, vec![]);
    let body_ui = ui.clone();
    let body: WidgetNode = Live::new("activity", move || {
        let ui = body_ui.clone();
        let _ = ui.version.get();
        let now = ui.now();
        let notes = ui.social(|s| s.notifications(ui.me));
        let mut rows = Vec::new();
        let requests = ui.social(|s| s.follow_requests(ui.me));
        for r in requests {
            let (u1, u2, me, rid) = (ui.clone(), ui.clone(), ui.me, r.id);
            rows.push(pad(
                EdgeInsets::symmetric(16.0, 10.0),
                row(
                    10.0,
                    vec![
                        avatar(&r.handle, &r.name, 40.0),
                        expanded(t(
                            format!("{} wants to follow you", r.handle),
                            size::BODY,
                            pal::INK,
                        )),
                        button("Confirm", true, true, move || {
                            let at = u1.now();
                            u1.act(Op::Approve {
                                owner: me,
                                requester: rid,
                                at,
                            });
                        }),
                        button("Delete", false, true, move || {
                            u2.act(Op::Decline {
                                owner: me,
                                requester: rid,
                            });
                        }),
                    ],
                ),
            ));
        }
        if notes.is_empty() && rows.is_empty() {
            rows.push(pad(
                EdgeInsets::all(32.0),
                column(
                    6.0,
                    vec![
                        b("Quiet for now", size::TITLE, pal::INK),
                        t(
                            "Likes, comments and follows show up here.",
                            size::BODY,
                            pal::MUTED,
                        ),
                    ],
                ),
            ));
        }
        for n in notes {
            let (by, words, post) = match n.notice {
                Notice::Liked { by, post } => (by, "liked your 3D post.".to_string(), Some(post)),
                Notice::Commented { by, post, comment } => {
                    let text = ui.social(|s| {
                        s.comments(ui.me, post).ok().and_then(|cs| {
                            cs.into_iter()
                                .find(|(c, _)| c.id == comment)
                                .map(|(c, _)| c.text)
                        })
                    });
                    (
                        by,
                        format!("commented: {}", text.unwrap_or_default()),
                        Some(post),
                    )
                }
                Notice::Followed { by } => (by, "started following you.".into(), None),
                Notice::FollowRequest { by } => (by, "asked to follow you.".into(), None),
                Notice::RequestApproved { by } => {
                    (by, "accepted your follow request.".into(), None)
                }
                Notice::Mentioned { by, post } => (by, "mentioned you.".into(), Some(post)),
            };
            let Some(u) = ui.social(|s| s.user(by).cloned()) else {
                continue;
            };
            let mut kids = vec![
                avatar(&u.handle, &u.name, 40.0),
                expanded(
                    RichText::new(vec![
                        Span::new(format!("{} ", u.handle))
                            .weight(FontWeight::Bold)
                            .color(pal::INK),
                        Span::new(format!("{words} ")).color(pal::INK),
                        Span::new(ago(n.at, now)).color(pal::MUTED),
                    ])
                    .style(TextStyle::new(size::BODY)),
                ),
            ];
            if let Some(pid) = post {
                if let Some(media) = ui.social(|s| s.post(pid).map(|p| p.media.clone())) {
                    if let Some(img) = ui.poster(&media, 44, 55) {
                        let ui2 = ui.clone();
                        kids.push(tap(
                            Clip::rounded(4.0).child(picture(img, 44.0, 55.0)),
                            move || ui2.open_viewer(pid),
                        ));
                    }
                }
            }
            let mut bg = Container::new().padding(EdgeInsets::symmetric(16.0, 10.0));
            if !n.read {
                bg = bg.color(pal::SURFACE);
            }
            rows.push(bg.child(row(12.0, kids)).into());
        }
        scroll(&ui.page_scroll, stretch_column(0.0, rows))
    })
    .into();
    Flex::column()
        .cross_axis_alignment(CrossAxisAlignment::Stretch)
        .children(vec![head, expanded(body)])
        .into()
}

// ── create ───────────────────────────────────────────────────────

pub fn capture(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("capture", move || {
        let v = ui.cap.get();
        if v.guidance.is_none() && ui.inner.capture.borrow().is_none() {
            return capture_intro(&ui);
        }
        capture_live(&ui, &v)
    })
    .into()
}

fn mode_card(ui: &Ui, mode: CaptureMode, title: &str, body: &str) -> WidgetNode {
    let ui2 = ui.clone();
    let on = ui.mode.get() == mode;
    tap(
        Container::new()
            .color(if on { pal::SURFACE2 } else { pal::SURFACE })
            .radius(18.0)
            .border(Border::new(
                if on { pal::ACCENT } else { pal::LINE },
                if on { 2.0 } else { 1.0 },
            ))
            .padding(EdgeInsets::all(16.0))
            .child(row(
                14.0,
                vec![
                    Container::new()
                        .width(54.0)
                        .height(54.0)
                        .radius(14.0)
                        .color(if on { pal::ACCENT } else { pal::SURFACE2 })
                        .alignment(Alignment::CENTER)
                        .child(ic(
                            if mode == CaptureMode::WalkAround {
                                icon::orbit()
                            } else {
                                icon::cube()
                            },
                            28.0,
                            Color::WHITE,
                        ))
                        .into(),
                    expanded(column(
                        4.0,
                        vec![
                            b(title.to_string(), size::TITLE, pal::INK),
                            t(body.to_string(), size::BODY, pal::MUTED),
                        ],
                    )),
                ],
            )),
        move || {
            ui2.mode.set(mode);
            ui2.start_capture_intro();
        },
    )
}

fn capture_intro(ui: &Ui) -> WidgetNode {
    let back_ui = ui.clone();
    let start_ui = ui.clone();
    let head = Container::new()
        .padding(EdgeInsets::only(16.0, top() + 8.0, 16.0, 8.0))
        .child(row(
            12.0,
            vec![
                tap(ic(icon::back(), 26.0, pal::INK), move || {
                    back_ui.cancel_capture()
                }),
                b("New 3D post", size::TITLE, pal::INK),
            ],
        ))
        .into();
    let body = pad(
        EdgeInsets::all(16.0),
        stretch_column(
            14.0,
            vec![
                column(
                    6.0,
                    vec![
                        b("Capture every side", size::DISPLAY, pal::INK),
                        t("Posts on 3 are real 3D models — viewers can walk all the way round, zoom in and pan, like a model in Blender. So they're captured here, with a guided capture: about a minute, two slow circles.", size::UI, pal::MUTED),
                    ],
                ),
                mode_card(ui, CaptureMode::WalkAround, "Walk around them", "They hold still; you circle them twice — once at chest height, once from above."),
                mode_card(ui, CaptureMode::TurnInPlace, "They turn in place", "Phone on a stand. They turn slowly on the spot, twice. Works for selfies."),
                Container::new()
                    .color(pal::SURFACE)
                    .radius(14.0)
                    .padding(EdgeInsets::all(14.0))
                    .child(column(
                        6.0,
                        vec![
                            b("First, the moment", size::UI, pal::INK),
                            t("You'll hold still for two seconds facing them — smile! That clip plays on the model whenever someone views it from the front.", size::BODY, pal::MUTED),
                        ],
                    ))
                    .into(),
                gap(0.0, 6.0),
                button(
                    if crate::capture::has_camera() { "Start capture" } else { "Start a practice capture" },
                    true,
                    true,
                    move || start_ui.start_capture(),
                ),
                t(
                    if crate::capture::has_camera() {
                        "Stand about a metre and a half away, in even light. Everything is built on this phone."
                    } else {
                        "Capturing a person needs an iPhone or iPad with a LiDAR depth sensor. Here you can practise: the same guided capture, filming a made-up figure."
                    },
                    size::SMALL,
                    pal::MUTED,
                ),
            ],
        ),
    );
    // The words scroll under the header: on a short phone they are longer
    // than the screen, and "Start capture" must still be reachable.
    Container::new()
        .color(pal::GROUND)
        .child(stretch_column(
            0.0,
            vec![head, expanded(scroll(&ui.page_scroll, body))],
        ))
        .into()
}

/// The ring of target angles, seen from above: green where filled, the
/// camera's place marked.
fn rings(g: &three_capture::Guidance, side: f32) -> WidgetNode {
    let mut layers: Vec<WidgetNode> = vec![gap(side, side)];
    let c = side / 2.0;
    for (ri, ring) in g.filled.iter().enumerate() {
        let r = if ri == 0 { c - 12.0 } else { c - 34.0 };
        let n = ring.len();
        for (i, f) in ring.iter().enumerate() {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            // Angle 0 = front (bottom of the dial: you start there).
            let (x, y) = (c - a.sin() * r, c + a.cos() * r);
            let d = if ri == 0 { 10.0 } else { 8.0 };
            let col = if *f {
                pal::GOOD
            } else {
                Color::rgba(255, 255, 255, 60)
            };
            layers.push(
                Positioned::new()
                    .left(x - d / 2.0)
                    .top(y - d / 2.0)
                    .child(
                        Container::new()
                            .width(d)
                            .height(d)
                            .radius(d / 2.0)
                            .color(col),
                    )
                    .into(),
            );
        }
    }
    if let Some(a) = g.azimuth {
        let r = c - 12.0;
        let (x, y) = (c - a.sin() * r, c + a.cos() * r);
        layers.push(
            Positioned::new()
                .left(x - 9.0)
                .top(y - 9.0)
                .child(
                    Container::new()
                        .width(18.0)
                        .height(18.0)
                        .radius(9.0)
                        .color(pal::ACCENT)
                        .border(Border::new(Color::WHITE, 2.0)),
                )
                .into(),
        );
    }
    layers.push(
        Positioned::new()
            .left(c - 14.0)
            .top(c - 14.0)
            .child(ic(icon::person(), 28.0, Color::rgba(255, 255, 255, 180)))
            .into(),
    );
    Stack::new().children(layers).into()
}

fn capture_live(ui: &Ui, v: &CaptureView) -> WidgetNode {
    let preview: WidgetNode = match &v.preview {
        Some(i) => picture(i.clone(), sw(), sh()),
        None => Container::new()
            .width(sw())
            .height(sh())
            .color(Color::BLACK)
            .into(),
    };
    let (prompt, phase, can_finish, progress) = match &v.guidance {
        Some(g) => (
            g.prompt.text(v.mode).to_string(),
            g.phase,
            g.can_finish,
            (g.ring_progress(0), g.ring_progress(1)),
        ),
        None => (
            "Starting the camera…".to_string(),
            Phase::Aim,
            false,
            (0.0, 0.0),
        ),
    };
    let urgent = matches!(
        v.guidance.as_ref().map(|g| g.prompt),
        Some(
            Prompt::SlowDown
                | Prompt::LostTracking
                | Prompt::SubjectMoved
                | Prompt::TooClose
                | Prompt::TooFar
                | Prompt::MomentRestarted
        )
    );
    let (cancel_ui, finish_ui) = (ui.clone(), ui.clone());
    let mut layers = vec![preview];
    // Dim the top and bottom for legibility.
    layers.push(
        Positioned::new()
            .left(0.0)
            .right(0.0)
            .top(0.0)
            .child(
                Container::new()
                    .height(220.0)
                    .gradient(Gradient::vertical().with_stops(&[
                        (0.0, Color::rgba(0, 0, 0, 200)),
                        (1.0, Color::rgba(0, 0, 0, 0)),
                    ])),
            )
            .into(),
    );
    layers.push(
        Positioned::new()
            .left(0.0)
            .right(0.0)
            .bottom(0.0)
            .child(
                Container::new()
                    .height(330.0)
                    .gradient(Gradient::vertical().with_stops(&[
                        (0.0, Color::rgba(0, 0, 0, 0)),
                        (1.0, Color::rgba(0, 0, 0, 220)),
                    ])),
            )
            .into(),
    );
    layers.push(
        Positioned::new()
            .left(16.0)
            .right(16.0)
            .top(top() + 6.0)
            .child(stretch_column(
                10.0,
                vec![
                    row(
                        10.0,
                        vec![
                            tap(ic(icon::back(), 26.0, pal::INK), move || {
                                cancel_ui.cancel_capture()
                            }),
                            chip(
                                phase_label(phase),
                                Color::WHITE,
                                if phase == Phase::Done {
                                    pal::GOOD
                                } else {
                                    pal::ACCENT
                                },
                            ),
                            expanded(gap(0.0, 0.0)),
                            chip(
                                format!("{:.0}% · {:.0}%", progress.0 * 100.0, progress.1 * 100.0),
                                pal::INK,
                                Color::rgba(0, 0, 0, 140),
                            ),
                        ],
                    ),
                    Container::new()
                        .color(if urgent {
                            pal::WARN.with_alpha(235)
                        } else {
                            Color::rgba(0, 0, 0, 150)
                        })
                        .radius(14.0)
                        .padding(EdgeInsets::symmetric(14.0, 10.0))
                        .child(b(
                            prompt,
                            size::TITLE,
                            if urgent { Color::BLACK } else { Color::WHITE },
                        ))
                        .into(),
                ],
            ))
            .into(),
    );
    if let Some(g) = &v.guidance {
        layers.push(
            Positioned::new()
                .left((sw() - 170.0) / 2.0)
                .bottom(118.0)
                .child(rings(g, 170.0))
                .into(),
        );
    }
    layers.push(
        Positioned::new()
            .left(24.0)
            .right(24.0)
            .bottom(40.0)
            .child(stretch_column(
                8.0,
                vec![
                    button(
                        if phase == Phase::Done {
                            "Build my 3D post"
                        } else {
                            "Finish"
                        },
                        true,
                        can_finish,
                        move || finish_ui.finish_capture(),
                    ),
                    Center::new()
                        .child(t(
                            if crate::capture::has_camera() {
                                "Built on this phone"
                            } else {
                                "Practice · a made-up figure"
                            },
                            size::SMALL,
                            Color::rgba(255, 255, 255, 150),
                        ))
                        .into(),
                ],
            ))
            .into(),
    );
    Stack::new().children(layers).into()
}

pub fn processing(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    Live::new("processing", move || {
        let v = ui.cap.get();
        let back = ui.clone();
        if let Some(e) = &v.error {
            return pad(
                EdgeInsets::only(24.0, top() + 40.0, 24.0, 24.0),
                stretch_column(
                    14.0,
                    vec![
                        b("That capture didn't work", size::HEAD, pal::INK),
                        t(e.clone(), size::UI, pal::MUTED),
                        button("Try again", true, true, move || back.pop()),
                    ],
                ),
            );
        }
        let bar_w = sw() - 64.0;
        Container::new()
            .color(pal::GROUND)
            .padding(EdgeInsets::only(32.0, top() + 140.0, 32.0, 24.0))
            .child(stretch_column(
                18.0,
                vec![
                    Center::new()
                        .child(ic(icon::cube(), 72.0, pal::ACCENT))
                        .into(),
                    Center::new()
                        .child(b("Building your 3D post", size::HEAD, pal::INK))
                        .into(),
                    Center::new()
                        .child(t(
                            if v.stage.is_empty() {
                                "Getting ready"
                            } else {
                                v.stage
                            },
                            size::UI,
                            pal::MUTED,
                        ))
                        .into(),
                    Stack::new()
                        .children(vec![
                            Container::new()
                                .width(bar_w)
                                .height(6.0)
                                .radius(3.0)
                                .color(pal::SURFACE2)
                                .into(),
                            Container::new()
                                .width((bar_w * v.progress).max(6.0))
                                .height(6.0)
                                .radius(3.0)
                                .gradient(
                                    Gradient::horizontal()
                                        .with_stops(&[(0.0, pal::ACCENT), (1.0, pal::LIKE)]),
                                )
                                .into(),
                        ])
                        .into(),
                    Center::new()
                        .child(t(
                            "On the phone — nothing leaves it until you share.",
                            size::SMALL,
                            pal::MUTED,
                        ))
                        .into(),
                ],
            ))
            .into()
    })
    .into()
}

pub fn compose(ui: &Ui) -> WidgetNode {
    let ui = ui.clone();
    let back_ui = ui.clone();
    let share_ui = ui.clone();
    let head = Container::new()
        .padding(EdgeInsets::only(16.0, top() + 8.0, 16.0, 8.0))
        .child(row(
            12.0,
            vec![
                tap(ic(icon::back(), 26.0, pal::INK), move || back_ui.pop()),
                b("New 3D post", size::TITLE, pal::INK),
                expanded(gap(0.0, 0.0)),
                tap(b("Share", size::UI, pal::ACCENT_INK), move || {
                    share_ui.share_draft()
                }),
            ],
        ))
        .into();
    let img_ui = ui.clone();
    let preview: WidgetNode = Live::new("draft", move || match img_ui.draft_img.get() {
        Some(i) => picture(i, post_w(), post_h()),
        None => gap(post_w(), post_h()),
    })
    .into();
    let field_ui = ui.clone();
    let field: WidgetNode = Live::new("caption", move || {
        let v = field_ui.caption.get();
        let c = field_ui.caption.clone();
        Container::new()
            .padding(EdgeInsets::all(16.0))
            .child(
                TextField::new(v)
                    .placeholder("Write a caption… #tags and @mentions work".to_string())
                    .placeholder_color(pal::MUTED)
                    .size(size::UI)
                    .color(pal::INK)
                    .cursor(pal::ACCENT_INK, 2.0)
                    .on_changed(Rc::new(move |x: TextEditingValue| c.set(x))),
            )
            .into()
    })
    .into();
    let facts = {
        let d = ui.inner.draft.borrow();
        d.as_ref().map(|(bytes, m)| {
            let p = &m.provenance;
            t(
                format!(
                    "{} triangles · {:.0}% of the way round · {} · {} · {:.1} MB",
                    m.mesh.triangle_count(),
                    p.coverage * 100.0,
                    if m.front_loop.is_some() {
                        "with the moment"
                    } else {
                        "no moment"
                    },
                    if m.surroundings.is_some() {
                        "with the place around them"
                    } else {
                        "subject only"
                    },
                    bytes.len() as f64 / 1e6
                ),
                size::SMALL,
                pal::MUTED,
            )
        })
    };
    // The caption above the picture: under it, a phone's keyboard would
    // cover the line being typed.
    let mut kids = vec![head, field, preview];
    if let Some(f) = facts {
        kids.push(pad(EdgeInsets::symmetric(16.0, 0.0), f));
    }
    Container::new()
        .color(pal::GROUND)
        .child(stretch_column(0.0, kids))
        .into()
}
