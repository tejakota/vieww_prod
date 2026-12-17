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
use vieww::foundation::TextEditingValue;
use vieww::prelude::*;

use crate::kit::{cover, image_data};

pub const W: f32 = 414.0;
pub const H: f32 = 896.0;
/// The phone's status-bar inset.
pub const TOP: f32 = 44.0;
pub const TAB_BAR: f32 = 64.0;
/// A post's 3D window in the feed: portrait 4:5.
pub const POST_W: u32 = 414;
pub const POST_H: u32 = 518;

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
    pub feed_scroll: Signal<f32>,
    pub feed_extent: Signal<(f32, f32)>,
    pub page_scroll: Signal<f32>,
    pub page_extent: Signal<(f32, f32)>,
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
            feed_scroll: rt.signal(0.0),
            feed_extent: rt.signal((0.0, 0.0)),
            page_scroll: rt.signal(0.0),
            page_extent: rt.signal((0.0, 0.0)),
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
        self.stack.set(st);
        self.page_scroll.set(0.0);
    }

    pub fn pop(&self) {
        let mut st = self.stack.get();
        if let Some(Screen::Viewer(_)) = st.last() {
            *self.inner.full.borrow_mut() = None;
            self.full_img.set(None);
        }
        st.pop();
        self.stack.set(st);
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
        self.stack.set(Vec::new());
        self.tab.set(t);
        self.page_scroll.set(0.0);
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
        let v = Viewer::new(&m, POST_W, POST_H);
        *self.inner.inline.borrow_mut() = Some((post, v));
        self.render_inline();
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
        let img = v.frame(&m);
        self.inline_img.set(Some((post, image_data(&img))));
    }

    pub fn open_viewer(&self, post: PostId) {
        let Some(media) = self.social(|s| s.post(post).map(|p| p.media.clone())) else {
            return;
        };
        let Some(m) = self.moment(&media) else { return };
        let v = Viewer::new(&m, W as u32, H as u32);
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
        self.full_img.set(Some(image_data(&v.frame(&m))));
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
            v.preview = Some(image_data(&cover(&p, W as u32, H as u32)));
            changed = true;
        }
        if (progress - v.progress).abs() > 1e-3 || stage != v.stage {
            v.progress = progress;
            v.stage = stage;
            changed = true;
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

    pub fn set_draft(&self, bytes: Vec<u8>, m: Moment) {
        let m = Rc::new(m);
        let mut view = Viewer::new(&m, POST_W, POST_H);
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
                self.feed_scroll.set(0.0);
                self.toast
                    .set(Some("Posted — in 3D, from every side".into()));
            }
            // The draft stays: fix the caption and share again.
            Err(e) => self.toast.set(Some(e.to_string())),
        }
    }

    // ── per frame ────────────────────────────────────────────────

    /// Advance clocks, spin and loop the live views, poll a capture.
    /// `dt` seconds since the last frame.
    pub fn pump(&self, dt: f32) {
        self.poll_capture();
        let on_feed = self.stack.get().is_empty() && self.tab.get() == Tab::Home;
        if on_feed {
            let mut redraw = false;
            if let Some((post, v)) = self.inner.inline.borrow_mut().as_mut() {
                let media = self.social(|s| s.post(*post).map(|p| p.media.clone()));
                if let Some(m) = media.and_then(|m| self.moment(&m)) {
                    redraw |= v.tick(&m, dt);
                    // Idle: a slow turntable, so the feed shows it is 3D.
                    if v.time - self.inner.touched.get() > 1.5 && v.orbit.velocity == (0.0, 0.0) {
                        v.orbit.yaw += dt * 0.45;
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
            }
        }
        if let Some(Screen::Compose) = self.top() {
            let draft = self.inner.draft.borrow().as_ref().map(|d| Rc::clone(&d.1));
            if let (Some(m), Some(v)) = (draft, self.inner.draft_view.borrow_mut().as_mut()) {
                v.tick(&m, dt);
                v.orbit.yaw += dt * 0.45;
                self.draft_img.set(Some(image_data(&v.frame(&m))));
            }
        }
    }

    pub fn tick_real(&self) {
        let now = Instant::now();
        let dt = self
            .inner
            .last_tick
            .get()
            .map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32().min(0.1));
        self.inner.last_tick.set(Some(now));
        self.pump(dt);
    }
}

/// For the compose screen: the phase words.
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
