//! The welcome: two hands meet in a namaste, bow, and open onto the home
//! screen, which is there underneath all the while.
//!
//! It is on the first frame, and so cannot wait for the hand to be read in,
//! which takes as long as a splash does. Its pictures are drawn beforehand:
//! those of the hand the app comes with are part of it (`examples/welcome.rs`
//! makes them), and a hand somebody has made their own is drawn aside once,
//! for the next time, into the app's own folder.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use vieww::animation::Curve;
use vieww::element::{Runtime, Signal};
use vieww::foundation::{FontFamily, FontWeight, Image as Pixels, Offset, Size, TextStyle};
use vieww::prelude::*;
use vieww::widget::{AccessibilityOf, Animated, KeyListener};
use vieww_ui_kit::splash::arrive;

use crate::flesh::{Build, Skin};
use crate::hand::{self, Pose};
use crate::vault::Settings;
use crate::{GROUND, INK, VIOLET};

/// How many pictures, and how large.
pub const FRAMES: usize = 26;
pub const SIDE: usize = 288;
/// How long it plays, once it can be seen.
pub const DURATION: Duration = Duration::from_millis(1700);

const SHIPPED: &[u8] = include_bytes!("../assets/splash/namaste.png");

/// Every picture, one under another, as straight-alpha pixels.
type Strip = Arc<OnceLock<Vec<u8>>>;

/// All of it, for `skin`.
#[must_use]
pub fn draw(skin: &Skin, mirror: bool) -> Vec<u8> {
    #[allow(clippy::cast_precision_loss)]
    let each = (0..FRAMES).map(|i| hand::picture(Pose::meeting(i as f32 / (FRAMES - 1) as f32), SIDE, mirror, skin));
    each.flat_map(|image| image.pixels().to_vec()).collect()
}

/// Where the pictures of a hand that is not the one shipped are kept.
fn kept(dir: &Path, s: &Settings) -> Option<PathBuf> {
    let skin = s.skin();
    let shipped = skin == Settings::default().skin() && !s.left_handed;
    let name = format!("welcome3-{}{}{}{}.rgba", if skin.build == Build::Man { 'm' } else { 'f' }, s.tone.unwrap_or(2), u8::from(skin.henna), u8::from(s.left_handed));
    (!shipped).then(|| dir.join(name))
}

/// Draw the pictures of this hand for next time, if there are none. Slow, and
/// so for a thread of its own.
pub fn keep(dir: &Path, s: &Settings) {
    let path = kept(dir, s);
    if path.as_ref().is_some_and(|p| p.exists()) {
        return;
    }
    // One hand's at a time.
    for old in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if old.file_name().to_string_lossy().starts_with("welcome") {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let Some(path) = path else { return };
    let part = path.with_extension("part");
    if std::fs::write(&part, draw(&s.skin(), s.left_handed)).is_ok() {
        let _ = std::fs::rename(part, path);
    }
}

fn load(dir: &Path, s: &Settings) -> Vec<u8> {
    const SIZE: usize = SIDE * SIDE * 4 * FRAMES;
    kept(dir, s)
        .and_then(|path| std::fs::read(path).ok())
        .filter(|strip| strip.len() == SIZE)
        .or_else(|| vieww_image::codec::decode(SHIPPED).ok().map(|d| d.rgba).filter(|strip| strip.len() == SIZE))
        .unwrap_or_default()
}

/// Over whatever root is set, after the system's own launch screen has gone.
pub fn around(runtime: &Runtime, dir: &Path, s: &Settings, cover: Duration) -> Rc<dyn Fn(WidgetNode) -> WidgetNode> {
    let up = runtime.signal(true);
    let strip = Strip::default();
    let (fill, dir, s) = (strip.clone(), dir.to_owned(), s.clone());
    std::thread::spawn(move || {
        let _ = fill.set(load(&dir, &s));
    });
    let shown = Rc::new(RefCell::new(None));
    Rc::new(move |app| {
        let over = Welcome { up: up.clone(), strip: strip.clone(), shown: shown.clone(), cover };
        Stack::new().fit(StackFit::Expand).children(vec![app, Positioned::fill().child(over).into()]).into()
    })
}

/// It while it plays, and nothing at all afterwards.
struct Welcome {
    up: Signal<bool>,
    strip: Strip,
    /// The picture on the screen, and which it is.
    shown: Rc<RefCell<Option<(usize, Pixels)>>>,
    cover: Duration,
}

impl std::fmt::Debug for Welcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Welcome").field("up", &self.up.peek()).finish_non_exhaustive()
    }
}

impl Widget for Welcome {
    fn debug_name(&self) -> &'static str {
        "welcome"
    }
    fn kind(&self) -> WidgetKind<'_> {
        WidgetKind::Composed
    }
    fn build(&self, ctx: &BuildContext) -> WidgetNode {
        if !self.up.get() || AccessibilityOf::of(ctx).reduce_motion {
            return SizedBox::shrink().into();
        }
        let (up, strip, shown) = (self.up.clone(), self.strip.clone(), self.shown.clone());
        let cover = self.cover.as_secs_f32() / DURATION.as_secs_f32();
        Animated::new(1.0)
            .from(-cover)
            .duration(self.cover + DURATION)
            // The first frames of a program are its slowest: they do not play
            // it before it is seen.
            .forgive_stalls(Duration::from_millis(50))
            .curve(Curve::Linear)
            .build(move |t| {
                if t >= 1.0 {
                    shown.borrow_mut().take();
                    return SizedBox::shrink().into();
                }
                let (tapped, typed) = (up.clone(), up.clone());
                let (strip, shown) = (strip.clone(), shown.clone());
                // It takes the press or key that ends it, which would open
                // whatever is underneath, unseen.
                KeyListener::new(move |e| {
                    if e.is_down() {
                        typed.set(false);
                    }
                    e.is_down()
                })
                .autofocus(true)
                .focus_ring(None)
                .child(GestureDetector::new().on_tap_down(move |_| tapped.set(false)).child(LayoutBuilder::new(move |c| {
                    frame(t.max(0.0), Size::new(c.max_width, c.max_height), &strip, &shown)
                })))
                .into()
            })
            .into()
    }
}
vieww::widget::widget_node_from!(Welcome);

/// Picture `n`, made when it is wanted and gone when the next is.
fn picture(n: usize, strip: &Strip, shown: &RefCell<Option<(usize, Pixels)>>) -> Option<Pixels> {
    let mut shown = shown.borrow_mut();
    if shown.as_ref().is_none_or(|(had, _)| *had != n) {
        const ONE: usize = SIDE * SIDE * 4;
        let from = strip.get()?.get(n * ONE..(n + 1) * ONE)?;
        let side = u32::try_from(SIDE).unwrap_or(1);
        *shown = Some((n, Pixels::from_rgba8(from.to_vec(), side, side)));
    }
    shown.as_ref().map(|(_, image)| image.clone())
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn frame(t: f32, size: Size, strip: &Strip, shown: &RefCell<Option<(usize, Pixels)>>) -> WidgetNode {
    let side = (size.width.min(size.height) * 0.86).clamp(120.0, 400.0);
    let n = ((t / 0.72).clamp(0.0, 1.0) * (FRAMES - 1) as f32).round() as usize;
    // Light opens from where the palms touch, as they do.
    let met = arrive(t, 0.26, 0.70);
    let ring = |size: f32, ink: f32| -> WidgetNode {
        let across = side * size * (0.35 + 0.65 * met);
        let alpha = (ink * met) as u8;
        Center::new().child(Container::new().size(across, across).radius(across / 2.0).color(VIOLET.with_alpha(alpha))).into()
    };
    let mut layers = vec![ring(1.0, 26.0), ring(0.76, 30.0)];
    if let Some(image) = picture(n, strip, shown) {
        layers.push(Center::new().child(Opacity::new(arrive(t, 0.0, 0.12)).child(Image::new(image).width(side).height(side))).into());
    }
    let named = arrive(t, 0.34, 0.60);
    let name = Text::new("cheyi").style(TextStyle::new(40.0).family(FontFamily::Named("Baloo 2".into())).weight(FontWeight::Bold).color(INK));
    let column = Flex::column().main_axis_size(MainAxisSize::Min).cross_axis_alignment(CrossAxisAlignment::Center).spacing(14.0).children(vec![
        SizedBox::from_size(Size::new(side, side)).child(Stack::new().fit(StackFit::Expand).children(layers)).into(),
        Transformed::translate(Offset::new(0.0, (1.0 - named) * 10.0)).child(Opacity::new(named).child(name)).into(),
    ]);
    Opacity::new(1.0 - arrive(t, 0.86, 1.0)).child(Container::new().color(GROUND).alignment(Alignment::CENTER).child(column)).into()
}
