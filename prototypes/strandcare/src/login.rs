//! The first screen: what the product does on the left, a demo sign-in on the right.

use std::rc::Rc;
use std::time::Duration;

use vieww::foundation::{Axis, Border, Color, FontWeight, Gradient, Offset, TextEditingValue};
use vieww::prelude::*;

use crate::{col, fill, row, txt, St, ACCENT, INK, LINE, MUTED, PANEL, WHITE};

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

pub fn view(st: &St) -> WidgetNode {
    let st = st.clone();
    LayoutBuilder::new(move |c: Constraints| {
        let wide = c.max_width >= 880.0;
        let slides = Slideshow {
            nudge: st.nudge.clone(),
            compact: !wide,
        };
        if wide {
            let form = Form {
                st: st.clone(),
                width: 340.0,
                centered: true,
            };
            Flex::row()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .children(children![
                    Flexible::expanded(11).child(slides),
                    Flexible::expanded(9).child(form),
                ])
                .into()
        } else {
            // A phone: the slideshow takes about a third of the height and the
            // form sits under it. The whole screen scrolls, so a short or
            // narrow phone can never cut the form off.
            let top = (c.max_height * 0.36).clamp(210.0, 300.0);
            let form = Form {
                st: st.clone(),
                width: (c.max_width - 40.0).min(340.0),
                centered: false,
            };
            let page: WidgetNode = Flex::column()
                .cross_axis_alignment(CrossAxisAlignment::Stretch)
                .main_axis_size(MainAxisSize::Min)
                .children(children![Container::new().height(top).child(slides), form])
                .into();
            crate::ScrollPane {
                scroll: st.scroll.clone(),
                height: c.max_height,
                child: page,
            }
            .into()
        }
    })
    .into()
}

/// Shows slide `nudge`. The host advances it on a timer (see `start`), and a
/// swipe or the arrows move it by hand. Nothing here animates between slides,
/// so an idle sign-in screen draws no frames.
#[derive(Debug)]
struct Slideshow {
    nudge: Signal<i32>,
    compact: bool,
}

fn ghost(label: &str, on_tap: impl Fn() + 'static) -> WidgetNode {
    let label = label.to_owned();
    Pressable::new(move |p: f32| {
        Container::new()
            .color(DEEP.lerp(ACCENT, p))
            .radius(99.0)
            .border(Border::new(MIST, 1.0))
            .padding(EdgeInsets::symmetric(14.0, 7.0))
            .child(txt(label.clone(), 13.0, WHITE).weight(FontWeight::Medium))
            .into()
    })
    .on_tap(on_tap)
    .into()
}

#[widget]
impl Slideshow {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let n = SLIDES.len() as i32;
        let index = self.nudge.get().rem_euclid(n) as usize;
        let (title, body) = SLIDES[index];
        let compact = self.compact;

        let slide: WidgetNode = Animated::new(1.0)
            .from(0.0)
            .duration(Duration::from_millis(520))
            .curve(Curve::EASE_OUT)
            .key(format!("slide-{index}"))
            .build(move |t: f32| {
                Opacity::new(t)
                    .child(
                        Transformed::translate(Offset::new((1.0 - t) * 44.0, 0.0)).child(col(
                            vec![
                                txt(format!("{} of {}", index + 1, SLIDES.len()), 13.0, MIST)
                                    .weight(FontWeight::Medium)
                                    .into(),
                                txt(title, if compact { 24.0 } else { 38.0 }, WHITE)
                                    .weight(FontWeight::Bold)
                                    .into(),
                                txt(body, if compact { 15.0 } else { 18.0 }, MIST).into(),
                            ],
                            if compact { 8.0 } else { 14.0 },
                        )),
                    )
                    .into()
            })
            .into();

        let dots: Vec<WidgetNode> = (0..SLIDES.len())
            .map(|i| {
                Container::new()
                    .size(if i == index { 22.0 } else { 8.0 }, 8.0)
                    .radius(4.0)
                    .color(if i == index {
                        WHITE
                    } else {
                        MIST.with_alpha(110)
                    })
                    .into()
            })
            .collect();
        let (back, next, swipe) = (self.nudge.clone(), self.nudge.clone(), self.nudge.clone());
        let controls = row(
            vec![
                fill(Flex::row().spacing(6.0).children(dots)),
                ghost("Previous", move || back.update(|n| *n -= 1)),
                ghost("Next", move || next.update(|n| *n += 1)),
            ],
            8.0,
        );

        let pad = if compact { 20.0 } else { 56.0 };
        GestureDetector::new()
            .drag_axis(Axis::Horizontal)
            .on_drag_end(move |d| {
                if d.velocity.dx < -250.0 {
                    swipe.update(|n| *n += 1);
                } else if d.velocity.dx > 250.0 {
                    swipe.update(|n| *n -= 1);
                }
            })
            .child(
                Container::new()
                    .gradient(Gradient::vertical().with_stops(&[(0.0, ACCENT), (1.0, DEEP)]))
                    .padding(EdgeInsets::all(pad))
                    .child(
                        Flex::column()
                            .cross_axis_alignment(CrossAxisAlignment::Stretch)
                            .main_axis_alignment(MainAxisAlignment::SpaceBetween)
                            .children(children![
                                txt("Strandcare", 22.0, WHITE).weight(FontWeight::Bold),
                                slide,
                                controls,
                            ]),
                    ),
            )
    }
}

#[derive(Debug)]
struct Form {
    st: St,
    width: f32,
    centered: bool,
}

fn field(
    value: Signal<TextEditingValue>,
    hint: &str,
    secret: bool,
    submit: Signal<bool>,
) -> WidgetNode {
    let write = value.clone();
    Container::new()
        .color(PANEL)
        .radius(10.0)
        .border(Border::new(LINE, 1.0))
        .padding(EdgeInsets::symmetric(12.0, 11.0))
        .height(46.0)
        .child(
            TextField::new(value.get())
                .single_line()
                .size(15.0)
                .color(INK)
                .cursor(ACCENT, 1.5)
                .obscure(secret)
                .placeholder(hint)
                .placeholder_color(MUTED)
                .semantics_label(hint)
                .on_changed(Rc::new(move |v: TextEditingValue| write.set(v)))
                .on_submit(Rc::new(move |_: String| submit.set(true))),
        )
        .into()
}

#[widget]
impl Form {
    fn build(&self, _ctx: &BuildContext) -> impl Into<WidgetNode> {
        let st = &self.st;
        let signed = st.signed.clone();
        let top = st.scroll.clone();
        let label =
            |s: &str| -> WidgetNode { txt(s, 13.0, MUTED).weight(FontWeight::Medium).into() };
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
                field(
                    st.email.clone(),
                    "you@agency.example",
                    false,
                    st.signed.clone(),
                ),
                label("Password"),
                field(st.pass.clone(), "Password", true, st.signed.clone()),
                SizedBox::height(6.0).into(),
                Pressable::new(|p: f32| {
                    Container::new()
                        .color(ACCENT.lerp(DEEP, p))
                        .radius(10.0)
                        .height(44.0)
                        .alignment(Alignment::CENTER)
                        .child(txt("Sign in", 15.0, WHITE).weight(FontWeight::Medium))
                        .into()
                })
                .on_tap(move || {
                    top.jump_to(0.0);
                    signed.set(true);
                })
                .into(),
                txt(
                    "Sample data only. Nothing you type is stored or sent.",
                    13.0,
                    MUTED,
                )
                .into(),
            ],
            9.0,
        );
        let boxed = Container::new().width(self.width).child(body);
        if self.centered {
            Container::new()
                .color(crate::BG)
                .alignment(Alignment::CENTER)
                .child(boxed)
        } else {
            Container::new()
                .color(crate::BG)
                .padding(EdgeInsets::symmetric(20.0, 22.0))
                .alignment(Alignment::TOP_CENTER)
                .child(boxed)
        }
    }
}
