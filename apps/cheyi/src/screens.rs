//! What is on screen: one home, settings, and the few sheets that come up.
//!
//! Home is laid out from the room it is given. The hand and what it is saying
//! come first; where there is room left there is a list as well, and where
//! there is not the same list is one touch away.

use std::rc::Rc;

use vieww::foundation::{Border, Color, EdgeInsets, FontFamily, FontWeight, Offset, Size, TextStyle, ViewMetrics};
use vieww::prelude::*;
use vieww::text::TextOverflow;
use vieww_ui_kit::flow::{self, Enter, Feel, Pager, Press, Sprung, Swipe, Toward};

use crate::brain::{self, Offer};
use crate::cloud::{self, Masked};
use crate::flesh::{Build, Skin, TONES};
use crate::hand::{self, Gesture, Pose};
use crate::vault::Todo;
use crate::when::Repeat;
use crate::{comfort, count, when, App, Ear, Motion, Over, ALTA, EDGE, GROUND, INK, MUTED, PANEL, ROSE, VIOLET, WHITE};

const CLEAR: Color = Color::rgba(0, 0, 0, 0);
/// The least a finger is given to press.
const TOUCH: f32 = 44.0;

// ---- small parts ---------------------------------------------------------------

/// The display face: rounded, heavy, made in Mumbai.
fn big(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s).style(TextStyle::new(size).weight(FontWeight::Bold).color(color).family(FontFamily::Named("Baloo 2"))).into()
}

fn say(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s).style(TextStyle::new(size).color(color)).into()
}

fn firm(s: impl Into<String>, size: f32, color: Color) -> WidgetNode {
    Text::new(s).style(TextStyle::new(size).weight(FontWeight::Medium).color(color)).into()
}

fn col(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::column().spacing(gap).main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Stretch).children(children).into()
}

fn row(gap: f32, children: Vec<WidgetNode>) -> WidgetNode {
    Flex::row().spacing(gap).main_axis_size(MainAxisSize::Max).cross_axis_alignment(CrossAxisAlignment::Center).children(children).into()
}

fn grow(child: impl Into<WidgetNode>) -> WidgetNode {
    Flexible::expanded(1).child(child).into()
}

fn gap(h: f32) -> WidgetNode {
    SizedBox::height(h).into()
}

fn nothing() -> WidgetNode {
    SizedBox::shrink().into()
}

fn slab(fill: Color, edge: Color, radius: f32, pad: EdgeInsets, child: WidgetNode) -> WidgetNode {
    Container::new().decoration(BoxDecoration::new().color(fill).radius(radius).border(Border::new(edge, 1.0))).padding(pad).child(child).into()
}

/// A pill to press. `loud` is the one thing a screen is for.
fn pill(label: &str, loud: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let (fill, edge, ink) = if loud { (VIOLET, VIOLET, WHITE) } else { (PANEL, EDGE, INK) };
    Press::new(slab(fill, edge, 24.0, EdgeInsets::symmetric(20.0, 13.0), firm(label, 16.0, ink))).label(label).on_tap(on_tap).into()
}

/// The same, as wide as it can be.
fn wide_pill(label: &str, loud: bool, on_tap: impl Fn() + 'static) -> WidgetNode {
    let (fill, edge, ink) = if loud { (VIOLET, VIOLET, WHITE) } else { (PANEL, EDGE, INK) };
    Press::new(
        Container::new()
            .height(50.0)
            .alignment(Alignment::CENTER)
            .decoration(BoxDecoration::new().color(fill).radius(25.0).border(Border::new(edge, 1.0)))
            .child(firm(label, 16.0, ink)),
    )
    .label(label)
    .on_tap(on_tap)
    .into()
}

fn link(label: &str, color: Color, on_tap: impl Fn() + 'static) -> WidgetNode {
    Press::new(Container::new().padding(EdgeInsets::symmetric(8.0, 13.0)).child(firm(label, 15.0, color))).label(label).on_tap(on_tap).into()
}

/// A widget that rebuilds by itself when what it reads changes, and takes
/// nothing around it along.
struct Part(&'static str, Rc<dyn Fn(&BuildContext) -> WidgetNode>);

impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl Widget for Part {
    fn debug_name(&self) -> &'static str {
        self.0
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        (self.1)(ctx)
    }
}
vieww::widget::widget_node_from!(Part);

fn part(name: &'static str, app: &Rc<App>, build: impl Fn(&Rc<App>, &BuildContext) -> WidgetNode + 'static) -> WidgetNode {
    let app = app.clone();
    WidgetNode::new(Part(name, Rc::new(move |ctx| build(&app, ctx))))
}

fn sized(build: impl Fn(f32, f32) -> WidgetNode + 'static) -> WidgetNode {
    LayoutBuilder::new(move |c| build(c.max_width, c.max_height)).into()
}

fn arriving(app: &App, index: usize, child: WidgetNode) -> WidgetNode {
    if app.motion == Motion::Still { child } else { Enter::new(index, child).into() }
}

// ---- the shell -------------------------------------------------------------------

pub(crate) fn shell(app: &Rc<App>) -> WidgetNode {
    part("CheyiShell", app, |app, ctx| {
        let metrics = ctx.inherit_or(ViewMetrics::default());
        let safe = metrics.safe_area;
        let base = Container::new()
            .color(GROUND)
            .padding(EdgeInsets::only(safe.left, safe.top + 4.0, safe.right, metrics.view_insets.bottom.max(safe.bottom) + 10.0))
            .child(home(app));
        let mut layers = vec![base.into()];
        if let Some(over) = app.over.get() {
            layers.push(above(app, &over, &metrics));
        }
        Stack::new().fit(StackFit::Expand).children(layers).into()
    })
}

fn above(app: &Rc<App>, over: &Over, metrics: &ViewMetrics) -> WidgetNode {
    let gone = app.clone();
    let (bottom, top) = (metrics.safe_area.bottom.max(metrics.view_insets.bottom), metrics.safe_area.top);
    let (toward, key, child) = match over {
        Over::Settings => (Toward::Right, "settings", settings(app, top, bottom)),
        Over::Item(id) => (Toward::Down, "item", sheet(app, bottom, item(app, id))),
        Over::All => (Toward::Down, "all", sheet(app, bottom, all(app))),
        Over::Wish(id) => (Toward::Down, "wish", sheet(app, bottom, wish(app, id))),
        Over::Ask(question) => (Toward::Down, "ask", sheet(app, bottom, asking(app, question))),
    };
    Positioned::fill()
        .key(key)
        .child(Swipe::new(toward, child).scrim(Color::rgba(40, 20, 82, 120)).closing(app.closing.get()).on_dismiss(move || gone.closed()))
        .into()
}

/// A sheet up from the bottom, as tall as what is in it and no taller than
/// there is room for. The dark above it closes it.
fn sheet(app: &Rc<App>, bottom: f32, child: WidgetNode) -> WidgetNode {
    let (away, scroll) = (app.clone(), app.scrolls[4].clone());
    sized(move |w, h| {
        let away = away.clone();
        let handle = Container::new().alignment(Alignment::CENTER).height(22.0).child(Container::new().width(44.0).height(5.0).radius(3.0).color(EDGE));
        let card = Container::new()
            .width(w.min(560.0))
            .decoration(BoxDecoration::new().color(PANEL).radius(28.0))
            .margin(EdgeInsets::only(8.0, 0.0, 8.0, bottom + 8.0))
            .padding(EdgeInsets::only(20.0, 6.0, 20.0, 18.0))
            .child(col(6.0, vec![handle.into(), child.clone()]));
        // Short phones, long sheets: it scrolls rather than spills.
        let raised: WidgetNode = if h < 620.0 { SizedBox::height(h * 0.94).child(flow::scrolling(&scroll, card)).into() } else { card.into() };
        Stack::new()
            .fit(StackFit::Expand)
            .children(vec![
                Positioned::fill().child(GestureDetector::new().on_tap(move |_| away.close()).child(Container::new().color(CLEAR))).into(),
                Align::new(Alignment::BOTTOM_CENTER).child(raised).into(),
            ])
            .into()
    })
}

/// What the hand is saying, and what it offers. `quiet` is what is there when
/// it is saying nothing.
fn speech(app: &Rc<App>, reply: Option<brain::Reply>, quiet: (String, String), size: f32) -> WidgetNode {
    let (title, body) = reply.as_ref().map_or(quiet, |r| (r.title.clone(), r.body.clone()));
    let offers = reply.map(|r| r.offers).unwrap_or_default();
    let mut parts = vec![big(title.clone(), size, INK)];
    if !body.is_empty() {
        parts.push(say(body, 17.0, MUTED));
    }
    if !offers.is_empty() {
        let pills = offers.into_iter().enumerate().map(|(i, offer)| {
            let label = match &offer {
                Offer::Wish(_) => "Choose a wish".to_owned(),
                Offer::Dial(n) if n == brain::TELE_MANAS => "Call Tele MANAS, 14416".into(),
                Offer::Dial(n) if n == comfort::WOMEN => "Call the women's helpline, 181".into(),
                Offer::Dial(n) => format!("Call {n}"),
                Offer::AskFurther(_) => "See what would be sent".into(),
                Offer::UsualEars => "Use my phone's usual service".into(),
            };
            let app = app.clone();
            pill(&label, i == 0, move || app.take(&offer))
        });
        parts.push(Container::new().padding(EdgeInsets::only(0.0, 8.0, 0.0, 0.0)).child(Wrap::new().spacing(8.0).run_spacing(8.0).children(pills)).into());
    }
    let words = Flex::column().spacing(2.0).main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Start).children(parts);
    if app.motion == Motion::Still { words.into() } else { Enter::new(0, words).rise(10.0).key(title).into() }
}

/// The hand itself, as large as the room allows, leaning with the phone.
/// Fingers that stand for something wear its number. Touching it is talking.
fn big_hand(app: &Rc<App>) -> WidgetNode {
    let app = app.clone();
    sized(move |w, h| {
        let side = w.min(h).min(460.0).floor();
        if side < 60.0 {
            return nothing();
        }
        let picture = part("Hand", &app, move |app, ctx| {
            let drawn_for = side;
            let side = app.steady.borrow().make_room(side, h / 2.0).0;
            let (mirror, skin) = app.vault(|v| (v.settings().left_handed, v.settings().skin()));
            // The phone's tilt turns the hand itself: it is a thing in a
            // place, and one can look round it.
            let pose = app.pose.get().leaned(app.steady.borrow().lean.get()).leaned(app.sway.get());
            let sharp = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio.max(1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let drawn = app.studio.borrow().draw(pose, (drawn_for * sharp) as usize, mirror, skin);
            let mut layers: Vec<WidgetNode> = Vec::new();
            if let Some(image) = drawn {
                layers.push(Image::new(image).width(side).height(side).into());
            }
            if app.ear.get() == Ear::Quiet && !app.venting.get() && app.says.get().is_none() && app.cheer.get().is_none() {
                let n = app.today().len().min(5);
                let round = (side * 0.062).clamp(17.0, 26.0);
                for (slot, f) in hand::ORDER.iter().enumerate().take(n) {
                    if pose.fold(*f) < 0.3 {
                        let at = pose.tip(*f, side, mirror);
                        layers.push(
                            Positioned::new()
                                .left(at.dx - round / 2.0)
                                .top(at.dy - round / 2.0)
                                .child(
                                    Container::new()
                                        .size(round, round)
                                        .alignment(Alignment::CENTER)
                                        .decoration(BoxDecoration::new().color(ALTA).radius(round / 2.0).border(Border::new(WHITE, 1.5)))
                                        .child(big((slot + 1).to_string(), round * 0.62, WHITE)),
                                )
                                .into(),
                        );
                    }
                }
            }
            SizedBox::from_size(Size::new(side, side)).child(Stack::new().children(layers)).into()
        });
        // Drawn for the room there is, and shown on its way there: words that
        // come and go beside it do not make it jump.
        part("Place", &app, move |app, _| {
            let (now, middle) = app.steady.borrow().make_room(side, h / 2.0);
            let (to, hold) = (app.clone(), app.clone());
            let picture = SizedBox::from_size(Size::new(now, now)).child(picture.clone());
            let hand = Press::new(picture).depth(0.03).dim(0.0).label("talk to cheyi").on_tap(move || to.touched()).on_long_press(move || hold.play(Gesture::Hold));
            let hand = played(app, now, hand);
            Stack::new()
                .fit(StackFit::Expand)
                .children(vec![
                    Positioned::fill().child(halo(app, w, now, middle)).into(),
                    Positioned::new().left((w - now) / 2.0).top(middle - now / 2.0).child(hand).into(),
                ])
                .into()
        })
    })
}

/// The hand turns after a finger drawn across it, and answers what that was:
/// up for a high five, down for a bump, across for a wave.
fn played(app: &Rc<App>, side: f32, hand: impl Into<WidgetNode>) -> WidgetNode {
    let from = Rc::new(std::cell::Cell::new(Offset::ZERO));
    let (start, moved, ended) = (from.clone(), from.clone(), from);
    let (turn, end) = (app.clone(), app.clone());
    GestureDetector::new()
        .on_drag_start(move |d| start.set(d.position))
        .on_drag_update(move |d| {
            let by = d.position - moved.get();
            turn.steady.borrow().push(Some(((by.dx / side * 1.6).clamp(-1.0, 1.0), (by.dy / side * 1.6).clamp(-1.0, 1.0))));
            // Something has to be drawn for it to be seen to turn.
            turn.pose.update(|_| ());
        })
        .on_drag_end(move |d| {
            let by = d.position - ended.get();
            end.steady.borrow().push(None);
            let far = side * 0.16;
            if by.dy < -far && by.dy.abs() > by.dx.abs() {
                end.play(Gesture::HighFive);
            } else if by.dy > far && by.dy > by.dx.abs() {
                end.play(Gesture::Bump);
            } else if by.dx.abs() > far {
                end.play(Gesture::Wave);
            }
        })
        .child(hand)
        .into()
}

/// Light behind the hand, as strong as the voice it is hearing.
fn halo(app: &Rc<App>, w: f32, side: f32, middle: f32) -> WidgetNode {
    part("Halo", app, move |app, _| {
        let glow = app.steady.borrow().glow.get();
        if glow < 0.004 {
            return nothing();
        }
        let rings = [(0.98, 0.10, 34.0), (0.80, 0.08, 40.0), (0.62, 0.06, 46.0)].map(|(size, grow, ink)| -> WidgetNode {
            let across = side.min(w * 0.9) * (size + grow * glow);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ink = (ink * (glow * 3.0).min(1.0) * (0.55 + 0.45 * glow)) as u8;
            Positioned::new()
                .left((w - across) / 2.0)
                .top(middle - across / 2.0)
                .child(Container::new().size(across, across).radius(across / 2.0).color(VIOLET.with_alpha(ink)))
                .into()
        });
        Stack::new().children(rings.to_vec()).into()
    })
}

fn head(app: &Rc<App>) -> WidgetNode {
    let to = app.clone();
    let day = when::date(app.now().day).format("%A, %-d %B").to_string();
    row(8.0, vec![
        grow(firm(day, 15.0, MUTED)),
        Press::new(Container::new().size(TOUCH, TOUCH).alignment(Alignment::CENTER).child(sliders()))
            .label("settings")
            .on_tap(move || to.open(Over::Settings))
            .into(),
    ])
}

/// Three sliders: settings.
fn sliders() -> WidgetNode {
    let line = |at: f32| -> WidgetNode {
        SizedBox::from_size(Size::new(22.0, 6.0))
            .child(Stack::new().children(vec![
                Positioned::new().left(0.0).top(2.0).child(Container::new().size(22.0, 2.0).radius(1.0).color(MUTED)).into(),
                Positioned::new().left(at).top(0.0).child(Container::new().size(6.0, 6.0).radius(3.0).color(INK)).into(),
            ]))
            .into()
    };
    Flex::column().main_axis_size(MainAxisSize::Min).spacing(2.0).children(vec![line(13.0), line(4.0), line(10.0)]).into()
}

// ---- today -----------------------------------------------------------------------

fn home(app: &Rc<App>) -> WidgetNode {
    let app = app.clone();
    sized(move |w, h| part("Home", &app, move |app, _| home_in(app, w, h)))
}

const NUMBERS: [&str; 6] = ["Nothing", "One thing", "Two things", "Three things", "Four things", "Five things"];

#[allow(clippy::too_many_lines)]
fn home_in(app: &Rc<App>, w: f32, h: f32) -> WidgetNode {
    let now = app.now();
    let open = app.today();
    let done = app.vault(|v| v.done_on(now.day));
    let births: Vec<String> = app.vault(|v| v.birthdays(now.day).into_iter().filter(|b| b.2 == 0).map(|b| b.1.name).collect());
    let (ear, venting, says) = (app.ear.get(), app.venting.get(), app.says.get());
    let heard = app.heard.get();
    let quiet = if ear == Ear::Listening {
        ("I'm listening.".to_owned(), String::new())
    } else {
        let title = match (open.len(), done) {
            (0, 0) => "Nothing on today.".to_owned(),
            (0, _) => "All done. Bump?".to_owned(),
            (n, _) => format!("{}.", NUMBERS.get(n).map_or_else(|| count(n, "thing"), |s| (*s).to_owned())),
        };
        let body = match (open.first(), births.first()) {
            (_, Some(name)) => format!("It's {name}'s birthday. Say “wish {name}”."),
            (Some((_, t)), None) => {
                let due = brain::due(t, now.day);
                if due.is_empty() { format!("First: {}.", t.what) } else { format!("First: {}, {due}.", t.what) }
            }
            (None, None) if app.voice.get() => "Touch my hand and talk to me.".to_owned(),
            (None, None) => "Tell me something to do, or how you are.".to_owned(),
        };
        // Hi and Bye are said by the hand; this is only their caption.
        app.cheer.get().map_or((title, body), |word| (word.to_owned(), String::new()))
    };
    // Somebody in danger gets the words, and nothing competing with them.
    let grave = says.as_ref().is_some_and(|r| r.offers.iter().any(|o| matches!(o, Offer::Dial(n) if n == brain::TELE_MANAS || n == brain::EMERGENCY)));
    let sideways = w > h && w >= 560.0;
    let size = if h >= 640.0 { 32.0 } else { 25.0 };
    let pad = |child: WidgetNode| -> WidgetNode { Container::new().padding(EdgeInsets::symmetric(20.0, 0.0)).child(child).into() };

    let mut said: Vec<WidgetNode> = Vec::new();
    let lines: u8 = if h >= 640.0 { 3 } else { 1 };
    let quote = (!heard.is_empty() && !grave)
        .then(|| Text::new(format!("“{heard}”")).style(TextStyle::new(16.0).color(ROSE)).max_lines(lines.into()).overflow(TextOverflow::Ellipsis));
    if ear == Ear::Listening {
        // Room for all of it from the start, so nothing moves as it fills.
        said.push(SizedBox::height(f32::from(lines) * 26.0).child(Align::new(Alignment::BOTTOM_LEFT).child(quote.map_or_else(nothing, Into::into))).into());
    } else if let Some(quote) = quote {
        said.push(quote.into());
    }
    // While it listens, what it hears is the thing to look at.
    let (reply, quiet) = if ear == Ear::Listening { (None, quiet) } else { (says, quiet) };
    said.push(speech(app, reply, quiet, size));
    let words = col(4.0, said);

    let list = |app: &Rc<App>| -> WidgetNode {
        let rows = open.iter().enumerate().map(|(i, (id, t))| arriving(app, i, item_row(app, i, id, t, now.day)).keyed(id)).collect();
        flow::scrolling(&app.scrolls[0], pad(col(8.0, rows)))
    };
    let listed = !open.is_empty() && !grave && !venting && ear != Ear::Listening;
    let mut foot: Vec<WidgetNode> = Vec::new();
    if venting && !grave {
        // Said aloud works too; this is for somebody who cannot find a voice.
        let (breathe, go) = (app.clone(), app.clone());
        foot.push(pad(row(8.0, vec![
            grow(wide_pill("Breathe with me", false, move || breathe.say("breathe with me"))),
            grow(wide_pill("Let it go", false, move || go.say("let it go"))),
        ])));
    }
    if !app.voice.get() {
        foot.push(pad(composer(app)));
        if app.outside.get() && h >= 600.0 {
            let to = app.clone();
            foot.push(Center::new().child(link("Talk instead of typing", VIOLET, move || to.open(Over::Settings))).into());
        }
    } else if h >= 600.0 && !venting && !grave {
        // Touching the hand does this too, and nobody has to know that.
        let to = app.clone();
        let label = match ear {
            Ear::Quiet => "Talk to me",
            Ear::Listening => "That's all",
            Ear::Speaking => "Stop, and listen",
        };
        foot.push(pad(wide_pill(label, ear == Ear::Quiet, move || to.touched())));
    }

    if sideways {
        let mut right = vec![pad(head(app)), if listed { pad(words) } else { grow(flow::scrolling(&app.scrolls[2], pad(words))) }];
        if listed {
            right.push(grow(list(app)));
        }
        right.extend(foot);
        return Flex::row()
            .cross_axis_alignment(CrossAxisAlignment::Stretch)
            .children(vec![grow(with_leaving(app, big_hand(app))), grow(Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(6.0).children(right))])
            .into();
    }
    let mut parts = vec![pad(head(app))];
    if h < 360.0 {
        // A keyboard is up: the words, and where they are typed.
        parts.push(grow(flow::scrolling(&app.scrolls[2], pad(words))));
    } else if grave {
        parts.push(SizedBox::height((h * 0.22).round()).child(big_hand(app)).into());
        parts.push(grow(flow::scrolling(&app.scrolls[2], pad(words))));
    } else {
        parts.push(grow(with_leaving(app, big_hand(app))));
        parts.push(pad(words));
        #[allow(clippy::cast_precision_loss)]
        let wanted = open.len() as f32 * 72.0 - 8.0;
        if listed && h >= 600.0 {
            parts.push(SizedBox::height(wanted.min((h * 0.28).max(136.0))).child(list(app)).into());
        } else if listed {
            let to = app.clone();
            parts.push(Center::new().child(link(&if open.len() == 1 { "See it".into() } else { format!("See all {}", open.len()) }, VIOLET, move || to.open(Over::All))).into());
        }
    }
    parts.extend(foot);
    Flex::column().cross_axis_alignment(CrossAxisAlignment::Stretch).spacing(10.0).children(parts).into()
}

/// The hand, and room above it for words on their way out of it.
fn with_leaving(app: &Rc<App>, hand: WidgetNode) -> WidgetNode {
    let app = app.clone();
    sized(move |w, h| Stack::new().fit(StackFit::Expand).children(vec![hand.clone(), Positioned::fill().child(leaving(&app, Offset::new(w * 0.5, h * 0.55), w)).into()]).into())
}

trait Keyed {
    fn keyed(self, key: &str) -> WidgetNode;
}
impl Keyed for WidgetNode {
    fn keyed(self, key: &str) -> WidgetNode {
        SizedBox::new().key(key.to_owned()).child(self).into()
    }
}

/// One thing to do. Pull it right and it is done, left and it is tomorrow's;
/// the ring does the first, and pressing opens it for the rest.
fn item_row(app: &Rc<App>, slot: usize, id: &str, todo: &Todo, today: i64) -> WidgetNode {
    const FAR: f32 = 88.0;
    let late = todo.day < today;
    let due = brain::due(todo, today);
    let (tick, opened) = ((app.clone(), id.to_owned()), (app.clone(), id.to_owned()));
    let ring = Press::new(
        Container::new().size(TOUCH, TOUCH).alignment(Alignment::CENTER).child(
            Container::new()
                .size(30.0, 30.0)
                .alignment(Alignment::CENTER)
                .decoration(BoxDecoration::new().color(if slot < 5 { ALTA } else { PANEL }).radius(15.0).border(Border::new(if slot < 5 { ALTA } else { MUTED }, 1.5)))
                .child(big(if slot < 5 { (slot + 1).to_string() } else { String::new() }, 15.0, WHITE)),
        ),
    )
    .label(format!("finish {}", todo.what))
    .on_tap(move || tick.0.finish(&tick.1));
    let mut words = vec![Text::new(todo.what.clone()).style(TextStyle::new(17.0).weight(FontWeight::Medium).color(INK)).max_lines(1).overflow(TextOverflow::Ellipsis).into()];
    if !due.is_empty() {
        words.push(say(due, 14.0, if late { ROSE } else { MUTED }));
    }
    let face = Container::new()
        .height(64.0)
        .decoration(BoxDecoration::new().color(PANEL).radius(20.0))
        .padding(EdgeInsets::only(8.0, 0.0, 16.0, 0.0))
        .child(row(8.0, vec![
            ring.into(),
            grow(
                Press::new(Container::new().color(CLEAR).height(64.0).alignment(Alignment::CENTER_LEFT).child(
                    Flex::column().main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Start).children(words),
                ))
                .depth(0.0)
                .label(format!("open {}", todo.what))
                .on_tap(move || opened.0.open(Over::Item(opened.1.clone()))),
            ),
        ]));
    let face: WidgetNode = face.into();
    let id = id.to_owned();
    part("Row", app, move |app, _| {
        let pulled = app.pull.get();
        let dx = if pulled.0 == id { pulled.1 } else { 0.0 };
        let held = pulled.0 == id;
        let (from, by, end) = ((app.clone(), id.clone()), app.clone(), (app.clone(), id.clone()));
        let face = face.clone();
        let behind = |label: &str, right: bool, color: Color| -> WidgetNode {
            Positioned::fill()
                .child(Container::new().padding(EdgeInsets::symmetric(22.0, 0.0)).alignment(if right { Alignment::CENTER_RIGHT } else { Alignment::CENTER_LEFT }).child(firm(label, 16.0, color)))
                .into()
        };
        let sure = dx.abs() >= FAR;
        let under = if dx > 1.0 {
            behind("Done", false, if sure { VIOLET } else { MUTED })
        } else if dx < -1.0 {
            behind("Tomorrow", true, if sure { VIOLET } else { MUTED })
        } else {
            nothing()
        };
        // Under a finger it is where the finger is; the spring keeps up
        // behind, and takes over from there when it is let go.
        let sliding = Sprung::new(dx).feel(Feel::Snappy).build(move |v| Transformed::translate(Offset::new(if held { dx } else { v }, 0.0)).child(face.clone()).into());
        GestureDetector::new()
            .drag_axis(Axis::Horizontal)
            .on_drag_start(move |_| from.0.pull.set((from.1.clone(), 0.0)))
            .on_drag_update(move |d| {
                by.pull.update(|p| {
                    let was = p.1.abs() >= FAR;
                    p.1 += d.delta.dx;
                    if (p.1.abs() >= FAR) != was {
                        vieww_ui_kit::sense::buzz(vieww::foundation::mobile::HapticPattern::Selection);
                    }
                });
            })
            .on_drag_end(move |d| {
                let (app, id) = &end;
                let at = app.pull.peek().1 + d.velocity.dx * 0.08;
                app.pull.set((String::new(), 0.0));
                if at >= FAR {
                    app.finish(id);
                } else if at <= -FAR {
                    app.tomorrow(id);
                }
            })
            .child(Stack::new().children(vec![under, sliding.into()]))
            .into()
    })
}

/// Where it is said on a phone that cannot hear by itself.
fn composer(app: &Rc<App>) -> WidgetNode {
    part("Composer", app, |app, _| {
        let draft = app.draft.get();
        let empty = draft.text.trim().is_empty();
        let (typed, entered, sent) = (app.clone(), app.clone(), app.clone());
        let field = TextField::new(draft)
            .single_line()
            .placeholder("Tell me anything")
            .placeholder_color(MUTED)
            .size(17.0)
            .color(INK)
            .cursor(VIOLET, 2.0)
            .semantics_label("tell cheyi something")
            .on_changed(Rc::new(move |v: TextEditingValue| typed.draft.set(v)))
            .on_submit(Rc::new(move |v: String| entered.say(&v)));
        let button = Press::new(
            Container::new()
                .height(46.0)
                .alignment(Alignment::CENTER)
                .padding(EdgeInsets::symmetric(18.0, 0.0))
                .decoration(BoxDecoration::new().color(if empty { EDGE } else { VIOLET }).radius(23.0))
                .child(firm("Say", 15.0, if empty { INK } else { WHITE })),
        )
        .label("say it")
        .on_tap(move || sent.say(&sent.draft.peek().text));
        Container::new()
            .height(58.0)
            .decoration(BoxDecoration::new().color(PANEL).radius(29.0).border(Border::new(EDGE, 1.0)))
            .padding(EdgeInsets::only(20.0, 5.0, 6.0, 5.0))
            .child(row(8.0, vec![grow(field), button.into()]))
            .into()
    })
}

fn all(app: &Rc<App>) -> WidgetNode {
    part("All", app, |app, _| {
        let today = app.now().day;
        let mut parts = vec![big("Today", 26.0, INK)];
        let open = app.today();
        if open.is_empty() {
            parts.push(say("All done.", 17.0, MUTED));
        }
        parts.extend(open.iter().enumerate().map(|(i, (id, t))| item_row(app, i, id, t, today).keyed(id)));
        col(4.0, parts)
    })
}

fn item(app: &Rc<App>, id: &str) -> WidgetNode {
    let id = id.to_owned();
    part("Item", app, move |app, _| {
        let now = app.now();
        let Some(todo) = app.vault(|v| v.todo(&id).cloned()) else { return say("It's gone.", 17.0, MUTED) };
        let act = |label: &str, loud: bool, f: fn(&App, &str)| {
            let (app, id) = (app.clone(), id.clone());
            wide_pill(label, loud, move || {
                f(&app, &id);
                app.close();
            })
        };
        let due = brain::due(&todo, now.day);
        let mut parts = vec![big(todo.what.clone(), 26.0, INK)];
        parts.push(say(if due.is_empty() { "Today, any time".into() } else { due }, 17.0, MUTED));
        parts.push(gap(10.0));
        parts.push(act("Done", true, App::finish));
        if todo.day <= now.day {
            parts.push(act("Tomorrow", false, App::tomorrow));
        }
        parts.push(act(if todo.repeat == Repeat::Never { "Forget it" } else { "Stop repeating it" }, false, |app, id| {
            app.change(|v, now| v.forget(id, now));
        }));
        parts.push(gap(2.0));
        parts.push(say(format!("Or say “move {} to Friday at 6”.", todo.what), 14.0, MUTED));
        col(8.0, parts)
    })
}

// ---- wishes ----------------------------------------------------------------

/// Three wishes, side by side: swipe between them, send the one showing.
fn wish(app: &Rc<App>, id: &str) -> WidgetNode {
    let id = id.to_owned();
    part("Wish", app, move |app, _| {
        let found = app.vault(|v| v.people().find(|(i, _)| *i == id).map(|(_, p)| p.clone()));
        let Some(p) = found else { return say("I don't know them any more.", 17.0, MUTED) };
        let year = {
            use chrono::Datelike;
            when::date(app.now().day).year()
        };
        let words = brain::wishes(&p.name, year);
        let at = app.wish.get().min(2);
        let (turned, sent, shown) = (app.clone(), app.clone(), words.clone());
        let pages = Pager::new(3, at, move |i| {
            Container::new()
                .margin(EdgeInsets::symmetric(3.0, 0.0))
                .padding(EdgeInsets::all(20.0))
                .alignment(Alignment::CENTER_LEFT)
                .decoration(BoxDecoration::new().color(GROUND).radius(22.0))
                .child(big(shown[i].clone(), 21.0, INK))
                .into()
        })
        .on_page(move |i| turned.wish.set(i));
        let dots = (0..3).map(|i| Container::new().size(if i == at { 22.0 } else { 8.0 }, 8.0).radius(4.0).color(if i == at { VIOLET } else { EDGE }).into());
        let chosen = words[at].clone();
        col(12.0, vec![
            big(format!("For {}", p.name), 26.0, INK),
            SizedBox::height(168.0).child(Clip::rect().child(pages)).into(),
            Center::new().child(Flex::row().main_axis_size(MainAxisSize::Min).spacing(6.0).children(dots.collect::<Vec<_>>())).into(),
            wide_pill("Send it myself", true, move || sent.send_wish(&chosen)),
            say("Opens your messaging app with the words in it. Nothing goes until you press send there.", 14.0, MUTED),
        ])
    })
}

// ---- letting go ------------------------------------------------------------

/// The words on their way out of the opened hand: up, apart, and faint.
fn leaving(app: &Rc<App>, from: Offset, w: f32) -> WidgetNode {
    part("Leaving", app, move |app, _| {
        let t = app.flight.get();
        let words = app.flown.get();
        if words.is_empty() {
            return nothing();
        }
        let out = 1.0 - (1.0 - t).powi(2);
        let each = words.into_iter().enumerate().map(|(i, word)| {
            // The golden angle: no two leave the same way, and none at random.
            #[allow(clippy::cast_precision_loss)]
            let n = i as f32;
            let angle = -std::f32::consts::FRAC_PI_2 + ((n * 2.399_963).sin() * 1.25);
            let far = w * (0.45 + 0.4 * (n * 1.7).cos().abs());
            let at = Offset::new(from.dx + angle.cos() * far * out - 24.0, from.dy + angle.sin() * far * out * 1.15 - 12.0);
            Positioned::new().left(at.dx).top(at.dy).child(big(word, 19.0, INK.with_alpha(fade(t)))).into()
        });
        Stack::new().children(each.collect::<Vec<_>>()).into()
    })
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn fade(t: f32) -> u8 {
    ((1.0 - t).clamp(0.0, 1.0) * 255.0) as u8
}

// ---- asking further --------------------------------------------------------------------

/// Exactly what would leave the phone, before it does.
fn asking(app: &Rc<App>, question: &Masked) -> WidgetNode {
    let (send, dont) = (app.clone(), app.clone());
    let (to, model) = app.vault(|v| (v.settings().ask_url.clone(), v.settings().ask_model.clone()));
    let bytes = cloud::letter(&model, question).to_string().len();
    let host = to.trim_start_matches("https://").split('/').next().unwrap_or_default().to_owned();
    let hidden = match question.hidden() {
        0 => "I found nothing to hide in it.".to_owned(),
        n => format!("I hid {}.", count(n, "detail")),
    };
    let ready = !host.is_empty();
    col(10.0, vec![
        big("This is what leaves", 26.0, INK),
        slab(GROUND, EDGE, 18.0, EdgeInsets::all(16.0), firm(question.text.clone(), 18.0, VIOLET)),
        say(
            format!("{hidden} Read it through: I can miss a name written in small letters. Whoever runs the model can read this text."),
            15.0,
            MUTED,
        ),
        wide_pill(&if ready { format!("Send {bytes} bytes to {host}") } else { "Set up a model in settings".into() }, true, move || {
            if ready {
                send.ask_further();
            } else {
                send.open(Over::Settings);
            }
        }),
        wide_pill("Don't send", false, move || dont.close()),
    ])
}

// ---- settings ----------------------------------------------------------------------------

fn settings(app: &Rc<App>, top: f32, bottom: f32) -> WidgetNode {
    part("Settings", app, move |app, ctx| {
        let width = ctx.inherit_or(ViewMetrics::default()).size.width;
        // A column that can be read, on a tablet as well.
        let side = ((width - 580.0) / 2.0).max(20.0);
        let s = app.vault(|v| v.settings().clone());
        let news = app.news.get();
        let busy = app.busy.get();
        let section = |name: &str| -> WidgetNode { Container::new().padding(EdgeInsets::only(0.0, 22.0, 0.0, 2.0)).child(big(name, 22.0, VIOLET)).into() };
        let note = |text: &str| say(text, 15.0, MUTED);
        let on = |f: fn(&App)| {
            let app = app.clone();
            move || f(&app)
        };
        let mut parts = vec![
            row(4.0, vec![grow(big("Settings", 30.0, INK)), link("Close", VIOLET, on(App::close))]),
            section("Open from anywhere"),
            switch("Floating hand", "A small hand over your other apps. Tap it and I'm here, even when closed.", s.floating, on(App::float)),
            wide_pill("Make me the phone's assistant", false, on(|app| {
                if app.phone.ask("assistant", "").is_none() {
                    app.news.set("That needs the Android app.".into());
                }
            })),
            note("Then the assistant gesture, or holding Home, opens me. This one uses no battery."),
            note("How: swipe in from a bottom corner of the screen, or hold Home if your phone has buttons. On many phones holding the power button can do it too; that is in the phone's own settings, under gestures or side button. There is no “hey Cheyi”: that needs the microphone on all day."),
            section("Talking"),
            note(if app.voice.get() && !s.usual_ears {
                "Touch the hand, or press Talk to me, and speak. When you stop, I answer aloud. Your voice is turned into words on this phone, and stays on it."
            } else if app.voice.get() {
                "Touch the hand, or press Talk to me, and speak. When you stop, I answer aloud. Your phone's usual speech service is listening: it may send your voice to the company that makes it."
            } else {
                "This phone has no speech recognition of its own that I can use, so you can type to me."
            }),
        ];
        if app.outside.get() {
            parts.push(switch("Use the phone's usual speech service", "Often Google's. It may send your voice to its servers, so it's off until you say so.", s.usual_ears, on(|app| {
                let now = app.vault(|v| v.settings().usual_ears);
                app.usual_ears(!now);
            })));
        }
        parts.extend([
            section("The hand"),
            looks(app, &s),
            switch("Left hand", "Thumb on the other side.", s.left_handed, on(|app| {
                app.change(|v, _| v.set(|s| s.left_handed = !s.left_handed));
            })),
            switch("Say what it's about on the lock screen", "Off: a reminder only says there is one.", s.words_on_lock, on(|app| {
                app.change(|v, _| v.set(|s| s.words_on_lock = !s.words_on_lock));
            })),
            section("What I can do"),
            note("Press one to see it. Say its name, or type it from your keyboard, and I'll do it too."),
            keys(app),
            note("On the hand itself: swipe up for a high five, down for a bump, across for a wave. Hold it, and it holds you. Shake the phone for rock, paper, scissors."),
            section("People"),
            note("Or just tell me: “Amma's birthday is 4 March”."),
            wide_pill(if busy { "Reading…" } else { "Add from my contacts" }, false, on(App::contacts)),
            section("Backup"),
        ]);
        // Off, and one line, until somebody wants it: whose cluster and which
        // key are for whoever sets it up, and nobody else.
        let kept = !s.qdrant_url.is_empty() && !s.qdrant_key.is_empty();
        if kept {
            parts.push(note("On. Locked on this phone before it goes, so whoever stores it cannot read it."));
            parts.push(wide_pill(if busy { "Working…" } else { "Back up now" }, true, on(App::sync)));
        } else {
            parts.push(note("Off. Everything is on this phone and nowhere else."));
        }
        if !news.is_empty() {
            parts.push(firm(news, 15.0, INK));
        }
        if app.backup.get() {
            parts.push(note("Your own Qdrant cluster keeps the locked copy. Its address and key are on its page at Qdrant Cloud."));
            parts.push(field("Cluster address", "https://….cloud.qdrant.io:6333", &app.fields.qdrant_url, false));
            parts.push(field("API key", "", &app.fields.qdrant_key, true));
            if !kept {
                parts.push(wide_pill(if busy { "Working…" } else { "Turn on backup" }, true, on(App::sync)));
            }
            if app.showing_code.get() {
                let code = app.vault(|v| v.key().recovery_code());
                parts.push(slab(PANEL, EDGE, 16.0, EdgeInsets::all(14.0), firm(code, 16.0, VIOLET)));
                parts.push(note("Write it down and keep it safe. Whoever has it can read your copy, and without it nobody can, not even you."));
            } else {
                parts.push(wide_pill("Show my recovery code", false, on(|app| app.showing_code.set(true))));
            }
            parts.push(field("Code from another phone", "", &app.fields.code, true));
            parts.push(wide_pill("Use that code here", false, on(App::adopt)));
        } else {
            parts.push(wide_pill(if kept { "Backup settings" } else { "Set up backup" }, false, on(|app| app.backup.set(true))));
        }
        parts.extend([
            section("Asking a language model"),
            note("For what I can't answer. A model has to read a question to answer it, so this can't be sealed: I hide names and numbers, show you the exact text, and send it only if you say so. What you tell me when you're upset is never sent, or saved."),
            switch("Offer to ask", "Off: I just say I don't know.", s.ask_on, on(|app| {
                app.change(|v, _| v.set(|s| s.ask_on = !s.ask_on));
            })),
        ]);
        if s.ask_on {
            parts.extend([
                field("Service address", "https://…/v1", &app.fields.ask_url, false),
                field("API key", "", &app.fields.ask_key, true),
                field("Model", "", &app.fields.ask_model, false),
            ]);
        }
        parts.push(section("What has left this phone"));
        let (total, ledger) = app.vault(|v| (v.total_sent(), v.ledger().iter().rev().take(12).cloned().collect::<Vec<_>>()));
        if total == 0 && ledger.is_empty() {
            parts.push(big("Nothing. 0 bytes.", 26.0, INK));
        } else {
            parts.push(big(format!("{} in all", bytes(total)), 26.0, INK));
            for sent in ledger {
                parts.push(row(10.0, vec![
                    grow(Flex::column().main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Start).children(vec![
                        firm(sent.what, 15.0, INK),
                        Text::new(if sent.to.contains("qdrant") { "Your backup".to_owned() } else { sent.to }).style(TextStyle::new(13.0).color(MUTED)).max_lines(1).overflow(TextOverflow::Ellipsis).into(),
                    ])),
                    say(bytes(sent.bytes as u64), 15.0, MUTED),
                ]));
            }
        }
        parts.push(section("Start again"));
        if app.erasing.get() {
            parts.push(note("Everything on this phone goes, and its key with it. Without your recovery code, a sealed copy can never be opened again."));
            parts.push(wide_pill("Yes, erase everything", true, on(App::erase)));
            parts.push(wide_pill("Keep it", false, on(|app| app.erasing.set(false))));
        } else {
            parts.push(wide_pill("Erase everything here", false, on(|app| app.erasing.set(true))));
        }
        parts.push(gap(24.0));
        Container::new()
            .color(GROUND)
            .padding(EdgeInsets::only(0.0, top + 8.0, 0.0, bottom))
            .child(flow::scrolling(
                &app.scrolls[3],
                Container::new().padding(EdgeInsets::symmetric(side, 0.0)).child(col(10.0, parts)),
            ))
            .into()
    })
}

/// A hand to choose, or a dot of its colour until it has been drawn.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn small_hand(app: &Rc<App>, gesture: Gesture, skin: Skin, mirror: bool, sharp: f32) -> WidgetNode {
    const SIDE: f32 = 52.0;
    let shown = app.small_hand((gesture, skin, mirror, (SIDE * sharp) as usize)).map_or_else(
        || {
            let [r, g, b] = skin.tone.map(|c| ((c * 1.25).min(1.0).powf(1.0 / 2.2) * 255.0) as u8);
            Container::new().size(30.0, 30.0).radius(15.0).color(Color::rgba(r, g, b, 150)).into()
        },
        |image| -> WidgetNode { Image::new(image).width(SIDE).height(SIDE).into() },
    );
    SizedBox::from_size(Size::new(SIDE, SIDE)).child(Center::new().child(shown)).into()
}

/// What the hand can do, as the hands on a keyboard: press one to see it.
fn keys(app: &Rc<App>) -> WidgetNode {
    let app = app.clone();
    sized(move |w, _| {
        let across = ((w / 78.0).floor() as usize).clamp(3, 8);
        part("Keys", &app, move |app, ctx| {
            let sharp = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio.max(1.0);
            let s = app.vault(|v| v.settings().clone());
            let key = |(_, gesture, name): &(char, Gesture, &'static str)| -> WidgetNode {
                let (to, gesture, name) = (app.clone(), *gesture, *name);
                let face = Flex::column()
                    .main_axis_size(MainAxisSize::Min)
                    .cross_axis_alignment(CrossAxisAlignment::Center)
                    .children(vec![small_hand(app, gesture, s.skin(), s.left_handed, sharp), Text::new(name).style(TextStyle::new(13.0).color(INK)).max_lines(1).into()]);
                grow(
                    Press::new(Container::new().height(84.0).alignment(Alignment::CENTER).decoration(BoxDecoration::new().color(PANEL).radius(18.0)).child(face))
                        .label(format!("show {name}"))
                        .on_tap(move || to.try_out(gesture, name)),
                )
            };
            let rows = crate::hand::KEYS.chunks(across).map(|some| {
                let mut some: Vec<WidgetNode> = some.iter().map(key).collect();
                some.resize_with(across, || grow(nothing()));
                row(6.0, some)
            });
            col(6.0, rows.collect())
        })
    })
}

/// Whose hand it is, and how it looks.
fn looks(app: &Rc<App>, s: &crate::vault::Settings) -> WidgetNode {
    let choice = |name: &str, build: Build| -> WidgetNode {
        let to = app.clone();
        grow(wide_pill(name, s.build == build, move || {
            vieww_ui_kit::sense::buzz(vieww::foundation::mobile::HapticPattern::Selection);
            to.change(|v, _| v.set(|s| s.build = build));
        }))
    };
    let chosen = usize::from(s.tone.unwrap_or(2));
    // The same hand in every tone, side by side, as a keyboard offers them;
    // the back of it, for palms are much more alike.
    let tones = part("Tones", app, move |app, ctx| {
        let sharp = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio.max(1.0);
        let s = app.vault(|v| v.settings().clone());
        let each = TONES.iter().enumerate().map(|(i, tone)| {
            let to = app.clone();
            let on = i == chosen;
            grow(
                Press::new(
                    Container::new()
                        .height(62.0)
                        .alignment(Alignment::CENTER)
                        .decoration(BoxDecoration::new().color(if on { PANEL } else { CLEAR }).radius(18.0).border(Border::new(if on { VIOLET } else { CLEAR }, 2.5)))
                        .child(small_hand(app, Gesture::Back, Skin { tone: *tone, ..s.skin() }, s.left_handed, sharp)),
                )
                .label(format!("skin tone {} of {}{}", i + 1, TONES.len(), if on { ", chosen" } else { "" }))
                .on_tap(move || {
                    vieww_ui_kit::sense::buzz(vieww::foundation::mobile::HapticPattern::Selection);
                    to.change(|v, _| v.set(|s| s.tone = u8::try_from(i).ok()));
                }),
            )
        });
        row(4.0, each.collect())
    });
    let skin = s.skin();
    let mirror = s.left_handed;
    let mut parts = vec![
        // What it will look like, here where it is being chosen.
        SizedBox::height(190.0)
            .child(Center::new().child(part("Preview", app, move |app, ctx| {
                let sharp = ctx.inherit_or(ViewMetrics::default()).device_pixel_ratio.max(1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let drawn = app.preview.borrow().draw(Pose::of(Gesture::Open), (190.0 * sharp) as usize, mirror, skin);
                drawn.map_or_else(nothing, |image| Image::new(image).width(190.0).height(190.0).into())
            })))
            .into(),
        row(8.0, vec![choice("Female hand", Build::Woman), choice("Male hand", Build::Man)]),
        firm("Skin tone", 17.0, INK),
        tones,
    ];
    if s.build == Build::Woman {
        let to = app.clone();
        parts.push(switch("Gorintaku", "Henna on the fingertips and a moon in the palm.", !s.no_henna, move || to.change(|v, _| v.set(|s| s.no_henna = !s.no_henna))));
    }
    col(10.0, parts)
}

fn bytes(n: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let n = n as f64;
    if n < 1000.0 {
        format!("{n} bytes")
    } else if n < 1e6 {
        format!("{:.1} KB", n / 1e3)
    } else {
        format!("{:.1} MB", n / 1e6)
    }
}

fn switch(name: &str, what: &str, on: bool, flip: impl Fn() + 'static) -> WidgetNode {
    let knob = Sprung::new(if on { 1.0 } else { 0.0 }).feel(Feel::Snappy).build(move |t| {
        Container::new()
            .size(54.0, 32.0)
            .decoration(BoxDecoration::new().color(if on { VIOLET } else { EDGE }).radius(16.0))
            .child(Stack::new().children(vec![Positioned::new()
                .left(4.0 + 22.0 * t)
                .top(4.0)
                .child(Container::new().size(24.0, 24.0).radius(12.0).color(if on { WHITE } else { MUTED }))
                .into()]))
            .into()
    });
    Press::new(Container::new().color(CLEAR).padding(EdgeInsets::symmetric(0.0, 6.0)).child(row(14.0, vec![
        grow(Flex::column().main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Start).children(vec![firm(name, 17.0, INK), say(what, 14.0, MUTED)])),
        knob.into(),
    ])))
    .depth(0.0)
    .label(format!("{name}, {}", if on { "on" } else { "off" }))
    .on_tap(flip)
    .into()
}

fn field(name: &str, hint: &str, value: &vieww::element::Signal<TextEditingValue>, secret: bool) -> WidgetNode {
    let (name, hint, value) = (name.to_owned(), hint.to_owned(), value.clone());
    WidgetNode::new(Part(
        "Field",
        Rc::new(move |_| {
            let typed = value.clone();
            let input = TextField::new(value.get())
                .single_line()
                .placeholder(hint.clone())
                .placeholder_color(MUTED)
                .size(16.0)
                .color(INK)
                .cursor(VIOLET, 2.0)
                .obscure(secret)
                .semantics_label(name.clone())
                .on_changed(Rc::new(move |v: TextEditingValue| typed.set(v)));
            col(4.0, vec![firm(name.clone(), 14.0, MUTED), slab(PANEL, EDGE, 16.0, EdgeInsets::symmetric(16.0, 14.0), Clip::rect().child(input).into())])
        }),
    ))
}
