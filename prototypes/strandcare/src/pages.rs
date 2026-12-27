//! The thirteen sections, and the sign-in screen's live preview. Each reads
//! the model and calls its rules; none of them holds a rule of its own.

use strand_kit::{
    avatar, banner, bar, boxed, boxed_css, btn, chip, cls, col, count, display, divider, donut,
    empty, fill, grid, icon, icon_sized, item, item_led, leaf, leaf_css, legend, live_pill, muted,
    panel, pill, ring, row, section, slider, strong, tick, toggle, txt, wrap, Kind, Tone, BAD,
    GOOD, INK, MUTED, ON_BRAND, RAIL_HI,
};
use vieww::foundation::FontWeight;
use vieww::prelude::*;
use vieww_platform_web_dom::Styled;

use crate::model::{self, Med, Model, Status, Visit, CONSENTS, FILTERS, SLOTS, SUGGESTED};
use crate::{St, PAGES};

// ---------- shared pieces ----------

fn first(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn status_pill(s: Status) -> WidgetNode {
    let (label, tone) = s.label();
    if s == Status::InProgress {
        live_pill(label, tone)
    } else {
        pill(label, tone)
    }
}

fn med_pill(s: Med) -> WidgetNode {
    match s {
        Med::Due => pill("Due", Tone::Warn),
        Med::Given => pill("Given", Tone::Good),
        Med::Missed => pill("Missed", Tone::Bad),
    }
}

fn hrs(h: f32) -> String {
    format!("{h} hour{}", if (h - 1.0).abs() < 0.01 { "" } else { "s" })
}

/// Which client the section is about.
fn client_picker(m: &Model, st: &St) -> WidgetNode {
    let chips = m
        .clients
        .iter()
        .enumerate()
        .map(|(i, c)| chip(c.name, i == m.sel, st.act(move |m| m.sel = i)))
        .collect();
    wrap(chips, 8.0)
}

/// "13:30" as 13.5.
fn hour(time: &str) -> f32 {
    let mut parts = time.split(':');
    let h: f32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let min: f32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
    h + min / 60.0
}

const DAY_START: f32 = 8.0;
const DAY_HOURS: f32 = 12.5;

fn at_hour(h: f32) -> f32 {
    ((h - DAY_START) / DAY_HOURS * 100.0).clamp(0.0, 100.0)
}

/// The day as lanes, one per member of staff, with their visits as blocks.
fn lanes(m: &Model) -> WidgetNode {
    let hours: Vec<WidgetNode> = [8, 10, 12, 14, 16, 18]
        .iter()
        .map(|h| {
            boxed_css(
                "hour",
                format!("left:{:.1}%", at_hour(*h as f32)),
                txt(format!("{h}:00"), 11.5, MUTED),
            )
        })
        .collect();
    let mut rows = vec![row(
        vec![leaf("lane-head"), fill(boxed("hours", row(hours, 0.0)))],
        0.0,
    )];
    for (s, person) in m.staff.iter().enumerate() {
        let mut blocks: Vec<WidgetNode> = m
            .visits
            .iter()
            .filter(|v| v.staff == s)
            .map(|v| {
                let (tone, state) = match v.status {
                    Status::Completed => (Tone::Good, "is-done"),
                    Status::InProgress => (Tone::Info, "is-live"),
                    Status::Scheduled => (Tone::Info, "is-planned"),
                    Status::Missed => (Tone::Bad, "is-done"),
                };
                boxed_css(
                    format!("block {} {state}", tone.class()),
                    format!(
                        "position:absolute;left:{:.2}%;width:{:.2}%",
                        at_hour(hour(v.time)),
                        v.hours / DAY_HOURS * 100.0
                    ),
                    txt(first(m.clients[v.client].name), 12.5, ON_BRAND)
                        .weight(FontWeight::Medium)
                        .max_lines(1),
                )
            })
            .collect();
        blocks.push(leaf_css(
            "now-line",
            format!(
                "position:absolute;left:{:.2}%",
                at_hour(m.clock as f32 / 60.0)
            ),
        ));
        let blocked = !m.expired(s).is_empty();
        let head = boxed(
            "lane-head",
            row(
                vec![
                    avatar(person.name, 30.0),
                    fill(col(
                        vec![
                            txt(person.name, 13.5, INK)
                                .weight(FontWeight::Medium)
                                .max_lines(1)
                                .into(),
                            txt(
                                if blocked {
                                    "Certificate expired"
                                } else {
                                    person.role
                                },
                                12.0,
                                if blocked { BAD } else { MUTED },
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
        rows.push(boxed(
            "lane",
            row(vec![head, fill(boxed("lane-track", row(blocks, 0.0)))], 0.0),
        ));
    }
    boxed("lanes noswipe", boxed("lanes-inner", col(rows, 6.0)))
}

/// Where a visit stands: scheduled, in progress, completed.
fn steps(status: Status) -> WidgetNode {
    let all = [Status::Scheduled, Status::InProgress, Status::Completed];
    let at = all.iter().position(|s| *s == status).unwrap_or(0);
    let cells: Vec<WidgetNode> = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let state = if i < at || status == Status::Completed {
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
                        txt(s.label().0, 12.0, if i <= at { INK } else { MUTED })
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

/// The three things a visit needs before it can be billed.
fn claim_checks(v: &Visit) -> WidgetNode {
    let (verified, noted, synced) = Model::claim(v);
    let one = |ok: bool, label: &str| {
        row(
            vec![
                icon_sized(
                    if ok { "circle-check" } else { "clock" },
                    15.0,
                    if ok { GOOD } else { MUTED },
                ),
                txt(label, 13.0, if ok { INK } else { MUTED }).into(),
            ],
            5.0,
        )
    };
    cls(
        "checks",
        wrap(
            vec![
                one(verified, "Verified"),
                one(noted, "Documented"),
                one(synced, "Synced"),
            ],
            14.0,
        ),
    )
}

fn photo(m: &Model, i: usize, extra: Vec<WidgetNode>) -> WidgetNode {
    let p = &m.photos[i];
    let (r, g, b) = p.tint;
    let mut body = vec![
        leaf_css(
            "tile-photo",
            format!("background:radial-gradient(60% 70% at 35% 35%,rgba(255,255,255,.28),transparent 70%),linear-gradient(135deg,rgb({r},{g},{b}),rgb({},{},{}))", r / 2, g / 2, b / 2),
        ),
        strong(p.label, 14.5),
        muted(m.clients[p.client].name),
    ];
    body.extend(extra);
    panel(body)
}

/// Controls beside Sign out: the connection switch.
#[must_use]
pub fn tools(st: &St) -> Vec<WidgetNode> {
    let online = st.m.get().online;
    let wide = st.nav.wide.get();
    let fg = if wide { RAIL_HI } else { INK };
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        boxed(
            "signout",
            row(
                vec![
                    icon_sized(if online { "wifi" } else { "wifi-off" }, 16.0, fg),
                    txt(if online { "Online" } else { "Offline" }, 13.5, fg)
                        .weight(FontWeight::Medium)
                        .into(),
                ],
                7.0,
            ),
        )
    })
    .on_tap(st.act(Model::toggle_online))
    .into();
    vec![Styled::css("flex:none", node).with("press").into()]
}

/// A section's widgets.
#[must_use]
pub fn view(st: &St, page: usize, wide: bool) -> Vec<WidgetNode> {
    let m = st.m.get();
    match page {
        0 => dashboard(&m, st, wide),
        1 => intake(&m, st),
        2 => schedule(&m, st),
        3 => visits(&m, st, wide),
        4 => notes(&m, st),
        5 => photos(&m, st, wide),
        6 => care_plan(&m, st, wide),
        7 => family(&m, st, wide),
        8 => billing(&m, wide),
        9 => workforce(&m, st, wide),
        10 => assistant(&m, st),
        11 => records(&m, st, wide),
        _ => audit(&m),
    }
}

/// The sign-in screen's preview: one visit, from the schedule to ready to bill.
#[must_use]
pub fn preview(step: i32, wide: bool) -> WidgetNode {
    const SAID: [&str; 6] = [
        "A visit is on today's schedule.",
        "The caregiver checks in. Time and location are recorded.",
        "Care plan tasks are ticked off as they are done.",
        "Checked out. The hours count against the authorisation.",
        "The note is dictated and written on the device.",
        "Verified, documented and synced: ready to bill.",
    ];
    let n = step.rem_euclid(6) as usize;
    let mut m = Model::seed();
    let i = 3;
    if n >= 1 {
        m.check_in(i);
    }
    if n >= 2 {
        let tasks = m.clients[m.visits[i].client].tasks.len();
        m.visits[i].done = vec![true; tasks];
    }
    if n >= 3 {
        m.check_out(i);
    }
    if n >= 4 {
        m.visits[i].note = Some(m.sample_note().to_owned());
    }
    let v = &m.visits[i];
    let c = &m.clients[v.client];
    let done = v.done.iter().filter(|d| **d).count();
    let card = boxed(
        "job-card",
        col(
            vec![
                boxed(
                    "job-head tone-info",
                    col(
                        vec![
                            row(
                                vec![
                                    fill(
                                        txt(
                                            format!("{}, {}", v.time, hrs(v.hours)),
                                            12.5,
                                            ON_BRAND,
                                        )
                                        .weight(FontWeight::Medium),
                                    ),
                                    txt(m.staff[v.staff].name, 12.5, ON_BRAND).into(),
                                ],
                                8.0,
                            ),
                            display(c.name, 19.0, ON_BRAND),
                        ],
                        6.0,
                    ),
                ),
                steps(v.status),
                row(
                    vec![
                        fill(muted(format!(
                            "{done} of {} care plan tasks done",
                            c.tasks.len()
                        ))),
                        status_pill(v.status),
                    ],
                    8.0,
                ),
                bar(done as f32 / c.tasks.len().max(1) as f32, Tone::Good),
                divider(),
                row(
                    vec![
                        fill(claim_checks(v)),
                        if Model::claim(v) == (true, true, true) {
                            pill("Ready to bill", Tone::Good)
                        } else {
                            pill("Not billable yet", Tone::Plain)
                        },
                    ],
                    8.0,
                ),
            ],
            12.0,
        ),
    );
    let mut frame = Vec::new();
    if wide {
        frame.push(lanes(&m));
    }
    frame.push(card);
    let dots: Vec<WidgetNode> = (0..6)
        .map(|k| leaf(if k == n { "dot-step on" } else { "dot-step" }))
        .collect();
    boxed(
        "preview",
        col(
            vec![
                boxed("preview-frame", cls("preview-stack", col(frame, 14.0))),
                row(
                    vec![
                        row(dots, 5.0),
                        fill(cls(
                            if n.is_multiple_of(2) {
                                "said said-a"
                            } else {
                                "said said-b"
                            },
                            txt(SAID[n], if wide { 15.5 } else { 14.0 }, RAIL_HI)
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

fn dashboard(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let n = |s: Status| m.visits.iter().filter(|v| v.status == s).count();
    let (done, live, planned, missed) = (
        n(Status::Completed),
        n(Status::InProgress),
        n(Status::Scheduled),
        n(Status::Missed),
    );
    let ready = m
        .visits
        .iter()
        .filter(|v| v.status == Status::Completed && Model::claim(v) == (true, true, true))
        .count();
    let headline = format!(
        "{done} of {} completed{}",
        plural(m.visits.len(), "visit", "visits"),
        if missed > 0 {
            format!(", {missed} missed.")
        } else {
            ".".to_owned()
        }
    );
    let nav = st.nav.clone();
    let day = panel(vec![
        row(
            vec![
                fill(display(headline, if wide { 24.0 } else { 20.0 }, INK)),
                btn(
                    "Open schedule",
                    Some("calendar-days"),
                    Kind::Primary,
                    move || nav.go(2),
                ),
            ],
            12.0,
        ),
        lanes(m),
    ]);
    let mix = [
        (done as f32, Tone::Good),
        (live as f32, Tone::Info),
        (planned as f32, Tone::Plain),
        (missed as f32, Tone::Bad),
    ];
    let line = |label: &str, tone: Tone, k: usize| {
        row(
            vec![fill(legend(label, tone)), strong(k.to_string(), 14.0)],
            8.0,
        )
    };
    let visits = section(
        "Visits today",
        vec![],
        vec![row(
            vec![
                donut(
                    &mix,
                    112.0,
                    col(
                        vec![
                            count(&m.visits.len().to_string(), 26.0, INK),
                            muted("visits"),
                        ],
                        0.0,
                    ),
                ),
                fill(col(
                    vec![
                        line("Completed", Tone::Good, done),
                        line("In progress", Tone::Info, live),
                        line("Scheduled", Tone::Plain, planned),
                        line("Missed", Tone::Bad, missed),
                    ],
                    8.0,
                )),
            ],
            18.0,
        )],
    );
    let bill = section(
        "Ready to bill",
        vec![],
        vec![
            row(
                vec![
                    count(&ready.to_string(), 30.0, INK),
                    txt(format!("of {} completed", done), 15.0, MUTED).into(),
                ],
                8.0,
            ),
            bar(
                if done > 0 {
                    ready as f32 / done as f32
                } else {
                    0.0
                },
                Tone::Good,
            ),
            muted("A visit is billable once it is verified, has a note and has synced."),
        ],
    );
    let mut hours = Vec::new();
    for c in &m.clients {
        let r = c.used / c.auth;
        let tone = if r > 1.0 {
            Tone::Bad
        } else if r >= 0.85 {
            Tone::Warn
        } else {
            Tone::Good
        };
        hours.push(col(
            vec![
                row(
                    vec![
                        fill(txt(c.name, 13.5, INK)),
                        txt(format!("{} of {}", c.used, c.auth), 13.0, MUTED).into(),
                    ],
                    8.0,
                ),
                bar(r, tone),
            ],
            5.0,
        ));
    }
    let hours = section("Authorised hours", vec![], hours);

    let issues = m.issues();
    let mut list = Vec::new();
    if issues.is_empty() {
        list.push(empty("circle-check", "Nothing needs attention."));
    }
    for (k, i) in issues.iter().enumerate() {
        if k > 0 {
            list.push(divider());
        }
        let (nav, page) = (st.nav.clone(), i.page);
        list.push(item_led(
            boxed(
                if i.urgent {
                    "badge tone-bad"
                } else {
                    "badge tone-warn"
                },
                icon(if i.urgent { "triangle-alert" } else { "clock" }),
            ),
            &i.text,
            &format!("Resolve under {}", PAGES[page].name),
            vec![btn("Open", Some("chevron-right"), Kind::Quiet, move || {
                nav.go(page)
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
        list,
    );
    vec![
        day,
        grid(vec![visits, bill, hours], if wide { 3 } else { 1 }, 16.0),
        attention,
    ]
}

fn intake(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut refs = Vec::new();
    for (i, c) in m.referrals.iter().enumerate() {
        if i > 0 {
            refs.push(divider());
        }
        let consents: Vec<WidgetNode> = ["Photos", "Family sharing", "Voice notes"]
            .iter()
            .enumerate()
            .map(|(k, label)| {
                pill(
                    label,
                    if c.consent[k] {
                        Tone::Good
                    } else {
                        Tone::Plain
                    },
                )
            })
            .collect();
        refs.push(item_led(
            avatar(c.name, 44.0),
            &format!("{}, {}", c.name, c.age),
            &format!("{}, {}, {} hours a month", c.city, c.payer, c.auth),
            vec![btn(
                "Register",
                Some("user-plus"),
                Kind::Primary,
                st.act(move |m| m.register(i)),
            )],
        ));
        refs.push(row(
            vec![muted("Agrees to"), fill(wrap(consents, 6.0))],
            10.0,
        ));
    }
    if m.referrals.is_empty() {
        refs.push(empty("circle-check", "No referrals are waiting."));
    }
    let mut cur = Vec::new();
    for (i, c) in m.clients.iter().enumerate() {
        if i > 0 {
            cur.push(divider());
        }
        cur.push(item_led(
            avatar(c.name, 38.0),
            &format!("{}, {}", c.name, c.age),
            &format!("{}, {}", c.city, c.payer),
            vec![],
        ));
    }
    vec![
        section(
            "Referrals waiting",
            vec![pill(
                &m.referrals.len().to_string(),
                if m.referrals.is_empty() {
                    Tone::Good
                } else {
                    Tone::Warn
                },
            )],
            refs,
        ),
        section("Current clients", vec![], cur),
    ]
}

fn schedule(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut order: Vec<usize> = (0..m.visits.len()).collect();
    order.sort_by_key(|i| m.visits[*i].time);
    let mut today = vec![lanes(m)];
    for i in order {
        let v = &m.visits[i];
        today.push(divider());
        let mut trail = vec![status_pill(v.status)];
        if v.status == Status::Scheduled {
            trail.push(btn(
                if v.reminded {
                    "Reminder sent"
                } else {
                    "Send reminder"
                },
                Some(if v.reminded { "check" } else { "send" }),
                Kind::Quiet,
                st.act(move |m| {
                    m.visits[i].reminded = true;
                    let name = m.clients[m.visits[i].client].name;
                    m.log("Owner", format!("Sent visit reminder to {name}"));
                }),
            ));
        }
        today.push(item_led(
            avatar(m.clients[v.client].name, 36.0),
            &format!("{}  {}", v.time, m.clients[v.client].name),
            &format!(
                "{}, {}, {} hours",
                m.staff[v.staff].name, m.clients[v.client].city, v.hours
            ),
            trail,
        ));
    }
    let (bc, bs, bt) = m.book;
    let who = m
        .clients
        .iter()
        .enumerate()
        .map(|(i, c)| chip(c.name, i == bc, st.act(move |m| m.book.0 = i)))
        .collect();
    let staff = m
        .staff
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let label = if m.expired(i).is_empty() {
                s.name.to_owned()
            } else {
                format!("{} (blocked)", s.name)
            };
            chip(&label, i == bs, st.act(move |m| m.book.1 = i))
        })
        .collect();
    let slots = SLOTS
        .iter()
        .enumerate()
        .map(|(i, t)| chip(t, i == bt, st.act(move |m| m.book.2 = i)))
        .collect();
    let book = section(
        "Book a two-hour visit",
        vec![],
        vec![
            muted("Client"),
            wrap(who, 8.0),
            muted("Caregiver"),
            wrap(staff, 8.0),
            muted("Start time"),
            wrap(slots, 8.0),
            row(
                vec![btn(
                    "Book visit",
                    Some("plus"),
                    Kind::Primary,
                    st.act(Model::book),
                )],
                8.0,
            ),
        ],
    );
    vec![
        section("Today", vec![live_pill(&m.now(), Tone::Warn)], today),
        book,
    ]
}

fn visits(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let open = m
        .visits
        .iter()
        .filter(|v| matches!(v.status, Status::Scheduled | Status::InProgress))
        .count();
    let mut app = vec![row(
        vec![
            fill(col(
                vec![
                    display("Today's visits", 22.0, INK),
                    muted(plural(open, "visit to go", "visits to go")),
                ],
                0.0,
            )),
            if m.online {
                pill("Online", Tone::Good)
            } else {
                pill("Offline", Tone::Warn)
            },
        ],
        10.0,
    )];
    let mut office = Vec::new();
    for (i, v) in m.visits.iter().enumerate() {
        if v.status == Status::Missed {
            continue;
        }
        let c = &m.clients[v.client];
        let mut rows = vec![
            boxed(
                "job-head tone-info",
                col(
                    vec![
                        row(
                            vec![
                                fill(
                                    txt(
                                        format!("{}, {} planned", v.time, hrs(v.hours)),
                                        12.5,
                                        ON_BRAND,
                                    )
                                    .weight(FontWeight::Medium),
                                ),
                                txt(m.staff[v.staff].name, 12.5, ON_BRAND).into(),
                            ],
                            8.0,
                        ),
                        display(c.name, 19.0, ON_BRAND),
                        row(
                            vec![
                                icon_sized("map-pin", 14.0, ON_BRAND),
                                fill(txt(c.city, 13.5, ON_BRAND)),
                            ],
                            6.0,
                        ),
                    ],
                    6.0,
                ),
            ),
            steps(v.status),
        ];
        let mut stamps = Vec::new();
        if let Some(t) = &v.check_in {
            stamps.push(format!("In {t}, location captured"));
        }
        if let Some(t) = &v.check_out {
            stamps.push(format!("out {t}"));
        }
        if !stamps.is_empty() || !v.synced {
            let mut cells = vec![
                icon_sized("map-pin", 15.0, MUTED),
                fill(muted(stamps.join(", "))),
            ];
            if !v.synced {
                cells.push(pill("Waiting to sync", Tone::Warn));
            }
            rows.push(row(cells, 8.0));
        }
        if v.status != Status::Scheduled {
            let done = v.done.iter().filter(|d| **d).count();
            rows.push(divider());
            rows.push(row(
                vec![
                    fill(strong("Care plan", 15.0)),
                    muted(format!("{} of {}", done.min(c.tasks.len()), c.tasks.len())),
                ],
                8.0,
            ));
            rows.push(bar(done as f32 / c.tasks.len().max(1) as f32, Tone::Good));
            for (k, task) in c.tasks.iter().enumerate() {
                let sig = st.m.clone();
                let on = v.done.get(k).copied().unwrap_or(false);
                let locked = v.status == Status::Completed;
                rows.push(tick(task, on, move || {
                    if locked {
                        return;
                    }
                    sig.update(|m| {
                        let v = &mut m.visits[i];
                        if v.done.len() <= k {
                            v.done.resize(k + 1, false);
                        }
                        v.done[k] = !on;
                    });
                }));
            }
        }
        rows.push(match v.status {
            Status::Scheduled => cls(
                "stretch",
                btn(
                    "Check in",
                    Some("map-pin"),
                    Kind::Primary,
                    st.act(move |m| m.check_in(i)),
                ),
            ),
            Status::InProgress => slider(i, "Slide to check out"),
            _ if v.note.is_some() => row(vec![pill("Note saved", Tone::Good)], 0.0),
            _ => {
                let nav = st.nav.clone();
                cls(
                    "stretch",
                    btn("Add visit note", Some("mic"), Kind::Quiet, move || {
                        nav.go(4)
                    }),
                )
            }
        });
        app.push(boxed("job-card", col(rows, 12.0)));
        office.push(col(
            vec![
                item(
                    &format!("{}  {}", v.time, c.name),
                    m.staff[v.staff].name,
                    vec![status_pill(v.status)],
                ),
                claim_checks(v),
            ],
            8.0,
        ));
    }
    let app = col(app, 14.0);
    if !wide {
        return vec![app];
    }
    let mut seen = Vec::new();
    for (k, o) in office.into_iter().enumerate() {
        if k > 0 {
            seen.push(divider());
        }
        seen.push(o);
    }
    let side = vec![
        section(
            "Works without signal",
            vec![if m.online { pill("Online", Tone::Good) } else { pill("Offline", Tone::Warn) }],
            vec![
                muted("Switch the connection off with the Online button beside Sign out. Check-ins and check-outs still work; they wait and sync when the connection returns."),
                row(
                    vec![
                        count(&m.waiting().to_string(), 26.0, INK),
                        txt(if m.waiting() == 1 { "change waiting to sync" } else { "changes waiting to sync" }, 14.0, MUTED).into(),
                    ],
                    8.0,
                ),
            ],
        ),
        section("What the office sees", vec![live_pill("Live", Tone::Good)], seen),
    ];
    vec![Flex::row()
        .spacing(28.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children![
            Styled::css("flex:0 0 auto", boxed("phone", boxed("phone-screen", app))),
            fill(col(side, 16.0)),
        ])
        .into()]
}

fn notes(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut open = Vec::new();
    for (i, v) in m.visits.iter().enumerate() {
        if v.note.is_some() || !matches!(v.status, Status::InProgress | Status::Completed) {
            continue;
        }
        if !open.is_empty() {
            open.push(divider());
        }
        open.push(item_led(
            avatar(m.clients[v.client].name, 36.0),
            &format!("{}  {}", v.time, m.clients[v.client].name),
            m.staff[v.staff].name,
            vec![btn(
                "Dictate note",
                Some("mic"),
                if m.dictating == Some(i) {
                    Kind::Quiet
                } else {
                    Kind::Primary
                },
                st.act(move |m| m.dictate(i)),
            )],
        ));
    }
    if open.is_empty() {
        open.push(empty(
            "circle-check",
            "Every visit that has started already has a note.",
        ));
    }
    let mut out = vec![section("Visits without a note", vec![], open)];
    if m.dictating.is_some() {
        let bars: Vec<WidgetNode> = (0..28)
            .map(|k| {
                leaf_css(
                    "wave-bar",
                    format!("animation-delay:-{}ms", (k * 137) % 1000),
                )
            })
            .collect();
        out.push(section(
            "Listening and writing on this device",
            vec![live_pill("Recording", Tone::Bad)],
            vec![
                cls("wave", row(bars, 4.0)),
                // The key makes each take a new element, so it types again.
                cls(
                    format!("typed take-{}", m.takes),
                    txt(m.sample_note(), 15.5, INK),
                ),
                row(
                    vec![
                        btn(
                            "Save to client record",
                            Some("check"),
                            Kind::Primary,
                            st.act(Model::save_note),
                        ),
                        btn(
                            "Discard",
                            Some("x"),
                            Kind::Quiet,
                            st.act(|m| m.dictating = None),
                        ),
                    ],
                    8.0,
                ),
            ],
        ));
    }
    let mut saved = Vec::new();
    for v in m.visits.iter().filter(|v| v.note.is_some()) {
        if !saved.is_empty() {
            saved.push(divider());
        }
        saved.push(item_led(
            avatar(m.staff[v.staff].name, 34.0),
            m.clients[v.client].name,
            &format!("{}, {}", m.staff[v.staff].name, v.time),
            vec![],
        ));
        saved.push(boxed(
            "quote-mark",
            txt(v.note.clone().unwrap_or_default(), 15.0, INK),
        ));
    }
    out.push(section("Saved notes", vec![], saved));
    out
}

fn photos(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let filters = FILTERS
        .iter()
        .enumerate()
        .map(|(i, f)| chip(f.0, i == m.filter, st.act(move |m| m.filter = i)))
        .collect();
    let word = FILTERS[m.filter].1;
    let mut tiles = Vec::new();
    for (i, p) in m.photos.iter().enumerate() {
        if !p.tags.contains(word) {
            continue;
        }
        let c = &m.clients[p.client];
        let extra = if c.consent[0] && c.consent[1] {
            vec![row(
                vec![
                    fill(muted(if p.shared {
                        "Shared with family"
                    } else {
                        "Not shared"
                    })),
                    btn(
                        if p.shared {
                            "Stop sharing"
                        } else {
                            "Share with family"
                        },
                        None,
                        Kind::Quiet,
                        st.act(move |m| m.share(i)),
                    ),
                ],
                8.0,
            )]
        } else {
            vec![row(
                vec![
                    icon_sized("lock", 14.0, MUTED),
                    fill(muted("Sharing needs photo and family consent")),
                ],
                6.0,
            )]
        };
        tiles.push(photo(m, i, extra));
    }
    let mut out = vec![section(
        "Find a photo by what it shows",
        vec![],
        vec![
            wrap(filters, 8.0),
            muted("The pictures here are colour placeholders."),
        ],
    )];
    if tiles.is_empty() {
        out.push(empty("images", "No photos match."));
    } else {
        out.push(grid(tiles, if wide { 4 } else { 1 }, 14.0));
    }
    out
}

fn care_plan(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let c = &m.clients[m.sel];
    let mut tasks: Vec<WidgetNode> = c
        .tasks
        .iter()
        .map(|t| {
            row(
                vec![
                    icon_sized("circle-check", 16.0, GOOD),
                    fill(txt(*t, 15.0, INK)),
                ],
                10.0,
            )
        })
        .collect();
    if m.extra_tasks < SUGGESTED.len() {
        let next = SUGGESTED[m.extra_tasks];
        tasks.push(row(
            vec![btn(
                &format!("Add \"{next}\""),
                Some("plus"),
                Kind::Quiet,
                st.act(move |m| {
                    let sel = m.sel;
                    m.clients[sel].tasks.push(next);
                    m.extra_tasks += 1;
                    let name = m.clients[sel].name;
                    m.log(
                        "Owner",
                        format!("Added care plan task \"{next}\" for {name}"),
                    );
                }),
            )],
            0.0,
        ));
    }
    tasks.push(muted(
        "Tasks added here appear in Visit verification straight away.",
    ));
    let mut meds = Vec::new();
    for (k, (time, name, state)) in c.meds.iter().enumerate() {
        if k > 0 {
            meds.push(divider());
        }
        let set = |to: Med| {
            st.act(move |m| {
                let sel = m.sel;
                m.clients[sel].meds[k].2 = to;
                let (med, who) = (m.clients[sel].meds[k].1, m.clients[sel].name);
                m.log("Caregiver", format!("Marked {med} as {to:?} for {who}"));
            })
        };
        meds.push(item_led(
            boxed("badge tone-info", icon("pill")),
            name,
            time,
            vec![med_pill(*state)],
        ));
        meds.push(row(
            vec![
                btn("Given", Some("check"), Kind::Quiet, set(Med::Given)),
                btn("Missed", Some("x"), Kind::Quiet, set(Med::Missed)),
            ],
            8.0,
        ));
    }
    if c.meds.is_empty() {
        meds.push(empty("pill", "No medications on file."));
    }
    vec![
        client_picker(m, st),
        grid(
            vec![
                section("Tasks for every visit", vec![], tasks),
                section("Medications today", vec![], meds),
            ],
            if wide { 2 } else { 1 },
            16.0,
        ),
    ]
}

fn family(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let (sel, c) = (m.sel, &m.clients[m.sel]);
    let mut app = vec![row(
        vec![
            avatar(c.contact, 42.0),
            fill(col(
                vec![
                    display(c.name, 21.0, INK),
                    muted(format!("Signed in as {}", c.contact)),
                ],
                0.0,
            )),
        ],
        12.0,
    )];
    if c.consent[1] {
        let mut v = vec![strong("Today's visits", 15.0)];
        for x in m.visits.iter().filter(|x| x.client == sel) {
            v.push(item(
                &format!("{}  {}", x.time, first(m.staff[x.staff].name)),
                "",
                vec![status_pill(x.status)],
            ));
        }
        app.push(boxed("job-card", col(v, 10.0)));
        let mut meds = vec![strong("Medications", 15.0)];
        for (time, name, state) in &c.meds {
            meds.push(item(name, time, vec![med_pill(*state)]));
        }
        app.push(boxed("job-card", col(meds, 10.0)));
        let mut up = vec![strong("Caregiver updates", 15.0)];
        for x in m.visits.iter().filter(|x| x.client == sel) {
            if let Some(n) = &x.note {
                up.push(boxed("quote-mark", txt(n.clone(), 14.5, INK)));
            }
        }
        if up.len() == 1 {
            up.push(muted("No updates yet today."));
        }
        app.push(boxed("job-card", col(up, 10.0)));
        let shared: Vec<usize> = (0..m.photos.len())
            .filter(|i| m.photos[*i].client == sel && m.photos[*i].shared && c.consent[0])
            .collect();
        if shared.is_empty() {
            app.push(boxed(
                "job-card",
                col(
                    vec![
                        strong("Shared photos", 15.0),
                        muted("No photos have been shared."),
                    ],
                    10.0,
                ),
            ));
        } else {
            for i in shared {
                app.push(photo(m, i, vec![]));
            }
        }
    } else {
        app.push(banner(
            &format!(
                "{} has not agreed to share updates with family, so nothing is shown.",
                c.name
            ),
            Tone::Info,
        ));
    }
    let app = col(app, 14.0);
    if !wide {
        return vec![client_picker(m, st), app];
    }
    let side = vec![
        section("Whose family", vec![], vec![client_picker(m, st)]),
        section(
            "What decides this page",
            vec![],
            vec![
                item_led(
                    boxed(
                        if c.consent[1] {
                            "badge tone-good"
                        } else {
                            "badge tone-plain"
                        },
                        icon(if c.consent[1] { "circle-check" } else { "lock" }),
                    ),
                    CONSENTS[1],
                    if c.consent[1] {
                        "On file"
                    } else {
                        "Not given: the portal shows nothing"
                    },
                    vec![],
                ),
                item_led(
                    boxed(
                        if c.consent[0] {
                            "badge tone-good"
                        } else {
                            "badge tone-plain"
                        },
                        icon(if c.consent[0] { "circle-check" } else { "lock" }),
                    ),
                    CONSENTS[0],
                    if c.consent[0] {
                        "On file"
                    } else {
                        "Not given: no photos are shown"
                    },
                    vec![],
                ),
                muted("Change these under Client records."),
            ],
        ),
    ];
    vec![Flex::row()
        .spacing(28.0)
        .cross_axis_alignment(CrossAxisAlignment::Start)
        .children(children![
            Styled::css("flex:0 0 auto", boxed("phone", boxed("phone-screen", app))),
            fill(col(side, 16.0)),
        ])
        .into()]
}

fn billing(m: &Model, wide: bool) -> Vec<WidgetNode> {
    let mut hours = Vec::new();
    for (i, c) in m.clients.iter().enumerate() {
        if i > 0 {
            hours.push(divider());
        }
        let r = c.used / c.auth;
        let (label, tone) = if r > 1.0 {
            ("Over limit", Tone::Bad)
        } else if r >= 0.85 {
            ("Near limit", Tone::Warn)
        } else {
            ("Within limit", Tone::Good)
        };
        hours.push(item_led(
            ring(
                r,
                tone,
                58.0,
                txt(format!("{:.0}%", r * 100.0), 13.0, INK)
                    .weight(FontWeight::Bold)
                    .into(),
            ),
            c.name,
            &format!("{}, {} of {} hours", c.payer, c.used, c.auth),
            vec![pill(label, tone)],
        ));
    }
    let mut done = Vec::new();
    for v in m.visits.iter().filter(|v| v.status == Status::Completed) {
        if !done.is_empty() {
            done.push(divider());
        }
        let (inout, note, synced) = Model::claim(v);
        let mut missing = Vec::new();
        if !inout {
            missing.push("check-out");
        }
        if !note {
            missing.push("note");
        }
        if !synced {
            missing.push("sync");
        }
        let (detail, p) = if missing.is_empty() {
            (
                "Verified, documented and synced".to_owned(),
                pill("Ready to bill", Tone::Good),
            )
        } else {
            (
                format!("Missing: {}", missing.join(", ")),
                pill("Blocked", Tone::Bad),
            )
        };
        done.push(item(
            &format!("{}  {}", v.time, m.clients[v.client].name),
            &detail,
            vec![p],
        ));
        done.push(claim_checks(v));
    }
    if done.is_empty() {
        done.push(empty("receipt", "No visits have been completed yet today."));
    }
    let both = vec![
        section("Authorised hours this month", vec![], hours),
        section("Completed visits", vec![], done),
    ];
    if wide {
        vec![grid(both, 2, 16.0)]
    } else {
        both
    }
}

fn workforce(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let mut cards = Vec::new();
    for (s, person) in m.staff.iter().enumerate() {
        let blocked = !m.expired(s).is_empty();
        let mut body = vec![item_led(
            avatar(person.name, 46.0),
            person.name,
            person.role,
            if blocked {
                vec![pill("Cannot be scheduled", Tone::Bad)]
            } else {
                vec![]
            },
        )];
        for (c, (cert, days)) in person.certs.iter().enumerate() {
            let (p, tone) = if *days < 0 {
                (pill("Expired", Tone::Bad), Tone::Bad)
            } else if *days < 30 {
                (pill(&format!("{days} days left"), Tone::Warn), Tone::Warn)
            } else {
                (pill("Valid", Tone::Good), Tone::Good)
            };
            let mut trail = vec![p];
            if *days < 30 {
                trail.push(btn(
                    "Mark renewed",
                    Some("badge-check"),
                    if *days < 0 {
                        Kind::Primary
                    } else {
                        Kind::Quiet
                    },
                    st.act(move |m| m.renew(s, c)),
                ));
            }
            body.push(divider());
            body.push(item_led(
                boxed(
                    format!("badge {}", tone.class()),
                    icon(if *days < 0 {
                        "shield-alert"
                    } else {
                        "shield-check"
                    }),
                ),
                cert,
                &if *days < 0 {
                    format!("Expired {} days ago", -days)
                } else {
                    format!("Expires in {days} days")
                },
                trail,
            ));
        }
        cards.push(panel(body));
    }
    vec![grid(cards, if wide { 3 } else { 1 }, 16.0)]
}

fn assistant(m: &Model, st: &St) -> Vec<WidgetNode> {
    let issues = m.issues();
    if issues.is_empty() {
        return vec![banner(
            "Nothing to do. Every visit is documented and every certificate is valid.",
            Tone::Good,
        )];
    }
    issues
        .into_iter()
        .map(|i| {
            let trailing = if m.approved.contains(&i.key) {
                pill("Approved and logged", Tone::Good)
            } else {
                let (key, text) = (i.key.clone(), i.text.clone());
                btn(
                    "Approve draft",
                    Some("check"),
                    Kind::Primary,
                    st.act(move |m| m.approve(&key, &text)),
                )
            };
            panel(vec![
                item_led(
                    boxed("badge tone-info", icon("bot")),
                    &i.text,
                    "",
                    vec![pill(
                        if i.urgent { "Urgent" } else { "Soon" },
                        if i.urgent { Tone::Bad } else { Tone::Warn },
                    )],
                ),
                boxed("quote-mark", txt(i.draft, 14.5, INK)),
                row(vec![trailing], 0.0),
            ])
        })
        .collect()
}

fn records(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let (sel, c) = (m.sel, &m.clients[m.sel]);
    let visits = m.visits.iter().filter(|v| v.client == sel).count();
    let notes = m
        .visits
        .iter()
        .filter(|v| v.client == sel && v.note.is_some())
        .count();
    let photos = m.photos.iter().filter(|p| p.client == sel).count();
    let fact = |glyph: &str, text: String| {
        row(
            vec![icon_sized(glyph, 15.0, MUTED), fill(txt(text, 14.5, INK))],
            8.0,
        )
    };
    let r = c.used / c.auth;
    let about = panel(vec![
        item_led(
            avatar(c.name, 54.0),
            &format!("{}, {}", c.name, c.age),
            &format!("{}, Arizona", c.city),
            vec![],
        ),
        divider(),
        fact("receipt", c.payer.to_owned()),
        fact("user", format!("Family contact: {}", c.contact)),
        fact(
            "calendar-days",
            format!(
                "{} today, {}, {}",
                plural(visits, "visit", "visits"),
                plural(notes, "note", "notes"),
                plural(photos, "photo", "photos")
            ),
        ),
        divider(),
        row(
            vec![
                fill(muted("Authorised hours this month")),
                txt(format!("{} of {}", c.used, c.auth), 13.5, INK).into(),
            ],
            8.0,
        ),
        bar(
            r,
            if r > 1.0 {
                Tone::Bad
            } else if r >= 0.85 {
                Tone::Warn
            } else {
                Tone::Good
            },
        ),
    ]);
    let mut consent = Vec::new();
    for (k, label) in CONSENTS.iter().enumerate() {
        let sig = st.m.clone();
        consent.push(row(
            vec![
                fill(txt(*label, 15.0, INK)),
                toggle(c.consent[k], move || {
                    sig.update(|m| m.set_consent(k, !m.clients[m.sel].consent[k]))
                }),
            ],
            12.0,
        ));
    }
    consent.push(muted("Each change is recorded in the audit log."));
    vec![
        client_picker(m, st),
        grid(
            vec![about, section("Consent", vec![], consent)],
            if wide { 2 } else { 1 },
            16.0,
        ),
    ]
}

fn audit(m: &Model) -> Vec<WidgetNode> {
    let rows: Vec<WidgetNode> = m
        .audit
        .iter()
        .map(|e| {
            let (glyph, tone) = match e.who.as_str() {
                "Owner" => ("user", Tone::Info),
                "System" => ("rotate-cw", Tone::Plain),
                _ => ("heart-pulse", Tone::Good),
            };
            boxed(
                "event",
                row(
                    vec![
                        boxed(format!("badge {}", tone.class()), icon(glyph)),
                        fill(col(
                            vec![
                                strong(e.what.clone(), 15.0),
                                muted(format!("{}, {}", e.at, e.who)),
                            ],
                            2.0,
                        )),
                        txt(model::stamp(e), 12.0, MUTED).into(),
                    ],
                    12.0,
                ),
            )
        })
        .collect();
    vec![boxed("panel timeline", col(rows, 0.0)), muted("The code at the right of each line stands in for the signed receipt the product would produce.")]
}
