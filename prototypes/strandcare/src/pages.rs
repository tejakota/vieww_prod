//! The thirteen screens. Each is a function from the model to widgets.

#[cfg(not(feature = "dom"))]
use std::time::Duration;

use vieww::foundation::{Color, FontWeight};
use vieww::prelude::*;

use crate::model::{self, Med, Model, Status, CONSENTS, FILTERS, SLOTS, SUGGESTED};
use crate::{
    banner, bar, btn, card, chip, col, divider, grid, heading, item, pill, row, sample_image, txt,
    St, Tone, INK, MUTED, PAGES,
};

const LEDES: [&str; 13] = [
    "Today at a glance. Every figure is calculated from the other sections, so a change anywhere shows up here.",
    "Register a referred client and record what they agree to. The client then appears in every other section.",
    "Book today's visits. A caregiver with an expired certificate cannot be booked, because this screen checks Workforce compliance first.",
    "What the caregiver sees on their phone. Check-in and check-out record time and location. Go offline with the button at the top right to see visits queue and sync later.",
    "The caregiver speaks and the note is written on the device, so no audio leaves it. In this prototype the transcription is simulated with a sample note.",
    "Photos stay in the client's record instead of a caregiver's camera roll. A photo can be shared only when both consents are on file. The pictures here are colour placeholders.",
    "The task list a caregiver follows on each visit, and today's medications. Tasks added here appear in Visit verification straight away.",
    "What a relative sees when they sign in. It shows only what the client has agreed to share. Turn consent off in Client records and this page goes blank.",
    "Hours used against hours approved, and which visits are ready to bill. A visit is ready only when it has check-in and check-out, a note, and has synced.",
    "Certificates and when they expire. Scheduling reads this list, so an expired certificate blocks new bookings until it is renewed.",
    "The assistant reads every section, proposes the next action and drafts the message. Nothing is sent without approval, and each approval is written to the audit log. These drafts come from templates; the product would use a language model running on the agency's own machine.",
    "One record per client, shared by every section. The consent switches control what the other sections are allowed to do.",
    "Every action in every section lands here with who did it and when. The signature column stands in for the signed receipts the product would produce.",
];

pub fn view(m: &Model, st: &St, page: usize, wide: bool) -> WidgetNode {
    let mut all: Vec<WidgetNode> = vec![
        txt(PAGES[page], 26.0, INK).weight(FontWeight::Bold).into(),
        txt(LEDES[page], 15.0, MUTED).into(),
    ];
    if let Some((tone, text)) = &m.msg {
        all.push(banner(text, *tone));
    }
    all.extend(match page {
        0 => dashboard(m, st, wide),
        1 => intake(m, st),
        2 => schedule(m, st, wide),
        3 => visits(m, st),
        4 => notes(m, st),
        5 => photos(m, st, wide),
        6 => care_plan(m, st, wide),
        7 => family(m, st, wide),
        8 => billing(m),
        9 => workforce(m, st),
        10 => assistant(m, st),
        11 => records(m, st, wide),
        _ => audit(m),
    });
    col(all, 16.0)
}

fn clients(m: &Model, st: &St, wide: bool) -> WidgetNode {
    let chips = m
        .clients
        .iter()
        .enumerate()
        .map(|(i, c)| chip(c.name, i == m.sel, st.act(move |m| m.sel = i)))
        .collect();
    grid(chips, if wide { 4 } else { 2 }, 8.0)
}

fn status(s: Status) -> WidgetNode {
    let (label, tone) = s.label();
    pill(label, tone)
}

fn med(s: Med) -> WidgetNode {
    match s {
        Med::Due => pill("Due", Tone::Warn),
        Med::Given => pill("Given", Tone::Good),
        Med::Missed => pill("Missed", Tone::Bad),
    }
}

fn first(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

fn dashboard(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let done: Vec<_> = m
        .visits
        .iter()
        .filter(|v| v.status == Status::Completed)
        .collect();
    let ready = done
        .iter()
        .filter(|v| Model::claim(v) == (true, true, true))
        .count();
    let missed = m
        .visits
        .iter()
        .filter(|v| v.status == Status::Missed)
        .count();
    let issues = m.issues();
    let tile = |n: String, label: &str| {
        card(vec![
            txt(n, 30.0, INK).weight(FontWeight::Bold).into(),
            txt(label, 13.0, MUTED).into(),
        ])
    };
    let tiles = vec![
        tile(
            format!("{}/{}", done.len(), m.visits.len()),
            "visits completed today",
        ),
        tile(missed.to_string(), "missed visits"),
        tile(ready.to_string(), "visits ready to bill"),
        tile(issues.len().to_string(), "items needing attention"),
    ];
    let mut list = vec![heading("Needs attention")];
    for i in &issues {
        let (s, page) = (st.clone(), i.page);
        list.push(item(
            &i.text,
            "",
            if wide {
                vec![
                    pill(
                        if i.urgent { "Urgent" } else { "Soon" },
                        if i.urgent { Tone::Bad } else { Tone::Warn },
                    ),
                    btn("Open", false, move || s.go(page)),
                ]
            } else {
                // A phone has room for the sentence and one button.
                vec![btn("Open", false, move || s.go(page))]
            },
        ));
    }
    if issues.is_empty() {
        list.push(txt("Nothing needs attention.", 14.0, MUTED).into());
    }
    vec![grid(tiles, if wide { 4 } else { 2 }, 12.0), card(list)]
}

fn intake(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut refs = vec![heading("Referrals waiting")];
    for (i, c) in m.referrals.iter().enumerate() {
        let agreed: Vec<&str> = (0..3)
            .filter(|k| c.consent[*k])
            .map(|k| ["photos", "family sharing", "voice notes"][k])
            .collect();
        refs.push(item(
            &format!("{}, {}", c.name, c.age),
            &format!(
                "{} · {} · {} hours a month · agrees to {}",
                c.city,
                c.payer,
                c.auth,
                agreed.join(", ")
            ),
            vec![btn("Register", true, st.act(move |m| m.register(i)))],
        ));
    }
    if m.referrals.is_empty() {
        refs.push(txt("No referrals are waiting.", 14.0, MUTED).into());
    }
    let mut cur = vec![heading("Current clients")];
    for c in &m.clients {
        cur.push(item(
            &format!("{}, {}", c.name, c.age),
            &format!("{} · {}", c.city, c.payer),
            vec![],
        ));
    }
    vec![card(refs), card(cur)]
}

fn schedule(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let mut order: Vec<usize> = (0..m.visits.len()).collect();
    order.sort_by_key(|i| m.visits[*i].time);
    let mut today = vec![heading("Today")];
    for i in order {
        let v = &m.visits[i];
        let mut trail = vec![status(v.status)];
        if v.status == Status::Scheduled {
            let label = if v.reminded {
                "Reminder sent"
            } else {
                "Send reminder"
            };
            trail.push(btn(
                label,
                false,
                st.act(move |m| {
                    m.visits[i].reminded = true;
                    let name = m.clients[m.visits[i].client].name;
                    m.log("Owner", format!("Sent visit reminder to {name}"));
                }),
            ));
        }
        today.push(item(
            &format!("{}  {}", v.time, m.clients[v.client].name),
            &format!(
                "{} · {} · {} hours",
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
    let n = if wide { 4 } else { 2 };
    let book = card(vec![
        heading("Book a two-hour visit"),
        txt("Client", 13.0, MUTED).into(),
        grid(who, n, 8.0),
        txt("Caregiver", 13.0, MUTED).into(),
        grid(staff, n.min(3), 8.0),
        txt("Start time", 13.0, MUTED).into(),
        grid(slots, 3, 8.0),
        row(vec![btn("Book visit", true, st.act(Model::book))], 8.0),
    ]);
    vec![card(today), book]
}

fn visits(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (i, v) in m.visits.iter().enumerate() {
        if v.status == Status::Missed {
            continue;
        }
        let c = &m.clients[v.client];
        let mut detail = format!(
            "{} · {} · {} hours planned",
            m.staff[v.staff].name, c.city, v.hours
        );
        if let Some(t) = &v.check_in {
            detail.push_str(&format!(" · in {t}, location captured"));
        }
        if let Some(t) = &v.check_out {
            detail.push_str(&format!(" · out {t}"));
        }
        let mut trail = vec![status(v.status)];
        if !v.synced {
            trail.push(pill("Waiting to sync", Tone::Warn));
        }
        let mut body = vec![item(&format!("{}  {}", v.time, c.name), &detail, trail)];
        if v.status != Status::Scheduled {
            for (k, task) in c.tasks.iter().enumerate() {
                let sig = st.m.clone();
                let on = v.done.get(k).copied().unwrap_or(false);
                let locked = v.status == Status::Completed;
                body.push(crate::tick(task, on, move || {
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
        let action = match v.status {
            Status::Scheduled => btn("Check in", true, st.act(move |m| m.check_in(i))),
            Status::InProgress => btn("Check out", true, st.act(move |m| m.check_out(i))),
            _ if v.note.is_some() => pill("Note saved", Tone::Good),
            _ => {
                let s = st.clone();
                btn("Add visit note", false, move || s.go(4))
            }
        };
        body.push(row(vec![action], 8.0));
        out.push(card(body));
    }
    out
}

fn notes(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut open = vec![heading("Visits without a note")];
    let mut any = false;
    for (i, v) in m.visits.iter().enumerate() {
        if v.note.is_some() || !matches!(v.status, Status::InProgress | Status::Completed) {
            continue;
        }
        any = true;
        open.push(item(
            &format!("{}  {}", v.time, m.clients[v.client].name),
            m.staff[v.staff].name,
            vec![btn(
                "Dictate note",
                m.dictating != Some(i),
                st.act(move |m| m.dictate(i)),
            )],
        ));
    }
    if !any {
        open.push(
            txt(
                "Every visit that has started already has a note.",
                14.0,
                MUTED,
            )
            .into(),
        );
    }
    let mut out = vec![card(open)];
    if m.dictating.is_some() {
        let full = m.sample_note();
        // The transcript writes itself out over a few seconds. In HTML there
        // is no frame clock to animate on, so it is simply shown.
        #[cfg(feature = "dom")]
        let typing: WidgetNode = txt(full, 15.0, INK).into();
        #[cfg(not(feature = "dom"))]
        let typing: WidgetNode = Animated::new(1.0)
            .from(0.0)
            .duration(Duration::from_millis(2800))
            .key(format!("take-{}", m.takes))
            .build(move |p: f32| {
                let n = (full.chars().count() as f32 * p).ceil() as usize;
                txt(full.chars().take(n.max(1)).collect::<String>(), 15.0, INK).into()
            })
            .into();
        out.push(card(vec![
            heading("Listening and writing on this device"),
            typing,
            row(
                vec![
                    btn("Save to client record", true, st.act(Model::save_note)),
                    btn("Discard", false, st.act(|m| m.dictating = None)),
                ],
                8.0,
            ),
        ]));
    }
    let mut saved = vec![heading("Saved notes")];
    for v in m.visits.iter().filter(|v| v.note.is_some()) {
        saved.push(divider());
        saved.push(
            txt(
                format!("{} · {}", m.clients[v.client].name, m.staff[v.staff].name),
                13.0,
                MUTED,
            )
            .into(),
        );
        saved.push(txt(v.note.clone().unwrap_or_default(), 15.0, INK).into());
    }
    out.push(card(saved));
    out
}

fn photo_tile(m: &Model, i: usize, extra: Vec<WidgetNode>) -> WidgetNode {
    let p = &m.photos[i];
    let a = Color::rgb(p.tint.0, p.tint.1, p.tint.2);
    let mut body = vec![
        sample_image(a, a.lerp(INK, 0.5)),
        txt(p.label, 14.0, INK).weight(FontWeight::Medium).into(),
        txt(m.clients[p.client].name, 13.0, MUTED).into(),
    ];
    body.extend(extra);
    card(body)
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
            let label = if p.shared {
                "Stop sharing"
            } else {
                "Share with family"
            };
            vec![row(
                vec![btn(label, false, st.act(move |m| m.share(i)))],
                0.0,
            )]
        } else {
            vec![txt("Sharing needs photo and family consent", 12.0, MUTED).into()]
        };
        tiles.push(photo_tile(m, i, extra));
    }
    vec![
        card(vec![
            heading("Find a photo by what it shows"),
            grid(filters, if wide { 5 } else { 2 }, 8.0),
        ]),
        grid(tiles, if wide { 4 } else { 2 }, 12.0),
    ]
}

fn care_plan(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let c = &m.clients[m.sel];
    let mut tasks = vec![heading("Tasks for every visit")];
    for t in &c.tasks {
        tasks.push(txt(format!("•  {t}"), 15.0, INK).into());
    }
    if m.extra_tasks < SUGGESTED.len() {
        let next = SUGGESTED[m.extra_tasks];
        tasks.push(row(
            vec![btn(
                &format!("Add \"{next}\""),
                false,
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
    let mut meds = vec![heading("Medications today")];
    for (k, (time, name, state)) in c.meds.iter().enumerate() {
        let set = |to: Med| {
            st.act(move |m| {
                let sel = m.sel;
                m.clients[sel].meds[k].2 = to;
                let (med, who) = (m.clients[sel].meds[k].1, m.clients[sel].name);
                m.log("Caregiver", format!("Marked {med} as {to:?} for {who}"));
            })
        };
        meds.push(item(
            name,
            time,
            vec![
                med(*state),
                btn("Given", false, set(Med::Given)),
                btn("Missed", false, set(Med::Missed)),
            ],
        ));
    }
    if c.meds.is_empty() {
        meds.push(txt("No medications on file.", 14.0, MUTED).into());
    }
    let pair = vec![card(tasks), card(meds)];
    vec![
        clients(m, st, wide),
        grid(pair, if wide { 2 } else { 1 }, 16.0),
    ]
}

fn family(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let (sel, c) = (m.sel, &m.clients[m.sel]);
    let mut out = vec![
        clients(m, st, wide),
        txt(format!("Signed in as {}", c.contact), 13.0, MUTED).into(),
    ];
    if !c.consent[1] {
        out.push(banner(
            &format!(
                "{} has not agreed to share updates with family, so nothing is shown.",
                c.name
            ),
            Tone::Info,
        ));
        return out;
    }
    let mut v = vec![heading("Today's visits")];
    for x in m.visits.iter().filter(|x| x.client == sel) {
        v.push(item(
            &format!("{}  {}", x.time, first(m.staff[x.staff].name)),
            "",
            vec![status(x.status)],
        ));
    }
    let mut meds = vec![heading("Medications")];
    for (time, name, state) in &c.meds {
        meds.push(item(name, time, vec![med(*state)]));
    }
    out.push(grid(
        vec![card(v), card(meds)],
        if wide { 2 } else { 1 },
        16.0,
    ));
    let mut up = vec![heading("Caregiver updates")];
    for x in m.visits.iter().filter(|x| x.client == sel) {
        if let Some(n) = &x.note {
            up.push(txt(n.clone(), 15.0, INK).into());
        }
    }
    if up.len() == 1 {
        up.push(txt("No updates yet today.", 14.0, MUTED).into());
    }
    out.push(card(up));
    let shared: Vec<WidgetNode> = (0..m.photos.len())
        .filter(|i| m.photos[*i].client == sel && m.photos[*i].shared && c.consent[0])
        .map(|i| photo_tile(m, i, vec![]))
        .collect();
    if shared.is_empty() {
        out.push(card(vec![
            heading("Shared photos"),
            txt("No photos have been shared.", 14.0, MUTED).into(),
        ]));
    } else {
        out.push(grid(shared, if wide { 4 } else { 2 }, 12.0));
    }
    out
}

fn billing(m: &Model) -> Vec<WidgetNode> {
    let mut hours = vec![heading("Authorised hours this month")];
    for c in &m.clients {
        let r = c.used / c.auth;
        let (label, tone) = if r > 1.0 {
            ("Over limit", Tone::Bad)
        } else if r >= 0.85 {
            ("Near limit", Tone::Warn)
        } else {
            ("Within limit", Tone::Good)
        };
        hours.push(item(
            c.name,
            &format!("{} · {} of {} hours", c.payer, c.used, c.auth),
            vec![pill(label, tone)],
        ));
        hours.push(bar(r, tone));
    }
    let mut done = vec![heading("Completed visits")];
    for v in m.visits.iter().filter(|v| v.status == Status::Completed) {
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
    }
    vec![card(hours), card(done)]
}

fn workforce(m: &Model, st: &St) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (s, person) in m.staff.iter().enumerate() {
        let mut body = vec![item(
            person.name,
            person.role,
            if m.expired(s).is_empty() {
                vec![]
            } else {
                vec![pill("Cannot be scheduled", Tone::Bad)]
            },
        )];
        for (c, (cert, days)) in person.certs.iter().enumerate() {
            let p = if *days < 0 {
                pill("Expired", Tone::Bad)
            } else if *days < 30 {
                pill(&format!("{days} days left"), Tone::Warn)
            } else {
                pill("Valid", Tone::Good)
            };
            let mut trail = vec![p];
            if *days < 30 {
                trail.push(btn("Mark renewed", false, st.act(move |m| m.renew(s, c))));
            }
            body.push(divider());
            body.push(item(
                cert,
                &if *days < 0 {
                    format!("Expired {} days ago", -days)
                } else {
                    format!("Expires in {days} days")
                },
                trail,
            ));
        }
        out.push(card(body));
    }
    out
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
                    true,
                    st.act(move |m| m.approve(&key, &text)),
                )
            };
            card(vec![
                item(
                    &i.text,
                    "",
                    vec![pill(
                        if i.urgent { "Urgent" } else { "Soon" },
                        if i.urgent { Tone::Bad } else { Tone::Warn },
                    )],
                ),
                Container::new()
                    .color(crate::BG)
                    .radius(8.0)
                    .padding(EdgeInsets::all(12.0))
                    .child(txt(i.draft, 14.0, INK))
                    .into(),
                row(vec![trailing], 0.0),
            ])
        })
        .collect()
}

fn records(m: &Model, st: &St, wide: bool) -> Vec<WidgetNode> {
    let (sel, c) = (m.sel, &m.clients[m.sel]);
    let count = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let visits = m.visits.iter().filter(|v| v.client == sel).count();
    let notes = m
        .visits
        .iter()
        .filter(|v| v.client == sel && v.note.is_some())
        .count();
    let photos = m.photos.iter().filter(|p| p.client == sel).count();
    let about = card(vec![
        heading(&format!("{}, {}", c.name, c.age)),
        txt(format!("{}, Arizona · {}", c.city, c.payer), 15.0, INK).into(),
        txt(format!("Family contact: {}", c.contact), 14.0, MUTED).into(),
        txt(
            format!(
                "{} today · {} · {}",
                count(visits, "visit"),
                count(notes, "note"),
                count(photos, "photo")
            ),
            14.0,
            MUTED,
        )
        .into(),
    ]);
    let mut consent = vec![heading("Consent")];
    for (k, label) in CONSENTS.iter().enumerate() {
        let sig = st.m.clone();
        consent.push(row(
            vec![
                crate::fill(txt(*label, 15.0, INK)),
                crate::toggle(c.consent[k], move || {
                    sig.update(|m| m.set_consent(k, !m.clients[m.sel].consent[k]))
                }),
            ],
            12.0,
        ));
    }
    consent.push(txt("Each change is recorded in the audit log.", 13.0, MUTED).into());
    vec![
        clients(m, st, wide),
        grid(vec![about, card(consent)], if wide { 2 } else { 1 }, 16.0),
    ]
}

fn audit(m: &Model) -> Vec<WidgetNode> {
    let mut rows = Vec::new();
    for (i, e) in m.audit.iter().enumerate() {
        if i > 0 {
            rows.push(divider());
        }
        rows.push(item(
            &e.what,
            &format!("{} · {}", e.at, e.who),
            vec![txt(model::stamp(e), 12.0, MUTED).into()],
        ));
    }
    vec![card(rows)]
}
