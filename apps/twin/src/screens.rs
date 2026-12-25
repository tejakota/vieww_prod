//! The eight screens and the shell (status line + tab bar) around them.

use std::rc::Rc;

use vieww::foundation::{Border, Color, EdgeInsets, FontWeight, Size, ViewMetrics};
use vieww::prelude::*;
use vieww_ui_kit::flow::{self, Enter, Feel, Pager, Press, Sprung, Swipe, Toward};
use vieww_ui_kit::sense::Lean;

use crate::life::{ago, Spot, TRAITS};
use crate::pixel::{Avatar, Morse};
use crate::scene::{Place, Scene};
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
        // Its shirt is its own: picked by the bytes that make it this twin.
        const SHIRTS: [Color; 5] = [
            Color::rgb(0x2C, 0x3A, 0x57),
            Color::rgb(0x2C, 0x57, 0x3A),
            Color::rgb(0x5A, 0x3A, 0x22),
            Color::rgb(0x46, 0x2C, 0x57),
            Color::rgb(0x22, 0x50, 0x55),
        ];
        let shirt = SHIRTS[self.state.life(|l| l.mark(SHIRTS.len()))];
        let mut a = Avatar { bust: self.bust, shirt, ..Avatar::new(self.scale) };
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

/// Where all of this is kept, said plainly.
fn home_banner() -> WidgetNode {
    flat(
        Color::rgb(0x0E, 0x1E, 0x18),
        MINT.with_alpha(70),
        4.0,
        row(10.0, vec![
            Container::new().width(PX * 3.0).height(PX * 3.0).color(MINT).into(),
            grow(text("lives on this phone — nothing is sent anywhere", 12.0, FontWeight::Regular, MINT)),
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
        text(&state.life(crate::Life::thought), 12.0, FontWeight::Regular, INK),
        EdgeInsets::symmetric(10.0, 8.0)));
    SizedBox::from_size(Size::new(w, h))
        .child(Clip::rect().child(Stack::new().fit(StackFit::Expand).children(vec![
            // Oversized by its own travel, so a lean never shows an edge.
            Positioned::new().left(-PX * 2.0).top(-PX * 2.0).child(
                Lean::new(tilt, -5.0, Scene::new(Place::Room, Size::new(w + PX * 4.0, h + PX * 4.0)))).into(),
            Positioned::new().left(grid(w * 0.36)).top(floor - scale * 16.8).child(twin).into(),
            Positioned::new().left(grid(w * 0.60)).right(PX * 2.0).top(grid(h * 0.32)).child(
                Align::new(Alignment::TOP_LEFT).child(words)).into(),
        ])))
        .into()
}

fn home(state: &Rc<TwinState>) -> WidgetNode {
    let (s1, s2, s3, s4, s5) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
    let now = state.now();
    let (name, notes, fresh, moments) = state.life(|l| {
        (l.name.clone(), l.notes.len(), l.fresh(now), l.moments.iter().rev().take(6).cloned().collect::<Vec<_>>())
    });
    // Full at a hundred: enough for it to have something to say to most
    // questions, which is what the bar is a picture of.
    #[allow(clippy::cast_precision_loss)]
    let known = notes as f32 / 100.0;
    let mut parts = vec![
        text(&name, 22.0, FontWeight::Bold, INK),
        // The room is the twin: tapping it is talking to it.
        Press::new(fitted(move |w| room(&s1, w))).depth(0.0).label("talk to your twin").on_tap(move || s5.go(Screen::Chat)).into(),
        col(6.0, vec![
            vieww_ui_kit::section_label(&crate::skin(), "what it knows of you"),
            row(10.0, vec![
                grow(SizedBox::height(6.0).child(bar(known)).into()),
                text(&format!("{} · +{fresh} today", count(notes, "note")), 11.0, FontWeight::Regular, MINT),
            ]),
        ]),
        row(8.0, vec![
            grow(kbutton("message", Kind::Primary, move || s2.go(Screen::Chat))),
            grow(kbutton("signal", Kind::Quiet, move || s3.go(Screen::Call))),
            grow(kbutton("teach", Kind::Quiet, move || s4.go(Screen::Teach))),
        ]),
        vieww_ui_kit::section_label(&crate::skin(), "recent moments"),
    ];
    parts.extend(moments.iter().enumerate().map(|(i, m)| moment(&m.text, &ago(m.at, now), [AMBER, BLUE, MINT][i % 3])));
    page(state, Screen::Home, parts)
}

fn count(n: usize, of: &str) -> String {
    format!("{n} {of}{}", if n == 1 { "" } else { "s" })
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

fn moment(what: &str, at: &str, accent: Color) -> WidgetNode {
    card(row(12.0, vec![
        Container::new().width(PX * 3.0).height(PX * 3.0).color(accent).into(),
        grow(col(2.0, vec![text(what, 14.0, FontWeight::Medium, INK), text(at, 11.0, FontWeight::Regular, MUTED)])),
    ]))
}

/// Where a resident stands, across the street.
pub(crate) const RESIDENT_AT: f32 = 0.74;

/// How somebody who lives in the world looks.
fn resident(name: &str, scale: f32) -> Avatar {
    let (shirt, hair, skin) = match name {
        "kira" => (Color::rgb(0x57, 0x2C, 0x3A), Color::rgb(0x2A, 0x22, 0x30), Color::rgb(0xF0, 0xC8, 0xA8)),
        _ => (Color::rgb(0x57, 0x4A, 0x2C), Color::rgb(0xB8, 0x7A, 0x3A), Color::rgb(0x9A, 0x6A, 0x4A)),
    };
    Avatar { shirt, hair, skin, ..Avatar::new(scale) }
}

/// The world, as wide as the page; it leans like the room. Tap the ground
/// and the twin walks there; walk up to somebody and they talk.
fn street(state: &Rc<TwinState>, width: f32) -> WidgetNode {
    let (w, h) = (grid(width), grid((width * 1.56).min(560.0)));
    let tilt = &state.tilt;
    // The horizon is at 55%; the twins stand on the ground past it.
    let feet = h * 0.76;
    let spot = state.life(|l| l.spot);
    // The same ground under three lights.
    let light = match spot {
        Spot::Gate => Color::rgba(0, 0, 0, 0),
        Spot::Festival => AMBER.with_alpha(34),
        Spot::Lanterns => BLUE.with_alpha(44),
    };
    let mut layers: Vec<WidgetNode> = vec![
        Positioned::new().left(-PX * 2.0).top(-PX * 2.0).child(
            Lean::new(tilt, -5.0, Scene::new(Place::World, Size::new(w + PX * 4.0, h + PX * 4.0)))).into(),
        Positioned::fill().child(Container::new().color(light)).into(),
    ];
    if let Some(who) = spot.resident() {
        layers.push(Positioned::new().left(grid(w * RESIDENT_AT) - 30.0).top(feet - 78.0)
            .child(Lean::new(tilt, 8.0, resident(who, 6.0).widget())).into());
    }
    // A stroll, not a jump: the slow spring carries it there.
    let walker = state.clone();
    let stand = state.stand.get();
    let walking = Sprung::new(stand).feel(Feel::Gentle).build(move |x| {
        let gone = (x - walker.stand.peek()).abs();
        // Its feet leave the ground every few steps on the way.
        let hop = if gone > 0.01 && (x * 40.0).rem_euclid(1.0) > 0.5 { 3.0 } else { 0.0 };
        Positioned::new().left(grid(w * x) - 30.0).top(feet - 96.0 - hop)
            .child(Lean::new(&walker.tilt, 6.0, avatar(6.0, &walker))).into()
    });
    layers.push(walking.into());
    if let Some(words) = state.said.get() {
        layers.push(Positioned::new().left(PX * 4.0).right(PX * 4.0).top(grid(feet - 150.0)).child(
            Align::new(Alignment::CENTER_RIGHT).child(flat(
                Color::rgb(0x0E, 0x1E, 0x18), AMBER, 3.0,
                text(&words, 12.0, FontWeight::Regular, INK), EdgeInsets::symmetric(10.0, 8.0)))).into());
    }
    layers.push(Positioned::new().left(12.0).top(12.0).child(pixel_label(&format!("linden · {}", spot.name()), MINT)).into());
    let tapped = state.clone();
    GestureDetector::new()
        .on_tap(move |d| tapped.walk(d.local.dx / w.max(1.0)))
        .child(SizedBox::from_size(Size::new(w, h))
            .child(Clip::rect().child(Stack::new().fit(StackFit::Expand).children(layers))))
        .into()
}

fn world(state: &Rc<TwinState>) -> WidgetNode {
    let (s1, s2) = (state.clone(), state.clone());
    let spot = state.life(|l| l.spot);
    let hint = match spot.resident() {
        Some(who) => format!("tap the ground to walk. {who} is about."),
        None => "tap the ground to walk. nobody else is out.".to_string(),
    };
    let next = Spot::ALL[(Spot::ALL.iter().position(|s| *s == spot).unwrap_or(0) + 1) % 3];
    let s3 = state.clone();
    page(state, Screen::World, vec![
        header("world", &hint),
        fitted(move |w| street(&s1, w)),
        // One above the other: the names of places are longer than half a
        // small phone.
        kbutton(&format!("go to {}", next.name()), Kind::Primary, move || {
            s3.said.set(None);
            s3.change(|l, now| l.go(next, now));
        }),
        kbutton("places & residents", Kind::Quiet, move || s2.go(Screen::Friends)),
    ])
}

/// The line being typed. A widget of its own, so a keystroke rebuilds this
/// and not the conversation.
#[derive(Debug)]
struct Composer {
    state: Rc<TwinState>,
}

impl Widget for Composer {
    fn debug_name(&self) -> &'static str {
        "Composer"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let draft = self.state.draft.get();
        let (typed, entered, sent) = (self.state.clone(), self.state.clone(), self.state.clone());
        row(8.0, vec![
            grow(flat(PANEL, EDGE, 4.0,
                TextField::new(draft)
                    .single_line()
                    .placeholder("say something…".to_string())
                    .placeholder_color(MUTED)
                    .size(14.0)
                    .color(INK)
                    .cursor(MINT, 2.0)
                    .on_changed(Rc::new(move |v: TextEditingValue| typed.draft.set(v)))
                    .on_submit(Rc::new(move |v: String| entered.say(&v)))
                    .into(),
                EdgeInsets::symmetric(14.0, 14.0))),
            kbutton("send", Kind::Solid, move || {
                let text = sent.draft.peek().text;
                sent.say(&text);
            }),
        ])
    }
}
vieww::widget::widget_node_from!(Composer);

/// How much of the conversation is laid out; the rest is still remembered.
const SHOWN: usize = 60;

fn chat(state: &Rc<TwinState>, typing: bool) -> WidgetNode {
    let s = state.clone();
    let now = state.now();
    let (name, spot, lines) = state.life(|l| {
        let from = l.thread.len().saturating_sub(SHOWN);
        (l.name.clone(), l.spot, l.thread[from..].to_vec())
    });
    let mut thread: Vec<WidgetNode> = vec![home_banner()];
    let mut last = 0u64;
    for line in &lines {
        // The time, where there was a pause.
        if line.at.saturating_sub(last) > 1800 {
            thread.push(Container::new().alignment(Alignment::CENTER)
                .child(text(&ago(line.at, now), 11.0, FontWeight::Regular, MUTED)).into());
        }
        last = line.at;
        let side = if line.mine { Alignment::CENTER_RIGHT } else { Alignment::CENTER_LEFT };
        // Never the full width: which side a line is on is who said it.
        let edge = if line.mine { EdgeInsets::only(40.0, 0.0, 0.0, 0.0) } else { EdgeInsets::only(0.0, 0.0, 40.0, 0.0) };
        thread.push(Padding::new(edge).child(Align::new(side).child(bubble(&line.text, line.mine))).into());
    }
    if state.thinking() {
        thread.push(text(&format!("{name} is thinking …"), 11.0, FontWeight::Regular, MUTED));
    }
    let thread = flow::scrolling(
        state.scroll(Screen::Chat),
        Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(10.0).children(thread),
    );
    let ask = |label: &'static str| {
        let s = state.clone();
        kchip(label, MINT, move || s.say(label))
    };
    let mut parts = vec![
        row(10.0, vec![
            portrait(state),
            grow(col(2.0, vec![text(&name, 15.0, FontWeight::Bold, INK), text(&format!("at {}", spot.name()), 11.0, FontWeight::Regular, MINT)])),
            kchip("signal", AMBER, move || s.go(Screen::Call)),
        ]),
        grow(thread),
    ];
    if !typing {
        // Things to ask it, a strip of their own: a narrow phone swipes it.
        parts.push(SizedBox::height(crate::skin().chip_height).child(
            Scrollable::horizontal(state.asks.offset())
                .on_drag(state.asks.on_drag())
                .on_drag_end(state.asks.on_drag_end())
                .on_extents(state.asks.on_extents())
                .child(Flex::row().spacing(8.0).children(vec![
                    ask("what do you know about me?"),
                    ask("what did you do today?"),
                    ask("be more playful"),
                    ask("where are you?"),
                ]))).into());
    }
    parts.push(WidgetNode::new(Composer { state: state.clone() }));
    Container::new()
        .padding(EdgeInsets::symmetric(16.0, 8.0))
        .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(10.0).children(parts))
        .into()
}

/// The Morse line: a pad under the thumb, the twin's lamp above it. Tap for
/// a dot, hold for a dash; a pause ends the letter. The twin answers in
/// light, and in the hand.
fn call(state: &Rc<TwinState>) -> WidgetNode {
    let st = state.clone();
    LayoutBuilder::new(move |c| {
        // Even scales only: every sprite cell stays on whole pixels. A short
        // phone gives the height to the pad.
        let scale = if c.max_height >= 700.0 { 10.0 } else if c.max_height >= 520.0 { 6.0 } else { 0.0 };
        let pad = if c.max_height >= 480.0 { 128.0 } else { 72.0 };
        WidgetNode::new(LampLine { state: st.clone(), scale, pad })
    })
    .into()
}

#[derive(Debug)]
struct LampLine {
    state: Rc<TwinState>,
    scale: f32,
    pad: f32,
}

impl Widget for LampLine {
    fn debug_name(&self) -> &'static str {
        "LampLine"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, _ctx: &BuildContext) -> WidgetNode {
        let state = &self.state;
        let lit = state.lamp.get();
        let (name, heard) = state.life(|l| {
            (l.name.clone(), l.thread.iter().rev().find(|t| !t.mine).map_or(String::new(), |t| t.text.clone()))
        });
        let heard = heard.lines().next().unwrap_or_default().to_string();
        let (typed, marks) = (state.typed.get(), state.marks.get());
        let line = if typed.is_empty() && marks.is_empty() {
            "tap · hold —".to_string()
        } else {
            format!("{typed}{}", marks.replace('.', "·").replace('-', "–"))
        };
        let lamp = Container::new()
            .width(PX * 8.0)
            .height(PX * 8.0)
            .color(if lit { AMBER } else { EDGE });
        let mut top: Vec<WidgetNode> = vec![lamp.into()];
        if self.scale > 0.0 {
            top.push(avatar(self.scale, state));
        }
        top.push(text(&name, 20.0, FontWeight::Bold, INK));
        top.push(
            Text::new(if state.thinking() { "…".to_string() } else { heard.clone() })
                .style(style(13.0, FontWeight::Regular, MINT, 0.0))
                .max_lines(2)
                .into(),
        );
        let (dot, dash, space_, send, again) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
        let pad = Press::new(
            Container::new()
                .height(self.pad)
                .alignment(Alignment::CENTER)
                .decoration(BoxDecoration::new().color(PANEL).radius(4.0).border(Border::new(AMBER.with_alpha(120), 1.0)))
                .child(text(&line, 18.0, FontWeight::Bold, if typed.is_empty() && marks.is_empty() { MUTED } else { AMBER })),
        )
        .label("morse key: tap for a dot, hold for a dash")
        .on_tap(move || dot.tap_mark(false))
        .on_long_press(move || dash.tap_mark(true));
        Container::new()
            .padding(EdgeInsets::symmetric(16.0, 8.0))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(12.0).children(vec![
                grow(Center::new().child(Flex::column().spacing(8.0).main_axis_size(MainAxisSize::Min)
                    .cross_axis_alignment(CrossAxisAlignment::Center).children(top)).into()),
                pad.into(),
                row(10.0, vec![
                    grow(kbutton("space", Kind::Quiet, move || space_.end_word())),
                    grow(kbutton("again", Kind::Quiet, move || again.tap_out(&heard))),
                    grow(kbutton("send", Kind::Solid, move || send.send_line())),
                ]),
            ]))
            .into()
    }
}
vieww::widget::widget_node_from!(LampLine);

/// One trait, taught by hand: drag anywhere along it.
fn slider(state: &Rc<TwinState>, index: usize) -> WidgetNode {
    let it = state.life(|l| l.traits[index].clone());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let sure = (it.sure * 100.0).round() as u32;
    let note = if it.set { "you set this".to_string() } else { format!("picked up · {sure}% sure") };
    let (tap, drag, done) = (state.clone(), state.clone(), state.clone());
    card(col(4.0, vec![
        row(8.0, vec![grow(text(TRAITS[index], 14.0, FontWeight::Medium, INK)), text(&note, 11.0, FontWeight::Regular, MUTED)]),
        // The bar is thin and the finger is not: the whole strip is live.
        fitted(move |w| {
            let w = w.max(1.0);
            let (tap, drag, done) = (tap.clone(), drag.clone(), done.clone());
            GestureDetector::new()
                .on_tap(move |d| {
                    vieww_ui_kit::sense::buzz(vieww::foundation::mobile::HapticPattern::Selection);
                    tap.change(|l, _| { l.set_trait(index, d.local.dx / w); l.save(); });
                })
                .on_drag_update(move |d| drag.change(|l, _| l.set_trait(index, d.local.dx / w)))
                .on_drag_end(move |_| done.change(|l, _| l.save()))
                .child(Container::new().height(36.0).width(w).alignment(Alignment::CENTER)
                    .color(Color::rgba(0, 0, 0, 0))
                    .child(SizedBox::height(9.0).child(bar(it.value))))
                .into()
        }),
    ]))
}

fn teach(state: &Rc<TwinState>) -> WidgetNode {
    let now = state.now();
    let corrections = state.life(|l| l.corrections.iter().rev().take(12).cloned().collect::<Vec<_>>());
    let mut parts = vec![header("teach", "who you want your twin to be. drag a bar, or just tell it.")];
    parts.extend((0..TRAITS.len()).map(|i| slider(state, i)));
    parts.push(vieww_ui_kit::section_label(&crate::skin(), "corrections"));
    if corrections.is_empty() {
        let s = state.clone();
        parts.push(card(col(8.0, vec![
            body("nothing yet. when it says something the wrong way, say so — “shorter answers”, “less formal”.", MUTED),
            kbutton("tell it something", Kind::Quiet, move || s.go(Screen::Chat)),
        ])));
    }
    parts.extend(corrections.iter().map(|c| {
        card(col(4.0, vec![
            body(&format!("“{}”", c.text), INK),
            text(&format!("you · {}", ago(c.at, now)), 11.0, FontWeight::Regular, MUTED),
        ]))
    }));
    page(state, Screen::Teach, parts)
}

fn mind(state: &Rc<TwinState>) -> WidgetNode {
    let now = state.now();
    // The newest hundred are laid out; all of them are remembered.
    let (total, fresh, corrections, notes) = state.life(|l| {
        let notes: Vec<_> = l.notes.iter().cloned().enumerate().rev().take(100).collect();
        (l.notes.len(), l.fresh(now), l.corrections.len(), notes)
    });
    let tile = |n: String, of: &str, c: Color| {
        grow(card(col(2.0, vec![text(&n, 20.0, FontWeight::Bold, c), text(of, 11.0, FontWeight::Regular, MUTED)])))
    };
    let s = state.clone();
    let mut parts = vec![
        header("mind", "everything it knows, it knows from you"),
        row(8.0, vec![
            tile(total.to_string(), "notes", MINT),
            tile(format!("+{fresh}"), "today", AMBER),
            tile(corrections.to_string(), "taught", BLUE),
        ]),
    ];
    if notes.is_empty() {
        parts.push(card(col(8.0, vec![
            body("empty, for now. tell it something true — “my sister lives in pune”, “i like rain” — then ask.", MUTED),
            kbutton("tell it something", Kind::Primary, move || s.go(Screen::Chat)),
        ])));
    } else {
        parts.push(vieww_ui_kit::section_label(&crate::skin(), "notes"));
    }
    parts.extend(notes.into_iter().map(|(index, note)| {
        let s = state.clone();
        card(row(12.0, vec![
            Container::new().width(PX * 2.0).height(PX * 10.0).color([MINT, AMBER, BLUE][index % 3]).into(),
            grow(col(2.0, vec![body(&note.text, INK), text(&ago(note.at, now), 11.0, FontWeight::Regular, MUTED)])),
            Press::new(Container::new().padding(EdgeInsets::symmetric(6.0, 12.0))
                .child(text("forget", 11.0, FontWeight::Medium, MUTED)))
                .label("forget this note")
                .on_tap(move || s.change(|l, _| l.forget(index)))
                .into(),
        ]))
    }));
    page(state, Screen::Mind, parts)
}

fn friends(state: &Rc<TwinState>) -> WidgetNode {
    let here = state.life(|l| l.spot);
    let mut parts = vec![
        header("linden", "a small made-up world. only your twin is somebody's."),
        vieww_ui_kit::section_label(&crate::skin(), "places"),
    ];
    parts.extend(Spot::ALL.into_iter().map(|spot| {
        let s = state.clone();
        let (who, face): (String, WidgetNode) = match spot.resident() {
            Some(name) => (format!("{name} lives here"), Avatar { bust: true, ..resident(name, 4.0) }.widget()),
            None => ("nobody lives here".into(), Container::new().width(40.0).height(40.0).color(BLUE.with_alpha(60)).into()),
        };
        let open = card(row(12.0, vec![
            face,
            grow(col(2.0, vec![text(spot.name(), 14.0, FontWeight::Medium, INK), text(&who, 11.0, FontWeight::Regular, MUTED)])),
            text(if spot == here { "here" } else { "go ›" }, 12.0, FontWeight::Medium, if spot == here { MINT } else { MUTED }),
        ]));
        Press::new(open).label(spot.name()).on_tap(move || {
            s.said.set(None);
            s.change(|l, now| l.go(spot, now));
            s.go(Screen::World);
        }).into()
    }));
    let s = state.clone();
    parts.push(kbutton("your twin's key", Kind::Quiet, move || s.go(Screen::Key)));
    page(state, Screen::Friends, parts)
}

fn key(state: &Rc<TwinState>) -> WidgetNode {
    let (name, code) = state.life(|l| (l.name.clone(), l.code()));
    let s = state.clone();
    let tapped = code.clone();
    let lit = state.lamp.get();
    page(state, Screen::Key, vec![
        header("key", "the pixels that make this twin this twin"),
        card(Flex::column().spacing(12.0).cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
            pixel_label(&name, MINT),
            // Wider than a narrow phone: clipped and never squeezed (a
            // squeezed strip would be a different key).
            SizedBox::height(6.0).child(Clip::rect().child(
                Scrollable::horizontal(0.0).child(Morse::new(&code, 3.0, if lit { INK } else { AMBER }).widget()))).into(),
            text(&code, 22.0, FontWeight::Bold, INK),
        ]).into()),
        kbutton("feel it", Kind::Primary, move || s.tap_out(&tapped)),
        card(body("made on this phone when your twin woke up, and different on every phone. when twins can visit each other, this is how you will know it is really them. they can't yet: that needs a server, and there isn't one.", MUTED)),
    ])
}

/// One screen's body.
#[must_use]
pub fn screen_view(state: &Rc<TwinState>, screen: Screen, typing: bool) -> WidgetNode {
    match screen {
        Screen::Home => home(state),
        Screen::World => world(state),
        Screen::Chat => chat(state, typing),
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
            grow(screen_view(state, screen, false)),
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
        let metrics = ctx.inherit_or(ViewMetrics::default());
        let safe = metrics.safe_area;
        let (top, bottom) = (safe.top + 8.0, safe.bottom);
        // With a keyboard up, the tabs step aside and what is being typed
        // sits on the keyboard.
        let typing = metrics.keyboard_is_visible();

        let (for_pages, for_swipe) = (state.clone(), state.clone());
        let pages = Pager::new(TABS.len(), showing, move |index| screen_view(&for_pages, TABS[index], typing))
            .on_page(move |index| for_swipe.go(TABS[index]));
        let base: WidgetNode = Container::new()
            .color(GROUND)
            .padding(EdgeInsets::only(0.0, top, 0.0, metrics.view_insets.bottom))
            .child(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).children(vec![
                grow(pages.into()),
                if typing { SizedBox::shrink().into() } else { tab_bar(state, showing, bottom) },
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
