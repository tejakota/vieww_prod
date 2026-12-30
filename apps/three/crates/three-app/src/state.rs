//! The app's state: who is signed in, which screen is up, the store, the
//! decoded models, the live 3D views and a capture in progress.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use vieww::ImageData;

use three_capture::{Guidance, Phase};
use three_core::{CaptureMode, Moment, RgbImage};
use three_social::journal::Store;
use three_social::{MediaId, Op, PostId, UserId};
use three_viewer::Viewer;
use vieww::element::ScrollController;
use vieww::foundation::mobile::HapticPattern;
use vieww::foundation::TextEditingValue;
use vieww::prelude::*;
use vieww::ScrollPhysics;
use vieww_ui_kit::sense::{buzz, Tilt};

use crate::kit::{cover, image_data};

/// The size the desktop window opens at, and the receipts are rendered at.
pub const W: f32 = 414.0;
pub const H: f32 = 896.0;
pub const TAB_BAR: f32 = 64.0;

/// The surface the app is drawn on, as the root last saw it.
///
/// The screens used to be laid out for one 414 × 896 phone with a 44 px status
/// bar. They read this instead, so the same code fits a 320-wide phone, a
/// tablet, and whatever notch or gesture bar the device has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub width: f32,
    pub height: f32,
    /// The status bar or notch, and the gesture bar.
    pub top: f32,
    pub bottom: f32,
    /// How much of the bottom the on-screen keyboard covers.
    pub keyboard: f32,
    /// 3D frames are rendered at this fraction of the logical size: the
    /// device tier's own number, so a low tier draws a quarter of the pixels.
    pub render_scale: f32,
    /// Idle motion (the feed's turntable, tilt) is allowed: the tier can
    /// afford it and the person has not asked for less.
    pub ambient: bool,
}

impl Surface {
    pub const DESIGN: Surface = Surface {
        width: W,
        height: H,
        top: 44.0,
        bottom: 0.0,
        keyboard: 0.0,
        render_scale: 1.0,
        ambient: true,
    };

    /// From what the platform published. A window with no inset of its own (a
    /// desktop, a snapshot) keeps the design's 44 px, so receipts stay phone-shaped.
    pub fn from(
        metrics: &vieww::ViewMetrics,
        quality: &vieww::foundation::QualityProfile,
        reduce_motion: bool,
    ) -> Surface {
        let size = metrics.size;
        Surface {
            width: if size.width > 0.0 { size.width } else { W },
            height: if size.height > 0.0 { size.height } else { H },
            top: if metrics.safe_area.top > 0.0 {
                metrics.safe_area.top
            } else {
                44.0
            },
            bottom: metrics.safe_area.bottom.max(0.0),
            keyboard: metrics.view_insets.bottom.max(0.0),
            render_scale: quality.settled_scale(),
            ambient: quality.allows_ambient_motion(reduce_motion),
        }
    }

    /// Pixels a 3D frame is rendered at for a `w × h` logical box. Never more
    /// than 720 wide: the renderer is on the CPU, and a tablet must not ask it
    /// for four times a phone's pixels.
    pub fn render_size(&self, w: f32, h: f32) -> (u32, u32) {
        let k = self.render_scale * (720.0 / w.max(1.0)).min(1.0);
        (((w * k) as u32).max(16), ((h * k) as u32).max(16))
    }
}

thread_local! {
    static SURFACE: Cell<Surface> = const { Cell::new(Surface::DESIGN) };
}

pub fn surface() -> Surface {
    SURFACE.with(Cell::get)
}

/// The surface's width and height, the top inset, and a feed post's 4:5 box.
pub fn sw() -> f32 {
    surface().width
}
pub fn sh() -> f32 {
    surface().height
}
pub fn top() -> f32 {
    surface().top
}
pub fn post_w() -> f32 {
    surface().width
}
pub fn post_h() -> f32 {
    (surface().width * 1.25).round()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Explore,
    Create,
    Activity,
    Profile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Viewer(PostId),
    Comments(PostId),
    Profile(UserId),
    Capture,
    Processing,
    Compose,
}

/// What the capture screens show, copied out of the worker thread.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureView {
    pub mode: CaptureMode,
    pub guidance: Option<Guidance>,
    pub preview: Option<ImageData>,
    /// Reconstruction progress, 0..1, and its stage's words.
    pub progress: f32,
    pub stage: &'static str,
    pub error: Option<String>,
}

impl Default for CaptureView {
    fn default() -> Self {
        CaptureView {
            mode: CaptureMode::WalkAround,
            guidance: None,
            preview: None,
            progress: 0.0,
            stage: "",
            error: None,
        }
    }
}

/// Shared with the capture worker thread.
#[derive(Default)]
pub struct CaptureShared {
    pub guidance: Option<Guidance>,
    pub preview: Option<RgbImage>,
    pub finish: bool,
    pub cancel: bool,
    pub progress: f32,
    pub stage: &'static str,
    pub result: Option<Result<Vec<u8>, String>>,
}

pub struct Inner {
    pub store: RefCell<Store>,
    pub moments: RefCell<HashMap<MediaId, Rc<Moment>>>,
    pub posters: RefCell<HashMap<(MediaId, u32, u32), ImageData>>,
    /// The feed post spinning on its own, and its view.
    pub inline: RefCell<Option<(PostId, Viewer)>>,
    /// The full-screen viewer.
    pub full: RefCell<Option<(PostId, Viewer)>>,
    pub capture: RefCell<Option<Arc<Mutex<CaptureShared>>>>,
    /// The capture's finished post, waiting for a caption.
    pub draft: RefCell<Option<(Vec<u8>, Rc<Moment>)>>,
    pub draft_view: RefCell<Option<Viewer>>,
    pub last_tick: Cell<Option<Instant>>,
    /// When the inline post was last touched (auto-spin waits a moment).
    pub touched: Cell<f32>,
    /// For a deterministic clock in snapshots.
    pub fixed_now: Cell<Option<u64>>,
    pub last_tap: Cell<Option<(Instant, PostId)>>,
    /// The feed post in focus, by its place in the feed.
    pub focus: Cell<usize>,
    /// How far the idle turntable has turned the post in focus, in radians.
    pub turned: Cell<f32>,
    /// The tilt already applied to the post in focus.
    pub leaned: Cell<(f32, f32)>,
    /// Screens appear in place rather than sliding in: for snapshots, which
    /// are of a screen and not of the way to it.
    pub instant: Cell<bool>,
    /// How large a moving 3D frame is drawn, by how long the last ones took.
    pub governor: Cell<crate::governor::Governor>,
    /// Frames are timed and governed: on for a run on a device, off for a
    /// test or a snapshot, whose pictures must not depend on the machine.
    pub governed: Cell<bool>,
    /// The picture on screen was drawn reduced, and is owed a full one.
    pub reduced: Cell<bool>,
    /// The frame being drawn is the full one owed after motion.
    pub settling: Cell<bool>,
}

#[derive(Clone)]
pub struct Ui {
    pub me: UserId,
    pub tab: Signal<Tab>,
    pub stack: Signal<Vec<Screen>>,
    /// Bumped whenever the store changes: lists rebuild.
    pub version: Signal<u64>,
    pub inline_img: Signal<Option<(PostId, ImageData)>>,
    pub full_img: Signal<Option<ImageData>>,
    pub draft_img: Signal<Option<ImageData>>,
    /// Flung and bounced by the frame's tickers; see `shell::attach`.
    pub feed_scroll: ScrollController,
    pub page_scroll: ScrollController,
    /// The top screen is sliding away; it is popped when it has gone.
    pub closing: Signal<bool>,
    /// How the phone is leaning: the post in focus turns with it.
    pub tilt: Tilt,
    pub caption: Signal<TextEditingValue>,
    pub comment: Signal<TextEditingValue>,
    pub search: Signal<TextEditingValue>,
    pub mode: Signal<CaptureMode>,
    pub cap: Signal<CaptureView>,
    pub toast: Signal<Option<String>>,
    pub heart: Signal<Option<PostId>>,
    pub inner: Rc<Inner>,
}

impl Ui {
    pub fn new(rt: &Runtime, store: Store, me: UserId) -> Ui {
        Ui {
            me,
            tab: rt.signal(Tab::Home),
            stack: rt.signal(Vec::new()),
            version: rt.signal(0),
            inline_img: rt.signal(None),
            full_img: rt.signal(None),
            draft_img: rt.signal(None),
            feed_scroll: ScrollController::new(rt, ScrollPhysics::ios()),
            page_scroll: ScrollController::new(rt, ScrollPhysics::ios()),
            closing: rt.signal(false),
            tilt: Tilt::new(rt),
            caption: rt.signal(TextEditingValue::new("")),
            comment: rt.signal(TextEditingValue::new("")),
            search: rt.signal(TextEditingValue::new("")),
            mode: rt.signal(CaptureMode::WalkAround),
            cap: rt.signal(CaptureView::default()),
            toast: rt.signal(None),
            heart: rt.signal(None),
            inner: Rc::new(Inner {
                store: RefCell::new(store),
                moments: RefCell::new(HashMap::new()),
                posters: RefCell::new(HashMap::new()),
                inline: RefCell::new(None),
                full: RefCell::new(None),
                capture: RefCell::new(None),
                draft: RefCell::new(None),
                draft_view: RefCell::new(None),
                last_tick: Cell::new(None),
                touched: Cell::new(-10.0),
                fixed_now: Cell::new(None),
                last_tap: Cell::new(None),
                focus: Cell::new(0),
                turned: Cell::new(0.0),
                leaned: Cell::new((0.0, 0.0)),
                instant: Cell::new(false),
                governor: Cell::new(crate::governor::Governor::default()),
                governed: Cell::new(false),
                reduced: Cell::new(false),
                settling: Cell::new(false),
            }),
        }
    }

    pub fn now(&self) -> u64 {
        self.inner.fixed_now.get().unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        })
    }

    pub fn bump(&self) {
        self.version.set(self.version.get() + 1);
    }

    /// Apply a social op; show its refusal as a toast.
    pub fn act(&self, op: Op) -> bool {
        let r = self.inner.store.borrow_mut().apply(op);
        match r {
            Ok(_) => {
                self.bump();
                true
            }
            Err(e) => {
                self.toast.set(Some(e.to_string()));
                false
            }
        }
    }

    pub fn social<R>(&self, f: impl FnOnce(&three_social::Social) -> R) -> R {
        f(&self.inner.store.borrow().social)
    }

    // ── navigation ───────────────────────────────────────────────

    pub fn push(&self, s: Screen) {
        let mut st = self.stack.get();
        st.push(s);
        self.closing.set(false);
        self.stack.set(st);
        self.page_scroll.jump_to(0.0);
    }

    /// Go back: the top screen slides away, and is popped when it has gone
    /// (`shell` calls [`pop_now`](Self::pop_now) from the slide's end).
    pub fn pop(&self) {
        if !self.stack.get().is_empty() {
            self.closing.set(true);
        }
    }

    /// Take the top screen off at once.
    pub fn pop_now(&self) {
        let mut st = self.stack.get();
        if let Some(Screen::Viewer(_)) = st.last() {
            *self.inner.full.borrow_mut() = None;
            self.full_img.set(None);
        }
        st.pop();
        self.closing.set(false);
        self.stack.set(st);
    }

    /// The system Back button: a screen back, then to the feed, then out.
    pub fn back(&self) -> bool {
        if !self.stack.get().is_empty() {
            if self.inner.capture.borrow().is_some() {
                self.cancel_capture();
            } else {
                self.pop();
            }
            true
        } else if self.tab.get() != Tab::Home {
            self.go_tab(Tab::Home);
            true
        } else {
            false
        }
    }

    /// The root saw a new surface: every live 3D view is re-sized to it.
    pub fn set_surface(&self, next: Surface) {
        if surface() == next {
            return;
        }
        let room = surface();
        SURFACE.with(|s| s.set(next));
        // A keyboard opening moves a bar; it does not resize a picture.
        if (Surface { keyboard: next.keyboard, ..room }) == next {
            return;
        }
        self.inner.posters.borrow_mut().clear();
        let (pw, ph) = next.render_size(post_w(), post_h());
        if let Some((_, v)) = self.inner.inline.borrow_mut().as_mut() {
            v.resize(pw, ph);
        }
        if let Some(v) = self.inner.draft_view.borrow_mut().as_mut() {
            v.resize(pw, ph);
        }
        let (fw, fh) = next.render_size(next.width, next.height);
        if let Some((_, v)) = self.inner.full.borrow_mut().as_mut() {
            v.resize(fw, fh);
        }
    }

    pub fn top(&self) -> Option<Screen> {
        self.stack.get().last().cloned()
    }

    pub fn go_tab(&self, t: Tab) {
        if t == Tab::Create {
            self.push(Screen::Capture);
            self.start_capture_intro();
            return;
        }
        self.closing.set(false);
        self.stack.set(Vec::new());
        self.tab.set(t);
        self.page_scroll.jump_to(0.0);
        if t == Tab::Activity {
            let me = self.me;
            self.act(Op::MarkRead { user: me });
        }
    }

    // ── media ────────────────────────────────────────────────────

    pub fn moment(&self, media: &MediaId) -> Option<Rc<Moment>> {
        if let Some(m) = self.inner.moments.borrow().get(media) {
            return Some(Rc::clone(m));
        }
        let bytes = self.inner.store.borrow().media(media).ok()?;
        let m = Rc::new(three_format::decode(&bytes).ok()?);
        self.inner
            .moments
            .borrow_mut()
            .insert(media.clone(), Rc::clone(&m));
        Some(m)
    }

    /// The post's still, scaled to fill `w × h`.
    pub fn poster(&self, media: &MediaId, w: u32, h: u32) -> Option<ImageData> {
        let key = (media.clone(), w, h);
        if let Some(i) = self.inner.posters.borrow().get(&key) {
            return Some(i.clone());
        }
        let m = self.moment(media)?;
        let img = image_data(&cover(&m.poster, w, h));
        self.inner.posters.borrow_mut().insert(key, img.clone());
        Some(img)
    }

    /// Make `post` the feed's spinning post.
    pub fn focus_inline(&self, post: PostId) {
        if self
            .inner
            .inline
            .borrow()
            .as_ref()
            .is_some_and(|(p, _)| *p == post)
        {
            return;
        }
        let Some(media) = self.social(|s| s.post(post).map(|p| p.media.clone())) else {
            return;
        };
        let Some(m) = self.moment(&media) else { return };
        let (w, h) = surface().render_size(post_w(), post_h());
        let v = Viewer::new(&m, w, h);
        *self.inner.inline.borrow_mut() = Some((post, v));
        // A new post in focus gets its own turn, from level.
        self.inner.turned.set(0.0);
        self.inner.leaned.set(self.tilt.peek());
        self.render_inline();
    }

    /// One 3D frame of a picture that is `full` pixels at rest. On a device
    /// a moving frame is drawn at the size the governor has found the phone
    /// can keep up with, and timed for the next one; see [`crate::governor`].
    fn draw(&self, v: &mut Viewer, m: &Moment, full: (u32, u32)) -> three_core::RgbImage {
        if !self.inner.governed.get() {
            v.resize(full.0, full.1);
            return v.frame(m);
        }
        let mut governor = self.inner.governor.get();
        let size = if self.inner.settling.get() { full } else { governor.size(full) };
        v.resize(size.0, size.1);
        let started = Instant::now();
        let image = v.frame(m);
        if !self.inner.settling.get() {
            governor.note(started.elapsed().as_secs_f32() * 1000.0);
            self.inner.governor.set(governor);
        }
        self.inner.reduced.set(size != full);
        image
    }

    /// The motion has stopped: draw what is on screen once more, whole.
    fn settle(&self) {
        if !self.inner.reduced.get() {
            return;
        }
        self.inner.settling.set(true);
        match self.top() {
            None if self.tab.get() == Tab::Home => self.render_inline(),
            Some(Screen::Viewer(_)) => self.render_full(),
            Some(Screen::Compose) => {
                let draft = self.inner.draft.borrow().as_ref().map(|d| Rc::clone(&d.1));
                if let (Some(m), Some(v)) = (draft, self.inner.draft_view.borrow_mut().as_mut()) {
                    let full = surface().render_size(post_w(), post_h());
                    self.draft_img.set(Some(image_data(&self.draw(v, &m, full))));
                }
            }
            _ => {}
        }
        self.inner.settling.set(false);
        self.inner.reduced.set(false);
    }

    pub fn render_inline(&self) {
        let mut slot = self.inner.inline.borrow_mut();
        let Some((post, v)) = slot.as_mut() else {
            return;
        };
        let post = *post;
        let Some(media) = self.social(|s| s.post(post).map(|p| p.media.clone())) else {
            return;
        };
        let Some(m) = self.moment(&media) else { return };
        let img = self.draw(v, &m, surface().render_size(post_w(), post_h()));
        self.inline_img.set(Some((post, image_data(&img))));
    }

    pub fn open_viewer(&self, post: PostId) {
        let Some(media) = self.social(|s| s.post(post).map(|p| p.media.clone())) else {
            return;
        };
        let Some(m) = self.moment(&media) else { return };
        let (w, h) = surface().render_size(sw(), sh());
        let v = Viewer::new(&m, w, h);
        *self.inner.full.borrow_mut() = Some((post, v));
        self.push(Screen::Viewer(post));
        self.render_full();
    }

    pub fn render_full(&self) {
        let mut slot = self.inner.full.borrow_mut();
        let Some((post, v)) = slot.as_mut() else {
            return;
        };
        let post = *post;
        let Some(media) = self.social(|s| s.post(post).map(|p| p.media.clone())) else {
            return;
        };
        let Some(m) = self.moment(&media) else { return };
        let img = self.draw(v, &m, surface().render_size(sw(), sh()));
        self.full_img.set(Some(image_data(&img)));
    }

    pub fn with_full(&self, f: impl FnOnce(&mut Viewer)) {
        if let Some((_, v)) = self.inner.full.borrow_mut().as_mut() {
            f(v);
        }
        self.render_full();
    }

    pub fn with_inline(&self, f: impl FnOnce(&mut Viewer)) {
        if let Some((_, v)) = self.inner.inline.borrow_mut().as_mut() {
            f(v);
        }
        self.inner.touched.set(self.clock());
        self.render_inline();
    }

    fn clock(&self) -> f32 {
        self.inner
            .inline
            .borrow()
            .as_ref()
            .map_or(0.0, |(_, v)| v.time)
    }

    /// A tap on a feed post: open it; two taps quickly: like it (with a
    /// heart), the gesture everyone already knows.
    pub fn tap_post(&self, post: PostId) {
        let now = Instant::now();
        if let Some((t, p)) = self.inner.last_tap.get() {
            if p == post && now.duration_since(t).as_millis() < 320 {
                self.inner.last_tap.set(None);
                let me = self.me;
                self.act(Op::Like {
                    by: me,
                    post,
                    at: self.now(),
                });
                buzz(HapticPattern::Success);
                self.heart.set(Some(post));
                return;
            }
        }
        self.inner.last_tap.set(Some((now, post)));
        self.open_viewer(post);
    }

    pub fn toggle_like(&self, post: PostId) {
        let me = self.me;
        let liked = self.social(|s| s.post_view(me, post).map(|v| v.liked).unwrap_or(false));
        buzz(if liked {
            HapticPattern::Light
        } else {
            HapticPattern::Medium
        });
        if liked {
            self.act(Op::Unlike { by: me, post });
        } else {
            self.act(Op::Like {
                by: me,
                post,
                at: self.now(),
            });
        }
    }

    pub fn toggle_save(&self, post: PostId) {
        let me = self.me;
        let saved = self.social(|s| s.post_view(me, post).map(|v| v.saved).unwrap_or(false));
        self.act(if saved {
            Op::Unsave { by: me, post }
        } else {
            Op::Save { by: me, post }
        });
        self.toast.set(Some(if saved {
            "Removed from saved".into()
        } else {
            "Saved".into()
        }));
    }

    pub fn send_comment(&self, post: PostId) {
        let text = self.comment.get().text.to_string();
        let me = self.me;
        if self.act(Op::Comment {
            by: me,
            post,
            text,
            at: self.now(),
        }) {
            self.comment.set(TextEditingValue::new(""));
        }
    }

    // ── create ───────────────────────────────────────────────────

    /// The capture screen opens on the mode choice; nothing runs yet.
    pub fn start_capture_intro(&self) {
        self.cap.set(CaptureView {
            mode: self.mode.get(),
            ..CaptureView::default()
        });
    }

    /// Start capturing (the simulated phone on a computer).
    pub fn start_capture(&self) {
        let shared = Arc::new(Mutex::new(CaptureShared::default()));
        *self.inner.capture.borrow_mut() = Some(Arc::clone(&shared));
        let mode = self.mode.get();
        crate::capture::spawn(mode, shared);
        self.cap.set(CaptureView {
            mode,
            ..CaptureView::default()
        });
    }

    pub fn finish_capture(&self) {
        if let Some(c) = self.inner.capture.borrow().as_ref() {
            if let Ok(mut s) = c.lock() {
                s.finish = true;
            }
        }
        self.show_processing();
    }

    /// The viewfinder gives way to the building screen.
    fn show_processing(&self) {
        let st: Vec<Screen> = self
            .stack
            .get()
            .into_iter()
            .filter(|s| *s != Screen::Capture)
            .chain([Screen::Processing])
            .collect();
        self.stack.set(st);
    }

    pub fn cancel_capture(&self) {
        if let Some(c) = self.inner.capture.borrow_mut().take() {
            if let Ok(mut s) = c.lock() {
                s.cancel = true;
            }
        }
        self.pop();
    }

    /// Copy the worker's state into the signals; move on when it is done.
    pub fn poll_capture(&self) {
        let Some(shared) = self.inner.capture.borrow().clone() else {
            return;
        };
        let (g, preview, progress, stage, result) = {
            let Ok(mut s) = shared.lock() else { return };
            (
                s.guidance.clone(),
                s.preview.take(),
                s.progress,
                s.stage,
                s.result.take(),
            )
        };
        let mut v = self.cap.get();
        let mut changed = false;
        if g != v.guidance {
            v.guidance = g;
            changed = true;
        }
        if let Some(p) = preview {
            let (w, h) = surface().render_size(sw(), sh());
            v.preview = Some(image_data(&cover(&p, w, h)));
            changed = true;
        }
        if (progress - v.progress).abs() > 1e-3 || stage != v.stage {
            v.progress = progress;
            v.stage = stage;
            changed = true;
        }
        // The worker moved on by itself — every side is in, or the camera
        // failed — so the screen leaves the viewfinder with it.
        if (progress > 0.0 || result.is_some()) && self.stack.peek().contains(&Screen::Capture) {
            self.show_processing();
        }
        if let Some(r) = result {
            *self.inner.capture.borrow_mut() = None;
            match r {
                Ok(bytes) => match three_format::decode(&bytes) {
                    Ok(m) => self.set_draft(bytes, m),
                    Err(e) => v.error = Some(e.to_string()),
                },
                Err(e) => v.error = Some(e),
            }
            changed = true;
        }
        if changed {
            self.cap.set(v);
        }
    }

    /// On a new install the feed is empty, and on a phone with no depth
    /// camera it would stay empty until a practice capture. So the app comes
    /// with one sample post — a practice capture of the simulated figure,
    /// made ahead of time by `examples/bake_sample.rs` — and a new install
    /// posts it: there is something in 3D to turn, like and comment on
    /// straight away. It is posted by an account called "3 Samples", its
    /// caption says what it is, and it carries the same "synthetic test
    /// subject" tag as every practice capture.
    ///
    /// Does nothing in a store that already has an account besides the
    /// person's own.
    pub fn start_sample(&self) {
        let fresh = self.social(|s| {
            s.feed(self.me, None, 1).is_empty() && s.by_handle(SAMPLE_HANDLE).is_none() && s.user(UserId(2)).is_none()
        });
        if !fresh {
            return;
        }
        let at = self.now();
        {
            let mut store = self.inner.store.borrow_mut();
            let by = match store.apply(Op::SignUp { handle: SAMPLE_HANDLE.into(), name: "3 Samples".into(), at }) {
                Ok(three_social::Applied::User(id)) => id,
                _ => return,
            };
            let _ = store.apply(Op::EditProfile {
                user: by,
                name: "3 Samples".into(),
                bio: "Sample posts that come with the app. Not real people.".into(),
                private: false,
            });
            let _ = store.apply(Op::Follow { by: self.me, who: by, at });
            let _ = store.publish(by, SAMPLE_CAPTION, SAMPLE_POST, at);
        }
        self.bump();
    }

    pub fn set_draft(&self, bytes: Vec<u8>, m: Moment) {
        let m = Rc::new(m);
        let (w, h) = surface().render_size(post_w(), post_h());
        let mut view = Viewer::new(&m, w, h);
        self.draft_img.set(Some(image_data(&view.frame(&m))));
        *self.inner.draft_view.borrow_mut() = Some(view);
        *self.inner.draft.borrow_mut() = Some((bytes, m));
        let st: Vec<Screen> = self
            .stack
            .get()
            .into_iter()
            .filter(|s| *s != Screen::Processing)
            .chain([Screen::Compose])
            .collect();
        self.stack.set(st);
    }

    pub fn share_draft(&self) {
        let bytes = match self.inner.draft.borrow().as_ref() {
            Some((b, _)) => b.clone(),
            None => return,
        };
        let caption = self.caption.get().text.to_string();
        let r = self
            .inner
            .store
            .borrow_mut()
            .publish(self.me, &caption, &bytes, self.now());
        match r {
            Ok(_) => {
                *self.inner.draft.borrow_mut() = None;
                *self.inner.draft_view.borrow_mut() = None;
                self.caption.set(TextEditingValue::new(""));
                self.bump();
                self.stack.set(Vec::new());
                self.tab.set(Tab::Home);
                self.feed_scroll.jump_to(0.0);
                buzz(HapticPattern::Success);
                self.toast
                    .set(Some("Posted — in 3D, from every side".into()));
            }
            // The draft stays: fix the caption and share again.
            Err(e) => self.toast.set(Some(e.to_string())),
        }
    }

    // ── per frame ────────────────────────────────────────────────

    /// The height of one feed card, and so which post a scroll offset is on.
    pub fn card_height() -> f32 {
        post_h() + 170.0
    }

    /// The feed post nearest the top of the screen is the one in focus: it
    /// is the live 3D view. Looked up only when the scroll crosses to another
    /// card, so scrolling never rebuilds the feed to find out.
    fn follow_feed(&self) {
        let card = Self::card_height();
        let index = ((self.feed_scroll.peek().max(0.0) + card * 0.3) / card) as usize;
        if index == self.inner.focus.get() && self.inner.inline.borrow().is_some() {
            return;
        }
        let me = self.me;
        let post = self.social(|s| {
            let posts = s.feed(me, None, 30);
            posts
                .get(index.min(posts.len().saturating_sub(1)))
                .map(|v| v.post.id)
        });
        if let Some(post) = post {
            self.inner.focus.set(index);
            self.focus_inline(post);
        }
    }

    /// Advance clocks, turn and loop the live views, poll a capture.
    /// `dt` seconds since the last frame. `true` while anything is still
    /// moving, so the caller knows whether to ask for another frame.
    pub fn pump(&self, dt: f32) -> bool {
        self.poll_capture();
        let mut moving = self.inner.capture.borrow().is_some();
        let ambient = surface().ambient;
        let on_feed = self.stack.get().is_empty() && self.tab.get() == Tab::Home;
        if on_feed {
            self.follow_feed();
            let mut redraw = false;
            if let Some((post, v)) = self.inner.inline.borrow_mut().as_mut() {
                let media = self.social(|s| s.post(*post).map(|p| p.media.clone()));
                if let Some(m) = media.and_then(|m| self.moment(&m)) {
                    let live = v.tick(&m, dt);
                    redraw |= live;
                    moving |= live;
                    // Idle: one slow turn, so the feed shows it is 3D, and
                    // then it rests. A turntable that never stops is a 3D
                    // frame rendered sixty times a second for as long as the
                    // app is open.
                    let turned = self.inner.turned.get();
                    if ambient
                        && turned < std::f32::consts::TAU
                        && v.time - self.inner.touched.get() > 1.5
                        && v.orbit.velocity == (0.0, 0.0)
                    {
                        let step = (dt * 0.45).min(std::f32::consts::TAU - turned);
                        v.orbit.yaw += step;
                        self.inner.turned.set(turned + step);
                        redraw = true;
                        moving = true;
                    } else if ambient && turned < std::f32::consts::TAU {
                        // Waiting out the pause before the turn.
                        moving = true;
                    }
                    // Lean the phone and the post turns with it.
                    let (lean, was) = (self.tilt.peek(), self.inner.leaned.get());
                    if (lean.0 - was.0).abs() > 1e-3 || (lean.1 - was.1).abs() > 1e-3 {
                        v.orbit.yaw += (lean.0 - was.0) * 0.6;
                        v.orbit.pitch = (v.orbit.pitch - (lean.1 - was.1) * 0.25).clamp(
                            -three_viewer::orbit::MAX_PITCH,
                            three_viewer::orbit::MAX_PITCH,
                        );
                        self.inner.leaned.set(lean);
                        redraw = true;
                    }
                }
            }
            if redraw {
                self.render_inline();
            }
        }
        if let Some(Screen::Viewer(_)) = self.top() {
            let mut redraw = false;
            if let Some((post, v)) = self.inner.full.borrow_mut().as_mut() {
                let media = self.social(|s| s.post(*post).map(|p| p.media.clone()));
                if let Some(m) = media.and_then(|m| self.moment(&m)) {
                    redraw = v.tick(&m, dt);
                }
            }
            if redraw {
                self.render_full();
                moving = true;
            }
        }
        if let Some(Screen::Compose) = self.top() {
            let draft = self.inner.draft.borrow().as_ref().map(|d| Rc::clone(&d.1));
            if let (Some(m), Some(v)) = (draft, self.inner.draft_view.borrow_mut().as_mut()) {
                let live = v.tick(&m, dt);
                if ambient {
                    v.orbit.yaw += dt * 0.45;
                }
                if live || ambient {
                    let full = surface().render_size(post_w(), post_h());
                    self.draft_img.set(Some(image_data(&self.draw(v, &m, full))));
                    moving = true;
                }
            }
        }
        moving
    }

    /// Tell the 3D governor how often the display shows a frame, as the
    /// platform reports it. Unknown (`None`) leaves its budget where it was.
    pub fn on_display(&self, period: Option<std::time::Duration>) {
        if let Some(period) = period {
            let mut governor = self.inner.governor.get();
            governor.on_display(period.as_secs_f32() * 1000.0);
            self.inner.governor.set(governor);
        }
    }

    pub fn tick_real(&self) -> bool {
        let now = Instant::now();
        let dt = self
            .inner
            .last_tick
            .get()
            .map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32().min(0.1));
        self.inner.last_tick.set(Some(now));
        self.inner.governed.set(true);
        let moving = self.pump(dt);
        if !moving {
            self.settle();
        }
        moving
    }
}

/// For the compose screen: the phase words.
/// The account the sample post is from, and what the post says it is.
pub const SAMPLE_HANDLE: &str = "samples";
pub const SAMPLE_CAPTION: &str =
    "Sample post: a practice capture of a synthetic figure, not a real person. Drag to turn it, pinch to zoom. #sample";
/// The sample itself, as `examples/bake_sample.rs` wrote it.
pub const SAMPLE_POST: &[u8] = include_bytes!("../assets/sample.3");

pub fn phase_label(p: Phase) -> &'static str {
    match p {
        Phase::Aim => "Aim",
        Phase::Moment(_) => "The moment",
        Phase::Ring(0) => "Ring 1 · chest height",
        Phase::Ring(_) => "Ring 2 · from above",
        Phase::Raise(_) => "Raise the phone",
        Phase::Done => "Every side captured",
    }
}
