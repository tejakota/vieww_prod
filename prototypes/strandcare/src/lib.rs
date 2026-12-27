//! Strandcare: a home care prototype. Thirteen connected sections on sample
//! data for a fictional agency; no real data, no server.
//!
//! The shell and design system around the sections — sign-in, navigation,
//! themes, charts, gestures — is the shared `strand-kit`; this crate is the
//! model ([`model`]) and the screens ([`pages`]).

pub mod model;
pub mod pages;

use std::rc::Rc;

pub use strand_kit::Tone;
use strand_kit::{Nav, Page, Spec};
use vieww::prelude::*;

use model::Model;

/// The sections, in order.
pub const PAGES: &[Page] = &[
    Page { name: "Dashboard", lede: "Today at a glance. Every figure comes from the other sections, so a change anywhere shows up here.", icon: "layout-dashboard" },
    Page { name: "Client intake", lede: "Register a referred client and record what they agree to. The client then appears in every other section.", icon: "user-plus" },
    Page { name: "Scheduling", lede: "Book today's visits. A caregiver with an expired certificate cannot be booked.", icon: "calendar-days" },
    Page { name: "Visit verification", lede: "What the caregiver sees on their phone. Check-in and check-out record time and location, with or without signal.", icon: "smartphone" },
    Page { name: "Clinical notes", lede: "The caregiver speaks and the note is written on the device. In this prototype the transcription is a sample note.", icon: "mic" },
    Page { name: "Clinical photos", lede: "Photos stay in the client's record, not a camera roll, and are shared only when both consents are on file.", icon: "images" },
    Page { name: "Care plans", lede: "The tasks a caregiver follows on each visit, and today's medications.", icon: "clipboard-list" },
    Page { name: "Family portal", lede: "What a relative sees when they sign in: only what the client has agreed to share.", icon: "house" },
    Page { name: "Billing", lede: "Hours used against hours approved, and which visits are ready to bill.", icon: "receipt" },
    Page { name: "Workforce compliance", lede: "Certificates and when they expire. An expired one blocks new bookings until it is renewed.", icon: "id-card" },
    Page { name: "Assistant", lede: "It reads every section and drafts the next message. Nothing is sent without approval. These drafts come from templates.", icon: "bot" },
    Page { name: "Client records", lede: "One record per client, shared by every section. The consent switches control what the others may do.", icon: "users" },
    Page { name: "Audit log", lede: "Every action in every section, with who did it and when.", icon: "scroll-text" },
];

/// Everything the screens read and write.
#[derive(Clone)]
pub struct St {
    pub m: Signal<Model>,
    pub nav: Nav,
}

impl std::fmt::Debug for St {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("St")
    }
}

impl St {
    /// A handler that applies `f` to the model.
    pub fn act(&self, f: impl Fn(&mut Model) + 'static) -> impl Fn() + 'static {
        let m = self.m.clone();
        move || m.update(|x| f(x))
    }
}

/// The application's state and the description the shared shell runs on.
#[must_use]
pub fn site(rt: &vieww::Runtime, wide: bool) -> (Spec, St) {
    let m = rt.signal(Model::seed());
    let nav = {
        let m = m.clone();
        Nav::new(rt, PAGES.len(), wide, move || m.update(|m| m.msg = None))
    };
    let st = St { m, nav };
    let (view, tools, message, action, badge) =
        (st.clone(), st.clone(), st.clone(), st.clone(), st.clone());
    let spec = Spec {
        name: "Strandcare",
        mark: "heart-pulse",
        theme: "brand-care",
        tenant: "Desert Rose Home Care",
        place: "Mesa, Arizona",
        pages: PAGES,
        records_from: 11,
        pitch: (
            "Every visit verified, documented and ready to bill.",
            "Scheduling, the caregiver's phone, notes, photos, families, billing and compliance, all reading the same record.",
        ),
        demo_email: "owner@desertrosecare.example",
        preview: Rc::new(pages::preview),
        view: Rc::new(move |page, wide| pages::view(&view, page, wide)),
        tools: Rc::new(move || pages::tools(&tools)),
        badge: Rc::new(move |page| {
            // The dashboard lists everything; the other sections count their own.
            let issues = badge.m.get().issues();
            let mine: Vec<_> = issues.iter().filter(|i| i.page == page && page != 0).collect();
            (!mine.is_empty()).then(|| (mine.len(), mine.iter().any(|i| i.urgent)))
        }),
        message: Rc::new(move || message.m.get().msg),
        action: Rc::new(move |kind, a, _| {
            if kind == "slide" {
                action.m.update(|m| m.check_out(a));
            }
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
