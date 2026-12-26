//! The twelve sections. Each reads the model and calls its rules; none of
//! them holds a rule of its own.

use strand_kit::{
    banner, bar, btn, card, chip, divider, fill, grid, heading, item, label, pill, row, stat, tick,
    toggle, txt, wrap, Tone, INK, MUTED,
};
use vieww::foundation::FontWeight;
use vieww::prelude::*;

use crate::model::{usd, Model, QuoteState, Stage, Trade, LABOUR_RATE};
use crate::{St, BRAND, PAGES};

fn stage_tone(stage: Stage) -> Tone {
    match stage {
        Stage::Unassigned => Tone::Bad,
        Stage::Scheduled => Tone::Info,
        Stage::OnTheWay | Stage::OnSite => Tone::Warn,
        Stage::Done => Tone::Good,
    }
}

fn trade_pill(trade: Trade) -> WidgetNode {
    pill(trade.name(), Tone::Plain)
}

fn para(s: impl Into<String>) -> WidgetNode {
    txt(s, 14.0, MUTED).into()
}

fn job_line(m: &Model, j: usize) -> (String, String) {
    let job = &m.jobs[j];
    let c = &m.customers[job.customer];
    (
        format!("{} · {}", job.id, job.title),
        format!("{} · {} · {}", c.name, c.address, job.window),
    )
}

/// A section's widgets.
#[must_use]
pub fn view(st: &St, page: usize, wide: bool) -> Vec<WidgetNode> {
    let m = st.m.get();
    match page {
        0 => dashboard(st, &m, wide),
        1 => requests(st, &m),
        2 => dispatch(st, &m),
        3 => technician(st, &m),
        4 => quotes(st, &m, wide),
        5 => invoices(st, &m),
        6 => plans(st, &m),
        7 => inventory(st, &m),
        8 => messages(&m),
        9 => team(st, &m),
        10 => customers(st, &m),
        _ => activity(&m),
    }
}

fn dashboard(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let open = m.jobs.iter().filter(|j| j.stage != Stage::Done).count();
    let done = m.jobs.iter().filter(|j| j.stage == Stage::Done).count();
    let stats = vec![
        stat(&open.to_string(), "Open jobs today"),
        stat(&done.to_string(), "Jobs completed"),
        stat(&usd(m.outstanding()), "Owed on sent invoices"),
        stat(
            &m.customers
                .iter()
                .filter(|c| c.plan.is_some())
                .count()
                .to_string(),
            "Plan members",
        ),
    ];
    let issues = m.issues();
    let mut rows = vec![heading("Needs attention")];
    if issues.is_empty() {
        rows.push(banner(
            "Nothing needs attention. Every job is staffed, invoiced and stocked.",
            Tone::Good,
        ));
    }
    for (i, issue) in issues.iter().enumerate() {
        if i > 0 {
            rows.push(divider());
        }
        let nav = st.nav.clone();
        let to = issue.page;
        rows.push(item(
            &issue.text,
            &format!("Resolve under {}", PAGES[to].0),
            vec![
                pill(
                    if issue.urgent { "Urgent" } else { "To do" },
                    if issue.urgent { Tone::Bad } else { Tone::Warn },
                ),
                btn(BRAND, "Open", false, move || nav.go(to)),
            ],
        ));
    }
    let mut board = vec![heading("Technicians today")];
    for (t, tech) in m.techs.iter().enumerate() {
        let load = m.load(t);
        board.push(item(
            tech.name,
            &format!("{load} open job{}", if load == 1 { "" } else { "s" }),
            vec![if tech.expires_in < 0 {
                pill("Licence expired", Tone::Bad)
            } else {
                pill("Available", Tone::Good)
            }],
        ));
        board.push(bar(
            BRAND,
            load as f32 / 4.0,
            if load >= 4 { Tone::Warn } else { Tone::Plain },
        ));
    }
    vec![
        grid(stats, if wide { 4 } else { 2 }, 12.0),
        card(rows),
        card(board),
    ]
}

fn requests(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (r, req) in m.requests.iter().enumerate() {
        let c = &m.customers[req.customer];
        let mut rows = vec![
            item(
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
            txt(format!("“{}”", req.text), 15.0, INK).into(),
        ];
        if !req.handled {
            let (a, b) = (st.clone(), st.clone());
            rows.push(row(
                vec![
                    btn(BRAND, "Create job", true, move || {
                        a.act(|m| Ok(m.answer(r, false)))
                    }),
                    btn(BRAND, "Start quote", false, move || {
                        b.act(|m| Ok(m.answer(r, true)))
                    }),
                ],
                8.0,
            ));
        }
        out.push(card(rows));
    }
    out
}

fn dispatch(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut waiting = vec![heading("Waiting for a technician")];
    let unassigned: Vec<usize> = (0..m.jobs.len())
        .filter(|&j| m.jobs[j].stage == Stage::Unassigned)
        .collect();
    if unassigned.is_empty() {
        waiting.push(banner("Every job has a technician.", Tone::Good));
    }
    for (n, &j) in unassigned.iter().enumerate() {
        if n > 0 {
            waiting.push(divider());
        }
        let (title, detail) = job_line(m, j);
        waiting.push(item(&title, &detail, vec![trade_pill(m.jobs[j].trade)]));
        let chips: Vec<WidgetNode> = (0..m.techs.len())
            .map(|t| {
                let st = st.clone();
                let first = m.techs[t].name.split(' ').next().unwrap_or("");
                let text = if m.blocked(t, m.jobs[j].trade).is_some() {
                    format!("{first} (blocked)")
                } else {
                    format!("Assign {first}")
                };
                chip(BRAND, &text, false, move || st.act(|m| m.assign(j, t)))
            })
            .collect();
        waiting.push(wrap(chips, 8.0));
    }
    let mut board = vec![heading("On the board")];
    let mut first = true;
    for j in (0..m.jobs.len()).filter(|&j| m.jobs[j].stage != Stage::Unassigned) {
        if !first {
            board.push(divider());
        }
        first = false;
        let job = &m.jobs[j];
        let (title, detail) = job_line(m, j);
        let who = job.tech.map_or("", |t| m.techs[t].name);
        board.push(item(
            &title,
            &format!("{detail} · {who}"),
            vec![pill(job.stage.name(), stage_tone(job.stage))],
        ));
    }
    vec![card(waiting), card(board)]
}

fn technician(st: &St, m: &Model) -> Vec<WidgetNode> {
    let me = st.tech.get().min(m.techs.len() - 1);
    let who: Vec<WidgetNode> = (0..m.techs.len())
        .map(|t| {
            let tech = st.tech.clone();
            chip(BRAND, m.techs[t].name, t == me, move || tech.set(t))
        })
        .collect();
    let mut out = vec![card(vec![
        label("Signed in on this phone as"),
        wrap(who, 8.0),
    ])];
    let mine: Vec<usize> = (0..m.jobs.len())
        .filter(|&j| m.jobs[j].tech == Some(me) && m.jobs[j].stage != Stage::Done)
        .collect();
    if mine.is_empty() {
        out.push(banner(
            &format!(
                "{} has no open jobs. Assign one under Dispatch and it appears here.",
                m.techs[me].name
            ),
            Tone::Info,
        ));
    }
    for j in mine {
        let job = &m.jobs[j];
        let (title, detail) = job_line(m, j);
        let mut rows = vec![item(
            &title,
            &detail,
            vec![pill(job.stage.name(), stage_tone(job.stage))],
        )];
        rows.push(para(format!(
            "Equipment on file: {}",
            m.customers[job.customer].equipment
        )));
        let done = job.checklist.iter().filter(|c| c.1).count();
        if job.stage == Stage::OnSite {
            rows.push(divider());
            rows.push(label(&format!(
                "Checklist · {done} of {}",
                job.checklist.len()
            )));
            rows.push(bar(
                BRAND,
                done as f32 / job.checklist.len() as f32,
                Tone::Plain,
            ));
            for (s, step) in job.checklist.iter().enumerate() {
                let st = st.clone();
                rows.push(tick(step.0, step.1, move || st.edit(|m| m.tick(j, s))));
            }
            rows.push(divider());
            rows.push(label("Parts used (tap to add one from the truck)"));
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
                    chip(BRAND, &text, used > 0, move || st.act(|m| m.use_part(j, p)))
                })
                .collect();
            rows.push(wrap(parts, 8.0));
            rows.push(divider());
            let photo = st.clone();
            rows.push(item(
                "Photo of the finished work",
                if job.photo {
                    "1 photo attached"
                } else {
                    "Required before the job can be completed"
                },
                vec![if job.photo {
                    pill("Attached", Tone::Good)
                } else {
                    btn(BRAND, "Add photo", false, move || {
                        photo.edit(|m| m.add_photo(j))
                    })
                }],
            ));
        }
        let next = match job.stage {
            Stage::Scheduled => "Set off",
            Stage::OnTheWay => "Arrived",
            _ => "Complete job",
        };
        let st2 = st.clone();
        rows.push(row(
            vec![btn(BRAND, next, true, move || st2.act(|m| m.advance(j)))],
            8.0,
        ));
        out.push(card(rows));
    }
    out
}

fn quotes(st: &St, m: &Model, wide: bool) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (q, quote) in m.quotes.iter().enumerate() {
        let (text, tone) = match quote.state {
            QuoteState::Draft => ("Draft", Tone::Plain),
            QuoteState::Sent => ("Sent, waiting for the customer", Tone::Warn),
            QuoteState::Approved => ("Approved", Tone::Good),
        };
        let mut rows = vec![item(
            &format!("{} · {}", quote.id, quote.title),
            m.customers[quote.customer].name,
            vec![pill(text, tone)],
        )];
        let options: Vec<WidgetNode> = quote
            .options
            .iter()
            .enumerate()
            .map(|(o, opt)| {
                let chosen = quote.chosen == Some(o);
                let mut cells = vec![
                    row(
                        vec![
                            fill(heading(opt.0)),
                            if chosen {
                                pill("Chosen", Tone::Good)
                            } else {
                                SizedBox::shrink().into()
                            },
                        ],
                        8.0,
                    ),
                    txt(usd(opt.2), 22.0, INK).weight(FontWeight::Bold).into(),
                    para(opt.1),
                ];
                if quote.state == QuoteState::Sent {
                    let st = st.clone();
                    cells.push(row(
                        vec![btn(BRAND, "Customer picks this", false, move || {
                            st.act(|m| Ok(m.approve(q, o)))
                        })],
                        0.0,
                    ));
                }
                card(cells)
            })
            .collect();
        rows.push(grid(options, if wide { 3 } else { 1 }, 10.0));
        if quote.state == QuoteState::Draft {
            let st = st.clone();
            rows.push(row(
                vec![btn(BRAND, "Send to customer", true, move || {
                    st.act(|m| Ok(m.send_quote(q)))
                })],
                8.0,
            ));
        }
        out.push(card(rows));
    }
    out
}

fn invoices(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut ready = vec![heading("Ready to invoice")];
    let jobs = m.to_invoice();
    if jobs.is_empty() {
        ready.push(para("No completed jobs are waiting. A job appears here the moment a technician completes it."));
    }
    for j in jobs {
        let (title, detail) = job_line(m, j);
        let (lines, total) = m.bill(j);
        let st = st.clone();
        ready.push(item(
            &title,
            &detail,
            vec![btn(BRAND, "Send invoice", true, move || {
                st.act(|m| m.invoice(j))
            })],
        ));
        for (text, amount) in &lines {
            ready.push(row(
                vec![
                    fill(para(text.clone())),
                    txt(usd(*amount), 14.0, INK).into(),
                ],
                8.0,
            ));
        }
        ready.push(row(
            vec![
                fill(txt("Total", 15.0, INK).weight(FontWeight::Bold)),
                txt(usd(total), 15.0, INK).weight(FontWeight::Bold).into(),
            ],
            8.0,
        ));
    }
    let working = m.jobs.iter().filter(|j| j.stage != Stage::Done).count();
    ready.push(para(format!(
        "{working} job{} still in progress and cannot be invoiced yet. Labour is billed at {} an hour.",
        if working == 1 { " is" } else { "s are" },
        usd(LABOUR_RATE)
    )));
    let mut sent = vec![heading("Sent invoices")];
    for (i, inv) in m.invoices.iter().enumerate() {
        if i > 0 {
            sent.push(divider());
        }
        let st = st.clone();
        let trailing = if inv.paid {
            vec![pill("Paid", Tone::Good)]
        } else {
            vec![
                pill(
                    if inv.age > 30 { "Overdue" } else { "Unpaid" },
                    if inv.age > 30 { Tone::Bad } else { Tone::Warn },
                ),
                btn(BRAND, "Record payment", false, move || {
                    st.act(|m| Ok(m.pay(i)))
                }),
            ]
        };
        sent.push(item(
            &format!("{} · {} · {}", inv.id, inv.title, usd(inv.total)),
            &format!(
                "{} · sent {} day{} ago",
                m.customers[inv.customer].name,
                inv.age,
                if inv.age == 1 { "" } else { "s" }
            ),
            trailing,
        ));
    }
    vec![card(ready), card(sent)]
}

fn plans(st: &St, m: &Model) -> Vec<WidgetNode> {
    let monthly: f32 = m
        .customers
        .iter()
        .filter_map(|c| c.plan.as_ref())
        .map(|p| p.monthly)
        .sum();
    let mut out = vec![banner(
        &format!("Plans bring in {} every month before a single call-out. Members get 15% off repairs in their plan's trade.", usd(monthly)),
        Tone::Info,
    )];
    for (c, customer) in m.customers.iter().enumerate() {
        let Some(plan) = &customer.plan else { continue };
        let (text, tone) = if plan.booked {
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
        let mut trailing = vec![pill(&text, tone)];
        if !plan.booked {
            let st = st.clone();
            trailing.push(btn(BRAND, "Book visit", plan.due_in <= 7, move || {
                st.act(|m| Ok(m.book_plan_visit(c)))
            }));
        }
        out.push(card(vec![
            item(
                customer.name,
                &format!("{} · {} a month", plan.name, usd(plan.monthly)),
                vec![trade_pill(plan.trade)],
            ),
            divider(),
            item(plan.visit, "Included in the plan", trailing),
        ]));
    }
    out
}

fn inventory(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut rows = vec![heading("On the truck")];
    for (p, part) in m.parts.iter().enumerate() {
        if p > 0 {
            rows.push(divider());
        }
        let low = part.stock < part.min;
        let mut trailing = vec![pill(
            &format!("{} in stock", part.stock),
            if part.stock == 0 {
                Tone::Bad
            } else if low {
                Tone::Warn
            } else {
                Tone::Good
            },
        )];
        if low {
            let st = st.clone();
            trailing.push(btn(BRAND, "Reorder", false, move || {
                st.act(|m| Ok(m.reorder(p)))
            }));
        }
        rows.push(item(
            part.name,
            &format!(
                "{} · minimum {} · {} each",
                part.trade.name(),
                part.min,
                usd(part.price)
            ),
            trailing,
        ));
        rows.push(bar(
            BRAND,
            part.stock as f32 / (part.min as f32 * 3.0),
            if low { Tone::Warn } else { Tone::Plain },
        ));
    }
    vec![card(rows)]
}

fn messages(m: &Model) -> Vec<WidgetNode> {
    let mut rows = vec![heading("Sent today")];
    if m.texts.is_empty() {
        rows.push(para("No texts sent yet. When a technician sets off in the Technician app, the customer is told they are on the way."));
    }
    for (i, (customer, text)) in m.texts.iter().enumerate() {
        if i > 0 {
            rows.push(divider());
        }
        rows.push(item(
            m.customers[*customer].name,
            text,
            vec![pill("Delivered", Tone::Good)],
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
    vec![card(rows), banner(&note, Tone::Info)]
}

fn team(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (t, tech) in m.techs.iter().enumerate() {
        let trades: Vec<&str> = tech.trades.iter().map(|t| t.name()).collect();
        let (text, tone) = if tech.expires_in < 0 {
            (format!("Expired {} days ago", -tech.expires_in), Tone::Bad)
        } else if tech.expires_in <= 30 {
            (format!("Expires in {} days", tech.expires_in), Tone::Warn)
        } else {
            (format!("Valid for {} days", tech.expires_in), Tone::Good)
        };
        let mut trailing = vec![pill(&text, tone)];
        if tech.expires_in <= 30 {
            let st = st.clone();
            trailing.push(btn(BRAND, "Mark renewed", tech.expires_in < 0, move || {
                st.act(|m| Ok(m.renew(t)))
            }));
        }
        let mut rows = vec![
            item(tech.name, &trades.join(" · "), vec![]),
            divider(),
            item(
                tech.licence,
                "Checked every time this person is dispatched",
                trailing,
            ),
        ];
        if tech.expires_in < 0 {
            rows.push(banner(
                "Cannot be dispatched until this is renewed.",
                Tone::Bad,
            ));
        }
        out.push(card(rows));
    }
    out
}

fn customers(st: &St, m: &Model) -> Vec<WidgetNode> {
    let mut out = Vec::new();
    for (c, customer) in m.customers.iter().enumerate() {
        let jobs = m.jobs.iter().filter(|j| j.customer == c).count();
        let owed: f32 = m
            .invoices
            .iter()
            .filter(|i| i.customer == c && !i.paid)
            .map(|i| i.total)
            .sum();
        let st = st.clone();
        let on = customer.texts;
        out.push(card(vec![
            item(
                customer.name,
                customer.address,
                vec![customer.plan.as_ref().map_or_else(
                    || pill("No plan", Tone::Plain),
                    |p| pill(p.name, Tone::Info),
                )],
            ),
            para(format!(
                "{} · {jobs} job{} on record · {} owed",
                customer.equipment,
                if jobs == 1 { "" } else { "s" },
                usd(owed)
            )),
            divider(),
            item(
                "Text messages",
                if on {
                    "Agreed to arrival and reminder texts"
                } else {
                    "Has not agreed; no texts are sent"
                },
                vec![toggle(on, move || st.edit(|m| m.set_texts(c, !on)))],
            ),
        ]));
    }
    out
}

fn activity(m: &Model) -> Vec<WidgetNode> {
    let mut rows = Vec::new();
    for (i, e) in m.log.iter().enumerate() {
        if i > 0 {
            rows.push(divider());
        }
        rows.push(item(&e.what, &format!("{} · {}", e.time, e.who), vec![]));
    }
    vec![card(rows)]
}
