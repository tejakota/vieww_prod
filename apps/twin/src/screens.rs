//! The eight screens and the shell (status line + tab bar) around them.

use std::rc::Rc;

use vieww::foundation::{Border, Color, EdgeInsets, FontWeight, Size, ViewMetrics};
use vieww::prelude::*;
use vieww_ui_kit::flow::{self, Enter, Feel, Pager, Press, Sprung, Swipe, Toward};
use vieww_ui_kit::sense::Lean;

use crate::pixel::{Avatar, Morse, Place, Scene};
use vieww_ui_kit::Kind;
use crate::{style, Motion, TwinState, AMBER, BLUE, EDGE, GROUND, INK, MINT, MUTED, PANEL, PX};

/// The eight screens. Four are tabs; Call, Friends and Key are reached from
/// inside the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Home,
    World,
    Chat,
    Call,
    Teach,
    Mind,
    Friends,
    Key,
}

impl Screen {
    pub const ALL: [Screen; 8] = [
        Screen::Home, Screen::World, Screen::Chat, Screen::Call,
        Screen::Teach, Screen::Mind, Screen::Friends, Screen::Key,
    ];

    /// Its place in [`Screen::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// One of the five in the tab bar, rather than pushed over them.
    #[must_use]
    pub fn is_tab(self) -> bool {
        TABS.contains(&self)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Screen::Home => "home",
            Screen::World => "world",
            Screen::Chat => "chat",
            Screen::Call => "call",
            Screen::Teach => "teach",
            Screen::Mind => "mind",
            Screen::Friends => "friends",
            Screen::Key => "key",
        }
    }
}

/// The tab bar, in order (DESIGN: `Nav`). The pager's pages.
pub const TABS: [Screen; 5] = [
    Screen::Home,
    Screen::World,
    Screen::Chat,
    Screen::Mind,
    Screen::Teach,
];

// ---- small parts -------------------------------------------------------------

fn text(s: &str, size: f32, weight: FontWeight, color: Color) -> WidgetNode {
    Text::new(s.to_owned()).style(style(size, weight, color, 0.0)).into()
}

fn body(s: &str, color: Color) -> WidgetNode {
    text(s, 14.0, FontWeight::Regular, color)
}

/// The pixel face's stand-in: small tracked capitals.
fn pixel_label(s: &str, color: Color) -> WidgetNode {
    Text::new(s.to_uppercase())
        .style(style(10.0, FontWeight::Bold, color, 2.4))
        .into()
}

fn flat(fill: Color, edge: Color, radius: f32, child: WidgetNode, pad: EdgeInsets) -> WidgetNode {
    Container::new()
        .decoration(BoxDecoration::new().color(fill).radius(radius).border(Border::new(edge, 1.0)))
        .padding(pad)
        .child(child)
        .into()
}

fn card(child: WidgetNode) -> WidgetNode {
    vieww_ui_kit::card(&crate::skin(), child)
}

fn col(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column().spacing(gap).cross_axis_alignment(CrossAxisAlignment::Start).children(children).into()
}

fn row(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::row().spacing(gap).main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Center).children(children).into()
}

/// Take the rest of the row or column, and fill it.
fn grow(child: WidgetNode) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

fn space(h: f32) -> WidgetNode {
    SizedBox::height(h).into()
}

/// A kit button of `kind`.
fn kbutton(label: &str, kind: vieww_ui_kit::Kind, on_tap: impl Fn() + 'static) -> WidgetNode {
    vieww_ui_kit::button(&crate::skin(), label, kind, on_tap)
}

/// A kit chip in `color` (quick replies, the key shortcut).
fn kchip(label: &str, color: Color, on_tap: impl Fn() + 'static) -> WidgetNode {
    vieww_ui_kit::chip(&crate::skin(), label, color, Rc::new(on_tap))
}

fn title(s: &str) -> WidgetNode {
    text(s, 22.0, FontWeight::Bold, INK)
}

fn header(s: &str, sub: &str) -> WidgetNode {
    col(4.0, vec![title(s), body(sub, MUTED)])
}

/// A screen's body: a padded column that scrolls, with a fling and a bounce,
/// and comes back where it was left.
fn page(state: &Rc<TwinState>, screen: Screen, children: Vec<WidgetNode>) -> WidgetNode {
    let still = state.motion == Motion::Still;
    let children = children
        .into_iter()
        .enumerate()
        // A held frame arrives whole; a moving one arrives as a wave.
        .map(|(i, child)| if still { child } else { Enter::new(i, child).into() })
        .collect::<Vec<_>>();
    flow::scrolling(
        state.scroll(screen),
        Container::new()
            .padding(EdgeInsets::symmetric(16.0, 8.0))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(14.0).children(children)),
    )
}

/// The twin. It bobs one cell on the idle beat and blinks now and then; a
/// held frame is rest.
#[derive(Debug)]
struct Twin {
    state: Rc<TwinState>,
    scale: f32,
    bust: bool,
}

impl Widget for Twin {
    fn debug_name(&self) -> &'static str {
        "Twin"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let mut a = Avatar { bust: self.bust, ..Avatar::new(self.scale) };
        if self.state.motion == Motion::Ambient {
            a.blink = self.state.blink.get();
            // A portrait is a picture of the twin: it blinks, it does not bob.
            if !self.bust {
                a.lift = self.state.lift.get();
            }
        }
        a.widget()
    }
}
vieww::widget::widget_node_from!(Twin);

fn avatar(scale: f32, state: &Rc<TwinState>) -> WidgetNode {
    WidgetNode::new(Twin { state: state.clone(), scale, bust: false })
}

/// The twin's portrait, for a header or a list: head and shoulders.
fn portrait(state: &Rc<TwinState>) -> WidgetNode {
    WidgetNode::new(Twin { state: state.clone(), scale: 4.0, bust: true })
}

/// Content laid out for the width it is given, so a scene fits any phone.
fn fitted(build: impl Fn(f32) -> WidgetNode + 'static) -> WidgetNode {
    LayoutBuilder::new(move |c| build(c.max_width)).into()
}

/// Snap to the pixel grid.
fn grid(v: f32) -> f32 {
    (v / PX).floor() * PX
}

fn bubble(s: &str, mine: bool) -> WidgetNode {
    let (fill, edge) = if mine { (Color::rgb(0x12, 0x2A, 0x1E), MINT.with_alpha(110)) } else { (PANEL, EDGE) };
    flat(fill, edge, 4.0, body(s, INK), EdgeInsets::symmetric(14.0, 10.0))
}

fn e2e_banner() -> WidgetNode {
    flat(
        Color::rgb(0x0E, 0x1E, 0x18),
        MINT.with_alpha(70),
        4.0,
        row(10.0, vec![
            Container::new().width(PX * 3.0).height(PX * 3.0).color(MINT).into(),
            grow(text("end-to-end encrypted — the server relays, never reads", 12.0, FontWeight::Regular, MINT)),
        ]),
        EdgeInsets::symmetric(12.0, 9.0),
    )
}

// ---- screens -----------------------------------------------------------------

/// The twin's room, as wide as the page. Its three depths lean past each
/// other as the phone tilts: the wall back, the twin forward, the words most.
fn room(state: &Rc<TwinState>, width: f32) -> WidgetNode {
    let (w, h) = (grid(width), grid((width * 0.84).min(300.0)));
    // Ten logical px a sprite pixel where there is room, eight where not.
    let scale = if w >= 340.0 { 10.0 } else { 8.0 };
    let floor = h * 0.88;
    let tilt = &state.tilt;
    let twin = Lean::new(tilt, 6.0, avatar(scale, state));
    let words = Lean::new(tilt, 10.0, flat(
        Color::rgb(0x0E, 0x1E, 0x18), MINT, 3.0,
        text("i read about lichens today.", 12.0, FontWeight::Regular, INK),
        EdgeInsets::symmetric(10.0, 8.0)));
    SizedBox::from_size(Size::new(w, h))
        .child(Clip::rect().child(Stack::new().fit(StackFit::Expand).children(vec![
            // Oversized by its own travel, so a lean never shows an edge.
            Positioned::new().left(-PX * 2.0).top(-PX * 2.0).child(
                Lean::new(tilt, -5.0, Scene { place: Place::Room }.widget(Size::new(w + PX * 4.0, h + PX * 4.0)))).into(),
            Positioned::new().left(grid(w * 0.36)).top(floor - scale * 16.8).child(twin).into(),
            Positioned::new().left(grid(w * 0.58)).right(PX * 2.0).top(grid(h * 0.28)).child(
                Align::new(Alignment::TOP_LEFT).child(words)).into(),
        ])))
        .into()
}

fn home(state: &Rc<TwinState>) -> WidgetNode {
    let (s1, s2, s3, s4) = (state.clone(), state.clone(), state.clone(), state.clone());
    page(state, Screen::Home, vec![
        text("twin", 22.0, FontWeight::Bold, INK),
        fitted(move |w| room(&s1, w)),
        col(6.0, vec![
            vieww_ui_kit::section_label(&crate::skin(), "knowledge"),
            row(10.0, vec![
                grow(SizedBox::height(6.0).child(bar(0.64)).into()),
                text("1,842 notes · +3 today", 11.0, FontWeight::Regular, MINT),
            ]),
        ]),
        row(8.0, vec![
            grow(kbutton("message", Kind::Primary, move || s2.go(Screen::Chat))),
            grow(kbutton("call", Kind::Quiet, move || s3.go(Screen::Call))),
            grow(kbutton("teach", Kind::Quiet, move || s4.go(Screen::Teach))),
        ]),
        vieww_ui_kit::section_label(&crate::skin(), "recent moments"),
        moment("visited the north gate with kira's twin", "world · linden", "21:12", AMBER),
        moment("asked about your day", "voice message · 0:42", "19:05", BLUE),
        moment("learned: lichen is a symbiosis", "new note · tagged #nature", "14:30", MINT),
    ])
}

/// A thin progress bar, `frac` of whatever width it is given.
fn bar(frac: f32) -> WidgetNode {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let filled = (frac.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let mut parts: Vec<WidgetNode> = Vec::new();
    if filled > 0 {
        parts.push(Flexible::expanded(filled).child(Container::new().color(MINT)).into());
    }
    if filled < 1000 {
        parts.push(Flexible::expanded(1000 - filled).child(Container::new().color(EDGE)).into());
    }
    Flex::row().cross_axis_alignment(CrossAxisAlignment::Stretch).children(parts).into()
}

fn moment(what: &str, meta: &str, at: &str, accent: Color) -> WidgetNode {
    card(row(12.0, vec![
        Container::new().width(PX * 3.0).height(PX * 3.0).color(accent).into(),
        grow(col(2.0, vec![text(what, 14.0, FontWeight::Medium, INK), text(meta, 11.0, FontWeight::Regular, MUTED)])),
        text(at, 11.0, FontWeight::Regular, MUTED),
    ]))
}

/// The shared world, as wide as the page; it leans like the room.
fn street(state: &Rc<TwinState>, width: f32) -> WidgetNode {
    let (w, h) = (grid(width), grid((width * 1.56).min(560.0)));
    let tilt = &state.tilt;
    // The horizon is at 55%; the twins stand on the ground past it.
    let feet = h * 0.76;
    let kira = Avatar {
        shirt: Color::rgb(0x57, 0x2C, 0x3A),
        hair: Color::rgb(0x2A, 0x22, 0x30),
        skin: Color::rgb(0xF0, 0xC8, 0xA8),
        ..Avatar::new(6.0)
    };
    SizedBox::from_size(Size::new(w, h))
        .child(Clip::rect().child(Stack::new().fit(StackFit::Expand).children(vec![
            Positioned::new().left(-PX * 2.0).top(-PX * 2.0).child(
                Lean::new(tilt, -5.0, Scene { place: Place::World }.widget(Size::new(w + PX * 4.0, h + PX * 4.0)))).into(),
            Positioned::new().left(grid(w * 0.42)).top(feet - 96.0).child(Lean::new(tilt, 6.0, avatar(6.0, state))).into(),
            Positioned::new().left(grid(w * 0.66)).top(feet - 78.0).child(Lean::new(tilt, 8.0, kira.widget())).into(),
            Positioned::new().left(12.0).top(12.0).child(pixel_label("linden · north gate", MINT)).into(),
        ])))
        .into()
}

fn world(state: &Rc<TwinState>) -> WidgetNode {
    let (s1, s2) = (state.clone(), state.clone());
    page(state, Screen::World, vec![
        header("world", "lamps are on tonight"),
        fitted(move |w| street(&s1, w)),
        row(8.0, vec![
            grow(kbutton("go to the gate", Kind::Primary, || {})),
            grow(kbutton("worlds", Kind::Quiet, move || s2.go(Screen::Friends))),
        ]),
    ])
}

fn chat(state: &Rc<TwinState>) -> WidgetNode {
    let s = state.clone();
    let wave: Vec<WidgetNode> = (0..28)
        .map(|i| {
            let h = 6.0 + ((i * 7 % 11) as f32) * 2.2;
            Container::new().width(PX).height(h).color(if i < 14 { MINT } else { EDGE }).into()
        })
        .collect();
    // The thread scrolls; who it is with stays above it and the composer below.
    let thread = flow::scrolling(
        state.scroll(Screen::Chat),
        Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(10.0).children(vec![
            Morse::new("safety morse", 3.0, AMBER).widget(),
            e2e_banner(),
            Container::new().alignment(Alignment::CENTER).child(text("today · 21:47", 11.0, FontWeight::Regular, MUTED)).into(),
            Align::new(Alignment::CENTER_LEFT).child(bubble("good evening.\nthe north gate lights are on tonight.", false)).into(),
            Align::new(Alignment::CENTER_RIGHT).child(bubble("that sounds nice — tell me more", true)).into(),
            card(row(10.0, vec![
                text("▶", 16.0, FontWeight::Bold, INK),
                grow(Clip::rect().child(Flex::row().spacing(2.0).cross_axis_alignment(CrossAxisAlignment::Center).children(wave)).into()),
                text("0:18", 11.0, FontWeight::Regular, MUTED),
            ])),
            Align::new(Alignment::CENTER_LEFT).child(bubble("it means the festival world is open.", false)).into(),
            text("mara is typing …", 11.0, FontWeight::Regular, MUTED),
        ]),
    );
    Container::new()
        .padding(EdgeInsets::symmetric(16.0, 8.0))
        .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(10.0).children(vec![
            row(10.0, vec![
                portrait(state),
                grow(col(2.0, vec![text("mara", 15.0, FontWeight::Bold, INK), text("awake · this device", 11.0, FontWeight::Regular, MINT)])),
                kchip("key", AMBER, move || s.go(Screen::Key)),
            ]),
            grow(thread),
            // The replies are a strip of their own: a narrow phone scrolls it.
            SizedBox::height(crate::skin().chip_height).child(Scrollable::horizontal(0.0).child(
                Flex::row().spacing(8.0).children(vec![
                    kchip("tell me more", MINT, || {}),
                    kchip("what did you learn today?", MINT, || {}),
                ]))).into(),
            row(8.0, vec![
                grow(flat(PANEL, EDGE, 4.0, text("say something…", 14.0, FontWeight::Regular, MUTED), EdgeInsets::symmetric(14.0, 14.0))),
                kbutton("send", Kind::Solid, || {}),
            ]),
        ]))
        .into()
}

fn call(state: &Rc<TwinState>) -> WidgetNode {
    let (s, st) = (state.clone(), state.clone());
    // Sized by the height it gets: a short phone has a smaller twin, and the
    // controls stay on screen.
    LayoutBuilder::new(move |c| {
        // Even scales only: every sprite cell stays on whole pixels.
        let scale = if c.max_height >= 560.0 { 14.0 } else if c.max_height >= 430.0 { 10.0 } else { 6.0 };
        let s = s.clone();
        Container::new()
            .padding(EdgeInsets::symmetric(16.0, 8.0))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(14.0).children(vec![
                grow(Center::new().child(Flex::column().spacing(8.0).main_axis_size(MainAxisSize::Min).children(vec![
                    avatar(scale, &st),
                    text("mara", 26.0, FontWeight::Bold, INK),
                    text("on a call · 03:12", 13.0, FontWeight::Regular, MINT),
                    space(8.0),
                    Morse::new("sealed", 4.0, AMBER).widget(),
                ])).into()),
                e2e_banner(),
                row(10.0, vec![
                    grow(kbutton("mute", Kind::Quiet, || {})),
                    grow(kbutton("speaker", Kind::Quiet, || {})),
                    grow(kbutton("end", Kind::Danger, move || { s.back(); })),
                ]),
            ]))
            .into()
    })
    .into()
}

fn slider(name: &str, value: f32, note: &str) -> WidgetNode {
    card(col(8.0, vec![
        row(8.0, vec![grow(text(name, 14.0, FontWeight::Medium, INK)), text(note, 11.0, FontWeight::Regular, MUTED)]),
        SizedBox::height(6.0).child(bar(value)).into(),
    ]))
}

fn teach(state: &Rc<TwinState>) -> WidgetNode {
    page(state, Screen::Teach, vec![
        header("teach", "who you want your twin to be"),
        slider("curious", 0.82, "you set · 93% sure"),
        slider("gentle", 0.64, "learned · 71% sure"),
        slider("playful", 0.35, "learned · 48% sure"),
        slider("direct", 0.55, "you set · 88% sure"),
        vieww_ui_kit::section_label(&crate::skin(), "corrections"),
        card(col(4.0, vec![
            body("\"less formal when i'm tired\"", INK),
            text("you · yesterday · applied to 12 replies", 11.0, FontWeight::Regular, MUTED),
        ])),
        card(col(4.0, vec![
            body("praised: short answers at night", INK),
            text("implied · 5 times · confidence rising", 11.0, FontWeight::Regular, MUTED),
        ])),
    ])
}

fn mind(state: &Rc<TwinState>) -> WidgetNode {
    let note = |t: &str, tag: &str, c: Color| {
        card(row(12.0, vec![
            Container::new().width(PX * 2.0).height(PX * 10.0).color(c).into(),
            grow(col(2.0, vec![body(t, INK), text(tag, 11.0, FontWeight::Regular, MUTED)])),
        ]))
    };
    page(state, Screen::Mind, vec![
        header("mind", "1,842 notes · sealed on this device"),
        row(8.0, vec![
            grow(card(col(2.0, vec![text("1,842", 20.0, FontWeight::Bold, MINT), text("notes", 11.0, FontWeight::Regular, MUTED)]))),
            grow(card(col(2.0, vec![text("+3", 20.0, FontWeight::Bold, AMBER), text("today", 11.0, FontWeight::Regular, MUTED)]))),
            grow(card(col(2.0, vec![text("17", 20.0, FontWeight::Bold, BLUE), text("friends", 11.0, FontWeight::Regular, MUTED)]))),
        ]),
        vieww_ui_kit::section_label(&crate::skin(), "recent notes"),
        note("lichen is a symbiosis of fungus and alga", "#nature · 14:30", MINT),
        note("kira likes the festival world", "#friends · yesterday", AMBER),
        note("prefers short answers late at night", "#you · learned", BLUE),
        note("the north gate lights are on at dusk", "#world · linden", MINT),
    ])
}

fn friends(state: &Rc<TwinState>) -> WidgetNode {
    let item = |name: &str, meta: &str, c: Color| {
        // Each twin its own hair and skin, told apart at a glance.
        let (hair, skin) = match name {
            "kira" => (Color::rgb(0x2A, 0x22, 0x30), Color::rgb(0xF0, 0xC8, 0xA8)),
            "juno" => (Color::rgb(0xB8, 0x7A, 0x3A), Color::rgb(0x9A, 0x6A, 0x4A)),
            _ => (Color::rgb(0x5A, 0x40, 0x32), Color::rgb(0xE6, 0xB8, 0x94)),
        };
        card(row(12.0, vec![
            Avatar { shirt: c, hair, skin, ..Avatar::portrait(4.0) }.widget(),
            grow(col(2.0, vec![text(name, 14.0, FontWeight::Medium, INK), text(meta, 11.0, FontWeight::Regular, MUTED)])),
            text("›", 18.0, FontWeight::Regular, MUTED),
        ]))
    };
    page(state, Screen::Friends, vec![
        header("worlds & twins", "who lives where"),
        vieww_ui_kit::section_label(&crate::skin(), "twins"),
        item("mara", "awake · linden", Color::rgb(0x2C, 0x57, 0x3A)),
        item("kira", "asleep · the lantern fields", Color::rgb(0x57, 0x2C, 0x3A)),
        item("juno", "awake · festival world", Color::rgb(0x57, 0x4A, 0x2C)),
        vieww_ui_kit::section_label(&crate::skin(), "worlds"),
        item("linden", "by mara · 214 twins", Color::rgb(0x1E, 0x5A, 0x3A)),
        item("festival world", "by juno · open tonight", Color::rgb(0x6A, 0x4A, 0x1E)),
    ])
}

fn key(state: &Rc<TwinState>) -> WidgetNode {
    // A strip is wider than a narrow phone: it is clipped, never squeezed
    // (a squeezed strip would be a different key).
    let strip = |code: &str| -> WidgetNode {
        Clip::rect().child(Scrollable::horizontal(0.0).child(Morse::new(code, 3.0, AMBER).widget())).into()
    };
    page(state, Screen::Key, vec![
        header("key", "compare pixels, like a safety number"),
        card(Flex::column().spacing(10.0).cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
            pixel_label("your twin", MINT),
            SizedBox::height(6.0).child(strip("a1 7f 3c")).into(),
            pixel_label("mara's twin", MINT),
            SizedBox::height(6.0).child(strip("a1 7f 3c")).into(),
        ]).into()),
        e2e_banner(),
        card(col(4.0, vec![
            text("matches", 16.0, FontWeight::Bold, MINT),
            body("the two strips are identical — this thread is sealed to the two of you.", INK),
        ])),
        kbutton("mark verified", Kind::Primary, || {}),
    ])
}

/// One screen's body.
#[must_use]
pub fn screen_view(state: &Rc<TwinState>, screen: Screen) -> WidgetNode {
    match screen {
        Screen::Home => home(state),
        Screen::World => world(state),
        Screen::Chat => chat(state),
        Screen::Call => call(state),
        Screen::Teach => teach(state),
        Screen::Mind => mind(state),
        Screen::Friends => friends(state),
        Screen::Key => key(state),
    }
}

/// The tab bar: five tabs that sink and tick, and a mark that slides to the
/// one showing.
fn tab_bar(state: &Rc<TwinState>, showing: usize, inset: f32) -> WidgetNode {
    let tabs: Vec<WidgetNode> = TABS
        .iter()
        .enumerate()
        .map(|(index, &to)| {
            let s = state.clone();
            let color = if index == showing { MINT } else { MUTED };
            grow(
                Press::new(Center::new().child(
                    Text::new(to.name().to_uppercase()).style(style(10.0, FontWeight::Bold, color, 2.0)),
                ))
                .label(to.name())
                .on_tap(move || s.go(to))
                .into(),
            )
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let mark = Sprung::new(showing as f32).feel(Feel::Snappy).build(|at| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let before = (at.clamp(0.0, 4.0) * 1000.0).round() as u16;
        let mut parts: Vec<WidgetNode> = Vec::new();
        if before > 0 {
            parts.push(Flexible::expanded(before).child(SizedBox::shrink()).into());
        }
        parts.push(
            Flexible::expanded(1000)
                .child(Center::new().child(Container::new().width(PX * 8.0).height(PX).color(MINT)))
                .into(),
        );
        if before < 4000 {
            parts.push(Flexible::expanded(4000 - before).child(SizedBox::shrink()).into());
        }
        SizedBox::height(PX).child(Flex::row().children(parts)).into()
    });
    Container::new()
        .decoration(BoxDecoration::new().color(PANEL).border(Border::new(EDGE, 1.0)))
        .padding(EdgeInsets::only(0.0, 0.0, 0.0, inset))
        .child(SizedBox::height(64.0).child(Stack::new().fit(StackFit::Expand).children(vec![
            Flex::row().children(tabs).into(),
            Positioned::new().left(0.0).right(0.0).top(0.0).child(mark).into(),
        ])))
        .into()
}

/// A pushed screen: a way back above its body.
fn pushed(state: &Rc<TwinState>, screen: Screen, top: f32, bottom: f32) -> WidgetNode {
    let s = state.clone();
    Container::new()
        .color(GROUND)
        .padding(EdgeInsets::only(0.0, top, 0.0, bottom))
        .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
            Align::new(Alignment::CENTER_LEFT)
                .child(
                    Press::new(
                        Container::new()
                            .padding(EdgeInsets::symmetric(16.0, 14.0))
                            .child(text("‹ back", 14.0, FontWeight::Medium, MINT)),
                    )
                    .label("back")
                    .on_tap(move || { s.back(); }),
                )
                .into(),
            grow(screen_view(state, screen)),
        ]))
        .into()
}

/// The shell: the tabs as pages side by side, the tab bar under them, and a
/// pushed screen sliding over both. Reads the screen signal inside its own
/// build, so navigation rebuilds this and no more.
#[derive(Debug)]
struct Shell {
    state: Rc<TwinState>,
}

impl Widget for Shell {
    fn debug_name(&self) -> &'static str {
        "TwinShell"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        let state = &self.state;
        let current = state.screen.get();
        let showing = match TABS.iter().position(|t| *t == current) {
            Some(index) => {
                state.tab.set(index);
                index
            }
            None => state.tab.get(),
        };
        // Under the status bar and above the gesture bar, whatever the phone.
        let safe = ctx.inherit_or(ViewMetrics::default()).safe_area;
        let (top, bottom) = (safe.top + 8.0, safe.bottom);

        let (for_pages, for_swipe) = (state.clone(), state.clone());
        let pages = Pager::new(TABS.len(), showing, move |index| screen_view(&for_pages, TABS[index]))
            .on_page(move |index| for_swipe.go(TABS[index]));
        let base: WidgetNode = Container::new()
            .color(GROUND)
            .padding(EdgeInsets::only(0.0, top, 0.0, 0.0))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
                grow(pages.into()),
                tab_bar(state, showing, bottom),
            ]))
            .into();

        let mut layers = vec![base];
        if !current.is_tab() {
            let gone = state.clone();
            layers.push(
                Positioned::fill()
                    .key(current.name())
                    .child(
                        Swipe::new(Toward::Right, pushed(state, current, top, bottom))
                            .scrim(Color::rgba(0, 0, 0, 150))
                            .closing(state.closing.get())
                            .on_dismiss(move || gone.dismissed()),
                    )
                    .into(),
            );
        }
        Stack::new().fit(StackFit::Expand).children(layers).into()
    }
}
vieww::widget::widget_node_from!(Shell);

pub(crate) fn shell(state: &Rc<TwinState>) -> WidgetNode {
    WidgetNode::new(Shell { state: state.clone() })
}
