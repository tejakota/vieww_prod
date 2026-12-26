//! Strandfield: a home services prototype for heating and cooling, pool and
//! pest control companies. Twelve connected sections on sample data for a
//! fictional company; no real data, no server.
//!
//! The shell around the sections — sign-in, navigation, transitions — is the
//! shared `strand-kit`; this crate is the model ([`model`]) and the screens
//! ([`pages`]).

pub mod model;
pub mod pages;

use std::rc::Rc;

use strand_kit::{Brand, Nav, Spec, Tone};
use vieww::foundation::Color;
use vieww::prelude::*;

use model::Model;

pub const BRAND: Brand = Brand {
    accent: Color::rgb(0x2A, 0x4F, 0xA3),
    deep: Color::rgb(0x14, 0x27, 0x5C),
    mist: Color::rgb(0xD6, 0xE0, 0xF7),
};

/// The sections, in order: a name and a line saying what it is for.
pub const PAGES: &[(&str, &str)] = &[
    (
        "Dashboard",
        "Today at a glance, and everything that needs someone's attention.",
    ),
    (
        "Requests",
        "What customers have asked for. Answer each with a job or a quote.",
    ),
    (
        "Dispatch",
        "Today's jobs. Put a qualified technician on each one.",
    ),
    (
        "Technician app",
        "What a technician sees on their phone: their jobs, step by step.",
    ),
    (
        "Quotes",
        "Good, better, best options. An approved quote becomes a job.",
    ),
    (
        "Invoices",
        "Completed jobs turn into invoices: labour, parts and plan discounts.",
    ),
    (
        "Maintenance plans",
        "Members, what their plan includes, and the visits coming due.",
    ),
    (
        "Inventory",
        "Parts on the truck. Using a part on a job takes it from here.",
    ),
    (
        "Customer messages",
        "Texts sent to customers, and only to those who agreed to them.",
    ),
    (
        "Team and licences",
        "Who can do which work, and whose licence is about to lapse.",
    ),
    (
        "Customers",
        "Each customer's equipment, plan, history and contact preferences.",
    ),
    ("Activity log", "Who did what, and when."),
];

const SLIDES: &[(&str, &str)] = &[
    ("The right technician on every job", "The board only lets you dispatch someone who is trained for the work and whose licence is current."),
    ("A job is not done until it is done", "Technicians work through a checklist and add a photo before a job can be completed."),
    ("Customers know when you will arrive", "An on-the-way text goes out the moment a technician sets off, to customers who agreed to texts."),
    ("Quotes that turn into work", "Offer good, better and best. The option a customer picks lands on the dispatch board as a job."),
    ("Invoices that write themselves", "Hours, the parts actually used and the member discount are already on the invoice when the job is finished."),
    ("Parts counted as they are used", "Every part a technician fits comes off the truck's stock, and low stock is flagged before it runs out."),
    ("Maintenance plans that fill the calendar", "Members' included visits come due on their own, ready to book in a tap."),
];

/// Everything the screens read and write.
#[derive(Clone)]
pub struct St {
    pub m: Signal<Model>,
    /// The result of the last action, shown under the section's title.
    pub flash: Signal<Option<(Tone, String)>>,
    /// Whose phone the Technician app is showing.
    pub tech: Signal<usize>,
    pub nav: Nav,
}

impl std::fmt::Debug for St {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("St")
    }
}

impl St {
    /// Run a rule against the model and show what it said.
    pub fn act(&self, rule: impl FnOnce(&mut Model) -> Result<String, String>) {
        let mut m = self.m.peek();
        let said = rule(&mut m);
        self.m.set(m);
        self.flash.set(Some(match said {
            Ok(text) => (Tone::Good, text),
            Err(text) => (Tone::Bad, text),
        }));
    }

    /// Change the model without a message.
    pub fn edit(&self, change: impl FnOnce(&mut Model)) {
        let mut m = self.m.peek();
        change(&mut m);
        self.m.set(m);
    }
}

/// The application's state and the description the shared shell runs on.
#[must_use]
pub fn site(rt: &vieww::Runtime, wide: bool) -> (Spec, St) {
    let flash = rt.signal(None::<(Tone, String)>);
    let nav = {
        let flash = flash.clone();
        Nav::new(rt, PAGES.len(), wide, move || flash.set(None))
    };
    let st = St {
        m: rt.signal(Model::sample()),
        flash,
        tech: rt.signal(0_usize),
        nav,
    };
    let (view, message) = (st.clone(), st.clone());
    let spec = Spec {
        name: "Strandfield",
        tenant: "Saguaro Home Services · Mesa, Arizona",
        brand: BRAND,
        slides: SLIDES,
        pages: PAGES,
        records_from: 10,
        demo_email: "owner@saguarohome.example",
        view: Rc::new(move |page, wide| pages::view(&view, page, wide)),
        top: Rc::new(Vec::new),
        message: Rc::new(move || message.flash.get()),
    };
    (spec, st)
}

#[cfg(target_arch = "wasm32")]
mod boot {
    use wasm_bindgen::prelude::*;

    /// Start the website in the page's `#app` element.
    ///
    /// # Errors
    ///
    /// When there is no browser window or no such element.
    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let runtime = vieww::Runtime::new();
        let (spec, st) = crate::site(&runtime, strand_kit::is_wide());
        strand_kit::start(runtime, spec, st.nav)
    }
}
