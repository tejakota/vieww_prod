//! Sample data for a fictional home services company, and the rules that tie
//! the sections together. Every rule lives here, so a change made in one
//! section is seen by all the others: a part used on a job leaves the truck's
//! stock, a job cannot be invoiced until it is finished, an expired licence
//! keeps a technician off the board.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    Hvac,
    Pool,
    Pest,
}

impl Trade {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hvac => "Heating and cooling",
            Self::Pool => "Pool",
            Self::Pest => "Pest control",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Customer {
    pub name: &'static str,
    pub address: &'static str,
    pub equipment: &'static str,
    /// Where they are on the service-area map, in its 160 × 100 grid.
    pub at: (f32, f32),
    /// Maintenance plan membership.
    pub plan: Option<Plan>,
    /// Whether the customer agreed to text messages.
    pub texts: bool,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub name: &'static str,
    pub trade: Trade,
    pub monthly: f32,
    pub visit: &'static str,
    /// Days until the next included visit is due; negative is overdue.
    pub due_in: i32,
    /// The job booked for that visit, once there is one.
    pub booked: bool,
}

#[derive(Clone, Debug)]
pub struct Tech {
    pub name: &'static str,
    pub trades: Vec<Trade>,
    pub licence: &'static str,
    /// Days until the licence expires; negative is expired.
    pub expires_in: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Unassigned,
    Scheduled,
    OnTheWay,
    OnSite,
    Done,
}

impl Stage {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unassigned => "Unassigned",
            Self::Scheduled => "Scheduled",
            Self::OnTheWay => "On the way",
            Self::OnSite => "On site",
            Self::Done => "Completed",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Job {
    pub id: u32,
    pub customer: usize,
    pub trade: Trade,
    pub title: String,
    pub window: &'static str,
    /// When it starts, as an hour of the day (13.5 is 1:30 pm).
    pub start: f32,
    pub tech: Option<usize>,
    pub stage: Stage,
    pub checklist: Vec<(&'static str, bool)>,
    pub photo: bool,
    /// (part index, quantity)
    pub parts: Vec<(usize, u32)>,
    pub hours: f32,
    pub invoiced: bool,
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: &'static str,
    pub trade: Trade,
    pub stock: u32,
    pub min: u32,
    pub price: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuoteState {
    Draft,
    Sent,
    Approved,
}

#[derive(Clone, Debug)]
pub struct Quote {
    pub id: u32,
    pub customer: usize,
    pub trade: Trade,
    pub title: String,
    pub options: Vec<(&'static str, &'static str, f32)>,
    pub state: QuoteState,
    pub chosen: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Invoice {
    pub id: u32,
    pub customer: usize,
    pub title: String,
    pub lines: Vec<(String, f32)>,
    pub total: f32,
    pub paid: bool,
    /// Days since it was sent.
    pub age: u32,
}

#[derive(Clone, Debug)]
pub struct Request {
    pub customer: usize,
    pub trade: Trade,
    pub text: &'static str,
    pub received: &'static str,
    pub handled: bool,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub time: String,
    pub who: &'static str,
    pub what: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub text: String,
    /// The section that resolves it.
    pub page: usize,
    pub urgent: bool,
}

/// The yard the trucks leave from, on the map's grid.
pub const DEPOT: (f32, f32) = (64.0, 38.0);
/// The time the sample day is frozen at, as an hour of the day.
pub const NOW: f32 = 8.7;
/// Invoiced revenue for the last seven days, today last.
pub const WEEK: [(&str, f32); 7] = [
    ("Sun", 420.0),
    ("Mon", 2_310.0),
    ("Tue", 1_840.0),
    ("Wed", 2_965.0),
    ("Thu", 2_120.0),
    ("Fri", 3_480.0),
    ("Today", 1_260.0),
];
/// Monthly recurring plan revenue for the last six months, this month last.
pub const PLAN_MONTHS: [f32; 6] = [96.0, 115.0, 134.0, 153.0, 187.0, 206.0];

pub const LABOUR_RATE: f32 = 95.0;
pub const PLAN_DISCOUNT: f32 = 0.15;

#[derive(Clone, Debug)]
pub struct Model {
    pub customers: Vec<Customer>,
    pub techs: Vec<Tech>,
    pub jobs: Vec<Job>,
    pub parts: Vec<Part>,
    pub quotes: Vec<Quote>,
    pub invoices: Vec<Invoice>,
    pub requests: Vec<Request>,
    /// Text messages sent to customers: (customer, text).
    pub texts: Vec<(usize, String)>,
    pub log: Vec<Entry>,
    clock: u32,
    next_id: u32,
}

/// Dollars, with thousands separators.
#[must_use]
pub fn usd(amount: f32) -> String {
    let cents = (f64::from(amount) * 100.0).round() as i64;
    let sign = if cents < 0 { "−" } else { "" };
    let cents = cents.abs();
    let (whole, frac) = (cents / 100, cents % 100);
    let digits = whole.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{sign}${out}.{frac:02}")
}

fn checklist(trade: Trade) -> Vec<(&'static str, bool)> {
    let items: &[&str] = match trade {
        Trade::Hvac => &[
            "Check refrigerant pressures",
            "Inspect capacitor and contactor",
            "Clear condensate drain",
            "Replace or wash filter",
        ],
        Trade::Pool => &[
            "Test and balance water chemistry",
            "Empty skimmer and pump baskets",
            "Brush walls and steps",
            "Check filter pressure",
        ],
        Trade::Pest => &[
            "Inspect entry points",
            "Treat perimeter and block wall",
            "Check bait stations",
            "Leave service notice",
        ],
    };
    items.iter().map(|s| (*s, false)).collect()
}

impl Default for Model {
    fn default() -> Self {
        Self::sample()
    }
}

impl Model {
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn sample() -> Self {
        let plan = |name, trade, monthly, visit, due_in| {
            Some(Plan {
                name,
                trade,
                monthly,
                visit,
                due_in,
                booked: false,
            })
        };
        let customers = vec![
            Customer {
                name: "Elena Ramirez",
                address: "2140 E Juniper Ave, Mesa",
                equipment: "4-ton heat pump, installed 2014",
                at: (84.0, 24.0),
                plan: plan(
                    "Comfort plan",
                    Trade::Hvac,
                    19.0,
                    "Pre-summer cooling tune-up",
                    -3,
                ),
                texts: true,
            },
            Customer {
                name: "Walter Nguyen",
                address: "615 W Saguaro Dr, Chandler",
                equipment: "15,000-gallon pool, variable-speed pump",
                at: (50.0, 70.0),
                plan: plan(
                    "Weekly pool care",
                    Trade::Pool,
                    145.0,
                    "Quarterly filter clean",
                    9,
                ),
                texts: true,
            },
            Customer {
                name: "Priya Shah",
                address: "88 N Ocotillo Ct, Gilbert",
                equipment: "Single-storey home, block wall yard",
                at: (92.0, 56.0),
                plan: plan(
                    "Pest shield",
                    Trade::Pest,
                    42.0,
                    "Bi-monthly perimeter treatment",
                    2,
                ),
                texts: false,
            },
            Customer {
                name: "Desert Bloom Dental",
                address: "3301 S Mill Ave, Tempe",
                equipment: "Two 5-ton rooftop units",
                at: (27.0, 44.0),
                plan: None,
                texts: true,
            },
            Customer {
                name: "Marcus Bell",
                address: "947 E Ironwood Way, Queen Creek",
                equipment: "3.5-ton split system, installed 2009",
                at: (124.0, 80.0),
                plan: None,
                texts: true,
            },
        ];
        let techs = vec![
            Tech {
                name: "Maria Lopez",
                trades: vec![Trade::Hvac],
                licence: "Refrigerant handling certificate",
                expires_in: 240,
            },
            Tech {
                name: "Devon Clark",
                trades: vec![Trade::Hvac, Trade::Pool],
                licence: "Refrigerant handling certificate",
                expires_in: 21,
            },
            Tech {
                name: "Aisha Karim",
                trades: vec![Trade::Pool],
                licence: "Pool operator certificate",
                expires_in: 410,
            },
            Tech {
                name: "Tom Becker",
                trades: vec![Trade::Pest],
                licence: "Pesticide applicator licence",
                expires_in: -6,
            },
        ];
        let job = |id, customer, trade, title: &str, window, tech: Option<usize>, stage| Job {
            id,
            customer,
            trade,
            title: title.to_owned(),
            window,
            start: match id {
                1041 => 8.0,
                1042 => 9.5,
                1043 => 10.5,
                1044 => 13.0,
                _ => 7.0,
            },
            tech,
            stage,
            checklist: checklist(trade),
            photo: false,
            parts: Vec::new(),
            hours: 1.5,
            invoiced: false,
        };
        let mut jobs = vec![
            job(
                1041,
                3,
                Trade::Hvac,
                "Rooftop unit not cooling",
                "8:00 – 10:00",
                Some(0),
                Stage::OnSite,
            ),
            job(
                1042,
                1,
                Trade::Pool,
                "Weekly pool service",
                "9:00 – 11:00",
                Some(2),
                Stage::Scheduled,
            ),
            job(
                1043,
                4,
                Trade::Hvac,
                "No cooling: outdoor unit humming",
                "10:00 – 12:00",
                None,
                Stage::Unassigned,
            ),
            job(
                1044,
                2,
                Trade::Pest,
                "Scorpions seen in garage",
                "1:00 – 3:00",
                None,
                Stage::Unassigned,
            ),
            job(
                1039,
                0,
                Trade::Hvac,
                "Thermostat replacement",
                "7:00 – 8:00",
                Some(1),
                Stage::Done,
            ),
        ];
        // The job in progress already has two steps ticked.
        jobs[0].checklist[0].1 = true;
        jobs[0].checklist[1].1 = true;
        // Yesterday's finished job, waiting for its invoice.
        for step in &mut jobs[4].checklist {
            step.1 = true;
        }
        jobs[4].photo = true;
        jobs[4].parts = vec![(3, 1)];
        jobs[4].hours = 1.0;

        let parts = vec![
            Part {
                name: "Run capacitor 45/5 µF",
                trade: Trade::Hvac,
                stock: 2,
                min: 4,
                price: 38.0,
            },
            Part {
                name: "Contactor, 2-pole 30 A",
                trade: Trade::Hvac,
                stock: 6,
                min: 3,
                price: 46.0,
            },
            Part {
                name: "Pleated filter 20×25×1",
                trade: Trade::Hvac,
                stock: 14,
                min: 8,
                price: 18.0,
            },
            Part {
                name: "Smart thermostat",
                trade: Trade::Hvac,
                stock: 3,
                min: 2,
                price: 189.0,
            },
            Part {
                name: "Chlorine tablets, 3-inch (each)",
                trade: Trade::Pool,
                stock: 40,
                min: 20,
                price: 4.5,
            },
            Part {
                name: "Pump basket",
                trade: Trade::Pool,
                stock: 1,
                min: 2,
                price: 27.0,
            },
            Part {
                name: "Perimeter concentrate (bottle)",
                trade: Trade::Pest,
                stock: 5,
                min: 3,
                price: 64.0,
            },
            Part {
                name: "Bait station",
                trade: Trade::Pest,
                stock: 9,
                min: 6,
                price: 12.0,
            },
        ];
        let quotes = vec![
            Quote {
                id: 507,
                customer: 4,
                trade: Trade::Hvac,
                title: "Replace 3.5-ton split system".to_owned(),
                options: vec![
                    (
                        "Good",
                        "14.3 SEER2 single-stage, 10-year parts warranty",
                        7_850.0,
                    ),
                    (
                        "Better",
                        "16 SEER2 two-stage, quieter, 10-year parts and labour",
                        9_640.0,
                    ),
                    (
                        "Best",
                        "18 SEER2 variable-speed heat pump, 12-year parts and labour",
                        12_300.0,
                    ),
                ],
                state: QuoteState::Sent,
                chosen: None,
            },
            Quote {
                id: 508,
                customer: 1,
                trade: Trade::Pool,
                title: "Replace pool filter".to_owned(),
                options: vec![
                    ("Good", "Cartridge filter, same size", 890.0),
                    (
                        "Better",
                        "Larger cartridge filter, cleaned twice a year",
                        1_240.0,
                    ),
                ],
                state: QuoteState::Draft,
                chosen: None,
            },
        ];
        let invoices = vec![
            Invoice {
                id: 2203,
                customer: 3,
                title: "Quarterly rooftop maintenance".to_owned(),
                lines: vec![
                    ("Labour, 3 hours".to_owned(), 285.0),
                    ("Filters ×4".to_owned(), 72.0),
                ],
                total: 357.0,
                paid: false,
                age: 34,
            },
            Invoice {
                id: 2207,
                customer: 1,
                title: "Pool pump seal replacement".to_owned(),
                lines: vec![
                    ("Labour, 2 hours".to_owned(), 190.0),
                    ("Seal kit".to_owned(), 41.0),
                ],
                total: 231.0,
                paid: true,
                age: 12,
            },
        ];
        let requests = vec![
            Request {
                customer: 0,
                trade: Trade::Hvac,
                text: "Upstairs is five degrees warmer than downstairs. Can someone look at it this week?",
                received: "Today, 7:42 am, website form",
                handled: false,
            },
            Request {
                customer: 2,
                trade: Trade::Pest,
                text: "Would like a price for a termite inspection before we list the house.",
                received: "Yesterday, 4:15 pm, phone",
                handled: false,
            },
        ];
        let mut m = Self {
            customers,
            techs,
            jobs,
            parts,
            quotes,
            invoices,
            requests,
            texts: Vec::new(),
            log: Vec::new(),
            clock: 8 * 60 + 5,
            next_id: 1045,
        };
        m.note(
            "Maria Lopez",
            "Arrived at Desert Bloom Dental for job 1041".to_owned(),
        );
        m
    }

    fn note(&mut self, who: &'static str, what: String) {
        self.clock += 7;
        let (h, min) = (self.clock / 60 % 24, self.clock % 60);
        let (h12, half) = (
            if h % 12 == 0 { 12 } else { h % 12 },
            if h < 12 { "am" } else { "pm" },
        );
        self.log.insert(
            0,
            Entry {
                time: format!("{h12}:{min:02} {half}"),
                who,
                what,
            },
        );
    }

    fn first_name(&self, tech: usize) -> &'static str {
        self.techs[tech].name.split(' ').next().unwrap_or("")
    }

    /// Why this technician cannot take this trade's work, if they cannot.
    #[must_use]
    pub fn blocked(&self, tech: usize, trade: Trade) -> Option<String> {
        let t = &self.techs[tech];
        if !t.trades.contains(&trade) {
            return Some(format!(
                "{} is not trained for {} work.",
                t.name,
                trade.name().to_lowercase()
            ));
        }
        if t.expires_in < 0 {
            return Some(format!(
                "{}'s {} expired {} days ago. Renew it under Team and licences first.",
                t.name,
                t.licence.to_lowercase(),
                -t.expires_in
            ));
        }
        None
    }

    /// Where a technician's truck is on the map: at a customer's when on
    /// site, part of the way there when on the way, otherwise at the yard.
    #[must_use]
    pub fn truck(&self, tech: usize) -> (f32, f32) {
        let home = (
            DEPOT.0 + tech as f32 * 5.5 - 8.0,
            DEPOT.1 + 6.0 - (tech % 2) as f32 * 2.5,
        );
        for j in &self.jobs {
            if j.tech != Some(tech) {
                continue;
            }
            let to = self.customers[j.customer].at;
            match j.stage {
                Stage::OnSite => return to,
                Stage::OnTheWay => {
                    return (
                        home.0 + (to.0 - home.0) * 0.62,
                        home.1 + (to.1 - home.1) * 0.62,
                    )
                }
                _ => {}
            }
        }
        home
    }

    /// The sign-in preview's story: the sample day after `step` actions,
    /// and a sentence about the last one.
    #[must_use]
    pub fn demo(step: i32) -> (Self, &'static str) {
        let mut m = Self::sample();
        let step = step.rem_euclid(6);
        let mut said = "Two jobs are waiting for a technician.";
        if step >= 1 {
            let _ = m.assign(2, 1);
            said = "The dispatcher drags a job onto Devon's lane.";
        }
        if step >= 2 {
            let _ = m.advance(2);
            said = "Devon sets off, and the customer gets a text.";
        }
        if step >= 3 {
            let _ = m.advance(2);
            said = "On site. The checklist and a photo come next.";
        }
        if step >= 4 {
            for i in 0..m.jobs[2].checklist.len() {
                m.tick(2, i);
            }
            m.add_photo(2);
            let _ = m.use_part(2, 0);
            let _ = m.advance(2);
            said = "Job completed, with the part taken off the truck.";
        }
        if step >= 5 {
            let _ = m.invoice(2);
            said = "The invoice is already written and sent.";
        }
        (m, said)
    }

    /// How many open jobs a technician has today.
    #[must_use]
    pub fn load(&self, tech: usize) -> usize {
        self.jobs
            .iter()
            .filter(|j| j.tech == Some(tech) && j.stage != Stage::Done)
            .count()
    }

    /// Put a technician on a job.
    ///
    /// # Errors
    ///
    /// When the technician is not trained for the trade or their licence has
    /// expired.
    pub fn assign(&mut self, job: usize, tech: usize) -> Result<String, String> {
        if let Some(why) = self.blocked(tech, self.jobs[job].trade) {
            return Err(why);
        }
        let j = &mut self.jobs[job];
        j.tech = Some(tech);
        j.stage = Stage::Scheduled;
        let (id, name) = (j.id, self.techs[tech].name);
        self.note("Dispatcher", format!("Assigned job {id} to {name}"));
        Ok(format!(
            "Job {id} assigned to {name}. It is now in their list in the Technician app."
        ))
    }

    /// Move a job to its next stage: set off, arrive, complete.
    ///
    /// # Errors
    ///
    /// When completing a job whose checklist or photo is missing.
    pub fn advance(&mut self, job: usize) -> Result<String, String> {
        let Some(tech) = self.jobs[job].tech else {
            return Err("Assign a technician first.".to_owned());
        };
        let who = self.techs[tech].name;
        let (id, customer) = (self.jobs[job].id, self.jobs[job].customer);
        let name = self.customers[customer].name;
        match self.jobs[job].stage {
            Stage::Scheduled => {
                self.jobs[job].stage = Stage::OnTheWay;
                self.note(who, format!("Set off for job {id}"));
                if self.customers[customer].texts {
                    let first = self.first_name(tech);
                    self.texts.insert(
                        0,
                        (customer, format!("{first} from Saguaro Home Services is on the way and should arrive in about 20 minutes.")),
                    );
                    Ok(format!(
                        "On the way. {name} was sent a text with the arrival time."
                    ))
                } else {
                    Ok(format!("On the way. {name} has not agreed to texts, so none was sent; call ahead instead."))
                }
            }
            Stage::OnTheWay => {
                self.jobs[job].stage = Stage::OnSite;
                self.note(who, format!("Arrived for job {id}"));
                Ok(
                    "Arrived. Work through the checklist, add a photo, then complete the job."
                        .to_owned(),
                )
            }
            Stage::OnSite => {
                let j = &self.jobs[job];
                let left = j.checklist.iter().filter(|c| !c.1).count();
                let mut missing = Vec::new();
                if left > 0 {
                    missing.push(format!(
                        "{left} checklist step{}",
                        if left == 1 { "" } else { "s" }
                    ));
                }
                if !j.photo {
                    missing.push("a photo of the finished work".to_owned());
                }
                if !missing.is_empty() {
                    return Err(format!(
                        "Job {id} cannot be completed yet. Missing: {}.",
                        missing.join(" and ")
                    ));
                }
                self.jobs[job].stage = Stage::Done;
                self.note(who, format!("Completed job {id}"));
                Ok(format!(
                    "Job {id} completed. It is ready to invoice under Invoices."
                ))
            }
            Stage::Unassigned | Stage::Done => Err("Nothing to do for this job.".to_owned()),
        }
    }

    pub fn tick(&mut self, job: usize, step: usize) {
        if self.jobs[job].stage == Stage::OnSite {
            let c = &mut self.jobs[job].checklist[step];
            c.1 = !c.1;
        }
    }

    pub fn add_photo(&mut self, job: usize) {
        self.jobs[job].photo = true;
        let (id, who) = (
            self.jobs[job].id,
            self.jobs[job]
                .tech
                .map_or("Technician", |t| self.techs[t].name),
        );
        self.note(who, format!("Added a photo to job {id}"));
    }

    /// Take one of a part off the truck and put it on the job.
    ///
    /// # Errors
    ///
    /// When there is none left.
    pub fn use_part(&mut self, job: usize, part: usize) -> Result<String, String> {
        if self.parts[part].stock == 0 {
            return Err(format!(
                "No {} left on the truck. Reorder it under Inventory.",
                self.parts[part].name
            ));
        }
        self.parts[part].stock -= 1;
        let j = &mut self.jobs[job];
        match j.parts.iter_mut().find(|p| p.0 == part) {
            Some(p) => p.1 += 1,
            None => j.parts.push((part, 1)),
        }
        let p = &self.parts[part];
        let low = if p.stock < p.min {
            " Stock is now below the minimum."
        } else {
            ""
        };
        Ok(format!(
            "{} added to the job. {} left on the truck.{low}",
            p.name, p.stock
        ))
    }

    /// What a finished job comes to: lines, discount and total.
    #[must_use]
    pub fn bill(&self, job: usize) -> (Vec<(String, f32)>, f32) {
        let j = &self.jobs[job];
        let mut lines = vec![(
            format!(
                "Labour, {} hour{}",
                j.hours,
                if (j.hours - 1.0).abs() < 0.01 {
                    ""
                } else {
                    "s"
                }
            ),
            j.hours * LABOUR_RATE,
        )];
        for &(part, qty) in &j.parts {
            let p = &self.parts[part];
            lines.push((format!("{} ×{qty}", p.name), p.price * qty as f32));
        }
        let subtotal: f32 = lines.iter().map(|l| l.1).sum();
        let member = self.customers[j.customer]
            .plan
            .as_ref()
            .filter(|p| p.trade == j.trade);
        let mut total = subtotal;
        if let Some(plan) = member {
            let off = subtotal * PLAN_DISCOUNT;
            lines.push((format!("{} member discount, 15%", plan.name), -off));
            total -= off;
        }
        (lines, total)
    }

    /// Turn a finished job into an invoice.
    ///
    /// # Errors
    ///
    /// When the job is not finished, or already invoiced.
    pub fn invoice(&mut self, job: usize) -> Result<String, String> {
        let j = &self.jobs[job];
        if j.stage != Stage::Done {
            return Err(format!(
                "Job {} is not completed yet, so it cannot be invoiced.",
                j.id
            ));
        }
        if j.invoiced {
            return Err(format!("Job {} has already been invoiced.", j.id));
        }
        let (lines, total) = self.bill(job);
        let (customer, title, id) = (
            j.customer,
            j.title.clone(),
            2208 + self.invoices.len() as u32,
        );
        self.jobs[job].invoiced = true;
        self.invoices.insert(
            0,
            Invoice {
                id,
                customer,
                title,
                lines,
                total,
                paid: false,
                age: 0,
            },
        );
        self.note("Office", format!("Sent invoice {id} for {}", usd(total)));
        Ok(format!(
            "Invoice {id} for {} sent to {}.",
            usd(total),
            self.customers[customer].name
        ))
    }

    pub fn pay(&mut self, invoice: usize) -> String {
        let i = &mut self.invoices[invoice];
        i.paid = true;
        let (id, total) = (i.id, i.total);
        self.note(
            "Office",
            format!("Recorded payment of {} for invoice {id}", usd(total)),
        );
        format!("Payment of {} recorded for invoice {id}.", usd(total))
    }

    pub fn send_quote(&mut self, quote: usize) -> String {
        let q = &mut self.quotes[quote];
        q.state = QuoteState::Sent;
        let (id, customer) = (q.id, q.customer);
        self.note("Office", format!("Sent quote {id}"));
        format!(
            "Quote {id} sent to {}. They can pick an option from the link.",
            self.customers[customer].name
        )
    }

    /// The customer picks an option: the quote becomes a job on the board.
    pub fn approve(&mut self, quote: usize, option: usize) -> String {
        let q = &mut self.quotes[quote];
        q.state = QuoteState::Approved;
        q.chosen = Some(option);
        let (id, customer, trade) = (q.id, q.customer, q.trade);
        let title = format!("{} ({})", q.title, q.options[option].0);
        let job = self.add_job(customer, trade, title, "To be scheduled");
        self.note(
            "Customer",
            format!("Approved quote {id}; job {job} created"),
        );
        format!(
            "Quote {id} approved. Job {job} is on the dispatch board, waiting for a technician."
        )
    }

    fn add_job(
        &mut self,
        customer: usize,
        trade: Trade,
        title: String,
        window: &'static str,
    ) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        self.jobs.push(Job {
            id,
            customer,
            trade,
            title,
            window,
            start: (14.0 + (id - 1045) as f32 * 0.75).min(15.5),
            tech: None,
            stage: Stage::Unassigned,
            checklist: checklist(trade),
            photo: false,
            parts: Vec::new(),
            hours: 1.5,
            invoiced: false,
        });
        id
    }

    /// Book the visit a maintenance plan includes.
    pub fn book_plan_visit(&mut self, customer: usize) -> String {
        let Some(plan) = self.customers[customer].plan.clone() else {
            return String::new();
        };
        let job = self.add_job(customer, plan.trade, plan.visit.to_owned(), "This week");
        if let Some(p) = &mut self.customers[customer].plan {
            p.booked = true;
        }
        self.note("Office", format!("Booked plan visit as job {job}"));
        format!(
            "{} booked as job {job}. It is on the dispatch board, waiting for a technician.",
            plan.visit
        )
    }

    /// Answer a customer's request with a job or a draft quote.
    pub fn answer(&mut self, request: usize, as_quote: bool) -> String {
        let r = self.requests[request].clone();
        self.requests[request].handled = true;
        let name = self.customers[r.customer].name;
        if as_quote {
            let id = 509 + self.quotes.len() as u32 - 2;
            self.quotes.insert(
                0,
                Quote {
                    id,
                    customer: r.customer,
                    trade: r.trade,
                    title: format!("{} for {name}", r.trade.name()),
                    options: vec![
                        ("Good", "Inspection and written report", 149.0),
                        ("Better", "Inspection, report and first treatment", 389.0),
                    ],
                    state: QuoteState::Draft,
                    chosen: None,
                },
            );
            self.note(
                "Office",
                format!("Started quote {id} from {name}'s request"),
            );
            format!("Draft quote {id} started for {name}. Review and send it under Quotes.")
        } else {
            let job = self.add_job(
                r.customer,
                r.trade,
                format!("{} visit: customer request", r.trade.name()),
                "This week",
            );
            self.note("Office", format!("Created job {job} from {name}'s request"));
            format!("Job {job} created for {name}. It is on the dispatch board, waiting for a technician.")
        }
    }

    pub fn reorder(&mut self, part: usize) -> String {
        let p = &mut self.parts[part];
        let add = p.min * 2;
        p.stock += add;
        let (name, stock) = (p.name, p.stock);
        self.note("Office", format!("Restocked {name} (+{add})"));
        format!("{add} × {name} received. {stock} now on the truck.")
    }

    pub fn renew(&mut self, tech: usize) -> String {
        let t = &mut self.techs[tech];
        t.expires_in = 365;
        let (name, licence) = (t.name, t.licence);
        self.note(
            "Office",
            format!("Recorded renewal of {name}'s {}", licence.to_lowercase()),
        );
        format!(
            "{name}'s {} renewed for a year. They can be dispatched again.",
            licence.to_lowercase()
        )
    }

    pub fn set_texts(&mut self, customer: usize, on: bool) {
        self.customers[customer].texts = on;
        let name = self.customers[customer].name;
        self.note(
            "Office",
            format!(
                "{name}: text messages {}",
                if on { "allowed" } else { "turned off" }
            ),
        );
    }

    /// Jobs that are finished and not yet invoiced.
    #[must_use]
    pub fn to_invoice(&self) -> Vec<usize> {
        (0..self.jobs.len())
            .filter(|&i| self.jobs[i].stage == Stage::Done && !self.jobs[i].invoiced)
            .collect()
    }

    /// Money owed on sent invoices.
    #[must_use]
    pub fn outstanding(&self) -> f32 {
        self.invoices
            .iter()
            .filter(|i| !i.paid)
            .map(|i| i.total)
            .sum()
    }

    /// How many things in a section are waiting for someone, and whether
    /// any is urgent.
    #[must_use]
    pub fn waiting(&self, page: usize) -> Option<(usize, bool)> {
        let (n, urgent) = match page {
            1 => (self.requests.iter().filter(|r| !r.handled).count(), false),
            2 => (
                self.jobs
                    .iter()
                    .filter(|j| j.stage == Stage::Unassigned)
                    .count(),
                true,
            ),
            5 => (
                self.to_invoice().len()
                    + self
                        .invoices
                        .iter()
                        .filter(|i| !i.paid && i.age > 30)
                        .count(),
                false,
            ),
            6 => {
                let due: Vec<_> = self
                    .customers
                    .iter()
                    .filter_map(|c| c.plan.as_ref())
                    .filter(|p| !p.booked && p.due_in <= 7)
                    .collect();
                (due.len(), due.iter().any(|p| p.due_in < 0))
            }
            7 => (self.parts.iter().filter(|p| p.stock < p.min).count(), false),
            9 => (
                self.techs.iter().filter(|t| t.expires_in <= 30).count(),
                self.techs.iter().any(|t| t.expires_in < 0),
            ),
            _ => (0, false),
        };
        (n > 0).then_some((n, urgent))
    }

    /// Everything that needs someone's attention, across all sections.
    #[must_use]
    pub fn issues(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        let unassigned = self
            .jobs
            .iter()
            .filter(|j| j.stage == Stage::Unassigned)
            .count();
        if unassigned > 0 {
            out.push(Issue {
                text: format!(
                    "{unassigned} job{} waiting for a technician",
                    if unassigned == 1 { " is" } else { "s are" }
                ),
                page: 2,
                urgent: true,
            });
        }
        for t in &self.techs {
            if t.expires_in < 0 {
                out.push(Issue {
                    text: format!(
                        "{}'s {} has expired; they cannot be dispatched",
                        t.name,
                        t.licence.to_lowercase()
                    ),
                    page: 9,
                    urgent: true,
                });
            } else if t.expires_in <= 30 {
                out.push(Issue {
                    text: format!(
                        "{}'s {} expires in {} days",
                        t.name,
                        t.licence.to_lowercase(),
                        t.expires_in
                    ),
                    page: 9,
                    urgent: false,
                });
            }
        }
        let open = self.requests.iter().filter(|r| !r.handled).count();
        if open > 0 {
            out.push(Issue {
                text: format!(
                    "{open} customer request{} not answered",
                    if open == 1 { "" } else { "s" }
                ),
                page: 1,
                urgent: false,
            });
        }
        let ready = self.to_invoice().len();
        if ready > 0 {
            out.push(Issue {
                text: format!(
                    "{ready} completed job{} not invoiced",
                    if ready == 1 { "" } else { "s" }
                ),
                page: 5,
                urgent: false,
            });
        }
        for i in self.invoices.iter().filter(|i| !i.paid && i.age > 30) {
            out.push(Issue {
                text: format!(
                    "Invoice {} ({}) is {} days old and unpaid",
                    i.id,
                    usd(i.total),
                    i.age
                ),
                page: 5,
                urgent: false,
            });
        }
        for c in &self.customers {
            if let Some(p) = c.plan.as_ref().filter(|p| !p.booked && p.due_in <= 7) {
                let when = if p.due_in < 0 {
                    format!("{} days overdue", -p.due_in)
                } else {
                    format!("due in {} days", p.due_in)
                };
                out.push(Issue {
                    text: format!("{}: {} is {when}", c.name, p.visit.to_lowercase()),
                    page: 6,
                    urgent: p.due_in < 0,
                });
            }
        }
        let low = self.parts.iter().filter(|p| p.stock < p.min).count();
        if low > 0 {
            out.push(Issue {
                text: format!(
                    "{low} part{} below minimum stock",
                    if low == 1 { " is" } else { "s are" }
                ),
                page: 7,
                urgent: false,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_licence_blocks_dispatch_until_renewed() {
        let mut m = Model::sample();
        assert!(m.assign(3, 3).is_err());
        m.renew(3);
        assert!(m.assign(3, 3).is_ok());
        assert_eq!(m.jobs[3].stage, Stage::Scheduled);
    }

    #[test]
    fn wrong_trade_blocks_dispatch() {
        let mut m = Model::sample();
        assert!(m.assign(2, 2).is_err());
        assert!(m.assign(2, 1).is_ok());
    }

    #[test]
    fn job_needs_checklist_and_photo_then_invoices_with_parts() {
        let mut m = Model::sample();
        assert!(m.advance(0).is_err());
        assert!(m.invoice(0).is_err());
        m.tick(0, 2);
        m.tick(0, 3);
        m.add_photo(0);
        let before = m.parts[0].stock;
        m.use_part(0, 0).unwrap();
        assert_eq!(m.parts[0].stock, before - 1);
        assert!(m.advance(0).is_ok());
        assert!(m.invoice(0).is_ok());
        assert!((m.invoices[0].total - (1.5 * LABOUR_RATE + 38.0)).abs() < 0.01);
        assert!(m.invoice(0).is_err());
    }

    #[test]
    fn plan_member_gets_discount() {
        let m = Model::sample();
        let (_, total) = m.bill(4);
        assert!((total - (95.0 + 189.0) * 0.85).abs() < 0.01);
    }

    #[test]
    fn text_respects_consent() {
        let mut m = Model::sample();
        m.set_texts(1, false);
        m.advance(1).unwrap();
        assert!(m.texts.is_empty());
    }

    #[test]
    fn approved_quote_becomes_job() {
        let mut m = Model::sample();
        let n = m.jobs.len();
        m.approve(0, 1);
        assert_eq!(m.jobs.len(), n + 1);
        assert_eq!(m.jobs[n].stage, Stage::Unassigned);
    }

    #[test]
    fn money() {
        assert_eq!(usd(12300.0), "$12,300.00");
        assert_eq!(usd(4.5), "$4.50");
    }
}
