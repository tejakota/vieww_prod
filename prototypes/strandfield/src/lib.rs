//! Strandfield: a home services prototype for heating and cooling, pool and
//! pest control companies. Twelve connected sections on sample data for a
//! fictional company; no real data, no server.
//!
//! The shell and design system around the sections — sign-in, navigation,
//! themes, charts, gestures — is the shared `strand-kit`; this crate is the
//! model ([`model`]) and the screens ([`pages`]).

pub mod model;
pub mod pages;

use std::rc::Rc;

use strand_kit::{Nav, Page, Spec, Tone};
use vieww::prelude::*;

use model::Model;

/// The sections, in order.
pub const PAGES: &[Page] = &[
    Page {
        name: "Today",
        lede: "The day so far, and everything that needs someone's attention.",
        icon: "layout-dashboard",
    },
    Page {
        name: "Requests",
        lede: "What customers have asked for. Answer each with a job or a quote.",
        icon: "inbox",
    },
    Page {
        name: "Dispatch",
        lede: "Drag a waiting job onto a technician. Only qualified people can take it.",
        icon: "map-pinned",
    },
    Page {
        name: "Technician app",
        lede: "What a technician sees on their phone, job by job.",
        icon: "smartphone",
    },
    Page {
        name: "Quotes",
        lede: "Proposals as the customer sees them. The option they pick becomes a job.",
        icon: "file-text",
    },
    Page {
        name: "Invoices",
        lede: "Completed jobs turn into invoices: labour, parts and plan discounts.",
        icon: "receipt",
    },
    Page {
        name: "Maintenance plans",
        lede: "Members, what their plan includes, and the visits coming due.",
        icon: "calendar-heart",
    },
    Page {
        name: "Inventory",
        lede: "Parts on the truck. Using a part on a job takes it from here.",
        icon: "package",
    },
    Page {
        name: "Customer messages",
        lede: "Texts sent to customers, and only to those who agreed to them.",
        icon: "message-square",
    },
    Page {
        name: "Team and licences",
        lede: "Who can do which work, and whose licence is about to lapse.",
        icon: "id-card",
    },
    Page {
        name: "Customers",
        lede: "Each customer's equipment, plan, history and contact preferences.",
        icon: "users",
    },
    Page {
        name: "Activity log",
        lede: "Who did what, and when.",
        icon: "history",
    },
];

/// Everything the screens read and write.
#[derive(Clone)]
pub struct St {
    pub m: Signal<Model>,
    /// The result of the last action, shown under the section's title.
    pub flash: Signal<Option<(Tone, String)>>,
    /// Whose phone the Technician app is showing.
    pub tech: Signal<usize>,
    /// The customer whose record is open.
    pub open: Signal<Option<usize>>,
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
        open: rt.signal(Some(0_usize)),
        nav,
    };
    let (view, message, action, badge) = (st.clone(), st.clone(), st.clone(), st.clone());
    let spec = Spec {
        name: "Strandfield",
        mark: "zap",
        theme: "brand-field",
        tenant: "Saguaro Home Services",
        place: "Mesa, Arizona",
        pages: PAGES,
        records_from: 10,
        pitch: (
            "Every job, truck and invoice on one board.",
            "Dispatch, the technician's phone, quotes, invoices, plans and stock, all working from the same day.",
        ),
        demo_email: "owner@saguarohome.example",
        preview: Rc::new(pages::preview),
        view: Rc::new(move |page, wide| pages::view(&view, page, wide)),
        tools: Rc::new(Vec::new),
        badge: Rc::new(move |page| badge.m.get().waiting(page)),
        message: Rc::new(move || message.flash.get()),
        action: Rc::new(move |kind, a, b| match kind {
            "drop" => action.act(|m| m.assign(a, b)),
            "slide" => action.act(|m| m.advance(a)),
            _ => {}
        }),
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
