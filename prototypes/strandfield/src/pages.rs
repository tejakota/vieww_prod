//! The twelve sections, and the sign-in screen's live preview. Each reads the
//! model and calls its rules; none of them holds a rule of its own.

use strand_kit::{
    area, avatar, banner, bar, boxed, boxed_css, btn, chip, cls, col, columns, count, display,
    divider, donut, draggable, drop_zone, empty, fill, grid, icon, icon_sized, item, item_led,
    leaf, leaf_css, legend, live_pill, muted, panel, pill, ring, row, section, slider, strong,
    tick, toggle, txt, wrap, Kind, Tone, BAD, GOOD, INK, MUTED, ON_BRAND, RAIL_HI, WARN,
};
use vieww::foundation::FontWeight;
use vieww::prelude::*;
use vieww_platform_web_dom::{Styled, Tag};

use crate::model::{
    usd, Model, QuoteState, Stage, Trade, DEPOT, LABOUR_RATE, NOW, PLAN_MONTHS, WEEK,
};
use crate::{St, PAGES};

// ---------- shared pieces ----------

const fn tone(trade: Trade) -> Tone {
    match trade {
        Trade::Hvac => Tone::C1,
        Trade::Pool => Tone::C2,
        Trade::Pest => Tone::C3,
    }
}

const fn glyph(trade: Trade) -> &'static str {
    match trade {
        Trade::Hvac => "thermometer-sun",
        Trade::Pool => "waves",
        Trade::Pest => "bug",
    }
}

const fn stage_tone(stage: Stage) -> Tone {
    match stage {
        Stage::Unassigned => Tone::Bad,
        Stage::Scheduled => Tone::Info,
        Stage::OnTheWay | Stage::OnSite => Tone::Warn,
        Stage::Done => Tone::Good,
    }
}

fn first(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn trade_pill(trade: Trade) -> WidgetNode {
    let t = tone(trade);
    boxed(
        format!("pill {}", t.class()),
        row(
            vec![
                icon_sized(glyph(trade), 13.0, t.ink()),
                txt(trade.name(), 12.5, t.ink())
                    .weight(FontWeight::Medium)
                    .into(),
            ],
            5.0,
        ),
    )
}

fn stage_pill(stage: Stage) -> WidgetNode {
    if matches!(stage, Stage::OnTheWay | Stage::OnSite) {
        live_pill(stage.name(), stage_tone(stage))
    } else {
        pill(stage.name(), stage_tone(stage))
    }
}

/// A job as a work ticket: a stripe in its trade's colour, what and where.
fn ticket(m: &Model, j: usize, grip: bool) -> WidgetNode {
    let job = &m.jobs[j];
    let c = &m.customers[job.customer];
    let mut cells = Vec::new();
    if grip {
        cells.push(
            Tag::new("div", boxed("grip", icon("grip-vertical")))
                .attr("data-grip", "1")
                .into(),
        );
    }
    cells.push(fill(col(
        vec![
            strong(format!("{} · {}", job.id, job.title), 15.0),
            muted(format!("{}, {}", c.name, c.address)),
            wrap(
                vec![trade_pill(job.trade), pill(job.window, Tone::Plain)],
                6.0,
            ),
        ],
        5.0,
    )));
    boxed(
        format!("ticket {}", tone(job.trade).class()),
        row(cells, 8.0),
    )
}

const DAY_START: f32 = 7.0;
const DAY_HOURS: f32 = 10.0;

fn at_hour(h: f32) -> f32 {
    ((h - DAY_START) / DAY_HOURS * 100.0).clamp(0.0, 100.0)
}

/// The day as lanes, one per technician, with their jobs as blocks. With
/// `drop`, each lane accepts a dragged ticket.
fn lanes(m: &Model, drop: bool) -> WidgetNode {
    let hours: Vec<WidgetNode> = (0..=5)
        .map(|i| {
            let h = 7 + i * 2;
            let text = match h {
                12 => "noon".to_owned(),
                h if h < 12 => format!("{h} am"),
                h => format!("{} pm", h - 12),
            };
            boxed_css(
                "hour",
                format!("left:{:.1}%", at_hour(h as f32)),
                txt(text, 11.5, MUTED),
            )
        })
        .collect();
    let mut rows = vec![row(
        vec![leaf("lane-head"), fill(boxed("hours", row(hours, 0.0)))],
        0.0,
    )];
    for (t, tech) in m.techs.iter().enumerate() {
        let mut blocks: Vec<WidgetNode> = m
            .jobs
            .iter()
            .filter(|j| j.tech == Some(t))
            .map(|j| {
                let stage = match j.stage {
                    Stage::Done => "is-done",
                    Stage::OnTheWay | Stage::OnSite => "is-live",
                    _ => "is-planned",
                };
                boxed_css(
                    format!("block {} {stage}", tone(j.trade).class()),
                    format!(
                        "position:absolute;left:{:.2}%;width:{:.2}%",
                        at_hour(j.start),
                        j.hours / DAY_HOURS * 100.0
                    ),
                    txt(j.title.clone(), 12.5, ON_BRAND)
                        .weight(FontWeight::Medium)
                        .max_lines(1),
                )
            })
            .collect();
        blocks.push(leaf_css(
            "now-line",
            format!("position:absolute;left:{:.2}%", at_hour(NOW)),
        ));
        let expired = tech.expires_in < 0;
        let load = m.load(t);
        let head = boxed(
            "lane-head",
            row(
                vec![
                    avatar(tech.name, 30.0),
                    fill(col(
                        vec![
                            txt(tech.name, 13.5, INK)
                                .weight(FontWeight::Medium)
                                .max_lines(1)
                                .into(),
                            txt(
                                if expired {
                                    "Licence expired".to_owned()
                                } else {
                                    plural(load, "open job", "open jobs")
                                },
                                12.0,
                                if expired { BAD } else { MUTED },
                            )
                            .max_lines(1)
                            .into(),
                        ],
                        0.0,
                    )),
                ],
                8.0,
            ),
        );
        let lane = row(vec![head, fill(boxed("lane-track", row(blocks, 0.0)))], 0.0);
        rows.push(if drop {
            drop_zone(t, "lane", lane)
        } else {
            boxed("lane", lane)
        });
    }
    boxed("lanes noswipe", boxed("lanes-inner", col(rows, 6.0)))
}

fn place(p: (f32, f32)) -> String {
    format!("left:{:.2}%;top:{:.2}%", p.0 / 160.0 * 100.0, p.1)
}

/// The service area: customers with work today, the yard, and each truck.
fn map(m: &Model) -> WidgetNode {
    let mut on: Vec<WidgetNode> = [
        ("Tempe", (16.0, 26.0)),
        ("Mesa", (62.0, 14.0)),
        ("Chandler", (30.0, 86.0)),
        ("Gilbert", (100.0, 70.0)),
        ("Queen Creek", (126.0, 94.0)),
    ]
    .iter()
    .map(|(name, p)| {
        boxed_css(
            "map-label",
            place(*p),
            txt(*name, 11.5, MUTED).weight(FontWeight::Medium),
        )
    })
    .collect();
    on.push(boxed_css("map-yard", place(DEPOT), icon("wrench")));
    for j in m
        .jobs
        .iter()
        .filter(|j| matches!(j.stage, Stage::Scheduled | Stage::OnTheWay))
    {
        let Some(t) = j.tech else { continue };
        let (from, to) = (m.truck(t), m.customers[j.customer].at);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        on.push(leaf_css(
            format!(
                "route {} {}",
                tone(j.trade).class(),
                if j.stage == Stage::OnTheWay {
                    "is-live"
                } else {
                    ""
                }
            ),
            // Length and angle twice: first for a 16:10 map, then, where the
            // browser can work it out, from the map's real shape.
            format!(
                "{};width:{:.2}%;transform:rotate({:.2}deg);width:hypot({a:.3}cqw,{b:.3}cqh);transform:rotate(atan2({b:.3}cqh,{a:.3}cqw))",
                place(from),
                dx.hypot(dy) / 160.0 * 100.0,
                dy.atan2(dx).to_degrees(),
                a = dx / 160.0 * 100.0,
                b = dy
            ),
        ));
    }
    for j in &m.jobs {
        let stage = match j.stage {
            Stage::Done => "is-done",
            Stage::Unassigned => "is-waiting",
            Stage::OnSite => "is-live",
            _ => "",
        };
        on.push(boxed_css(
            format!("pin {} {stage}", tone(j.trade).class()),
            place(m.customers[j.customer].at),
            icon(glyph(j.trade)),
        ));
    }
    for (t, tech) in m.techs.iter().enumerate() {
        on.push(boxed_css(
            "truck",
            place(m.truck(t)),
            avatar(tech.name, 26.0),
        ));
    }
    boxed("map noswipe", row(on, 0.0))
}

fn map_key() -> WidgetNode {
    wrap(
        vec![
            legend(Trade::Hvac.name(), Tone::C1),
            legend(Trade::Pool.name(), Tone::C2),
            legend(Trade::Pest.name(), Tone::C3),
        ],
        14.0,
    )
}

/// A section's widgets.
#[must_use]
pub fn view(st: &St, page: usize, wide: bool) -> Vec<WidgetNode> {
    let m = st.m.get();
    match page {
        0 => today(st, &m, wide),
        1 => requests(st, &m),
        2 => dispatch(st, &m, wide),
        3 => technician(st, &m, wide),
        4 => quotes(st, &m, wide),
        5 => invoices(st, &m, wide),
        6 => plans(st, &m, wide),
        7 => inventory(st, &m),
        8 => messages(&m),
        9 => team(st, &m, wide),
        10 => customers(st, &m),
        _ => activity(&m),
    }
}

/// The sign-in screen's preview: the real map and day, playing a job from
/// waiting to invoiced.
#[must_use]
pub fn preview(step: i32, wide: bool) -> WidgetNode {
    let (m, said) = Model::demo(step);
    let n = step.rem_euclid(6) as usize;
    // The job the story follows, as the office sees it.
    let job = &m.jobs[2];
    let mut cells = vec![boxed(
        format!("badge {}", tone(job.trade).class()),
        icon(glyph(job.trade)),
    )];
    cells.push(fill(col(
        vec![
            txt(format!("{} · {}", job.id, job.title), 14.0, INK)
                .weight(FontWeight::Medium)
                .max_lines(1)
                .into(),
            txt(
                job.tech.map_or("No technician yet", |t| m.techs[t].name),
                12.5,
                MUTED,
            )
            .max_lines(1)
            .into(),
        ],
        1.0,
    )));
    cells.extend(job.tech.map(|t| avatar(m.techs[t].name, 30.0)));
    cells.push(if job.invoiced {
        pill(
            &format!("Invoiced {}", usd(m.invoices[0].total)),
            Tone::Good,
        )
    } else {
        stage_pill(job.stage)
    });
    let frame = vec![map(&m), boxed("preview-job", row(cells, 10.0))];
    let dots: Vec<WidgetNode> = (0..6)
        .map(|i| leaf(if i == n { "dot-step on" } else { "dot-step" }))
        .collect();
    boxed(
        "preview",
        col(
            vec![
                boxed("preview-frame", col(frame, 12.0)),
                row(
                    vec![
                        row(dots, 5.0),
                        fill(cls(
                            if n.is_multiple_of(2) {
                                "said said-a"
                            } else {
                                "said said-b"
                            },
                            txt(said, if wide { 15.5 } else { 14.0 }, RAIL_HI)
                                .weight(FontWeight::Medium),
                        )),
                    ],
                    14.0,
                ),
            ],
            14.0,
        ),
    )
}

// ---------- sections ----------

fn today(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let open = m.jobs.iter().filter(|j| j.stage != Stage::Done).count();
    let waiting = m
        .jobs
        .iter()
        .filter(|j| j.stage == Stage::Unassigned)
        .count();
    let done = m.jobs.iter().filter(|j| j.stage == Stage::Done).count();
    let headline = if waiting == 0 {
        format!(
            "{} open, and every one has a technician.",
            plural(open, "job", "jobs")
        )
    } else {
        format!(
            "{} open. {} still {} a technician.",
            plural(open, "job", "jobs"),
            waiting,
            if waiting == 1 { "needs" } else { "need" }
        )
    };
    let to_dispatch = st.nav.clone();
    let day = panel(vec![
        row(
            vec![
                fill(display(headline, if wide { 26.0 } else { 21.0 }, INK)),
                btn(
                    "Open dispatch",
                    Some("map-pinned"),
                    Kind::Primary,
                    move || to_dispatch.go(2),
                ),
            ],
            12.0,
        ),
        lanes(m, false),
    ]);

    let week: f32 = WEEK.iter().map(|d| d.1).sum();
    let revenue = section(
        "Invoiced this week",
        vec![],
        vec![
            count(&usd(week), 30.0, INK),
            columns(&WEEK, WEEK.len() - 1, 96.0),
        ],
    );
    let mix: Vec<(f32, Tone)> = [Trade::Hvac, Trade::Pool, Trade::Pest]
        .iter()
        .map(|t| {
            (
                m.jobs.iter().filter(|j| j.trade == *t).count() as f32,
                tone(*t),
            )
        })
        .collect();
    let jobs = section(
        "Jobs by trade",
        vec![],
        vec![row(
            vec![
                donut(
                    &mix,
                    112.0,
                    col(
                        vec![count(&m.jobs.len().to_string(), 26.0, INK), muted("today")],
                        0.0,
                    ),
                ),
                fill(col(
                    [Trade::Hvac, Trade::Pool, Trade::Pest]
                        .iter()
                        .map(|t| {
                            let n = m.jobs.iter().filter(|j| j.trade == *t).count();
                            row(
                                vec![
                                    fill(legend(t.name(), tone(*t))),
                                    strong(n.to_string(), 14.0),
                                ],
                                8.0,
                            )
                        })
                        .collect(),
                    10.0,
                )),
            ],
            18.0,
        )],
    );
    let owed = m.outstanding();
    let late: f32 = m
        .invoices
        .iter()
        .filter(|i| !i.paid && i.age > 30)
        .map(|i| i.total)
        .sum();
    let money = section(
        "Owed to you",
        vec![],
        vec![
            count(&usd(owed), 30.0, INK),
            bar(if owed > 0.0 { late / owed } else { 0.0 }, Tone::Bad),
            muted(format!(
                "{} of it is more than 30 days old. {} completed today.",
                usd(late),
                plural(done, "job", "jobs")
            )),
        ],
    );

    let issues = m.issues();
    let mut rows = Vec::new();
    if issues.is_empty() {
        rows.push(empty(
            "circle-check",
            "Nothing needs attention. Every job is staffed, invoiced and stocked.",
        ));
    }
    for (i, issue) in issues.iter().enumerate() {
        if i > 0 {
            rows.push(divider());
        }
        let nav = st.nav.clone();
        let to = issue.page;
        rows.push(item_led(
            boxed(
                if issue.urgent {
                    "badge tone-bad"
                } else {
                    "badge tone-warn"
                },
                icon(if issue.urgent {
                    "triangle-alert"
                } else {
                    "clock"
                }),
            ),
            &issue.text,
            &format!("Resolve under {}", PAGES[to].name),
            vec![btn("Open", Some("chevron-right"), Kind::Quiet, move || {
                nav.go(to)
            })],
        ));
    }
    let attention = section(
        "Needs attention",
        vec![pill(
            &issues.len().to_string(),
            if issues.iter().any(|i| i.urgent) {
                Tone::Bad
            } else {
                Tone::Plain
            },
        )],
        rows,
    );
    let charts = vec![revenue, jobs, money];
    vec![day, grid(charts, if wide { 3 } else { 1 }, 16.0), attention]
}

fn requests(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (r, req) in m.requests.iter().enumerate() {
        let c = &m.customers[req.customer];
        let mut rows = vec![
            item_led(
                avatar(c.name, 40.0),
                c.name,
                req.received,
                vec![
                    trade_pill(req.trade),
                    if req.handled {
                        pill("Answered", Tone::Good)
                    } else {
                        pill("New", Tone::Warn)
                    },
                ],
            ),
            boxed("quote-mark", txt(req.text, 16.0, INK)),
        ];
        if !req.handled {
            let (a, b) = (st.clone(), st.clone());
            rows.push(row(
                vec![
                    btn("Create job", Some("plus"), Kind::Primary, move || {
                        a.act(|m| Ok(m.answer(r, false)))
                    }),
                    btn("Start quote", Some("file-text"), Kind::Quiet, move || {
                        b.act(|m| Ok(m.answer(r, true)))
                    }),
                ],
                8.0,
            ));
        }
        out.push(panel(rows));
    }
    out
}

fn dispatch(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let waiting: Vec<usize> = (0..m.jobs.len())
        .filter(|&j| m.jobs[j].stage == Stage::Unassigned)
        .collect();
    let mut queue = Vec::new();
    if waiting.is_empty() {
        queue.push(empty("circle-check", "Every job has a technician."));
    } else {
        queue.push(muted(
            "Drag a ticket onto a technician's lane, or pick a name.",
        ));
    }
    for &j in &waiting {
        let chips: Vec<WidgetNode> = (0..m.techs.len())
            .map(|t| {
                let st = st.clone();
                let name = first(m.techs[t].name);
                let blocked = m.blocked(t, m.jobs[j].trade).is_some();
                let text = if blocked {
                    format!("{name} (blocked)")
                } else {
                    format!("Assign {name}")
                };
                let node = chip(&text, false, move || st.act(|m| m.assign(j, t)));
                if blocked {
                    cls("is-blocked", node)
                } else {
                    node
                }
            })
            .collect();
        queue.push(draggable(
            j,
            col(vec![ticket(m, j, true), wrap(chips, 6.0)], 8.0),
        ));
    }
    let queue = section(
        "Waiting",
        vec![pill(
            &waiting.len().to_string(),
            if waiting.is_empty() {
                Tone::Good
            } else {
                Tone::Bad
            },
        )],
        queue,
    );
    let area_map = section("Service area", vec![map_key()], vec![map(m)]);
    let board = section(
        "Today's lanes",
        vec![live_pill("8:42 am", Tone::Warn)],
        vec![lanes(m, true)],
    );
    if wide {
        vec![Flex::row()
            .spacing(16.0)
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .children(children![
                Styled::css("flex:0 0 340px", queue),
                fill(col(vec![area_map, board], 16.0)),
            ])
            .into()]
    } else {
        vec![queue, board, area_map]
    }
}

fn steps(stage: Stage) -> WidgetNode {
    let all = [
        Stage::Scheduled,
        Stage::OnTheWay,
        Stage::OnSite,
        Stage::Done,
    ];
    let at = all.iter().position(|s| *s == stage).unwrap_or(0);
    let cells: Vec<WidgetNode> = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let state = if i < at {
                "was"
            } else if i == at {
                "now"
            } else {
                "next"
            };
            fill(boxed(
                format!("step {state}"),
                col(
                    vec![
                        leaf("step-bar"),
                        txt(s.name(), 12.0, if i <= at { INK } else { MUTED })
                            .weight(FontWeight::Medium)
                            .into(),
                    ],
                    6.0,
                ),
            ))
        })
        .collect();
    row(cells, 6.0)
}

fn technician(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let me = st.tech.get().min(m.techs.len() - 1);
    let who: Vec<WidgetNode> = (0..m.techs.len())
        .map(|t| {
            let tech = st.tech.clone();
            chip(m.techs[t].name, t == me, move || tech.set(t))
        })
        .collect();
    let switcher = panel(vec![muted("Signed in on this phone as"), wrap(who, 8.0)]);

    let mine: Vec<usize> = (0..m.jobs.len())
        .filter(|&j| m.jobs[j].tech == Some(me) && m.jobs[j].stage != Stage::Done)
        .collect();
    let mut app = vec![row(
        vec![
            avatar(m.techs[me].name, 42.0),
            fill(col(
                vec![
                    display(format!("Hi, {}", first(m.techs[me].name)), 22.0, INK),
                    muted(plural(mine.len(), "job left today", "jobs left today")),
                ],
                0.0,
            )),
        ],
        12.0,
    )];
    if mine.is_empty() {
        app.push(empty(
            "inbox",
            &format!(
                "{} has no open jobs. Assign one under Dispatch and it appears here.",
                m.techs[me].name
            ),
        ));
    }
    let mut office = Vec::new();
    for &j in &mine {
        let job = &m.jobs[j];
        let c = &m.customers[job.customer];
        let mut rows = vec![
            boxed(
                format!("job-head {}", tone(job.trade).class()),
                col(
                    vec![
                        row(
                            vec![
                                fill(
                                    txt(format!("Job {}", job.id), 12.5, ON_BRAND)
                                        .weight(FontWeight::Medium),
                                ),
                                txt(job.window, 12.5, ON_BRAND).into(),
                            ],
                            8.0,
                        ),
                        display(job.title.clone(), 19.0, ON_BRAND),
                        row(
                            vec![
                                icon_sized("map-pin", 14.0, ON_BRAND),
                                fill(txt(format!("{}, {}", c.name, c.address), 13.5, ON_BRAND)),
                            ],
                            6.0,
                        ),
                    ],
                    6.0,
                ),
            ),
            steps(job.stage),
            row(
                vec![
                    icon_sized(glyph(job.trade), 15.0, MUTED),
                    fill(muted(format!("On file: {}", c.equipment))),
                ],
                8.0,
            ),
        ];
        match job.stage {
            Stage::OnSite => {
                let done = job.checklist.iter().filter(|c| c.1).count();
                let left = job.checklist.len() - done;
                rows.push(divider());
                rows.push(row(
                    vec![
                        fill(strong("Checklist", 15.0)),
                        muted(format!("{done} of {}", job.checklist.len())),
                    ],
                    8.0,
                ));
                rows.push(bar(
                    done as f32 / job.checklist.len() as f32,
                    tone(job.trade),
                ));
                for (s, step) in job.checklist.iter().enumerate() {
                    let st = st.clone();
                    rows.push(tick(step.0, step.1, move || st.edit(|m| m.tick(j, s))));
                }
                rows.push(divider());
                rows.push(strong("Parts used", 15.0));
                let parts: Vec<WidgetNode> = (0..m.parts.len())
                    .filter(|&p| m.parts[p].trade == job.trade)
                    .map(|p| {
                        let st = st.clone();
                        let used = job.parts.iter().find(|u| u.0 == p).map_or(0, |u| u.1);
                        let text = if used > 0 {
                            format!("{} ×{used}", m.parts[p].name)
                        } else {
                            format!("{} ({} left)", m.parts[p].name, m.parts[p].stock)
                        };
                        chip(&text, used > 0, move || st.act(|m| m.use_part(j, p)))
                    })
                    .collect();
                rows.push(wrap(parts, 8.0));
                rows.push(divider());
                rows.push(strong("Photo of the finished work", 15.0));
                if job.photo {
                    let kind = match job.trade {
                        Trade::Hvac => "photo photo-hvac",
                        Trade::Pool => "photo photo-pool",
                        Trade::Pest => "photo photo-pest",
                    };
                    rows.push(boxed(
                        kind,
                        boxed("photo-tag", txt("Sample photo attached", 12.0, RAIL_HI)),
                    ));
                } else {
                    let st = st.clone();
                    rows.push(
                        Pressable::new(move |_p: f32| {
                            boxed(
                                "photo-add",
                                row(
                                    vec![
                                        icon_sized("camera", 18.0, MUTED),
                                        txt("Add photo", 14.5, INK)
                                            .weight(FontWeight::Medium)
                                            .into(),
                                    ],
                                    8.0,
                                ),
                            )
                        })
                        .on_tap(move || st.edit(|m| m.add_photo(j)))
                        .into(),
                    );
                }
                let mut need = Vec::new();
                if left > 0 {
                    need.push(plural(left, "checklist step", "checklist steps"));
                }
                if !job.photo {
                    need.push("a photo".to_owned());
                }
                rows.push(if need.is_empty() {
                    row(
                        vec![
                            icon_sized("circle-check", 15.0, GOOD),
                            fill(txt("Everything is in. Slide to finish.", 13.5, GOOD)),
                        ],
                        6.0,
                    )
                } else {
                    row(
                        vec![
                            icon_sized("clock", 15.0, WARN),
                            fill(txt(
                                format!("Still needed: {}.", need.join(" and ")),
                                13.5,
                                WARN,
                            )),
                        ],
                        6.0,
                    )
                });
                rows.push(slider(j, "Slide to complete job"));
            }
            _ => {
                let (text, glyph) = if job.stage == Stage::Scheduled {
                    ("Set off", "navigation")
                } else {
                    ("Arrived", "map-pin")
                };
                let st = st.clone();
                rows.push(cls(
                    "stretch",
                    btn(text, Some(glyph), Kind::Primary, move || {
                        st.act(|m| m.advance(j))
                    }),
                ));
            }
        }
        app.push(boxed("job-card", col(rows, 12.0)));

        let texted = m.texts.iter().find(|t| t.0 == job.customer);
        let mut seen = vec![item(
            &format!("{} · {}", job.id, job.title),
            c.name,
            vec![stage_pill(job.stage)],
        )];
        if let Some((_, text)) = texted {
            seen.push(boxed("bubble", txt(text.clone(), 14.0, ON_BRAND)));
            seen.push(muted(format!("Text delivered to {}", c.name)));
        } else if job.stage != Stage::Scheduled && !c.texts {
            seen.push(muted(format!(
                "{} has not agreed to texts, so none was sent.",
                c.name
            )));
        }
        for &(p, qty) in &job.parts {
            seen.push(row(
                vec![
                    icon_sized("package", 15.0, MUTED),
                    fill(muted(format!(
                        "{} ×{qty} taken from the truck, {} left",
                        m.parts[p].name, m.parts[p].stock
                    ))),
                ],
                8.0,
            ));
        }
        office.push(col(seen, 8.0));
    }
    let app = col(app, 14.0);
    if !wide {
        return vec![switcher, app];
    }
    let mut side = vec![switcher, section("Service area", vec![], vec![map(m)])];
    if !office.is_empty() {
        let mut rows = Vec::new();
        for (i, o) in office.into_iter().enumerate() {
            if i > 0 {
                rows.push(divider());
            }
            rows.push(o);
        }
        side.push(section(
            "What the office sees",
            vec![live_pill("Live", Tone::Good)],
            rows,
        ));
    }
    vec![Flex::row()
        .spacing(28.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children![
            Styled::css("flex:0 0 auto", boxed("phone", boxed("phone-screen", app))),
            fill(col(side, 16.0)),
        ])
        .into()]
}

fn quotes(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (q, quote) in m.quotes.iter().enumerate() {
        let c = &m.customers[quote.customer];
        let status = match quote.state {
            QuoteState::Draft => pill("Draft", Tone::Plain),
            QuoteState::Sent => live_pill("Sent, waiting for the customer", Tone::Warn),
            QuoteState::Approved => pill("Approved", Tone::Good),
        };
        let mut head = vec![
            boxed("mark", icon("zap")),
            fill(col(
                vec![
                    display(quote.title.clone(), 21.0, INK),
                    muted(format!(
                        "Proposal {} for {}, {}",
                        quote.id, c.name, c.address
                    )),
                ],
                2.0,
            )),
        ];
        if wide {
            head.push(status.clone());
        }
        let mut rows = vec![row(head, 12.0)];
        if !wide {
            rows.push(row(vec![status], 0.0));
        }
        let middle = quote.options.len() / 2;
        let options: Vec<WidgetNode> = quote
            .options
            .iter()
            .enumerate()
            .map(|(o, opt)| {
                let chosen = quote.chosen == Some(o);
                let passed = quote.chosen.is_some() && !chosen;
                let mut cells = vec![cls(
                    "option-head",
                    row(
                        vec![
                            fill(strong(opt.0, 15.0)),
                            if chosen {
                                pill("Chosen", Tone::Good)
                            } else if o == middle && quote.options.len() > 2 && !passed {
                                pill("Most chosen", Tone::Info)
                            } else {
                                SizedBox::shrink().into()
                            },
                        ],
                        8.0,
                    ),
                )];
                cells.push(count(&usd(opt.2), 30.0, INK));
                for part in opt.1.split(", ") {
                    let mut chars = part.chars();
                    let part: String = chars
                        .next()
                        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect());
                    cells.push(row(
                        vec![icon_sized("check", 15.0, GOOD), fill(txt(part, 14.0, INK))],
                        8.0,
                    ));
                }
                if quote.state == QuoteState::Sent {
                    let st = st.clone();
                    cells.push(Styled::empty("flex:1 1 auto;min-height:4px").into());
                    cells.push(cls(
                        "stretch",
                        btn(
                            "Customer picks this",
                            None,
                            if o == middle {
                                Kind::Primary
                            } else {
                                Kind::Quiet
                            },
                            move || st.act(|m| Ok(m.approve(q, o))),
                        ),
                    ));
                }
                boxed(
                    format!(
                        "option {}",
                        if chosen {
                            "is-chosen"
                        } else if passed {
                            "is-passed"
                        } else {
                            ""
                        }
                    ),
                    col(cells, 10.0),
                )
            })
            .collect();
        rows.push(grid(
            options,
            if wide { quote.options.len().min(3) } else { 1 },
            12.0,
        ));
        if quote.state == QuoteState::Draft {
            let st = st.clone();
            rows.push(row(
                vec![btn(
                    "Send to customer",
                    Some("send"),
                    Kind::Primary,
                    move || st.act(|m| Ok(m.send_quote(q))),
                )],
                8.0,
            ));
        }
        out.push(boxed("panel proposal", col(rows, 16.0)));
    }
    out
}

fn invoices(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let mut ready = Vec::new();
    let jobs = m.to_invoice();
    for j in &jobs {
        let j = *j;
        let job = &m.jobs[j];
        let c = &m.customers[job.customer];
        let (lines, total) = m.bill(j);
        let mut rows = vec![
            row(
                vec![
                    fill(col(
                        vec![
                            display("Invoice", 20.0, INK),
                            muted(format!("Job {} · {}", job.id, job.title)),
                        ],
                        2.0,
                    )),
                    col(vec![strong(c.name, 14.0), muted(c.address)], 2.0),
                ],
                12.0,
            ),
            leaf("perforation"),
        ];
        for (text, amount) in &lines {
            rows.push(row(
                vec![
                    fill(txt(text.clone(), 14.5, INK)),
                    txt(usd(*amount), 14.5, if *amount < 0.0 { GOOD } else { INK }).into(),
                ],
                8.0,
            ));
        }
        rows.push(leaf("perforation"));
        let st = st.clone();
        rows.push(row(
            vec![
                fill(col(
                    vec![muted("Total due"), count(&usd(total), 28.0, INK)],
                    0.0,
                )),
                btn("Send invoice", Some("send"), Kind::Primary, move || {
                    st.act(|m| m.invoice(j))
                }),
            ],
            12.0,
        ));
        ready.push(boxed("paper", col(rows, 12.0)));
    }
    if jobs.is_empty() {
        ready.push(empty("receipt", "No completed jobs are waiting. A job appears here the moment a technician completes it."));
    }
    let working = m.jobs.iter().filter(|j| j.stage != Stage::Done).count();
    ready.push(muted(format!(
        "{} still in progress and cannot be invoiced yet. Labour is billed at {} an hour.",
        if working == 1 {
            "1 job is".to_owned()
        } else {
            format!("{working} jobs are")
        },
        usd(LABOUR_RATE)
    )));
    let ready = section(
        "Ready to invoice",
        vec![pill(
            &jobs.len().to_string(),
            if jobs.is_empty() {
                Tone::Plain
            } else {
                Tone::Warn
            },
        )],
        ready,
    );

    let paid: f32 = m.invoices.iter().filter(|i| i.paid).map(|i| i.total).sum();
    let late: f32 = m
        .invoices
        .iter()
        .filter(|i| !i.paid && i.age > 30)
        .map(|i| i.total)
        .sum();
    let due = m.outstanding() - late;
    let mut sent = vec![row(
        vec![
            donut(
                &[(paid, Tone::Good), (due, Tone::Warn), (late, Tone::Bad)],
                96.0,
                icon_sized("dollar-sign", 22.0, MUTED),
            ),
            fill(col(
                vec![
                    row(
                        vec![fill(legend("Paid", Tone::Good)), strong(usd(paid), 14.0)],
                        8.0,
                    ),
                    row(
                        vec![fill(legend("Unpaid", Tone::Warn)), strong(usd(due), 14.0)],
                        8.0,
                    ),
                    row(
                        vec![fill(legend("Overdue", Tone::Bad)), strong(usd(late), 14.0)],
                        8.0,
                    ),
                ],
                8.0,
            )),
        ],
        18.0,
    )];
    for (i, inv) in m.invoices.iter().enumerate() {
        sent.push(divider());
        let st = st.clone();
        let c = &m.customers[inv.customer];
        let trailing = if inv.paid {
            vec![pill("Paid", Tone::Good)]
        } else {
            vec![
                pill(
                    if inv.age > 30 { "Overdue" } else { "Unpaid" },
                    if inv.age > 30 { Tone::Bad } else { Tone::Warn },
                ),
                btn(
                    "Record payment",
                    Some("credit-card"),
                    Kind::Quiet,
                    move || st.act(|m| Ok(m.pay(i))),
                ),
            ]
        };
        sent.push(item_led(
            avatar(c.name, 36.0),
            &format!("{} · {} · {}", inv.id, inv.title, usd(inv.total)),
            &format!(
                "{}, sent {} ago",
                c.name,
                plural(inv.age as usize, "day", "days")
            ),
            trailing,
        ));
    }
    let sent = section("Sent invoices", vec![], sent);
    if wide {
        vec![grid(vec![ready, sent], 2, 16.0)]
    } else {
        vec![ready, sent]
    }
}

fn plans(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let monthly: f32 = m
        .customers
        .iter()
        .filter_map(|c| c.plan.as_ref())
        .map(|p| p.monthly)
        .sum();
    let mut months = PLAN_MONTHS;
    months[5] = monthly;
    let hero = panel(vec![
        row(
            vec![
                fill(col(
                    vec![
                        muted("Recurring plan revenue"),
                        row(vec![count(&usd(monthly), 34.0, INK), txt("a month", 15.0, MUTED).into()], 8.0),
                        muted("Before a single call-out. Members get 15% off repairs in their plan's trade."),
                    ],
                    4.0,
                )),
                pill("Up 10% on last month", Tone::Good),
            ],
            12.0,
        ),
        area(&months, 84.0),
        Flex::row()
            .main_axis_alignment(MainAxisAlignment::SpaceBetween)
            .children(
                ["Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
                    .iter()
                    .map(|s| txt(*s, 12.0, MUTED).into())
                    .collect::<Vec<WidgetNode>>(),
            )
            .into(),
    ]);
    let mut cards = Vec::new();
    for (c, customer) in m.customers.iter().enumerate() {
        let Some(plan) = &customer.plan else { continue };
        let (text, t) = if plan.booked {
            ("Booked".to_owned(), Tone::Good)
        } else if plan.due_in < 0 {
            (format!("{} days overdue", -plan.due_in), Tone::Bad)
        } else {
            (
                format!("Due in {} days", plan.due_in),
                if plan.due_in <= 7 {
                    Tone::Warn
                } else {
                    Tone::Plain
                },
            )
        };
        let ratio = if plan.booked {
            1.0
        } else {
            1.0 - (plan.due_in.max(0) as f32 / 30.0).min(1.0)
        };
        let middle = if plan.booked {
            icon_sized("check", 22.0, GOOD)
        } else {
            col(
                vec![
                    count(&plan.due_in.abs().to_string(), 20.0, INK),
                    txt("days", 11.0, MUTED).into(),
                ],
                0.0,
            )
        };
        let mut rows = vec![
            item_led(
                avatar(customer.name, 40.0),
                customer.name,
                &format!("{}, {} a month", plan.name, usd(plan.monthly)),
                vec![],
            ),
            row(
                vec![
                    ring(ratio, t, 76.0, middle),
                    fill(col(
                        vec![
                            strong(plan.visit, 15.0),
                            wrap(vec![trade_pill(plan.trade), pill(&text, t)], 6.0),
                        ],
                        8.0,
                    )),
                ],
                14.0,
            ),
        ];
        if !plan.booked {
            let st = st.clone();
            rows.push(cls(
                "stretch",
                btn(
                    "Book visit",
                    Some("plus"),
                    if plan.due_in <= 7 {
                        Kind::Primary
                    } else {
                        Kind::Quiet
                    },
                    move || st.act(|m| Ok(m.book_plan_visit(c))),
                ),
            ));
        }
        cards.push(panel(rows));
    }
    vec![hero, grid(cards, if wide { 3 } else { 1 }, 16.0)]
}

fn inventory(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for trade in [Trade::Hvac, Trade::Pool, Trade::Pest] {
        let mut rows = Vec::new();
        for (p, part) in m.parts.iter().enumerate().filter(|(_, p)| p.trade == trade) {
            if !rows.is_empty() {
                rows.push(divider());
            }
            let low = part.stock < part.min;
            let t = if part.stock == 0 {
                Tone::Bad
            } else if low {
                Tone::Warn
            } else {
                tone(trade)
            };
            let mut trailing = vec![pill(
                &format!("{} in stock", part.stock),
                if low { t } else { Tone::Good },
            )];
            if low {
                let st = st.clone();
                trailing.push(btn("Reorder", Some("rotate-cw"), Kind::Quiet, move || {
                    st.act(|m| Ok(m.reorder(p)))
                }));
            }
            let full = part.min as f32 * 3.0;
            rows.push(col(
                vec![
                    item(
                        part.name,
                        &format!("Minimum {}, {} each", part.min, usd(part.price)),
                        trailing,
                    ),
                    boxed(
                        "gauge",
                        row(
                            vec![
                                leaf_css(
                                    format!("meter-fill {}", t.class()),
                                    format!(
                                        "width:{:.1}%",
                                        (part.stock as f32 / full * 100.0).min(100.0)
                                    ),
                                ),
                                leaf_css(
                                    "gauge-min",
                                    format!("left:{:.1}%", part.min as f32 / full * 100.0),
                                ),
                            ],
                            0.0,
                        ),
                    ),
                ],
                8.0,
            ));
        }
        out.push(section(
            trade.name(),
            vec![boxed(
                format!("badge {}", tone(trade).class()),
                icon(glyph(trade)),
            )],
            rows,
        ));
    }
    out
}

fn messages(m: &Model) -> Vec<WidgetNode> {
    let mut rows = Vec::new();
    if m.texts.is_empty() {
        rows.push(empty(
            "message-square",
            "No texts sent yet. When a technician sets off in the Technician app, the customer is told they are on the way.",
        ));
    }
    for (customer, text) in &m.texts {
        let c = &m.customers[*customer];
        rows.push(col(
            vec![
                row(
                    vec![
                        avatar(c.name, 30.0),
                        fill(strong(c.name, 14.5)),
                        pill("Delivered", Tone::Good),
                    ],
                    10.0,
                ),
                boxed("bubble", txt(text.clone(), 14.5, ON_BRAND)),
            ],
            8.0,
        ));
    }
    let off: Vec<&str> = m
        .customers
        .iter()
        .filter(|c| !c.texts)
        .map(|c| c.name)
        .collect();
    let note = if off.is_empty() {
        "Every customer has agreed to text messages.".to_owned()
    } else {
        format!(
            "Not texted, because they have not agreed to texts: {}. Change this under Customers.",
            off.join(", ")
        )
    };
    vec![
        boxed("thread", section("Sent today", vec![], rows)),
        banner(&note, Tone::Info),
    ]
}

fn team(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let mut cards = Vec::new();
    for (t, tech) in m.techs.iter().enumerate() {
        let (text, tn) = if tech.expires_in < 0 {
            (format!("Expired {} days ago", -tech.expires_in), Tone::Bad)
        } else if tech.expires_in <= 30 {
            (format!("Expires in {} days", tech.expires_in), Tone::Warn)
        } else {
            (format!("Valid for {} days", tech.expires_in), Tone::Good)
        };
        let middle = if tech.expires_in < 0 {
            icon_sized("shield-alert", 24.0, BAD)
        } else {
            col(
                vec![
                    count(&tech.expires_in.to_string(), 19.0, INK),
                    txt("days", 11.0, MUTED).into(),
                ],
                0.0,
            )
        };
        let mut rows = vec![
            item_led(
                avatar(tech.name, 48.0),
                tech.name,
                &plural(m.load(t), "open job today", "open jobs today"),
                vec![],
            ),
            wrap(tech.trades.iter().map(|t| trade_pill(*t)).collect(), 6.0),
            divider(),
            row(
                vec![
                    ring(tech.expires_in.max(0) as f32 / 365.0, tn, 76.0, middle),
                    fill(col(
                        vec![
                            strong(tech.licence, 15.0),
                            wrap(vec![pill(&text, tn)], 6.0),
                            muted("Checked every time this person is dispatched"),
                        ],
                        6.0,
                    )),
                ],
                14.0,
            ),
        ];
        if tech.expires_in < 0 {
            rows.push(banner(
                "Cannot be dispatched until this is renewed.",
                Tone::Bad,
            ));
        }
        if tech.expires_in <= 30 {
            let st = st.clone();
            rows.push(cls(
                "stretch",
                btn(
                    "Mark renewed",
                    Some("badge-check"),
                    if tech.expires_in < 0 {
                        Kind::Primary
                    } else {
                        Kind::Quiet
                    },
                    move || st.act(|m| Ok(m.renew(t))),
                ),
            ));
        }
        cards.push(panel(rows));
    }
    vec![grid(cards, if wide { 2 } else { 1 }, 16.0)]
}

fn customers(st: &St, m: &Model) -> Vec<WidgetNode> {
    let open = st.open.get();
    let mut out = Vec::new();
    for (c, customer) in m.customers.iter().enumerate() {
        let is_open = open == Some(c);
        let owed: f32 = m
            .invoices
            .iter()
            .filter(|i| i.customer == c && !i.paid)
            .map(|i| i.total)
            .sum();
        let pick = st.open.clone();
        let name = customer.name;
        let address = customer.address;
        let plan = customer.plan.as_ref().map(|p| p.name);
        let head: WidgetNode = Pressable::new(move |_p: f32| {
            item_led(
                avatar(name, 44.0),
                name,
                address,
                vec![
                    plan.map_or_else(|| pill("No plan", Tone::Plain), |p| pill(p, Tone::Info)),
                    boxed(
                        if is_open { "chev open" } else { "chev" },
                        icon("chevron-down"),
                    ),
                ],
            )
        })
        .on_tap(move || pick.set(if is_open { None } else { Some(c) }))
        .into();

        let mut detail = vec![
            divider(),
            row(
                vec![
                    icon_sized("wrench", 15.0, MUTED),
                    fill(txt(customer.equipment, 14.5, INK)),
                ],
                8.0,
            ),
            row(
                vec![
                    icon_sized("dollar-sign", 15.0, MUTED),
                    fill(txt(
                        format!("{} owed", usd(owed)),
                        14.5,
                        if owed > 0.0 { WARN } else { INK },
                    )),
                ],
                8.0,
            ),
        ];
        let history: Vec<&crate::model::Job> = m.jobs.iter().filter(|j| j.customer == c).collect();
        for j in &history {
            detail.push(item(
                &format!("{} · {}", j.id, j.title),
                j.window,
                vec![trade_pill(j.trade), stage_pill(j.stage)],
            ));
        }
        if history.is_empty() {
            detail.push(muted("No jobs on record yet."));
        }
        detail.push(divider());
        let st2 = st.clone();
        let on = customer.texts;
        detail.push(item_led(
            boxed("badge tone-info", icon("message-square")),
            "Text messages",
            if on {
                "Agreed to arrival and reminder texts"
            } else {
                "Has not agreed; no texts are sent"
            },
            vec![toggle(on, move || st2.edit(|m| m.set_texts(c, !on)))],
        ));
        out.push(boxed(
            if is_open {
                "panel record open"
            } else {
                "panel record"
            },
            col(
                vec![
                    cls("press record-head", head),
                    boxed(
                        if is_open { "reveal open" } else { "reveal" },
                        boxed("reveal-inner", col(detail, 12.0)),
                    ),
                ],
                0.0,
            ),
        ));
    }
    out
}

fn activity(m: &Model) -> Vec<WidgetNode> {
    let rows: Vec<WidgetNode> = m
        .log
        .iter()
        .map(|e| {
            let (glyph, t) = match e.who {
                "Office" => ("receipt", Tone::Info),
                "Dispatcher" => ("map-pinned", Tone::Info),
                "Customer" => ("user", Tone::Good),
                _ => ("wrench", Tone::Warn),
            };
            boxed(
                "event",
                row(
                    vec![
                        boxed(format!("badge {}", t.class()), icon(glyph)),
                        fill(col(
                            vec![
                                strong(e.what.clone(), 15.0),
                                muted(format!("{}, {}", e.time, e.who)),
                            ],
                            2.0,
                        )),
                    ],
                    12.0,
                ),
            )
        })
        .collect();
    vec![boxed("panel timeline", col(rows, 0.0))]
}
