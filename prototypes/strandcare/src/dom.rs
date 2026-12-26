//! The website: the same screens as real HTML, laid out and drawn by the
//! browser through vieww's DOM backend.
//!
//! The data, the rules and the thirteen screens are the ones the canvas
//! build uses (`model.rs`, `pages.rs`). What is different here is the shell
//! around them: the page scrolls natively, the sign-in fields are real
//! `<input>`s, and movement is CSS (`web/site.css`).

use vieww::foundation::{Border, FontWeight, Gradient};
use vieww::prelude::*;
use vieww_platform_web_dom::{Styled, Tag};

use crate::{
    col, fill, nav_item, pages, rail, row, top_bar, txt, St, ACCENT, BG, INK, LINE, MUTED, PAGES,
    PANEL, WHITE,
};

const SLIDES: [(&str, &str); 7] = [
    ("Every visit verified", "Caregivers check in and out with time and location. It keeps working without signal and syncs later."),
    ("Notes written by voice", "The caregiver speaks and the note is written on the device. No audio leaves it."),
    ("Clinical photos with consent", "Photos live in the client's record, not a camera roll, and are shared only when consent is on file."),
    ("Families kept informed", "Relatives see visits, medications and updates, limited to what the client has agreed to share."),
    ("Visits that are ready to bill", "Hours are tracked against each authorisation, and a visit is billable only when it is verified and documented."),
    ("Compliance that prevents mistakes", "A caregiver with an expired certificate cannot be scheduled until it is renewed."),
    ("An assistant you approve", "It drafts reminders and requests from what it sees. Nothing is sent until someone approves it."),
];
const DEEP: Color = Color::rgb(0x08, 0x3F, 0x3A);
const MIST: Color = Color::rgb(0xC9, 0xE4, 0xDF);

use vieww::foundation::Color;

/// The root widget of the website.
#[derive(Debug)]
pub struct Site {
    pub st: St,
    /// Whether the window is wide enough for the sidebar layout.
    pub wide: Signal<bool>,
}

#[widget]
impl Site {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let st = &self.st;
        let wide = self.wide.get();
        let screen = if st.signed.get() {
            app(st, wide)
        } else {
            sign_in(st, wide)
        };
        // A grid item fills its cell both ways, so either screen is at least
        // as tall as the window.
        let signed = st.signed.get();
        Styled::block("min-height:100vh;display:grid", screen).with(if signed {
            "screen screen-app"
        } else {
            "screen screen-door"
        })
    }
}

fn app(st: &St, wide: bool) -> WidgetNode {
    let m = st.m.get();
    let page = st.page.get();
    let content = pages::view(&m, st, page, wide);
    // The class changes on every move between sections, which restarts the
    // slide-in animation; an edit within a section leaves it alone.
    let class = format!(
        "page {}-{}",
        if st.dir.get() >= 0.0 {
            "from-right"
        } else {
            "from-left"
        },
        if st.moves.get().is_multiple_of(2) {
            "a"
        } else {
            "b"
        }
    );
    let pad = if wide { 24 } else { 14 };
    let body: WidgetNode = Styled::block(
        format!("padding:{pad}px {pad}px 64px;max-width:1040px"),
        content,
    )
    .with(class)
    .into();

    let mut header = vec![top_bar(&m, st, wide)];
    if !wide {
        let items: Vec<WidgetNode> = (0..PAGES.len())
            .map(|i| nav_item(st, i, i == page))
            .collect();
        header.push(
            Styled::block(
                "overflow-x:auto;min-width:0;max-width:100vw;background:#fff;border-bottom:1px solid #d9e0de;padding:8px 10px",
                Flex::row().main_axis_size(MainAxisSize::Min).spacing(4.0).children(items),
            )
            .with("strip")
            .into(),
        );
    }
    let header: WidgetNode = Styled::block(
        "position:sticky;top:0;z-index:5;min-width:0;max-width:100vw",
        col(header, 0.0),
    )
    .with("vw-header")
    .into();
    let main = col(vec![header, body], 0.0);
    if wide {
        Flex::row()
            .cross_axis_alignment(CrossAxisAlignment::Start)
            .children(children![
                Styled::css(
                    "position:sticky;top:0;height:100vh;overflow-y:auto;flex:none",
                    rail(st, page),
                ),
                fill(main),
            ])
            .into()
    } else {
        main
    }
}

fn ghost(label: &str, on_tap: impl Fn() + 'static) -> WidgetNode {
    let label = label.to_owned();
    let node: WidgetNode = Pressable::new(move |_p: f32| {
        Container::new()
            .color(DEEP)
            .radius(99.0)
            .border(Border::new(MIST, 1.0))
            .padding(EdgeInsets::symmetric(14.0, 7.0))
            .child(txt(label.clone(), 13.0, WHITE).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(on_tap)
    .into();
    Styled::css("flex:none;white-space:nowrap", node)
        .with("vw-btn")
        .into()
}

fn slideshow(st: &St, wide: bool) -> WidgetNode {
    let index = st.nudge.get().rem_euclid(SLIDES.len() as i32) as usize;
    let (title, body) = SLIDES[index];
    let slide: WidgetNode = Styled::class(
        if index.is_multiple_of(2) {
            "slide slide-a"
        } else {
            "slide slide-b"
        },
        col(
            vec![
                txt(format!("{} of {}", index + 1, SLIDES.len()), 13.0, MIST)
                    .weight(FontWeight::Medium)
                    .into(),
                txt(title, if wide { 38.0 } else { 24.0 }, WHITE)
                    .weight(FontWeight::Bold)
                    .into(),
                txt(body, if wide { 18.0 } else { 15.0 }, MIST).into(),
            ],
            if wide { 14.0 } else { 8.0 },
        ),
    )
    .into();
    let dots: Vec<WidgetNode> = (0..SLIDES.len())
        .map(|i| {
            Styled::empty("")
                .with(if i == index { "vw-dot on" } else { "vw-dot" })
                .into()
        })
        .collect();
    let (back, next) = (st.nudge.clone(), st.nudge.clone());
    let controls = col(
        vec![
            // Fills over the five seconds a slide is shown.
            Styled::block(
                "height:3px;border-radius:2px;background:rgba(255,255,255,.22);overflow:hidden",
                Styled::empty("").with(if index.is_multiple_of(2) {
                    "vw-timer vw-timer-a"
                } else {
                    "vw-timer vw-timer-b"
                }),
            )
            .into(),
            row(
                vec![
                    fill(Flex::row().spacing(6.0).children(dots)),
                    ghost("Previous", move || back.update(|n| *n -= 1)),
                    ghost("Next", move || next.update(|n| *n += 1)),
                ],
                8.0,
            ),
        ],
        14.0,
    );
    let pad = if wide { 56.0 } else { 20.0 };
    Container::new()
        .gradient(Gradient::vertical().with_stops(&[(0.0, ACCENT), (1.0, DEEP)]))
        .padding(EdgeInsets::all(pad))
        .child(
            Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .spacing(24.0)
                .children(children![
                    txt("Strandcare", 22.0, WHITE).weight(FontWeight::Bold),
                    slide,
                    controls,
                ]),
        )
        .into()
}

/// A real `<input>`: the browser brings the keyboard, the caret, selection,
/// autofill and the password manager.
fn input(
    id: &'static str,
    kind: &'static str,
    value: &'static str,
    auto: &'static str,
    label: &'static str,
) -> WidgetNode {
    Tag::new("input", Styled::empty_class("vw-input"))
        .id(id)
        .label(label)
        .attr("type", kind)
        .attr("name", auto)
        .attr("autocomplete", auto)
        .attr("value", value)
        .into()
}

fn form(st: &St) -> WidgetNode {
    let (signed, top) = (st.signed.clone(), st.scroll.clone());
    let label = |s: &str| -> WidgetNode { txt(s, 13.0, MUTED).weight(FontWeight::Medium).into() };
    let button: WidgetNode = Tag::new(
        "button",
        Styled::class(
            "vw-btn vw-primary",
            Pressable::new(|_p: f32| {
                Container::new()
                    .color(ACCENT)
                    .radius(10.0)
                    .height(44.0)
                    .alignment(Alignment::CENTER)
                    .child(txt("Sign in", 15.0, WHITE).weight(FontWeight::Medium))
                    .into()
            })
            .on_tap(move || {
                top.jump_to(0.0);
                signed.set(true);
            }),
        ),
    )
    .id("signin")
    .attr("type", "button")
    .into();
    let body = col(
        vec![
            txt("Sign in", 28.0, INK).weight(FontWeight::Bold).into(),
            txt(
                "This is a demonstration. Any email and password will sign you in.",
                15.0,
                MUTED,
            )
            .into(),
            SizedBox::height(6.0).into(),
            label("Email"),
            input(
                "email",
                "email",
                "demo@strandcare.example",
                "username",
                "Email",
            ),
            label("Password"),
            input(
                "password",
                "password",
                "demo",
                "current-password",
                "Password",
            ),
            SizedBox::height(6.0).into(),
            button,
            txt(
                "Sample data only. Nothing you type is stored or sent.",
                13.0,
                MUTED,
            )
            .into(),
        ],
        9.0,
    );
    Container::new()
        .color(BG)
        .padding(EdgeInsets::symmetric(20.0, 28.0))
        .alignment(Alignment::CENTER)
        .child(Styled::block("width:100%;max-width:340px", body).with("vw-form"))
        .into()
}

fn sign_in(st: &St, wide: bool) -> WidgetNode {
    if wide {
        Flex::row()
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .children(children![
                Flexible::expanded(11).child(slideshow(st, wide)),
                Flexible::expanded(9).child(form(st)),
            ])
            .into()
    } else {
        Flex::column()
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .children(children![
                Styled::css("min-height:36vh", slideshow(st, wide)),
                Flexible::expanded(1).child(form(st)),
            ])
            .into()
    }
}

#[allow(dead_code)]
const _: (Color, Color) = (PANEL, LINE);

// ---------- start-up (browser only) ----------

#[cfg(target_arch = "wasm32")]
mod boot {
    use std::cell::RefCell;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen::{closure::Closure, JsCast};

    use super::Site;
    use crate::{St, PAGES};

    thread_local! {
        static STATE: RefCell<Option<St>> = const { RefCell::new(None) };
    }

    fn is_wide() -> bool {
        web_sys::window()
            .and_then(|w| w.inner_width().ok())
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w >= 880.0)
    }

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
        let runtime = vieww::Runtime::new();
        let st = crate::state(&runtime, 0);
        let wide = runtime.signal(is_wide());

        // The layout has two shapes; switch when the window crosses between.
        let on_resize = {
            let wide = wide.clone();
            Closure::<dyn FnMut()>::new(move || {
                let now = is_wide();
                if wide.peek() != now {
                    wide.set(now);
                }
            })
        };
        window.add_event_listener_with_callback("resize", on_resize.as_ref().unchecked_ref())?;
        on_resize.forget();

        // The sign-in slideshow advances every five seconds.
        let tick = {
            let st = st.clone();
            Closure::<dyn FnMut()>::new(move || {
                if !st.signed.peek() {
                    st.nudge.update(|n| *n += 1);
                }
            })
        };
        window.set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            5000,
        )?;
        tick.forget();

        STATE.with(|slot| *slot.borrow_mut() = Some(st.clone()));
        vieww_platform_web_dom::DomApp::mount_in("app", runtime, Site { st, wide })
            .map(std::mem::forget)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// A sideways swipe, reported by the page: `1` moves on, `-1` moves back.
    /// Between sections when signed in, between slides when not.
    #[wasm_bindgen]
    pub fn strandcare_swipe(direction: i32) {
        let Some(st) = STATE.with(|slot| slot.borrow().clone()) else {
            return;
        };
        if !st.signed.peek() {
            st.nudge.update(|n| *n += direction.signum());
            return;
        }
        let page = st.page.peek();
        if direction > 0 && page + 1 < PAGES.len() {
            st.go(page + 1);
        } else if direction < 0 && page > 0 {
            st.go(page - 1);
        }
    }
}
