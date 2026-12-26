//! The web backend — a vieww application on an HTML `<canvas>`.
//!
//! # Status: compiled, and run
//!
//! This crate carried a banner saying it had never been through `rustc` — the
//! machine it was written on could not install `wasm32-unknown-unknown`,
//! because `rustup target add` fetches from `static.rust-lang.org` and that
//! host was outside its network policy.
//!
//! It has now been compiled and run, on 2026-09-06, against rustc 1.95.0. The
//! target was not downloaded: `library/` from `rust-lang/rust` at tag `1.95.0`
//! was installed as the `rust-src` component and `std` built from source with
//! `-Z build-std=std,panic_abort` (under `RUSTC_BOOTSTRAP=1`), which needs
//! github.com rather than `static.rust-lang.org`. `ci/check/wasm-check.sh` documents
//! the download path; this is the path for a machine that cannot take it.
//!
//! **Re-certified 2026-10-09 on the pinned 1.98.1 toolchain**, on a machine
//! that can reach `static.rust-lang.org`: `ci/check/wasm-check.sh` passed in
//! full — the stage-0 `web-sys` feature audit, `cargo check --all-targets`
//! and clippy `-D warnings` for `wasm32-unknown-unknown` — and the
//! `publish = false` this crate carried while it waited for that is gone;
//! see its `Cargo.toml` for the removal's own record.
//!
//! What the first compile found, in full:
//!
//! * `vieww-foundation`'s `compile_error!` guard listed five `target_os`
//!   values, and `wasm32-unknown-unknown` reports `target_os = "unknown"` — so
//!   the workspace refused before this crate was reached. Fixed by matching the
//!   architecture and adding `TargetPlatform::Web`.
//! * one missing `web-sys` feature: `HtmlCanvasElement::style()` is inherited
//!   from `HtmlElement`, and web-sys gates inherited methods behind the
//!   ancestor's feature. `ci/check/wasm-check.sh`'s stage-0 audit cannot find this
//!   class — the crate names neither `HtmlElement` nor `CssStyleDeclaration`.
//!
//! Nothing else. Every `web-sys` call in this file type-checked as written.
//!
//! What *running* it then found — none of which a compiler could have — is
//! recorded where each was fixed:
//!
//! * the frame loop never ran the pipeline, so nothing ever changed on screen
//!   (`Loop::frame`);
//! * the damage-culled scene is the wrong scene for a backend that hands
//!   `put_image_data` a whole buffer — the page drew once and erased itself
//!   (same place);
//! * there was no wheel listener and no resize listener, so nothing scrolled
//!   and a window resize did not reach the tree;
//! * the driver was never told where an unpressed pointer was, so every hover
//!   state in every tree rendered as dead paint (`install_pointer_listeners`);
//! * `Cursor::css_name` — written for this backend — had no caller, so a page
//!   of tappable rows showed an arrow over all of them
//!   (`WebSurface::set_cursor`);
//! * there was nowhere to hand the rasteriser a device-pixel scale
//!   (`WebSurface::resize`) — closed since: the ratio is applied to the
//!   finished scene, `Scene::scaled` in `Loop::frame`, which is after
//!   compositing and survives repaint boundaries (see `resize`'s own notes).
//!
//! `apps/viewwsite` is the application that exercised all of it: a page laid
//! out, scrolled, tapped and resized in a browser.
//!
//! # Certified, 2026-09-14
//!
//! `ci/check/wasm-check.sh` passed for the first time — the same `rustc` and
//! `clippy -D warnings` as every other crate, on this target — and then
//! `examples/test-web` went further than a compile: it mounts this crate in
//! a headless Chromium and compares the canvas readback **byte for byte**
//! against a native `render_to_pixels` of the same scene, at
//! `devicePixelRatio` 1, in two pointer states. Equal, all 2,304,000 bytes
//! both times, plus a tap that re-rendered exactly the native "tapped"
//! state — the pointer pipeline included. That example's directory holds
//! the comparison and its evidence.
//!
//! # Why the canvas is a 2D context and not WebGL
//!
//! Because the renderer that produces the pixels is `vieww-paint`'s CPU
//! rasterizer, and it produces *finished, straight-alpha RGBA8*. There is
//! nothing left to shade. A WebGL context would exist only to upload that
//! buffer as a texture and draw one quad, which is what
//! `CanvasRenderingContext2d::put_image_data` already does with less code and
//! no context loss to handle.
//!
//! This is the same decision the Vulkan path made for the same reason — see
//! `vieww-hal`'s `vulkan::swapchain`, which also only ferries CPU pixels to a
//! surface. `vieww-gpu`'s scene path can now plan every command a frame
//! contains (every fixture in the gallery plans complete — see
//! `examples/fixtures`' `--census`), and its shaders are WGSL that `naga`
//! already cross-compiles, so a WebGPU backend under the same `ScenePlan` is a
//! question worth asking. It has not been asked yet: nothing in this crate
//! uses the GPU path.
//!
//! # Device pixels, CSS pixels, and the bug that lives between them
//!
//! (Names below are written as plain code rather than as links: this whole
//! crate is `#![cfg(target_arch = "wasm32")]`, so on a host `cargo doc` —
//! which is what `ci/check/checks.sh` runs — none of its items exist to link to.)
//!
//! A canvas has two sizes: its `width`/`height` attributes, which are the
//! pixel buffer, and its CSS `width`/`height`, which are how big it looks.
//! Setting only the first gives a crisp canvas at the wrong size; setting
//! only the second gives a blurry one. `WebSurface::resize` sets both, from
//! one logical size and the window's `devicePixelRatio`, which is the only
//! place in this crate that arithmetic happens.
//!
//! vieww works in **logical** pixels throughout — `FrameDriver::resize` takes
//! a logical `Size`, pointer events arrive in logical coordinates — so the
//! ratio is applied at exactly two boundaries: the canvas buffer size, and
//! the scale handed to the rasterizer. Anything else that multiplies by it is
//! a bug.

#![cfg(target_arch = "wasm32")]

mod bridge;
#[cfg(feature = "webgpu")]
mod gpu;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Duration;

use vieww_foundation::{
    Color, Cursor, ImeEvent, KeyEvent, Modifiers, NamedKey, Offset, PointerDeviceKind,
    PointerEvent, PointerId, ScrollEvent, Size, Transform,
};
use vieww_paint::native::NativeRenderer;
use vieww_render::FrameDriver;
use vieww_widget::WidgetNode;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, ImageData, KeyboardEvent,
    PointerEvent as DomPointerEvent,
};

/// What can go wrong bringing a vieww application up in a browser.
/// The capabilities the browser provides, for the app to put in its tree
/// (as `vieww_platform_winit::services::platform()` does on desktop).
///
/// * `dyn AudioPlayer` (AU-01): the engine over Web Audio. It opens an
///   `AudioContext` on the first play, never at load; browsers start one
///   suspended until a user gesture, so the page should `attach(wasm, {
///   autoResume: true })` with `vieww-audio.js` (see docs/guide/audio.md,
///   "The web").
#[must_use]
pub fn services() -> vieww_foundation::service::Services {
    let mut services = vieww_foundation::service::Services::new();
    vieww_audio::EnginePlayer::register(&mut services);
    services
}

#[derive(Debug, Clone)]
pub enum WebError {
    /// No `window`, no `document`, or no `performance` — which means this is
    /// not running in a browser at all (a worker, or a test harness).
    NoBrowser(&'static str),
    /// The element id given to [`WebApp::mount`] matched nothing, or matched
    /// something that is not a `<canvas>`.
    NoCanvas(String),
    /// `getContext("2d")` returned nothing. In practice this means the canvas
    /// already has a context of a different kind — a canvas cannot change its
    /// context type once it has one, and the error says so because the fix
    /// ("use a different canvas") is not guessable from "returned null".
    NoContext,
    /// Something in the DOM said no, with its own message.
    Dom(String),
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBrowser(what) => write!(
                f,
                "no {what}: vieww's web backend needs a browser main thread"
            ),
            Self::NoCanvas(id) => write!(
                f,
                "no <canvas> with id {id:?}; the element must exist before mount() is called"
            ),
            Self::NoContext => write!(
                f,
                "getContext(\"2d\") returned null, which usually means this canvas already \
                 holds a context of another kind — a canvas cannot change context type, so \
                 use a fresh one"
            ),
            Self::Dom(message) => write!(f, "DOM error: {message}"),
        }
    }
}

impl std::error::Error for WebError {}

impl From<JsValue> for WebError {
    fn from(value: JsValue) -> Self {
        Self::Dom(value.as_string().unwrap_or_else(|| format!("{value:?}")))
    }
}

/// A canvas, its 2D context, and the size bookkeeping between them.
#[derive(Debug)]
pub struct WebSurface {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    /// The size the *application* thinks in.
    logical: Size,
    /// The backing buffer, in device pixels — `logical` times the ratio, which
    /// is what the rasteriser is asked for and what `put_image_data` is handed.
    device: Size,
    /// `devicePixelRatio` at the last resize. Re-read on every resize rather
    /// than cached at startup: dragging a window between a laptop screen and
    /// an external monitor changes it, and a canvas that kept the old one is
    /// blurry until the page is reloaded.
    scale: f32,
    /// The shape last written to the canvas's `cursor` style. See
    /// [`set_cursor`](Self::set_cursor).
    /// [`WebApp::max_scale`].
    max_scale: f32,
    /// A second, off-page canvas: where a reduced-resolution frame lands
    /// before the browser stretches it onto the real one.
    scratch: Option<(HtmlCanvasElement, CanvasRenderingContext2d)>,
    /// The canvas the browser bridge lays over the visible part of a
    /// pinch-zoomed page.
    lens: Option<(HtmlCanvasElement, CanvasRenderingContext2d)>,
    cursor: Cursor,
}

impl WebSurface {
    /// Take over the `<canvas>` with this id.
    ///
    /// # Errors
    ///
    /// [`WebError::NoBrowser`], [`WebError::NoCanvas`] or
    /// [`WebError::NoContext`] — see each.
    pub fn by_id(id: &str) -> Result<Self, WebError> {
        let document = web_sys::window()
            .ok_or(WebError::NoBrowser("window"))?
            .document()
            .ok_or(WebError::NoBrowser("document"))?;
        let canvas: HtmlCanvasElement = document
            .get_element_by_id(id)
            .ok_or_else(|| WebError::NoCanvas(id.to_owned()))?
            .dyn_into()
            .map_err(|_| WebError::NoCanvas(id.to_owned()))?;
        Self::from_canvas(canvas)
    }

    /// Take over a canvas already in hand.
    ///
    /// # Errors
    ///
    /// [`WebError::NoContext`] if the canvas will not give up a 2D context.
    pub fn from_canvas(canvas: HtmlCanvasElement) -> Result<Self, WebError> {
        let context: CanvasRenderingContext2d = canvas
            .get_context("2d")?
            .ok_or(WebError::NoContext)?
            .dyn_into()
            .map_err(|_| WebError::NoContext)?;
        // The canvas attributes are the starting size, in CSS pixels until
        // `resize` has run once and applied the device-pixel ratio to them.
        let logical = Size::new(canvas.width() as f32, canvas.height() as f32);
        Ok(Self {
            canvas,
            context,
            logical,
            device: logical,
            scale: 1.0,
            max_scale: 3.0,
            scratch: None,
            lens: None,
            cursor: Cursor::Default,
        })
    }

    /// The logical size the application should lay out for.
    #[must_use]
    pub const fn logical_size(&self) -> Size {
        self.logical
    }

    /// The backing buffer, in device pixels.
    ///
    /// [`logical_size`](Self::logical_size) times [`scale`](Self::scale),
    /// rounded — the size the rasteriser draws and the canvas holds.
    #[must_use]
    pub const fn device_size(&self) -> Size {
        self.device
    }

    /// The device-pixel ratio in force.
    #[must_use]
    pub const fn scale(&self) -> f32 {
        self.scale
    }

    /// Resize the backing buffer and the CSS box together.
    ///
    /// See the crate doc: this is the one place the device-pixel ratio is
    /// applied, and the CSS size is set as well as the buffer size because
    /// setting only one of them is the difference between a canvas at the
    /// wrong size and a blurry one.
    ///
    /// # Errors
    ///
    /// [`WebError::Dom`] if the style could not be set.
    pub fn resize(&mut self, logical: Size) -> Result<(), WebError> {
        // **The buffer is device pixels; the tree is not.**
        //
        // This spent a while at 1:1 — buffer the same size as the CSS box — and
        // the page was visibly soft on every modern screen, because the browser
        // was upscaling a 1x canvas. It then spent a while with the *tree* laid
        // out in device pixels under a root `Transformed::scale(ratio)`, which
        // is correct in principle and does not survive a repaint boundary: a
        // boundary records into a scene of its own from an identity canvas and
        // composites back through an `Offset`, so the scale was silently
        // dropped for everything inside the page's `Scrollable`.
        //
        // The ratio is applied to the finished scene instead — `Scene::scaled`
        // in `Loop::frame` — which is after compositing, where the command list
        // is flat and there is no boundary left to lose it. So the tree,
        // pointer positions and wheel deltas are all in plain logical points,
        // and `scale()` is read in exactly one place.
        let ratio = web_sys::window()
            .map(|w| w.device_pixel_ratio())
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
            .unwrap_or(1.0) as f32;
        let scale = ratio.clamp(1.0, self.max_scale);
        // `logical` arrives in CSS pixels — it is the window's size — and is
        // kept that way: the tree lays out in logical points, and the ratio is
        // applied to the finished scene on the way to the rasteriser. See the
        // note above `Scene::scaled` in `frame`.
        let device_width = (logical.width * scale).round().max(1.0);
        let device_height = (logical.height * scale).round().max(1.0);
        self.logical = logical;
        self.device = Size::new(device_width, device_height);
        self.scale = scale;

        self.canvas.set_width(device_width as u32);
        self.canvas.set_height(device_height as u32);

        let style = self.canvas.style();
        style.set_property("width", &format!("{}px", logical.width))?;
        style.set_property("height", &format!("{}px", logical.height))?;
        Ok(())
    }

    /// Set the pointer shape over the canvas.
    ///
    /// A canvas is one element, so the browser's own cursor logic — which is
    /// per element — cannot help: without this, a page of tappable rows shows
    /// an arrow over every one of them, and nothing on it looks clickable.
    /// [`Cursor::css_name`] exists for exactly this and had no caller.
    ///
    /// The last shape written is remembered because this runs on every mouse
    /// move, which on a trackpad is a few hundred times a second, and setting
    /// a CSS property is a style invalidation each time. The common case — the
    /// pointer moving *within* one widget — costs a comparison.
    ///
    /// # Errors
    ///
    /// [`WebError::Dom`] if the style could not be set.
    pub fn set_cursor(&mut self, cursor: Cursor) -> Result<(), WebError> {
        if cursor == self.cursor {
            return Ok(());
        }
        self.canvas
            .style()
            .set_property("cursor", cursor.css_name())?;
        self.cursor = cursor;
        Ok(())
    }

    /// Put a straight-alpha RGBA8 buffer of `width` x `height` **device**
    /// pixels onto the canvas.
    ///
    /// # Why the buffer is copied into an `ImageData` rather than wrapped
    ///
    /// `ImageData::new_with_u8_clamped_array_and_sh` copies. There is a
    /// zero-copy shape — construct a `Uint8ClampedArray` view over the wasm
    /// linear memory and hand that to `ImageData` — and it is a trap: any
    /// allocation in wasm can grow the memory, which detaches every existing
    /// view, and the detachment is silent. The copy is a memcpy of the frame,
    /// which for a 1440x900 window is about 5 MB and is not the expensive
    /// part of a frame that just ran a software rasterizer over the same
    /// pixels.
    ///
    /// # Errors
    ///
    /// [`WebError::Dom`] if the browser rejects the buffer — which it does if
    /// `pixels.len()` is not exactly `width * height * 4`.
    pub fn present(&self, pixels: &[u8], width: u32, height: u32) -> Result<(), WebError> {
        let expected = width as usize * height as usize * 4;
        debug_assert_eq!(
            pixels.len(),
            expected,
            "present() got {} bytes for a {width}x{height} frame, wanted {expected}",
            pixels.len()
        );
        let clamped = wasm_bindgen::Clamped(pixels);
        let image = ImageData::new_with_u8_clamped_array_and_sh(clamped, width, height)?;
        self.context.put_image_data(&image, 0.0, 0.0)?;
        Ok(())
    }

    /// Put a frame on screen: `size` pixels, shown `out` pixels large, on the
    /// main canvas or — `lens` — on the canvas the browser bridge lays over
    /// the visible part of a zoomed page.
    fn show(
        &mut self,
        pixels: &[u8],
        size: (u32, u32),
        out: (u32, u32),
        lens: bool,
    ) -> Result<(), WebError> {
        if !lens {
            return if size == out {
                self.present(pixels, size.0, size.1)
            } else {
                self.present_scaled(pixels, size.0, size.1)
            };
        }
        if self.lens.is_none() {
            let canvas: HtmlCanvasElement = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("vieww-lens"))
                .ok_or_else(|| WebError::NoCanvas("vieww-lens".to_owned()))?
                .dyn_into()
                .map_err(|_| WebError::NoCanvas("vieww-lens".to_owned()))?;
            let context: CanvasRenderingContext2d = canvas
                .get_context("2d")?
                .ok_or(WebError::NoContext)?
                .dyn_into()
                .map_err(|_| WebError::NoContext)?;
            self.lens = Some((canvas, context));
        }
        let Some((canvas, context)) = &self.lens else {
            return Err(WebError::NoContext);
        };
        // The backing store is always the size of the reduced frame; CSS,
        // which the bridge sets, stretches it over what the reader sees.
        if canvas.width() != size.0 || canvas.height() != size.1 {
            canvas.set_width(size.0);
            canvas.set_height(size.1);
        }
        let _ = out;
        let clamped = wasm_bindgen::Clamped(pixels);
        let image = ImageData::new_with_u8_clamped_array_and_sh(clamped, size.0, size.1)?;
        context.put_image_data(&image, 0.0, 0.0)?;
        Ok(())
    }

    /// Where a pointer event is, in the canvas's logical pixels — from the
    /// event's client position, because with the browser bridge the event's
    /// target may be an element lying over the canvas rather than the canvas.
    fn local(&self, client_x: f64, client_y: f64) -> Offset {
        let rect = self.canvas.get_bounding_client_rect();
        Offset::new(
            (client_x - rect.left()) as f32,
            (client_y - rect.top()) as f32,
        )
    }

    /// Put a frame that is smaller than the canvas on screen, stretched to
    /// fill it.
    ///
    /// `put_image_data` cannot scale, so the pixels go to a scratch canvas of
    /// their own size and `drawImage` stretches that over the real one — the
    /// browser's compositor does the stretching, not this crate.
    ///
    /// # Errors
    ///
    /// [`WebError`] if the scratch canvas cannot be made or the browser
    /// rejects the buffer.
    pub fn present_scaled(
        &mut self,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<(), WebError> {
        if self.scratch.is_none() {
            let document = web_sys::window()
                .and_then(|w| w.document())
                .ok_or(WebError::NoBrowser("document"))?;
            let canvas: HtmlCanvasElement = document
                .create_element("canvas")?
                .dyn_into()
                .map_err(|_| WebError::NoCanvas("scratch".to_owned()))?;
            let context: CanvasRenderingContext2d = canvas
                .get_context("2d")?
                .ok_or(WebError::NoContext)?
                .dyn_into()
                .map_err(|_| WebError::NoContext)?;
            self.scratch = Some((canvas, context));
        }
        let Some((canvas, context)) = &self.scratch else {
            return Err(WebError::NoContext);
        };
        if canvas.width() != width || canvas.height() != height {
            canvas.set_width(width);
            canvas.set_height(height);
        }
        let clamped = wasm_bindgen::Clamped(pixels);
        let image = ImageData::new_with_u8_clamped_array_and_sh(clamped, width, height)?;
        context.put_image_data(&image, 0.0, 0.0)?;
        self.context
            .draw_image_with_html_canvas_element_and_dw_and_dh(
                canvas,
                0.0,
                0.0,
                f64::from(self.device.width),
                f64::from(self.device.height),
            )?;
        Ok(())
    }
}

/// A vieww application running in a browser.
///
/// # The shape, and why it is not `App::run` like the desktop one
///
/// `vieww-platform-winit`'s `App::run` takes the thread and does not return —
/// which is what a native event loop is. A browser has one event loop and it
/// is not ours: blocking it is how a tab stops responding. So the web
/// equivalent *mounts* and returns, having registered a
/// `requestAnimationFrame` callback and the DOM listeners, and the browser
/// calls back in.
///
/// That difference is why [`mount`](Self::mount) returns a [`WebHandle`]
/// rather than a report: the application is still running when the function
/// returns, and the handle is how it is stopped.
#[derive(Debug)]
pub struct WebApp {
    surface: WebSurface,
    background: Color,
    fill_window: bool,
    adaptive_resolution: bool,
    browser_bridge: bool,
    /// `Some(software)` when the graphics-card path was asked for.
    #[cfg(feature = "webgpu")]
    gpu: Option<bool>,
}

/// A mounted application. Dropping it stops the frame loop.
///
/// Kept alive by whoever mounted the app. Dropping the handle cancels the
/// pending animation frame and releases the DOM listeners — a `WebHandle`
/// that is created and immediately dropped mounts an application that renders
/// exactly nothing, which is a surprising-but-correct consequence of tying
/// the lifetime to a value rather than leaking it.
pub struct WebHandle {
    inner: Rc<RefCell<Loop>>,
}

impl core::fmt::Debug for WebHandle {
    /// The loop behind the handle is borrowed by the frame callback whenever a
    /// frame is in flight, so printing its contents could panic. A handle has
    /// no state a caller can act on anyway — it is alive or it is dropped.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WebHandle").finish_non_exhaustive()
    }
}

impl WebHandle {
    /// Stop the frame loop and release the listeners.
    ///
    /// Idempotent, and what [`Drop`] calls.
    pub fn stop(&self) {
        self.inner.borrow_mut().stop();
    }
}

impl Drop for WebHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

thread_local! {
    /// What the browser's translator has turned each of the application's
    /// strings into: original → translation. Filled by the browser bridge.
    static TRANSLATIONS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// `text` as the browser's page translator last rendered it, or `text`
/// itself where it has not been translated.
///
/// The browser bridge ([`WebApp::browser_bridge`]) shows every label to the
/// browser as real text. When the reader translates the page, the browser
/// rewrites that text, the bridge reads the new words back, records them
/// here and rebuilds the application. An application that passes its strings
/// through this function on the way into a `Text` is therefore redrawn in
/// the reader's language; one that does not is unaffected.
#[must_use]
pub fn translated(text: &str) -> String {
    TRANSLATIONS.with(|table| {
        table
            .borrow()
            .get(text)
            .cloned()
            .unwrap_or_else(|| text.to_owned())
    })
}

thread_local! {
    static TRANSLATION_LISTENERS: RefCell<Vec<Box<dyn Fn()>>> = const { RefCell::new(Vec::new()) };
}

/// Call `listener` whenever [`translated`] starts answering differently.
///
/// A translation changes what a string *says*, which nothing in the widget
/// tree is subscribed to. The application says here how to rebuild — usually
/// by bumping a signal its root reads.
pub fn on_translated(listener: impl Fn() + 'static) {
    TRANSLATION_LISTENERS.with(|all| all.borrow_mut().push(Box::new(listener)));
}

/// Record that the page now shows `from` as `to`. `from` may itself be a
/// translation (the reader switched language, or switched back).
fn record_translation(from: &str, to: &str) {
    TRANSLATIONS.with(|table| {
        let mut table = table.borrow_mut();
        let original = table
            .iter()
            .find(|(_, shown)| shown.as_str() == from)
            .map_or_else(|| from.to_owned(), |(original, _)| original.clone());
        if original == to {
            table.remove(&original);
        } else {
            table.insert(original, to.to_owned());
        }
    });
}

/// How often, at most, the page's hidden HTML is brought up to date while
/// the application keeps changing.
const BRIDGE_SYNC_MS: f64 = 120.0;

/// The least time a reduced-resolution frame stands before it is redrawn
/// sharp; a device whose sharp frame is slow waits longer (see `frame`).
const SETTLE_MS: f64 = 70.0;
/// A changed frame within this long of the last one's end is part of a
/// motion.
const MOTION_GAP_MS: f64 = 50.0;
/// The longest a full-resolution frame may take and still be drawn at once
/// for a lone change. Past this the wait is felt more than a soft frame
/// that sharpens; under it, a soft frame is a flicker the reader did not
/// need to see.
const LONE_FRAME_MS: f64 = 120.0;
/// What a frame in motion may spend rasterising, leaving the rest of 16.7 ms
/// for the build, the copy to the canvas and the browser.
const FRAME_BUDGET_MS: f64 = 10.0;

/// `performance.now()`, or 0 where there is no clock to read.
fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}

/// The Rust half of the browser bridge's state.
struct BridgeState {
    mirror: bridge::Mirror,
    /// Kept alive for as long as the page may call it.
    _callback: Closure<dyn FnMut(String, String, String, f64)>,
    /// The application changed since the page was last told.
    dirty: bool,
    last_sync_ms: f64,
}

/// The per-frame state the `requestAnimationFrame` closure owns.
struct Loop {
    driver: FrameDriver,
    renderer: NativeRenderer,
    surface: WebSurface,
    background: Color,
    /// The registered callback, kept so it can be cancelled.
    animation_frame: Option<i32>,
    /// The closure itself, kept alive: a `Closure` dropped while the browser
    /// still holds a reference to it is a use-after-free, and the usual
    /// workaround (`Closure::forget`) leaks it for the life of the page. This
    /// keeps it exactly as long as the loop is running.
    callback: Option<Closure<dyn FnMut(f64)>>,
    /// DOM listeners, kept alive for the same reason.
    listeners: Vec<Listener>,
    running: bool,
    /// `performance.now()` at the first frame, so frame times are relative to
    /// the application starting rather than to the page loading.
    origin: Option<f64>,
    /// Time since the first frame, updated once per frame and read by the
    /// event listeners.
    ///
    /// Events are stamped with this rather than with a fresh
    /// `performance.now()` because `std::time::Instant` panics on wasm and
    /// because a gesture's velocity should be measured on the same clock the
    /// frames are — see `PointerEvent::timestamp`. It is one frame stale at
    /// worst, which is the same staleness a native platform's event queue
    /// introduces.
    elapsed: Duration,
    /// The last position seen per pointer, so a move can report its delta.
    last_pointer: BTreeMap<PointerId, Offset>,
    /// Whether anything has been put on the canvas yet. See `frame`.
    presented: bool,
    /// [`WebApp::adaptive_resolution`].
    adaptive: bool,
    /// The fraction of full resolution a frame in motion is drawn at; steered
    /// frame by frame towards what fits the frame budget.
    motion: f32,
    /// Whether the frame on the canvas was drawn below full resolution.
    soft: bool,
    /// What a full-resolution frame costs to rasterise here, as last measured.
    full_cost_ms: f64,
    /// `performance.now()` when the last presented frame finished.
    last_present_ms: f64,
    /// The browser bridge, when [`WebApp::browser_bridge`] asked for it.
    bridge: Option<BridgeState>,
    /// The graphics-card path, when [`WebApp::gpu`] asked for it.
    #[cfg(feature = "webgpu")]
    gpu: Option<gpu::Gpu>,
    /// Where the reader has pinch-zoomed to, if anywhere.
    zoom: Option<bridge::Zoom>,
    /// Draw the next frame whether or not the application changed: the
    /// zoom did, or the text scale, or a translation arrived.
    force: bool,
    /// A mouse press that began on selectable text: its position, and
    /// whether the pointer has since moved far enough to be a selection.
    text_press: Option<(PointerId, Offset, bool)>,
    /// `FrameDriver::scene_rebuilds` at the last present, so an unchanged
    /// frame can be skipped. See `frame`.
    last_rebuild: u64,
}

impl Loop {
    fn stop(&mut self) {
        self.running = false;
        if let (Some(handle), Some(window)) = (self.animation_frame.take(), web_sys::window()) {
            let _ = window.cancel_animation_frame(handle);
        }
        self.callback = None;
        self.listeners.clear();
    }

    /// Lay out, paint, rasterize and present one frame.
    /// Bring the page's hidden HTML up to date, if the application has
    /// changed and it has not just been done.
    fn sync_bridge(&mut self, now_ms: f64) {
        let Some(bridge) = &mut self.bridge else {
            return;
        };
        if !bridge.dirty || now_ms - bridge.last_sync_ms < BRIDGE_SYNC_MS {
            return;
        }
        bridge.dirty = false;
        bridge.last_sync_ms = now_ms;
        let json = bridge
            .mirror
            .serialise(&self.driver.semantics(), self.driver.renders());
        bridge::vw_bridge_sync(&json);
    }

    /// Something happened in the page's hidden HTML.
    fn bridge_event(&mut self, kind: &str, id: &str, text: &str, number: f64) {
        let at = self.elapsed;
        let node = self.bridge.as_ref().and_then(|b| b.mirror.lookup(id));
        let key = |named: NamedKey| KeyEvent::named(named, at);
        match kind {
            // The real input is where the editing happens. Make the field
            // say what the input says, with the caret where the input's is.
            "input" => {
                let Some(node) = node else { return };
                self.driver.set_focus(Some(node));
                // Select everything by intent, not by walking the caret:
                // End and Home are answered from the laid-out text, which
                // is a frame behind when two edits arrive in one frame, and
                // a selection made from it would leave the newest character
                // outside.
                let platform = vieww_foundation::TargetPlatform::current();
                self.driver.handle_key(
                    &KeyEvent::character("a", at).with_modifiers(Modifiers::shortcut_for(platform)),
                );
                if text.is_empty() {
                    self.driver.handle_key(&key(NamedKey::Backspace));
                } else {
                    self.driver.handle_ime(&ImeEvent::commit(text));
                }
                self.place_caret(number, text.chars().count());
            }
            "caret" => {
                let Some(node) = node else { return };
                self.driver.set_focus(Some(node));
                self.place_caret(number, usize::MAX);
            }
            "focus" => {
                if let Some(node) = node {
                    self.driver.set_focus(Some(node));
                }
            }
            "key" => {
                let named = if text == "Enter" {
                    NamedKey::Enter
                } else {
                    NamedKey::Escape
                };
                self.driver.handle_key(&key(named));
            }
            "activate" => {
                if let Some(node) = node {
                    self.driver
                        .handle_semantic_action(node, vieww_render::SemanticAction::Activate);
                }
            }
            "translate" => {
                if let Some((from, to)) = text.split_once('\u{1}') {
                    record_translation(from, to);
                    TRANSLATION_LISTENERS.with(|all| {
                        for listener in all.borrow().iter() {
                            listener();
                        }
                    });
                }
            }
            "textscale" => {
                let scale = number as f32;
                if scale.is_finite() && scale > 0.0 {
                    let mut accessibility = self.driver.accessibility();
                    accessibility.text_scale = scale;
                    self.driver.set_accessibility(accessibility);
                }
            }
            "viewport" => {
                self.zoom = bridge::Zoom::parse(text);
            }
            _ => return,
        }
        self.force = true;
        if let Some(bridge) = &mut self.bridge {
            bridge.dirty = true;
        }
    }

    /// Put the focused field's caret `index` characters in. `len` is the
    /// field's length when it is known, to skip the walk when the caret is
    /// already at the end.
    fn place_caret(&mut self, index: f64, len: usize) {
        let index = index.max(0.0) as usize;
        if index >= len {
            return;
        }
        let at = self.elapsed;
        self.driver.handle_key(&KeyEvent::named(NamedKey::Home, at));
        // Bounded: a field is a line of text, not a document.
        for _ in 0..index.min(4096) {
            self.driver
                .handle_key(&KeyEvent::named(NamedKey::ArrowRight, at));
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let origin = *self.origin.get_or_insert(now_ms);
        let elapsed = Duration::from_secs_f64(((now_ms - origin).max(0.0)) / 1000.0);
        self.elapsed = elapsed;

        // **The pipeline, not just the pointers.** This used to call
        // `tick_pointers` and then ask for the scene, which runs neither the
        // animate phase nor the rebuild: signals written by an event handler
        // never reached the tree, animations never advanced, and the page
        // presented the same first frame for ever while every listener
        // underneath it worked perfectly. `draw_frame_at` is animate → build →
        // layout → paint → composite, and it calls `tick_pointers` itself as
        // the first half of its build phase, which is why that call is gone
        // rather than moved.
        //
        // Every frame, unconditionally, because `requestAnimationFrame` is
        // already the browser's own "when it is worth drawing" — the frame
        // scheduling a native loop does with `frame_deadline` is done for us
        // here, and a tab that is not visible is not called back at all.
        self.driver.draw_frame_at(elapsed);

        // **Nothing was repainted, so present nothing.** A canvas keeps its
        // pixels between frames, while `requestAnimationFrame` fires sixty
        // times a second whether or not the page moved — so without this an
        // idle page rasterises the whole window sixty times a second, which is
        // a battery bug rather than a frame rate.
        //
        // The question is asked of `scene_rebuilds`, which counts flattening
        // passes: it goes up exactly when something repainted, and it is a
        // counter rather than a flag, so a frame that rebuilt twice cannot be
        // mistaken for one that rebuilt none. `damage` was the first thing
        // tried here and is the wrong question — it is empty on a frame that
        // rebuilt the whole scene, so the page drew once and then froze while
        // the loop kept running and every event kept arriving.
        //
        // `presented` covers the first frame, which has to reach the canvas
        // before "unchanged" can mean "already on screen".
        self.sync_bridge(now_ms);

        let rebuilds = self.driver.scene_rebuilds();
        #[cfg(feature = "webgpu")]
        if let Some(gpu) = &mut self.gpu {
            // The frame on screen may be incomplete (the device was lost),
            // or the GPU has just proved itself: draw it again either way.
            if gpu.lost() || gpu.poll_check() {
                self.force = true;
            }
        }
        let forced = std::mem::take(&mut self.force);
        if self.presented && rebuilds == self.last_rebuild && !self.driver.is_animating() && !forced
        {
            // Nothing moved. If the last frame went out at reduced resolution
            // (see `adaptive_resolution`), this is where it is redrawn sharp:
            // once, after the motion has been still for a moment.
            // How long to wait depends on what the sharp frame costs: where
            // it is quick it can follow at once, and where it is slow it must
            // not land in the pause between two movements of one gesture.
            let settle = (self.full_cost_ms * 1.5).clamp(SETTLE_MS, 320.0);
            if self.soft && now_ms - self.last_present_ms > settle {
                self.render(1.0, now_ms);
            }
            return;
        }
        self.last_rebuild = rebuilds;
        if let Some(bridge) = &mut self.bridge {
            bridge.dirty = true;
        }
        // With `adaptive_resolution`: a frame that follows the last one
        // closely is part of a motion — a scroll, a transition, a pinch —
        // and is drawn at the resolution this device has shown it can afford,
        // then redrawn sharp above once the screen has been still for
        // `SETTLE_MS`. A lone change — a tap, a resize, a zoom step — is drawn
        // sharp straight away wherever a full frame is quick enough not to be
        // felt, so it never passes through a soft frame it did not need.
        let moving = self.presented && now_ms - self.last_present_ms < MOTION_GAP_MS;
        let factor = if !self.adaptive {
            1.0
        } else if moving || self.full_cost_ms > LONE_FRAME_MS {
            self.motion
        } else {
            1.0
        };
        self.render(factor, now_ms);
    }

    /// The lowest share of full resolution a frame in motion may be drawn at.
    ///
    /// One and a half raster pixels per logical point: on a 3x phone that is
    /// half resolution, where moving text is soft but not smeared. Only a
    /// device that cannot hold twenty frames a second even there goes down
    /// to one pixel per point, below which text stops being legible.
    fn motion_floor(&self, full: f32) -> f32 {
        let gentle = (1.5 / full).min(1.0);
        let cost_there = self.full_cost_ms * f64::from(gentle * gentle);
        if cost_there > 50.0 {
            (1.0 / full).min(1.0)
        } else {
            gentle
        }
    }

    /// Rasterise the current scene at `factor` of the surface's resolution
    /// and present it. `factor` 1.0 is the plain path: one buffer the size of
    /// the canvas, handed to `put_image_data`. Below 1.0 the scene is
    /// rasterised into a smaller buffer and the browser stretches it over the
    /// canvas, which costs `factor²` of the pixels.
    fn render(&mut self, factor: f32, now_ms: f64) {
        // **The whole scene, not the damage-culled one.** `damage_culled_scene`
        // is for a backend that presents the damaged rectangle into a surface
        // it keeps; this one rasterises into a fresh buffer and hands the
        // *entire* buffer to `put_image_data`, so anything culled out is not
        // "left as it was", it is painted over with transparent black. Taking
        // the culled scene here drew the page on the first frame and erased it
        // on the second, which looks exactly like a mount that failed.
        //
        // Presenting only the damaged rectangle — `put_image_data`'s dirty-rect
        // overload, against a buffer rasterised at that size — is the version
        // of this that would let the cull pay off. It needs the rasteriser to
        // be given an origin, which it cannot be told today.
        let scene = self.driver.scene();
        // **The device-pixel ratio is applied here, to the finished scene.**
        //
        // The tree is laid out in logical points, so its commands are in
        // logical points; the canvas is `scale` times that in each direction.
        // `Scene::scaled` maps the flat, already-composited command list into
        // device space — glyph outlines included, which is where the sharpness
        // comes from — and is the one place in this backend that knows about
        // the ratio at all. Doing it in the *tree*, under a root
        // `Transformed::scale`, is the version that does not work: a repaint
        // boundary records from an identity canvas and composites back through
        // an offset, so a scale above one is dropped for everything inside it.
        // Zoomed in, only what the reader can see is drawn, at the zoomed
        // resolution, into the lens canvas the bridge has laid over it. The
        // pixel count is the screen's either way.
        let zoom = self.zoom;
        let full = match zoom {
            Some(z) => (self.surface.scale() * z.scale).min(self.surface.max_scale.max(1.0)),
            None => self.surface.scale(),
        };
        let (view, origin) = match zoom {
            Some(z) => (Size::new(z.width, z.height), Offset::new(z.left, z.top)),
            None => (self.surface.logical_size(), Offset::ZERO),
        };
        let factor = factor.clamp(self.motion_floor(full), 1.0);
        let soft = factor < 0.999;
        let scale = if soft { full * factor } else { full };
        let out_width = (view.width * full).round().max(1.0) as u32;
        let out_height = (view.height * full).round().max(1.0) as u32;
        let device_width = (view.width * scale).round().max(1.0) as u32;
        let device_height = (view.height * scale).round().max(1.0) as u32;
        #[cfg(feature = "webgpu")]
        if let Some(gpu) = &mut self.gpu {
            // The GPU draws whole, unzoomed frames at full resolution; it
            // has no use for the reduced resolution the CPU needs in motion.
            if zoom.is_none() && gpu.ready() && gpu.proven() {
                let whole = scene.scaled(full);
                if gpu.draw(&whole, (out_width, out_height), view, self.background) {
                    self.presented = true;
                    self.soft = false;
                    self.last_present_ms = now().max(now_ms);
                    return;
                }
            } else {
                gpu.hide();
            }
        }
        let scene = scene.scaled(scale);
        let scene = if origin == Offset::ZERO {
            scene
        } else {
            let mut shifted = vieww_paint::Scene::new();
            shifted.append(
                &scene,
                Transform::translate(Offset::new(-origin.dx * scale, -origin.dy * scale)),
            );
            shifted
        };
        let started = now();

        match self
            .renderer
            .render_to_pixels(&scene, device_width, device_height, self.background)
        {
            Ok((pixels, _report)) => {
                let shown = self.surface.show(
                    pixels.data(),
                    (device_width, device_height),
                    (out_width, out_height),
                    zoom.is_some(),
                );
                #[cfg(feature = "webgpu")]
                if let Some(gpu) = &mut self.gpu {
                    // The first whole, sharp frame the CPU draws is also
                    // drawn on the GPU, unseen, and the two are compared.
                    if !soft && zoom.is_none() && gpu.ready() && !gpu.proven() {
                        gpu.begin_check(
                            &scene,
                            (device_width, device_height),
                            view,
                            self.background,
                            pixels.data(),
                        );
                    }
                }
                if shown.is_ok() {
                    self.presented = true;
                    self.soft = soft;
                    // The clock when this frame *finished*: a frame that took
                    // 300 ms is still part of the motion the next one continues.
                    self.last_present_ms = now().max(now_ms);
                    if self.adaptive {
                        // Steer the motion resolution by what this frame cost:
                        // down quickly when a frame overran its 16.7 ms, up
                        // slowly when there was room to spare.
                        let cost = now() - started;
                        let per_full = cost / f64::from(factor * factor);
                        self.full_cost_ms = if self.full_cost_ms > 0.0 {
                            self.full_cost_ms * 0.5 + per_full * 0.5
                        } else {
                            per_full
                        };
                        let affordable = (FRAME_BUDGET_MS / per_full.max(0.01)).sqrt() as f32;
                        self.motion = if affordable < self.motion {
                            affordable
                        } else {
                            self.motion + (affordable - self.motion) * 0.2
                        }
                        .clamp(self.motion_floor(full), 1.0);
                    }
                }
            }
            Err(_error) => {
                // A frame that failed to rasterize is a bug in the scene, not
                // a reason to stop the loop: the next frame usually renders,
                // and a stopped loop is a frozen page with no clue in it.
                // The error is dropped rather than logged because this crate
                // does not own the application's logging.
            }
        }
    }
}

/// A DOM listener that removes itself when dropped.
struct Listener {
    target: web_sys::EventTarget,
    kind: &'static str,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.kind, self.closure.as_ref().unchecked_ref());
    }
}

impl WebApp {
    /// An application that will draw onto `surface`.
    #[must_use]
    pub const fn new(surface: WebSurface) -> Self {
        Self {
            surface,
            background: Color::WHITE,
            fill_window: false,
            adaptive_resolution: false,
            browser_bridge: false,
            #[cfg(feature = "webgpu")]
            gpu: None,
        }
    }

    /// Follow the browser window's size rather than the canvas's own.
    ///
    /// Off by default, because a canvas placed inside a page has a size its
    /// author chose and a backend that overrode it would be taking a decision
    /// that is not its to take. Turned on, the surface and the frame driver are
    /// resized together on every `resize` event — which is the only way a vieww
    /// tree learns that a browser window changed shape, there being no
    /// `WindowEvent::Resized` here to route.
    #[must_use]
    pub const fn fill_window(mut self, fill: bool) -> Self {
        self.fill_window = fill;
        self
    }

    /// The colour behind everything the widget tree draws.
    /// Draw each changed frame at whatever resolution fits the frame budget
    /// on this device, and redraw at full resolution once the screen has been
    /// still for a moment.
    ///
    /// The rasteriser's cost is the number of pixels, and a phone's canvas
    /// has seven to nine times the pixels of its logical size. Without this a
    /// frame that takes 100 ms is shown at full sharpness ten times a second;
    /// with it the same phone scrolls smoothly and slightly soft, and is
    /// pixel-exact again a moment after it comes to rest. Off by default,
    /// because a frame at rest is the only kind the pixel-equality tests see
    /// and they are owed the plain path.
    #[must_use]
    pub const fn adaptive_resolution(mut self, adaptive: bool) -> Self {
        self.adaptive_resolution = adaptive;
        self
    }

    /// Draw frames on the graphics card where the browser has WebGPU, and on
    /// the CPU rasteriser everywhere else — decided frame by frame, so a
    /// browser without WebGPU, a lost device, or a frame the GPU planner
    /// cannot draw all simply get the CPU's pixels.
    ///
    /// `software` also accepts a software adapter (SwiftShader, llvmpipe),
    /// which is slower than this crate's own rasteriser and is for tests.
    ///
    /// The page must load `vieww-hal/web/vieww-gpu-web.js` as the
    /// `vieww_gpu_web` module and call its `attach` with the wasm exports.
    #[cfg(feature = "webgpu")]
    #[must_use]
    pub const fn gpu(mut self, software: bool) -> Self {
        self.gpu = Some(software);
        self
    }

    /// Keep an invisible HTML document in step with the application, so the
    /// browser's own features work on a canvas: text selection, copy, find
    /// in page, screen readers and reader mode; the phone keyboard, IME,
    /// paste, autofill and password managers in text fields; the reader's
    /// default font size; page translation (see [`translated`]); and a sharp
    /// redraw under pinch zoom.
    ///
    /// Off by default: it adds elements to the page, and it moves text
    /// editing from the key events this crate translates to a real
    /// `<input>`, which is the only thing a phone will raise a keyboard for.
    #[must_use]
    pub const fn browser_bridge(mut self, bridge: bool) -> Self {
        self.browser_bridge = bridge;
        self
    }

    /// The most raster pixels per logical point the surface will use.
    ///
    /// The default, 3, bounds the cost on phones that report a ratio of 4 or
    /// more. Raise it for an application that should stay sharp when the
    /// reader zooms the page: browser zoom raises `devicePixelRatio` and
    /// shrinks the window by the same factor, so the canvas keeps the same
    /// number of device pixels and only this cap makes it blur.
    #[must_use]
    pub fn max_scale(mut self, max: f32) -> Self {
        self.surface.max_scale = max.max(1.0);
        self
    }

    #[must_use]
    pub const fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }

    /// Mount, with the driver in hand before the first frame.
    ///
    /// The web counterpart of `vieww_platform_winit::App::run`'s closure, and
    /// needed for the same reasons: a [`ScrollController`] has to be attached
    /// to the driver's tickers or a fling stops dead when the finger lifts, an
    /// application's signals have to be created on *this* tree's runtime to
    /// mark anything pending, and the root has to be set through
    /// [`FrameDriver::set_root`] so it is republished under
    /// `Inherited<ViewMetrics>`.
    ///
    /// [`mount`](Self::mount) is this with a closure that only sets the root.
    ///
    /// [`ScrollController`]: https://docs.rs/vieww-element
    ///
    /// # Errors
    ///
    /// [`WebError::NoBrowser`] if there is no `window`, and anything
    /// [`WebSurface::resize`] can fail with.
    pub fn mount_with(
        mut self,
        build: impl FnOnce(&mut FrameDriver),
    ) -> Result<WebHandle, WebError> {
        let window = web_sys::window().ok_or(WebError::NoBrowser("window"))?;
        let logical = if self.fill_window {
            window_size(&window).unwrap_or_else(|| self.surface.logical_size())
        } else {
            self.surface.logical_size()
        };
        self.surface.resize(logical)?;
        // The driver gets the **logical** size — CSS pixels, the window's own
        // size. The buffer is that times the device-pixel ratio, and the ratio
        // is applied to the scene rather than to the tree; see `Loop::frame`.
        let surface = self.surface.logical_size();

        let mut driver = FrameDriver::new(surface);
        build(&mut driver);

        let inner = Rc::new(RefCell::new(Loop {
            driver,
            renderer: NativeRenderer::new(),
            surface: self.surface,
            background: self.background,
            animation_frame: None,
            callback: None,
            listeners: Vec::new(),
            running: true,
            origin: None,
            elapsed: Duration::ZERO,
            last_pointer: BTreeMap::new(),
            presented: false,
            adaptive: self.adaptive_resolution,
            motion: 1.0,
            soft: false,
            full_cost_ms: 0.0,
            last_present_ms: 0.0,
            bridge: None,
            #[cfg(feature = "webgpu")]
            gpu: self.gpu.map(gpu::Gpu::new),
            zoom: None,
            force: false,
            text_press: None,
            last_rebuild: 0,
        }));

        install_accessibility_listeners(&inner, &window)?;
        install_pointer_listeners(&inner, &window)?;
        install_pointer_out_listener(&inner, &window)?;
        install_wheel_listener(&inner, &window)?;
        install_key_listeners(&inner, &window)?;
        if self.fill_window {
            install_resize_listener(&inner, &window)?;
        }
        if self.browser_bridge {
            install_bridge(&inner);
        }
        schedule(&inner, &window);
        Ok(WebHandle { inner })
    }

    /// Mount `root` and start the frame loop.
    ///
    /// Returns as soon as the first frame is scheduled — see [`WebApp`] on
    /// why this does not block. Keep the returned [`WebHandle`] alive for as
    /// long as the application should run.
    ///
    /// # Errors
    ///
    /// [`WebError::NoBrowser`] if there is no `window`, and anything
    /// [`WebSurface::resize`] can fail with.
    pub fn mount(self, root: impl Into<WidgetNode>) -> Result<WebHandle, WebError> {
        self.mount_with(move |driver| driver.set_root(root))
    }
}

/// Register the next animation frame, and the closure that will register the
/// one after it.
///
/// The recursion is the standard `requestAnimationFrame` shape and the part
/// worth reading twice: the closure holds an `Rc` to the loop, and the loop
/// holds the closure, which is a cycle. It is broken by [`Loop::stop`]
/// clearing `callback` — not by `Drop`, which cannot run while the cycle
/// exists. That is why [`WebHandle::drop`] calls `stop` rather than relying
/// on the refcount.
fn schedule(inner: &Rc<RefCell<Loop>>, window: &web_sys::Window) {
    let weak = Rc::downgrade(inner);
    let closure = Closure::wrap(Box::new(move |now: f64| {
        let Some(inner) = weak.upgrade() else { return };
        // The borrow is released before scheduling the next frame: a frame
        // whose widget code re-enters this loop would otherwise panic on a
        // double borrow, and it can, through an event handler that requests
        // a redraw.
        let still_running = {
            let mut guard = inner.borrow_mut();
            if !guard.running {
                false
            } else {
                guard.animation_frame = None;
                guard.frame(now);
                true
            }
        };
        if still_running {
            if let Some(window) = web_sys::window() {
                schedule(&inner, &window);
            }
        }
    }) as Box<dyn FnMut(f64)>);

    let handle = window
        .request_animation_frame(closure.as_ref().unchecked_ref())
        .ok();
    let mut guard = inner.borrow_mut();
    guard.animation_frame = handle;
    guard.callback = Some(closure);
}

/// The browser's reduced-motion and contrast preferences, pushed into the
/// frame driver (FW-02 / WEB-01).
///
/// The page's stylesheet already honours `prefers-reduced-motion` for the DOM
/// it owns; the canvas is drawn by the framework, which only knows what
/// `FrameDriver::set_accessibility` tells it. So this reads both media queries
/// once at mount and again on each query's `change` event — a person flipping
/// the OS setting with the page open sees the canvas settle, no reload — and
/// every animation in the tree goes through the same ticker path the native
/// platforms use (`Tickers::set_reduce_motion`).
///
/// A browser without `matchMedia` (or one that rejects the query) leaves the
/// default, "nothing requested", in force.
fn install_accessibility_listeners(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    let query = |text: &str| window.match_media(text).ok().flatten();
    let reduced = query("(prefers-reduced-motion: reduce)");
    let contrast = query("(prefers-contrast: more)");

    let read: Rc<dyn Fn() -> vieww_foundation::Accessibility> = {
        let (reduced, contrast) = (reduced.clone(), contrast.clone());
        Rc::new(move || {
            vieww_foundation::Accessibility::from_media_queries(
                reduced
                    .as_ref()
                    .is_some_and(web_sys::MediaQueryList::matches),
                contrast
                    .as_ref()
                    .is_some_and(web_sys::MediaQueryList::matches),
            )
        })
    };
    inner.borrow_mut().driver.set_accessibility(read());

    for list in [reduced, contrast].into_iter().flatten() {
        let weak = Rc::downgrade(inner);
        let read = Rc::clone(&read);
        let closure = Closure::wrap(Box::new(move |_event: web_sys::Event| {
            let Some(inner) = weak.upgrade() else { return };
            // Both queries are re-read, not just the one that fired: the value
            // is one struct, and the other half may have moved in the same
            // settings change.
            inner.borrow_mut().driver.set_accessibility(read());
        }) as Box<dyn FnMut(web_sys::Event)>);
        let target: web_sys::EventTarget = list.into();
        target.add_event_listener_with_callback("change", closure.as_ref().unchecked_ref())?;
        inner.borrow_mut().listeners.push(Listener {
            target,
            kind: "change",
            closure,
        });
    }
    Ok(())
}

/// Pointer events, translated into vieww's own.
///
/// Pointer events rather than mouse events, deliberately: a browser delivers
/// touch, pen and mouse through one `PointerEvent` API with a `pointerId` per
/// contact, which is exactly the shape `vieww_foundation::PointerEvent`
/// already has. Listening for `mousedown` instead would make a two-finger
/// gesture arrive as one confused cursor.
fn install_pointer_listeners(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    for kind in ["pointerdown", "pointermove", "pointerup", "pointercancel"] {
        let weak = Rc::downgrade(inner);
        let closure = Closure::wrap(Box::new(move |event: web_sys::Event| {
            let Some(inner) = weak.upgrade() else { return };
            let Ok(pointer) = event.dyn_into::<DomPointerEvent>() else {
                return;
            };
            let mut guard = inner.borrow_mut();
            // `offsetX`/`offsetY` are already relative to the target element
            // and already in CSS (logical) pixels, which is the space the tree
            // is laid out in — so nothing is multiplied by the device pixel
            // ratio here. The ratio is applied to the finished scene instead;
            // see `Loop::frame`.
            let position = guard
                .surface
                .local(f64::from(pointer.client_x()), f64::from(pointer.client_y()));
            let id = PointerId(pointer.pointer_id() as u64);
            // A mouse press on selectable text (the browser bridge's) may be
            // the start of a selection. The application gets the press, and
            // then either a release where it began — a click — or a cancel:
            // never the drag, which belongs to the browser.
            let mut kind = kind;
            let mut position = position;
            let on_text = pointer
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|e| matches!(e.closest("[data-vw-text]"), Ok(Some(_))));
            if kind == "pointerdown" && on_text && pointer.pointer_type() == "mouse" {
                guard.text_press = Some((id, position, false));
            } else if let Some((pressed, origin, moved)) = guard.text_press {
                if pressed == id {
                    match kind {
                        "pointermove" => {
                            let far = (position.dx - origin.dx).abs() > 4.0
                                || (position.dy - origin.dy).abs() > 4.0;
                            guard.text_press = Some((pressed, origin, moved || far));
                            return;
                        }
                        "pointerup" => {
                            guard.text_press = None;
                            position = origin;
                            if moved {
                                kind = "pointercancel";
                            }
                        }
                        _ => guard.text_press = None,
                    }
                }
            }
            let timestamp = guard.elapsed;
            // `previous` for a move: the framework computes `delta` from it,
            // and a delta measured against the wrong origin is what makes a
            // fling's velocity wrong — see `PointerEvent::timestamp`'s doc.
            let previous = guard.last_pointer.get(&id).copied().unwrap_or(position);
            let event = match kind {
                "pointerdown" => PointerEvent::down(id, position, timestamp),
                "pointermove" => PointerEvent::moved(id, previous, position, timestamp),
                "pointerup" => PointerEvent::up(id, position, timestamp),
                _ => PointerEvent::cancel(id, position, timestamp),
            }
            .with_kind(device_kind(&pointer))
            .with_modifiers(modifiers_of_mouse(&pointer));

            if kind == "pointerup" || kind == "pointercancel" {
                guard.last_pointer.remove(&id);
            } else {
                guard.last_pointer.insert(id, position);
            }
            guard.driver.handle_pointer(&event);

            // **Hover, which is not a pointer event.** `handle_pointer` routes
            // presses and drags; what is *under* an unpressed cursor is a
            // separate question, and the driver has to be asked it or nothing
            // on the page ever looks hovered. Without this a `Pressable` built
            // from `Sense` sees `hover: 0.0` for ever, and every hover state on
            // a page renders as dead paint.
            //
            // Mouse and pen only: a finger has no hover, and telling the tree
            // that a touch is hovering leaves a highlight behind after the
            // finger lifts.
            if kind == "pointermove" && event.kind != PointerDeviceKind::Touch {
                guard.driver.handle_hover(Some(position));
                let cursor = guard.driver.cursor_at(position);
                let _ = guard.surface.set_cursor(cursor);
            }
        }) as Box<dyn FnMut(web_sys::Event)>);

        let target: web_sys::EventTarget = window.clone().into();
        target.add_event_listener_with_callback(kind, closure.as_ref().unchecked_ref())?;
        inner.borrow_mut().listeners.push(Listener {
            target,
            kind,
            closure,
        });
    }
    Ok(())
}

/// The browser window's inner size, in logical pixels.
///
/// `None` rather than a guess when either dimension is missing or is not a
/// number: a surface sized from a guess is worse than one left at the size the
/// canvas already had.
fn window_size(window: &web_sys::Window) -> Option<Size> {
    let width = window.inner_width().ok()?.as_f64()?;
    let height = window.inner_height().ok()?.as_f64()?;
    if width <= 0.0 || height <= 0.0 {
        return None;
    }
    Some(Size::new(width as f32, height as f32))
}

/// The pointer leaving the canvas.
///
/// Its own listener rather than a fifth entry in the loop above, because it
/// produces no `PointerEvent` at all: nothing was pressed, so there is nothing
/// to cancel — the only thing that changed is that the tree is no longer
/// hovered. A page that skips this keeps its last hovered row lit after the
/// pointer has moved to another window, which is how a hover highlight ends up
/// looking like a selection.
fn install_pointer_out_listener(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    let weak = Rc::downgrade(inner);
    let closure = Closure::wrap(Box::new(move |_event: web_sys::Event| {
        let Some(inner) = weak.upgrade() else { return };
        let mut guard = inner.borrow_mut();
        guard.driver.handle_hover(None);
        let _ = guard.surface.set_cursor(Cursor::Default);
    }) as Box<dyn FnMut(web_sys::Event)>);

    let target: web_sys::EventTarget = window.clone().into();
    target.add_event_listener_with_callback("pointerout", closure.as_ref().unchecked_ref())?;
    inner.borrow_mut().listeners.push(Listener {
        target,
        kind: "pointerout",
        closure,
    });
    Ok(())
}

/// Wheel and trackpad scrolling.
///
/// # The two conversions, and the sign that is easy to get backwards
///
/// A `WheelEvent` reports its delta in one of three units — pixels, lines or
/// pages — and says which in `deltaMode`. Only a platform knows how far a line
/// is, so the conversion happens here, at the same 40 logical pixels
/// `vieww-platform-winit` uses for a wheel notch, so that a page scrolls the
/// same distance per notch in a browser as it does in a window.
///
/// The sign is inverted, and that is not a mistake to be tidied away later:
/// [`ScrollEvent::delta`] is **finger-equivalent** — the movement a drag would
/// have made — while the DOM reports a scroll *downward* (content moving up)
/// as a **positive** `deltaY`. A finger producing that scroll travels up the
/// screen, which is negative. `vieww-platform-winit`'s own `scroll` carries the
/// long version of this argument, written after the opposite convention shipped
/// and made every wheel run backwards.
fn install_wheel_listener(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    /// One wheel notch, in logical pixels. `vieww-platform-winit`'s
    /// `LINE_HEIGHT`, restated rather than shared: the two crates have no
    /// dependency between them, and a browser's idea of a line is its own.
    const LINE_HEIGHT: f64 = 40.0;
    /// A page, for `DOM_DELTA_PAGE`. A screenful, less the overlap a reader
    /// needs to keep their place — the same fraction a browser's own Page Down
    /// leaves behind.
    const PAGE_FRACTION: f64 = 0.9;

    let weak = Rc::downgrade(inner);
    let closure = Closure::wrap(Box::new(move |event: web_sys::Event| {
        let Some(inner) = weak.upgrade() else { return };
        let Ok(wheel) = event.clone().dyn_into::<web_sys::WheelEvent>() else {
            return;
        };
        let mut guard = inner.borrow_mut();
        let logical = guard.surface.logical_size();
        let unit = match wheel.delta_mode() {
            web_sys::WheelEvent::DOM_DELTA_LINE => (LINE_HEIGHT, LINE_HEIGHT),
            web_sys::WheelEvent::DOM_DELTA_PAGE => (
                f64::from(logical.width) * PAGE_FRACTION,
                f64::from(logical.height) * PAGE_FRACTION,
            ),
            // `DOM_DELTA_PIXEL`, and anything a future browser invents:
            // pixels are the unit vieww already works in.
            _ => (1.0, 1.0),
        };
        // Logical pixels throughout, for the reason the pointer listener gives.
        let delta = Offset::new(
            -(wheel.delta_x() * unit.0) as f32,
            -(wheel.delta_y() * unit.1) as f32,
        );
        let position = guard
            .surface
            .local(f64::from(wheel.client_x()), f64::from(wheel.client_y()));
        let timestamp = guard.elapsed;
        let scroll = ScrollEvent::new(position, delta, timestamp);
        // Only swallow the browser's own scrolling when the tree actually
        // scrolled. A canvas that eats every wheel event inside a longer page
        // traps the reader on it, which is the same accessibility failure the
        // key listener avoids for the same reason.
        if guard.driver.handle_scroll(&scroll) {
            event.prevent_default();
        }
    }) as Box<dyn FnMut(web_sys::Event)>);

    let target: web_sys::EventTarget = window.clone().into();
    // Not passive: `prevent_default` above is the whole point, and a passive
    // listener that calls it is ignored with a console warning.
    let options = web_sys::AddEventListenerOptions::new();
    options.set_passive(false);
    target.add_event_listener_with_callback_and_add_event_listener_options(
        "wheel",
        closure.as_ref().unchecked_ref(),
        &options,
    )?;
    inner.borrow_mut().listeners.push(Listener {
        target,
        kind: "wheel",
        closure,
    });
    Ok(())
}

/// The browser window changing shape.
///
/// Installed only under [`WebApp::fill_window`]. The surface and the driver are
/// resized together and in that order — the driver lays out against the size
/// the surface will present at, and a frame laid out for the old size and
/// presented into the new buffer is the flash of stretched pixels every
/// canvas-based UI has shipped at least once.
fn install_resize_listener(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    let weak = Rc::downgrade(inner);
    let closure = Closure::wrap(Box::new(move |_event: web_sys::Event| {
        let Some(inner) = weak.upgrade() else { return };
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(size) = window_size(&window) else {
            return;
        };
        let mut guard = inner.borrow_mut();
        if guard.surface.logical_size() == size {
            return;
        }
        // A failed resize leaves the old size in place rather than a
        // half-applied one: `resize` sets the buffer and the CSS box together,
        // and the driver is only told once that has succeeded.
        if guard.surface.resize(size).is_ok() {
            let device = guard.surface.logical_size();
            guard.driver.resize(device);
        }
    }) as Box<dyn FnMut(web_sys::Event)>);

    let target: web_sys::EventTarget = window.clone().into();
    target.add_event_listener_with_callback("resize", closure.as_ref().unchecked_ref())?;
    inner.borrow_mut().listeners.push(Listener {
        target,
        kind: "resize",
        closure,
    });
    Ok(())
}

/// Keyboard events, translated into vieww's own.
/// Start the browser bridge: build the page side and give it the callback
/// its events come back through.
fn install_bridge(inner: &Rc<RefCell<Loop>>) {
    let weak = Rc::downgrade(inner);
    let callback = Closure::<dyn FnMut(String, String, String, f64)>::new(
        move |kind: String, id: String, text: String, number: f64| {
            let Some(inner) = weak.upgrade() else { return };
            // The page can call back while a frame holds the loop — a focus
            // the sync itself caused, say. Those are echoes; drop them.
            let Ok(mut guard) = inner.try_borrow_mut() else {
                return;
            };
            guard.bridge_event(&kind, &id, &text, number);
        },
    );
    let id = inner.borrow().surface.canvas.id();
    // The page side may call back during this — the text scale, at once —
    // so the loop must not be borrowed while it runs.
    bridge::vw_bridge_init(&id, callback.as_ref());
    inner.borrow_mut().bridge = Some(BridgeState {
        mirror: bridge::Mirror::default(),
        _callback: callback,
        dirty: true,
        last_sync_ms: 0.0,
    });
}

fn install_key_listeners(
    inner: &Rc<RefCell<Loop>>,
    window: &web_sys::Window,
) -> Result<(), WebError> {
    for kind in ["keydown", "keyup"] {
        let weak = Rc::downgrade(inner);
        let closure = Closure::wrap(Box::new(move |event: web_sys::Event| {
            let Some(inner) = weak.upgrade() else { return };
            let Ok(key) = event.clone().dyn_into::<KeyboardEvent>() else {
                return;
            };
            // Typing into one of the browser bridge's real inputs is the
            // input's business; what it ends up holding comes back through
            // the bridge. Translating the keys here too would type twice.
            if key
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|e| e.has_attribute("data-vw-field"))
            {
                return;
            }
            let mut guard = inner.borrow_mut();
            let timestamp = guard.elapsed;
            let translated = keys::translate(&key, kind == "keydown", timestamp);
            // Only prevent the browser's own handling when the widget tree
            // actually consumed the key. Swallowing everything breaks the
            // browser's find bar, its shortcuts, and tab navigation out of
            // the canvas — the accessibility failure a canvas-based UI is
            // most likely to ship with.
            if guard.driver.handle_key(&translated) {
                event.prevent_default();
            }
        }) as Box<dyn FnMut(web_sys::Event)>);

        let target: web_sys::EventTarget = window.clone().into();
        target.add_event_listener_with_callback(kind, closure.as_ref().unchecked_ref())?;
        inner.borrow_mut().listeners.push(Listener {
            target,
            kind,
            closure,
        });
    }
    Ok(())
}

/// Browser key names to vieww key events.
mod keys {
    use vieww_foundation::{KeyEvent, KeyState, LogicalKey, Modifiers, NamedKey};
    use web_sys::KeyboardEvent;

    /// Translate a DOM keyboard event.
    ///
    /// Reads `event.key()` rather than `event.code()`: `key` is the character
    /// or named key the user meant *after* their layout and any dead-key
    /// composition have been applied, which is what a text field wants, while
    /// `code` is the physical position and would hand a Dvorak typist a
    /// QWERTY layout.
    ///
    /// An unrecognised name becomes [`LogicalKey::Unidentified`] rather than
    /// being dropped, matching that variant's own documented contract:
    /// delivered so an application can handle it, ignored by everything
    /// built in.
    pub(crate) fn translate(
        event: &KeyboardEvent,
        pressed: bool,
        timestamp: core::time::Duration,
    ) -> KeyEvent {
        let name = event.key();
        let key = match name.as_str() {
            "Enter" => LogicalKey::Named(NamedKey::Enter),
            "Tab" => LogicalKey::Named(NamedKey::Tab),
            " " => LogicalKey::Named(NamedKey::Space),
            "Backspace" => LogicalKey::Named(NamedKey::Backspace),
            "Delete" => LogicalKey::Named(NamedKey::Delete),
            "Escape" => LogicalKey::Named(NamedKey::Escape),
            "ArrowLeft" => LogicalKey::Named(NamedKey::ArrowLeft),
            "ArrowRight" => LogicalKey::Named(NamedKey::ArrowRight),
            "ArrowUp" => LogicalKey::Named(NamedKey::ArrowUp),
            "ArrowDown" => LogicalKey::Named(NamedKey::ArrowDown),
            "Home" => LogicalKey::Named(NamedKey::Home),
            "End" => LogicalKey::Named(NamedKey::End),
            "PageUp" => LogicalKey::Named(NamedKey::PageUp),
            "PageDown" => LogicalKey::Named(NamedKey::PageDown),
            "Insert" => LogicalKey::Named(NamedKey::Insert),
            "Shift" => LogicalKey::Named(NamedKey::Shift),
            "Control" => LogicalKey::Named(NamedKey::Control),
            "Alt" => LogicalKey::Named(NamedKey::Alt),
            "Meta" => LogicalKey::Named(NamedKey::Meta),
            "CapsLock" => LogicalKey::Named(NamedKey::CapsLock),
            // A DOM `key` that is a single grapheme is text the layout
            // produced. Longer unrecognised names ("F7", "MediaPlayPause")
            // are keys this framework has no name for.
            other if other.chars().take(2).count() == 1 => LogicalKey::Character(other.to_owned()),
            _ => LogicalKey::Unidentified,
        };
        KeyEvent {
            key,
            state: if pressed {
                KeyState::Down
            } else {
                KeyState::Up
            },
            repeat: event.repeat(),
            modifiers: modifiers_of_key(event),
            timestamp,
        }
    }

    fn modifiers_of_key(event: &KeyboardEvent) -> Modifiers {
        let mut modifiers = Modifiers::NONE;
        if event.shift_key() {
            modifiers = modifiers.union(Modifiers::SHIFT);
        }
        if event.ctrl_key() {
            modifiers = modifiers.union(Modifiers::CONTROL);
        }
        if event.alt_key() {
            modifiers = modifiers.union(Modifiers::ALT);
        }
        if event.meta_key() {
            modifiers = modifiers.union(Modifiers::META);
        }
        modifiers
    }
}

/// A DOM pointer's `pointerType` as vieww's own device kind.
///
/// The default is `Mouse` rather than `Touch` for an unknown type, and the
/// choice matters: `PointerDeviceKind` decides a recogniser's slop, and
/// giving a precise device a finger's 18-pixel tolerance makes small targets
/// hard to hit, while giving a finger a mouse's makes taps get dropped as
/// drags. An unrecognised `pointerType` on the web is overwhelmingly a mouse.
fn device_kind(event: &DomPointerEvent) -> PointerDeviceKind {
    match event.pointer_type().as_str() {
        "touch" => PointerDeviceKind::Touch,
        "pen" => PointerDeviceKind::Stylus,
        _ => PointerDeviceKind::Mouse,
    }
}

/// The modifier keys held during a pointer event.
///
/// Carried rather than dropped because `PointerEvent::modifiers`' own doc
/// explains what breaks without it: shift-click to extend a selection,
/// meta-click to add one, alt-drag to copy.
fn modifiers_of_mouse(event: &DomPointerEvent) -> Modifiers {
    let mut modifiers = Modifiers::NONE;
    if event.shift_key() {
        modifiers = modifiers.union(Modifiers::SHIFT);
    }
    if event.ctrl_key() {
        modifiers = modifiers.union(Modifiers::CONTROL);
    }
    if event.alt_key() {
        modifiers = modifiers.union(Modifiers::ALT);
    }
    if event.meta_key() {
        modifiers = modifiers.union(Modifiers::META);
    }
    modifiers
}
