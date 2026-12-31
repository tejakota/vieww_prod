//! Windowed presentation on `vieww`'s own stack, end to end: scenes are
//! rasterised on the CPU by `vieww_paint::native::NativeRenderer` (the
//! ground-up engine that replaced `vello_cpu`) and the resulting pixels are
//! presented through `vieww_hal::vulkan`'s real `VK_KHR_swapchain` — raw
//! Vulkan, no `wgpu`, no vello anywhere in this path — this is this crate's
//! one and only renderer.
//!
//! # What this is
//!
//! [`NativeRenderer::for_window`] opens a window's surface via
//! `vieww_hal::vulkan::VulkanDevice::for_window` and
//! [`NativeRenderer::present`] rasterises a [`vieww_paint::Scene`] to
//! straight-alpha RGBA8 pixels, then hands them to
//! `VulkanDevice::present_pixels`, which uploads them and copies them onto
//! the next swapchain image with `vkCmdCopyBufferToImage` — see
//! `vieww-hal`'s `vulkan::swapchain` module for the Vulkan half of this and
//! why it is correct rather than fast. **Nothing in this module, or anything
//! it calls, touches vello, `vello_cpu`, `vello_hybrid` or `wgpu`.**
//!
//! # Two ways a frame reaches the screen
//!
//! A window presents through one of two [`PresentPath`]s, chosen when it
//! opens:
//!
//! - **[`PresentPath::Cpu`]** — the default. The CPU rasterizer's pixels go to
//!   the OS compositor through `softbuffer` (X11 SHM, `wl_shm`, GDI,
//!   `ANativeWindow_lock`, CoreGraphics), and **no GPU driver is loaded at
//!   all**. Only the rows a frame's damage touched are converted, on platforms
//!   whose buffers say how old they are (see `CpuPresenter`).
//! - **[`PresentPath::Metal`]** — Apple targets: the GPU rasterizer's frames
//!   go onto a `CAMetalLayer` through `vieww_hal::metal` — no MoltenVK. The
//!   default for a GPU window on iOS; `VIEWW_PRESENT=metal` on macOS,
//!   `VIEWW_PRESENT=vulkan` on iOS for the MoltenVK A/B.
//! - **[`PresentPath::D3d12`]** — Windows: the GPU rasterizer's frames go
//!   onto a DXGI flip swapchain through `vieww_hal::d3d12`. The default for
//!   a GPU window on Windows (`VIEWW_PRESENT=vulkan` for the A/B): Vulkan
//!   woke a hybrid laptop's sleeping GPU for a 19 s first frame and crashed
//!   on its Intel GPU, where D3D12 passed the full parity matrix.
//! - **[`PresentPath::Vulkan`]** — a window that asked for the GPU
//!   (`prefer_gpu`), or set `VIEWW_PRESENT=vulkan`, or whose CPU present could
//!   not open. Everything below describes this path.
//!
//! Why the split: a window that never draws on the GPU was loading the Vulkan
//! loader, every installed ICD and the GPU driver just to copy a CPU buffer
//! onto the screen. On the reference laptop that was most of the window's
//! resident memory, ~400 ms of Windows start-up (device 215 ms, first present
//! ~200 ms), and on an LG Stylo 5 half of each CPU frame (present 19.8 ms of
//! 41 ms) — `PENDING.md` §3.5 and §4.2 have the measurements.
//!
//! # What this is not, yet
//!
//! - **Damage-region rasterisation, whole-buffer upload.**
//!   [`present_damaged`](NativeRenderer::present_damaged) repaints only the
//!   regions a frame's `Damage` names, onto pixels the renderer retains
//!   between frames; [`present`](NativeRenderer::present) is the
//!   repaint-everything case a resize and a first frame want. What is *not*
//!   yet incremental is the upload: a swapchain hands out a different image
//!   each frame, so the whole buffer is still copied onto it. Narrowing that
//!   needs `VK_KHR_incremental_present` and a per-image record of what each
//!   already holds — see `present_damaged`'s own docs.
//! - **No multi-window device sharing.** Every
//!   [`NativeRenderer::for_window`] builds its own `VulkanDevice`; there is
//!   no shared-instance equivalent to what `vieww_paint::gpu`'s `GpuContext`
//!   used to give the vello path. One `vieww-hal` device per window is
//!   correct, just not the cheapest shape — a follow-up, not a defect.
//! - **GPU rasterisation goes through host memory.**
//!   [`present_planned`](NativeRenderer::present_planned) is the GPU path:
//!   scenes the [`Planner`](vieww_gpu::Planner) can express are executed by
//!   `vieww-hal`'s `SceneRenderer` — one batched draw per frame — and their
//!   pixels are presented through this same swapchain, with a CPU fallback
//!   for plans with gaps. But the GPU's frame is read back into host memory
//!   and uploaded like the CPU's, because `SceneRenderer` renders into its
//!   own framebuffer, not into the swapchain image directly. Rendering
//!   straight onto the presentable image is the follow-up that makes the
//!   GPU path a *fast* windowed path rather than a correct one.
//!
//! What *is* resolved: HiDPI rasterisation. A frame whose logical size does
//! not match the swapchain's extent is lifted into physical pixels through
//! [`Scene::scaled`](vieww_paint::Scene::scaled) — scan-converting glyph
//! outlines and hairlines at the device's own resolution — rather than
//! rasterised small and magnified. See [`NativeRenderer::present_damaged`].
//!
//! This module *is* `crate::app`'s one and only renderer — vello,
//! `vello_cpu`, `vello_hybrid` and `wgpu` are gone from this crate and from
//! `vieww-paint` entirely, not merely unused by default. See
//! `docs/RENDERER-MIGRATION.md` for the full account of the migration.
//!
//! # Verification
//!
//! This sandbox has a real (virtual, via `Xvfb`) X server, so this path is
//! proven the direct way: this crate's examples (`hello`, `gallery`, `grid`,
//! …) and `apps/viewwstudio` are run for real under it, through this exact
//! `App` → `crate::app` → [`NativeRenderer`] code path, and the live
//! window is screenshotted (ImageMagick's `import`) rather than checked
//! through an offscreen stand-in. `vieww-hal`'s own
//! `tests/vulkan_smoke.rs` separately proves the headless half (device,
//! pipeline, render-to-texture-then-readback) against `lavapipe`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::io::Write as _;
// Only the softbuffer present (not Android, which locks the ANativeWindow) uses it.
#[cfg(not(target_os = "android"))]
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use winit::window::Window;

use vieww_foundation::{Color, Rect};
use vieww_gpu::{PixelRect, Planner as GpuPlanner};
use vieww_hal::vulkan::{
    GpuFrameTimings, GpuPassTimes, Redrawn, SceneRenderer, VulkanDevice, VulkanError,
    VulkanSwapchain,
};
use vieww_paint::native::{
    NativeRenderer as CpuRenderer, RasterKindTimes, RendererError, SceneReport,
};
use vieww_paint::{Damage, Scene};
use vieww_render_planner::{DeviceProfile, Executor, GpuKind, ShadowPlanner};

use crate::scale::{Physical, Scale};

/// Why a windowed present through [`NativeRenderer`] could not happen.
#[derive(Debug)]
pub enum NativeError {
    /// No Vulkan loader was found, or no physical device offers both a
    /// graphics queue and presentation support on this window's surface.
    /// The one variant worth matching on: `vieww-hardware`'s capability
    /// probe and `tests/wait_loop.rs` both recognise a headless runner this
    /// way, exactly as they used to recognise `vieww_paint::gpu::GpuError::NoAdapter`.
    NoAdapter,
    /// A Vulkan call other than adapter/queue selection failed while
    /// opening the device or surface.
    Device(String),
    /// The swapchain image could not be acquired or presented, even after
    /// one rebuild attempt. Ordinary during a resize race; not ordinary
    /// otherwise.
    Present(String),
    /// The CPU rasterizer itself failed — an unbalanced `PushLayer`/
    /// `PopLayer` pair in the scene, the one way
    /// [`vieww_paint::native::NativeRenderer`] can fail at all.
    Render(String),
}

impl fmt::Display for NativeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter => f.write_str("no Vulkan adapter available"),
            Self::Device(message) => write!(f, "opening a GPU device/surface: {message}"),
            Self::Present(message) => write!(f, "presenting a frame: {message}"),
            Self::Render(message) => write!(f, "rasterising a scene: {message}"),
        }
    }
}

impl std::error::Error for NativeError {}

impl From<RendererError> for NativeError {
    fn from(error: RendererError) -> Self {
        match error {
            RendererError::Render(message) => Self::Render(message),
        }
    }
}

impl From<VulkanError> for NativeError {
    fn from(error: VulkanError) -> Self {
        match error {
            VulkanError::NoAdapter => Self::NoAdapter,
            other => Self::Device(other.to_string()),
        }
    }
}

/// The core this thread is running on, where the OS can say.
fn current_core() -> Option<u16> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        // SAFETY: takes no arguments; a negative return is an error.
        u16::try_from(unsafe { libc::sched_getcpu() }).ok()
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        None
    }
}

/// How a window's frames reach the screen. See the module docs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentPath {
    /// CPU pixels straight to the OS compositor, no GPU driver loaded.
    Cpu,
    /// A Vulkan swapchain, which the GPU rasterizer can draw into.
    Vulkan,
    /// A `CAMetalLayer` (Apple targets), which the Metal scene renderer
    /// draws into. Anywhere else it opens as [`PresentPath::Vulkan`].
    Metal,
    /// A DXGI swapchain (Windows), which the D3D12 scene renderer draws
    /// into. Anywhere else it opens as [`PresentPath::Vulkan`].
    D3d12,
}

impl PresentPath {
    /// The path a window should take: Vulkan when it wants the GPU, CPU
    /// otherwise — with `VIEWW_PRESENT=vulkan` or `=cpu` overriding either way,
    /// for comparing the two on one machine.
    #[must_use]
    pub fn choose(prefer_gpu: bool) -> Self {
        match std::env::var("VIEWW_PRESENT").ok().as_deref() {
            Some("vulkan") => Self::Vulkan,
            Some("cpu") => Self::Cpu,
            Some("metal") => Self::Metal,
            Some("d3d12") => Self::D3d12,
            _ if prefer_gpu && cfg!(target_os = "windows") => Self::D3d12,
            // The iPhone's GPU path is native Metal, not MoltenVK (PENDING
            // 1.2): MoltenVK's pacing held the GPU path at 16.2 ms there.
            _ if prefer_gpu && cfg!(target_os = "ios") => Self::Metal,
            _ if prefer_gpu => Self::Vulkan,
            _ => Self::Cpu,
        }
    }

    /// Whether this path loads a GPU driver (Vulkan or Metal).
    #[must_use]
    pub const fn is_gpu(self) -> bool {
        !matches!(self, Self::Cpu)
    }
}

/// A window's presentable surface: a Vulkan swapchain, or a CPU buffer the OS
/// composites. See [`PresentPath`].
#[derive(Debug)]
pub struct NativeSurface {
    kind: SurfaceKind,
}

// A swapchain is inline on purpose: one surface per window, held for the
// window's life and moved only by a rebuild, so the 272-byte `Vulkan`
// variant's size over `Cpu` never copies anywhere hot. Boxing it would
// thread a deref through every present, resize and rebuild match below
// for no measured gain (the lint fired when the two-frames-in-flight ring
// added its acquire semaphores to `VulkanSwapchain`).
#[allow(clippy::large_enum_variant)]
enum SurfaceKind {
    /// See [`vieww_hal::vulkan::VulkanSwapchain`] for the Vulkan object this
    /// owns.
    Vulkan(VulkanSwapchain),
    Cpu(CpuPresenter),
    /// A `CAMetalLayer` on the window's view — see
    /// [`vieww_hal::metal::MetalLayerPresenter`].
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    Metal(vieww_hal::metal::MetalLayerPresenter),
    /// A DXGI swapchain on the window — see
    /// [`vieww_hal::d3d12::D3d12WindowPresenter`].
    #[cfg(target_os = "windows")]
    D3d12(vieww_hal::d3d12::D3d12WindowPresenter),
}

impl fmt::Debug for SurfaceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vulkan(swapchain) => f.debug_tuple("Vulkan").field(swapchain).finish(),
            Self::Cpu(cpu) => f.debug_tuple("Cpu").field(&cpu.extent).finish(),
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            Self::Metal(layer) => f.debug_tuple("Metal").field(&layer.extent()).finish(),
            #[cfg(target_os = "windows")]
            Self::D3d12(window) => f.debug_tuple("D3d12").field(&window.extent()).finish(),
        }
    }
}

impl NativeSurface {
    /// Destroy the swapchain and its `VkSurfaceKHR` while `renderer`'s device
    /// and the window are both still alive. Must run before either is dropped;
    /// see `VulkanSwapchain::release` for the crash that ordering caused.
    /// Idempotent. The surface cannot present afterwards. A CPU surface holds
    /// no driver objects and has nothing to release early.
    pub fn release(&mut self, renderer: &NativeRenderer) {
        if let (SurfaceKind::Vulkan(swapchain), Some(device)) = (&mut self.kind, &renderer.device) {
            swapchain.release(device);
        }
    }

    /// Which path this surface presents through.
    #[must_use]
    pub const fn path(&self) -> PresentPath {
        match self.kind {
            SurfaceKind::Vulkan(_) => PresentPath::Vulkan,
            SurfaceKind::Cpu(_) => PresentPath::Cpu,
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            SurfaceKind::Metal(_) => PresentPath::Metal,
            #[cfg(target_os = "windows")]
            SurfaceKind::D3d12(_) => PresentPath::D3d12,
        }
    }

    /// The surface's size in physical pixels.
    #[must_use]
    pub fn extent(&self) -> (u32, u32) {
        match &self.kind {
            SurfaceKind::Vulkan(swapchain) => swapchain.extent(),
            SurfaceKind::Cpu(cpu) => cpu.extent,
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            SurfaceKind::Metal(layer) => layer.extent(),
            #[cfg(target_os = "windows")]
            SurfaceKind::D3d12(window) => window.extent(),
        }
    }
}

/// Which pixels of the CPU rasterizer's output one frame changed, in physical
/// pixels: integer, half-open `(left, top, right, bottom)` — exactly the
/// bounds `render_retained_in_place` writes (it floors and ceils each damage
/// region the same way).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Changed {
    All,
    Regions(Vec<(u32, u32, u32, u32)>),
}

impl Changed {
    fn from_damage(damage: &Damage, extent: (u32, u32)) -> Self {
        Self::from_damage_with(damage, extent, true)
    }

    /// [`from_damage`](Self::from_damage), with `moved` saying whether the
    /// copies' destinations count. A renderer that carries the copies itself
    /// (the GPU path at full resolution) redraws only the regions.
    fn from_damage_with(damage: &Damage, (width, height): (u32, u32), moved: bool) -> Self {
        if damage.is_everything() {
            return Self::All;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a surface extent is a small number of pixels"
        )]
        let full = Rect::new(0.0, 0.0, width as f32, height as f32);
        let mut regions = Vec::new();
        // A copy's destination changed too: its pixels were carried there
        // rather than repainted, but they are new on screen all the same. A
        // presenter converting only `regions` — and the GPU path, which cannot
        // carry pixels and must redraw what moved — left last frame's rows
        // standing wherever a scroll had moved content (the glitch on the
        // Redmi, on both paths).
        let moved: Vec<Rect> = if moved {
            damage.copies().iter().map(|copy| copy.dst).collect()
        } else {
            Vec::new()
        };
        for region in damage.regions().iter().chain(moved.iter()) {
            let region = region.intersect(full);
            if region.is_empty() {
                continue;
            }
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to the surface above"
            )]
            let bounds = (
                region.left.floor().max(0.0) as u32,
                region.top.floor().max(0.0) as u32,
                (region.right.ceil() as u32).min(width),
                (region.bottom.ceil() as u32).min(height),
            );
            if bounds.0 < bounds.2 && bounds.1 < bounds.3 {
                regions.push(bounds);
            }
        }
        Self::Regions(regions)
    }
}

/// A CPU frame's way to the screen without a GPU: `softbuffer`, everywhere
/// but Android (see `native_android.rs` for that one).
///
/// # Converting only what changed
///
/// The rasterizer's output is straight-alpha RGBA8 bytes; the OS wants
/// `0x00RRGGBB` words. Converting a whole 1080x2340 frame is ~10 MB of
/// traffic, so the conversion follows damage — but a compositor hands back
/// one of several buffers, each holding whatever frame it last showed.
/// `softbuffer`'s [`age`](softbuffer::Buffer::age) says which: 1 is the
/// previous frame, 2 the one before, 0 unknown. So this keeps the last few
/// frames' changed regions and converts the union of the ones the buffer
/// missed; age 0, or older than the history, converts everything. Platforms
/// that do not track age (Android, macOS) always report 0 and always convert
/// in full, which is still one pass with no GPU upload.
#[cfg(not(target_os = "android"))]
struct CpuPresenter {
    // Field order is drop order: the surface before the context it came from.
    surface: softbuffer::Surface<Arc<Window>, Arc<Window>>,
    _context: softbuffer::Context<Arc<Window>>,
    extent: (u32, u32),
    /// Changed regions of recent presented frames, newest first.
    history: VecDeque<Changed>,
}

/// How many frames of change history a buffer age can use. Triple buffering
/// is the deepest swap any of `softbuffer`'s backends does.
#[cfg(not(target_os = "android"))]
const CPU_HISTORY: usize = 3;

#[cfg(target_os = "android")]
#[path = "native_android.rs"]
mod android;
#[cfg(target_os = "android")]
use android::CpuPresenter;

#[cfg(not(target_os = "android"))]
impl CpuPresenter {
    fn new(window: &Arc<Window>, width: u32, height: u32) -> Result<Self, NativeError> {
        let context = softbuffer::Context::new(Arc::clone(window))
            .map_err(|error| NativeError::Device(format!("CPU present: {error}")))?;
        let surface = softbuffer::Surface::new(&context, Arc::clone(window))
            .map_err(|error| NativeError::Device(format!("CPU present: {error}")))?;
        let mut presenter = Self {
            surface,
            _context: context,
            extent: (0, 0),
            history: VecDeque::with_capacity(CPU_HISTORY),
        };
        presenter.resize(width, height)?;
        Ok(presenter)
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), NativeError> {
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        if self.extent == (width, height) {
            return Ok(());
        }
        self.surface
            .resize(w, h)
            .map_err(|error| NativeError::Present(error.to_string()))?;
        self.extent = (width, height);
        self.history.clear();
        Ok(())
    }

    /// Put `frame` (straight RGBA8, `extent`) on screen, converting at least
    /// `changed` and whatever the buffer handed back is missing. Returns how
    /// long getting a buffer took (`FrameStages::acquire`).
    fn present(
        &mut self,
        frame: &[u8],
        extent: (u32, u32),
        changed: Changed,
    ) -> Result<Duration, NativeError> {
        self.resize(extent.0, extent.1)?;
        let (width, height) = self.extent;
        let acquiring = Instant::now();
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|error| NativeError::Present(error.to_string()))?;
        let acquired = acquiring.elapsed();
        if buffer.len() != frame.len() / 4 {
            // The surface and the frame disagree about the size (a resize the
            // rasterizer has not caught up with). The next frame repaints.
            return Ok(acquired);
        }
        let plan = conversion_plan(usize::from(buffer.age()), &self.history, &changed);
        match &plan {
            None => convert_rows(frame, &mut buffer, width, (0, 0, width, height)),
            Some(regions) => {
                for &region in regions {
                    convert_rows(frame, &mut buffer, width, region);
                }
            }
        }
        let full = plan.is_none();
        let presented = match &changed {
            Changed::Regions(regions) if !full => {
                let rects: Vec<softbuffer::Rect> = regions
                    .iter()
                    .filter_map(|&(l, t, r, b)| {
                        Some(softbuffer::Rect {
                            x: l,
                            y: t,
                            width: NonZeroU32::new(r - l)?,
                            height: NonZeroU32::new(b - t)?,
                        })
                    })
                    .collect();
                buffer.present_with_damage(&rects)
            }
            _ => buffer.present(),
        };
        presented.map_err(|error| NativeError::Present(error.to_string()))?;
        self.history.push_front(changed);
        self.history.truncate(CPU_HISTORY);
        Ok(acquired)
    }
}

/// Which window buffer holds which frame, for a platform that hands buffers
/// back without saying how old they are (Android's `ANativeWindow_lock`).
///
/// A buffer is known by its address. Each present records which frame it
/// now holds; when the same address comes round again, the regions changed
/// in every frame since are what it is missing. An address not seen before,
/// a history too short to cover the gap, or a full repaint in it, means
/// "copy everything" — so if a platform maps a buffer at a new address each
/// time, this degrades to a full copy per frame and is never wrong.
#[derive(Debug, Default)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
struct BufferAges {
    /// The number of the frame being presented now.
    frame: u64,
    /// Buffer address -> the frame it last showed.
    holds: Vec<(usize, u64)>,
    /// Changes of recent frames, newest first: (frame number, change).
    history: VecDeque<(u64, Changed)>,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl BufferAges {
    /// Frames of history kept: more than any buffer queue rotates through.
    const DEPTH: usize = 6;

    /// Forget everything — after a resize, when every buffer is new.
    fn reset(&mut self) {
        self.holds.clear();
        self.history.clear();
    }

    /// What buffer `address` must have copied into it for this frame, whose
    /// own change is `changed`; `None` means everything. The regions come
    /// back disjoint (`disjoint_regions`) and with adjacent runs merged
    /// (`coalesce_regions`). Records the answer: after this call the buffer
    /// holds this frame.
    fn plan(&mut self, address: usize, changed: Changed) -> Option<Vec<(u32, u32, u32, u32)>> {
        self.frame += 1;
        let now = self.frame;
        let held = self
            .holds
            .iter()
            .find(|(a, _)| *a == address)
            .map(|&(_, f)| f);
        let mut plan = Some(Vec::new());
        match held {
            Some(last) if now - last - 1 <= self.history.len() as u64 => {
                for change in std::iter::once((now, &changed))
                    .chain(self.history.iter().map(|(f, c)| (*f, c)))
                    .take_while(|(f, _)| *f > last)
                    .map(|(_, c)| c)
                {
                    match (change, plan.as_mut()) {
                        (Changed::All, _) => plan = None,
                        (Changed::Regions(r), Some(p)) => p.extend_from_slice(r),
                        (Changed::Regions(_), None) => {}
                    }
                }
            }
            _ => plan = None,
        }
        let plan = plan.map(disjoint_regions).map(coalesce_regions);
        match self.holds.iter_mut().find(|(a, _)| *a == address) {
            Some(slot) => slot.1 = now,
            None => {
                self.holds.push((address, now));
                if self.holds.len() > Self::DEPTH {
                    self.holds.remove(0);
                }
            }
        }
        self.history.push_front((now, changed));
        self.history.truncate(Self::DEPTH);
        plan
    }
}

/// Which regions a CPU present must convert into a buffer that last showed
/// the frame `age` frames ago (`softbuffer`'s convention: 1 is the previous
/// frame, 0 unknown), given the changes of recent frames (`history`, newest
/// first) and this frame's. `None` means everything.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn conversion_plan(
    age: usize,
    history: &VecDeque<Changed>,
    changed: &Changed,
) -> Option<Vec<(u32, u32, u32, u32)>> {
    // The buffer holds frame N-age; frames N-age+1 .. N-1 (the newest
    // `age - 1` entries of the history) and this one changed it since.
    let missed = age.checked_sub(1)?;
    if missed > history.len() {
        return None;
    }
    let mut regions = Vec::new();
    for change in std::iter::once(changed).chain(history.iter().take(missed)) {
        match change {
            Changed::All => return None,
            Changed::Regions(r) => regions.extend_from_slice(r),
        }
    }
    Some(disjoint_regions(regions))
}

/// `regions` with every pixel in exactly one rectangle: each rectangle keeps
/// only what the ones before it did not already cover, in order.
///
/// A buffer two or three frames old is missing every one of those frames'
/// changes, and a scroll changes the same place every frame — the list. The
/// plans above used to hand back the frames' regions end to end, so a
/// triple-buffered window had the list copied into it three times a frame:
/// the Redmi Note 7 Pro's CPU pass spent 10-11 ms presenting a scroll whose
/// raster was 6.6 (2026-11-16), writing some 21 MB to fill a 10 MB buffer.
/// Disjoint, the rows are also what the parallel copy says they are — no
/// two workers write the same bytes.
fn disjoint_regions(regions: Vec<(u32, u32, u32, u32)>) -> Vec<(u32, u32, u32, u32)> {
    let mut out: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(regions.len());
    let mut pieces: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut next: Vec<(u32, u32, u32, u32)> = Vec::new();
    for region in regions {
        if region.0 >= region.2 || region.1 >= region.3 {
            continue;
        }
        pieces.clear();
        pieces.push(region);
        for &(l, t, r, b) in &out {
            next.clear();
            for &(pl, pt, pr, pb) in &pieces {
                // The overlap of the piece and a rectangle already kept.
                let (ol, ot, or, ob) = (pl.max(l), pt.max(t), pr.min(r), pb.min(b));
                if ol >= or || ot >= ob {
                    next.push((pl, pt, pr, pb));
                    continue;
                }
                // Up to four bands of the piece survive: above and below
                // the overlap at full width, left and right of it between.
                for band in [
                    (pl, pt, pr, ot),
                    (pl, ob, pr, pb),
                    (pl, ot, ol, ob),
                    (or, ot, pr, ob),
                ] {
                    if band.0 < band.2 && band.1 < band.3 {
                        next.push(band);
                    }
                }
            }
            std::mem::swap(&mut pieces, &mut next);
            if pieces.is_empty() {
                break;
            }
        }
        out.extend_from_slice(&pieces);
    }
    out
}

/// `regions` with abutting runs merged into one rectangle: two rectangles
/// that share their columns and touch in rows, or share their rows and
/// touch in columns, become the single rectangle that covers exactly
/// both — C-12's plan half, run after [`disjoint_regions`].
///
/// `disjoint_regions` turns a scroll's per-frame damage into a staircase:
/// each frame's strip clipped to what newer frames had not already
/// covered, abutting its neighbours but separate. Both shapes cost the
/// present: every rectangle in the plan is another entry the flattening
/// loop walks and clips (`native_android.rs` makes one copy span per
/// rectangle-row), and two rectangles that share rows make two copy
/// spans for a row where one longer one would do. Merging unions only
/// the *borders between* those adjacent writes: the merged rectangle's
/// pixels are exactly the two fragments' pixels, never a row more and
/// never one twice, so the bytes moved are the same rows. Overlapping
/// rectangles never reach this pass — `disjoint_regions` has already
/// clipped them, each overlap row written once, by whichever rectangle
/// came first — but the merge conditions below are written as unions, so
/// a pair that *overlapped* would union too: same rows, once, either
/// way.
///
/// Both merge shapes are exact unions, which is what keeps the pool's
/// parallel copy sound: the write path's SAFETY argument
/// (`native_android.rs`, `run_piece`) rests on the jobs' rows being
/// disjoint, and the union of two disjoint rectangles is disjoint from
/// every rectangle disjoint from both — so merged or not, no two rows in
/// the plan are ever the same bytes twice.
///
/// The list stays in damage order — a merge lands in the earlier
/// rectangle's slot — which is the order the plan's readers already
/// walk, none of them caring which fragment came first.
///
/// The pass repeats until it merges nothing: a rectangle can absorb its
/// neighbours in one round and be absorbed into another in the next (a
/// bridging fragment listed before what it bridges), and the lists are
/// plan-sized — a history of six frames' damage — so the rounds are few,
/// and what a round misses costs list length only, never rows.
fn coalesce_regions(mut regions: Vec<(u32, u32, u32, u32)>) -> Vec<(u32, u32, u32, u32)> {
    loop {
        let mut out: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(regions.len());
        let mut merged = false;
        'next: for &(l, t, r, b) in &regions {
            for earlier in out.iter_mut() {
                // Same columns, rows touching or overlapping: the union is
                // the taller rectangle on the same span.
                if earlier.0 == l && earlier.2 == r && t <= earlier.3 && earlier.1 <= b {
                    earlier.1 = earlier.1.min(t);
                    earlier.3 = earlier.3.max(b);
                    merged = true;
                    continue 'next;
                }
                // Same rows, columns touching or overlapping: the union is
                // the wider rectangle on the same rows.
                if earlier.1 == t && earlier.3 == b && l <= earlier.2 && earlier.0 <= r {
                    earlier.0 = earlier.0.min(l);
                    earlier.2 = earlier.2.max(r);
                    merged = true;
                    continue 'next;
                }
            }
            out.push((l, t, r, b));
        }
        if !merged {
            return out;
        }
        regions = out;
    }
}

/// Straight RGBA8 bytes to `0x00RRGGBB` words, for the rows and columns of
/// `region` (half-open). Alpha is dropped: the window is opaque, exactly as
/// the Vulkan path's opaque composite ignores it.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn convert_rows(rgba: &[u8], out: &mut [u32], width: u32, region: (u32, u32, u32, u32)) {
    let (left, top, right, bottom) = region;
    let width = width as usize;
    for y in top as usize..bottom as usize {
        let row = y * width;
        let src = &rgba[(row + left as usize) * 4..(row + right as usize) * 4];
        let dst = &mut out[row + left as usize..row + right as usize];
        for (px, d) in src.as_chunks::<4>().0.iter().zip(dst) {
            *d = (u32::from(px[0]) << 16) | (u32::from(px[1]) << 8) | u32::from(px[2]);
        }
    }
}

thread_local! {
    /// The one `VkInstance`/`VkDevice` this process opens, kept alive for as
    /// long as any window holds it — and **only** that long.
    ///
    /// # Why `Weak`
    ///
    /// This was an `Rc`, which kept the device alive for as long as the
    /// *thread* lived rather than as long as a window held it. Every window's
    /// renderer let go when it closed, and the device was finally destroyed
    /// by this thread-local's destructor — at process exit. On Windows that
    /// runs during the loader's process-detach phase, and NVIDIA's driver
    /// faults there: `tests/wait_loop.rs`' `self_close` and `gpu_frame` exited
    /// with `0xc0000005` *after* passing, on a GeForce 920MX (driver
    /// 32.0.15.7652, 2026-10-15), on the CPU path as well as the GPU one, and
    /// passed with `VIEWW_KEEP_VULKAN=1` — which leaks the device, so nothing
    /// was ever destroyed at exit. A `Weak` here destroys the device when the
    /// last window that uses it closes, inside the event loop, where the
    /// driver is fully alive. Sharing between windows is unchanged: while any
    /// window holds the device, this upgrades to it.
    static SHARED_DEVICE: RefCell<Weak<VulkanDevice>> = const { RefCell::new(Weak::new()) };

    /// An instance a [`Prewarm`] made beside the window's creation (FW-05),
    /// waiting for the first device to be opened from it. Taken by
    /// [`shared_device_for`]; whatever is left after the window opened (a CPU
    /// present wanted no device) is dropped by [`discard_prewarmed_instance`].
    static PREWARMED: RefCell<Option<PrewarmedVulkan>> = const { RefCell::new(None) };
}

/// What a [`Prewarm`] made beside the window's creation: the `VkInstance`
/// (FW-05), or — since the device half landed — the whole `VulkanDevice`,
/// adapter picked and queues made, leaving only the surface, the present
/// check and the swapchain after the window exists.
#[allow(
    clippy::large_enum_variant,
    reason = "the enum lives in one process-wide cell and is taken on first use"
)]
pub(crate) enum PrewarmedVulkan {
    Instance(vieww_hal::vulkan::VulkanInstance),
    Device(vieww_hal::vulkan::VulkanDevice),
}

/// A device made on the prewarm thread, carried to the window's thread.
///
/// # Safety of the crossing
///
/// Nothing touches the device between its creation on the prewarm thread and
/// its hand-over here: no Vulkan call, no borrow, only the move through the
/// join. The handles it holds are integers naming driver objects, and the
/// Vulkan spec's external-synchronisation rules govern concurrent *use* —
/// a transfer of ownership between threads with no interleaved use is not
/// that. The caches inside the device are already thread-safe.
struct DeviceCrossing(vieww_hal::vulkan::VulkanDevice);
unsafe impl Send for DeviceCrossing {}

/// Give the next device open what a prewarm made ahead of time.
pub(crate) fn offer_prewarmed(half: PrewarmedVulkan) {
    PREWARMED.with(|cell| *cell.borrow_mut() = Some(half));
}

/// Drop an offered half nothing used — on the thread that opens windows,
/// where a Vulkan teardown belongs. A device half also renounces its
/// pipeline-cache write first: nothing replaced it, so the file it read is
/// simply left as it was.
pub(crate) fn discard_prewarmed() {
    let mut unused = PREWARMED.with(|cell| cell.borrow_mut().take());
    if let Some(PrewarmedVulkan::Device(device)) = unused.as_mut() {
        // A device nothing used: renounce its pipeline-cache write — nothing
        // replaced it, so the file it read is simply left as it was — and
        // drop it here, on the thread that opens windows, where a Vulkan
        // teardown belongs.
        device.forget_pipeline_cache_file();
    }
    drop(unused);
}

/// A device for `window`: from the prewarmed instance when there is one.
fn open_device(
    window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
    width: u32,
    height: u32,
) -> Result<(VulkanDevice, VulkanSwapchain), VulkanError> {
    match PREWARMED.with(|cell| cell.borrow_mut().take()) {
        Some(PrewarmedVulkan::Device(mut device)) => {
            match device.swapchain_for_window(window, width, height) {
                Ok(swapchain) => Ok((device, swapchain)),
                Err(error) => {
                    // The window cannot present through the adapter the
                    // prewarm picked (or the surface would not build). The
                    // serial path opens a device of its own — but this one's
                    // `Drop` would write the pipeline cache the replacement
                    // is about to write, so it renounces its write first.
                    device.forget_pipeline_cache_file();
                    drop(device);
                    let _ = error;
                    VulkanDevice::for_window(window, width, height)
                }
            }
        }
        Some(PrewarmedVulkan::Instance(instance)) => {
            VulkanDevice::for_window_with(instance, window, width, height)
        }
        None => VulkanDevice::for_window(window, width, height),
    }
}

/// The shared device, and a swapchain for this window on it.
///
/// **One driver per process, not one per window.** Opening a `VkInstance` and
/// a `VkDevice` per window meant that closing any window destroyed a driver
/// out from under the windows that were still open, and the next window's
/// `vkDestroySwapchainKHR` crashed inside it — a null jump on NVIDIA, a double
/// free on Mesa's Intel driver, both reproduced by the desktop suite the
/// moment it closed a second window. See
/// [`VulkanDevice::swapchain_for_window`] for the measurements.
///
/// The event loop is single-threaded, so the cache is thread-local rather than
/// a lock, and it is only ever read on the thread that opens windows.
///
/// If the existing adapter cannot present to the new window — a second GPU
/// driving a second monitor is the case — this opens a device for that window
/// alone rather than failing, which is the old behaviour for the one situation
/// that needed it.
fn shared_device_for(
    window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
    width: u32,
    height: u32,
) -> Result<(Rc<VulkanDevice>, VulkanSwapchain), NativeError> {
    let existing = SHARED_DEVICE.with(|cell| cell.borrow().upgrade());
    if let Some(device) = existing {
        match device.swapchain_for_window(window, width, height) {
            Ok(swapchain) => return Ok((device, swapchain)),
            // Not this adapter's window. Fall through to a device of its own.
            Err(VulkanError::NoAdapter) => {}
            Err(error) => return Err(error.into()),
        }
        let (device, swapchain) = VulkanDevice::for_window(window, width, height)?;
        return Ok((Rc::new(device), swapchain));
    }

    let (device, swapchain) = open_device(window, width, height)?;
    let device = Rc::new(device);
    SHARED_DEVICE.with(|cell| *cell.borrow_mut() = Rc::downgrade(&device));
    Ok((device, swapchain))
}

/// The GPU rasterizer half of a windowed renderer: the planner that turns a
/// scene into a batched plan, and the renderer that executes it on the same
/// [`VulkanDevice`] the swapchain presents through.
///
/// Created lazily by [`NativeRenderer::present_planned`], once, on the first
/// frame that asks for the GPU path — a window that never does never pays
/// for the pipelines. A creation failure is remembered by
/// `gpu_unavailable` on the renderer rather than retried per frame: a
/// pipeline that could not build once will not build better forty times a
/// second, and retrying would turn every present into a failed build.
struct GpuRaster {
    planner: GpuPlanner,
    renderer: SceneRenderer,
}

/// Where one presented frame's time went, stage by stage.
///
/// # Why
///
/// The audit's first GPU finding was a single number — a 21 ms median frame on
/// an Adreno 612 — and its first ask was to break that number down. A frame on
/// this path is up to six different kinds of work, each with a different fix:
/// lifting the scene to device resolution, planning it for the GPU,
/// rasterising it on the CPU, the GPU's own upload/record/submit/execute/
/// readback (see [`GpuFrameTimings`]), acquiring a swapchain image, and
/// presenting. Every frame now records all of them, for the price of a few
/// `Instant::now()` calls and no allocation.
///
/// A stage the frame did not use is zero. The stages are sequential, so
/// [`total`](Self::total) is the frame's whole cost on this thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStages {
    /// `Scene::scaled`, lifting an off-1x frame to device pixels.
    pub scale: Duration,
    /// `vieww_gpu::Planner::plan` — only [`NativeRenderer::present_planned`]
    /// plans.
    pub plan: Duration,
    /// The CPU rasterizer, on a CPU frame.
    pub cpu_raster: Duration,
    /// The GPU rasterizer, on a GPU frame, by stage. Its `wait` on the direct
    /// path includes waiting for the swapchain image to become free, because
    /// the frame's final blit waits on that semaphore.
    pub gpu: GpuFrameTimings,
    /// The GPU's own time for a GPU frame, by kind of work, from timestamp
    /// queries (see [`GpuPassTimes`]). `None` on a CPU frame or where the
    /// queue records no timestamps. **Not a stage of this thread**: it is the
    /// GPU's clock, overlapping `gpu.wait`, so [`total`](Self::total) leaves
    /// it out.
    pub gpu_passes: Option<GpuPassTimes>,
    /// Acquiring a swapchain image to render straight into (direct path).
    pub acquire: Duration,
    /// Handing the frame to the swapchain: `present_pixels` (staging upload,
    /// copy and present) for CPU and readback frames, `present_acquired` on
    /// the direct path.
    pub present: Duration,
    /// The CPU core the thread was on when a CPU raster finished
    /// (`sched_getcpu`, Linux and Android only), `None` on a GPU frame or
    /// elsewhere. Not a stage: it is here so the frame log can say which
    /// core a slow raster ran on — the LG Stylo 5 drew the same frame in
    /// 31 ms presented to the window and 21 ms through Vulkan (2026-10-17),
    /// and a core or its clock is the remaining suspect.
    pub cpu_core: Option<u16>,
    /// The CPU raster by kind of command — text, shadows, layer composites
    /// and the rest ([`RasterKindTimes`]) — on a CPU frame, when
    /// `VIEWW_RASTER_PROFILE=1` asked for it. Not a stage: it divides
    /// [`cpu_raster`](Self::cpu_raster) rather than adding to it.
    pub cpu_kinds: Option<RasterKindTimes>,
    /// What a GPU frame was made of ([`FrameCounts`]); zeros on a CPU frame.
    /// Not a stage: it is here so a slow frame can say what it was slow at.
    pub counts: FrameCounts,
}

/// How much a planned GPU frame held, and how full the planner's atlases
/// were when it was planned — the difference between one frame's and the
/// next is what that frame had to make for the first time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameCounts {
    /// Draw calls, and the steps that draw somewhere other than the frame.
    pub draws: u32,
    pub offscreen: u32,
    pub triangles: u32,
    /// Entries in the mask, glyph and image atlases.
    pub masks: u32,
    pub glyphs: u32,
    pub images: u32,
    /// Tenths of a millisecond the plan spent making masks it did not hold,
    /// and reducing and placing images.
    pub mask_time: u32,
    pub image_time: u32,
    /// And blurring shadows it did not hold.
    pub shadow_time: u32,
    /// The share of full resolution the frame was drawn at, in hundredths.
    pub scale: u32,
}

/// A planner for this device.
///
/// On a handheld below the high tier a group that only fades is faded by its
/// contents, without a layer (`vieww_gpu::Planner::fade_without_layers`):
/// these are the GPUs on which a layer is two passes over whole tiles, and
/// the screens on which a page arrives by fading a dozen blocks in.
/// `VIEWW_GPU_FADE_LAYERS=1` keeps the layers, for an A/B on one device.
fn gpu_planner() -> GpuPlanner {
    let mut planner = GpuPlanner::new();
    let leans = crate::rasterizer_choice::leans_gpu(
        crate::device_tier::device_facts().tier,
        crate::device_tier::device_class(),
    );
    planner.fade_without_layers(leans && std::env::var_os("VIEWW_GPU_FADE_LAYERS").is_none());
    planner
}

impl FrameCounts {
    fn of(planner: &vieww_gpu::Planner, plan: &vieww_gpu::ScenePlan) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        Self {
            draws: n(plan.draw_call_count()),
            offscreen: n(plan.offscreen_step_count()),
            triangles: n(plan.triangle_count()),
            masks: n(planner.mask_atlas().len()),
            glyphs: n(planner.atlas().len()),
            images: n(planner.image_atlas().len()),
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a frame's milliseconds"
            )]
            mask_time: n((planner.first_sight().0.as_secs_f64() * 1e4) as usize),
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a frame's milliseconds"
            )]
            image_time: n((planner.first_sight().1.as_secs_f64() * 1e4) as usize),
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a frame's milliseconds"
            )]
            shadow_time: n((planner.shadows_blurred().as_secs_f64() * 1e4) as usize),
            scale: 100,
        }
    }
}

impl FrameStages {
    /// Every stage, summed.
    #[must_use]
    pub fn total(&self) -> Duration {
        self.scale + self.plan + self.cpu_raster + self.gpu.total() + self.acquire + self.present
    }
}

/// Shadow mode for the hybrid planner on a live window — see
/// [`NativeRenderer::enable_planner_shadow`].
struct PlannerShadow {
    planner: ShadowPlanner,
    out: std::io::BufWriter<std::fs::File>,
    /// Set after the first failed write, so a full disk is reported once and
    /// then shadow mode quietly stops rather than failing every frame.
    broken: bool,
    /// `VIEWW_PLANNER_AUTHORITATIVE=1`: the mode machine inside
    /// [`ShadowPlanner`] may promote past shadow and, once its gate
    /// clears, hand whole-frame executor decisions back. The shadow log
    /// stays the observation record either way — the gate is fed by the
    /// same frames it.
    authoritative: bool,
    /// The plan computed before this frame drew (`plan_for_frame`), so
    /// [`Self::record_shadow`] observes the prediction the decision was
    /// actually made on instead of planning the frame a second time.
    /// `None` in plain shadow mode, where the plan is computed at record
    /// time exactly as it always was.
    pending: Option<(Option<Executor>, vieww_render_planner::ShadowPlan)>,
}

/// Presents [`vieww_paint::Scene`]s rasterised by `vieww-paint`'s `native`
/// backend, through `vieww-hal`'s Vulkan swapchain. See the module docs for
/// what this does and does not cover yet.
pub struct NativeRenderer {
    /// The Vulkan device, on [`PresentPath::Vulkan`]; `None` on the CPU path,
    /// which loads no GPU driver.
    device: Option<Rc<VulkanDevice>>,
    cpu: CpuRenderer,
    /// The GPU rasterizer, built on first use — see [`GpuRaster`].
    gpu: Option<GpuRaster>,
    /// Set when [`GpuRaster`]'s creation failed, so the attempt is made once
    /// and never again.
    gpu_unavailable: bool,
    /// The last presented frame's stage timings — see [`FrameStages`].
    stages: FrameStages,
    /// The hybrid planner in shadow mode, when enabled.
    shadow: Option<PlannerShadow>,
    /// The resolution scale of the GPU rasterizer's last frame, when that
    /// frame is what is on screen — the condition for the next GPU frame at
    /// the same scale redrawing only its damage. Any CPU frame or failure
    /// clears it: the GPU's kept frame no longer matches what the damage is
    /// measured against. (A change of scale is a new target size, which the
    /// renderer would refuse to keep anyway.)
    gpu_frame_current: Option<f32>,
    /// Which route a frame that may go direct takes — fixed, or measured on
    /// this device. See [`crate::gpu_route`].
    gpu_route: crate::gpu_route::RouteChooser,
    /// The resolution a GPU frame draws at — see [`crate::gpu_resolution`].
    gpu_resolution: crate::gpu_resolution::ResolutionChooser,
    /// Whether the last GPU frame had layers: the kind this frame is taken to
    /// be, because its scale is chosen before it is planned.
    gpu_lane: crate::gpu_resolution::Lane,
    /// Small-damage frames on a direct-route device take the blit route's
    /// retained damage path instead — see [`crate::gpu_route::SmallDamage`].
    small_damage: crate::gpu_route::SmallDamage,
    /// The Metal half, on [`PresentPath::Metal`] — see [`MetalGpu`].
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    metal: Option<MetalGpu>,
    /// The D3D12 half, on [`PresentPath::D3d12`] — see [`D3d12Gpu`].
    #[cfg(target_os = "windows")]
    d3d12: Option<D3d12Gpu>,
}

/// The D3D12 device a [`PresentPath::D3d12`] window presents through, and
/// the scene renderer built at the first GPU frame on the window's queue
/// (once; a failure is remembered).
#[cfg(target_os = "windows")]
struct D3d12Gpu {
    device: vieww_hal::d3d12::D3d12Device,
    renderer: Option<vieww_hal::d3d12::D3d12SceneRenderer>,
    planner: GpuPlanner,
    unavailable: bool,
}

/// The Metal device a [`PresentPath::Metal`] window presents through, and
/// the scene renderer built on it at the first GPU frame (once; a failure
/// is remembered, as [`GpuRaster`]'s is).
#[cfg(any(target_os = "ios", target_os = "macos"))]
struct MetalGpu {
    device: vieww_hal::metal::MetalDevice,
    renderer: Option<vieww_hal::metal::MetalSceneRenderer>,
    planner: GpuPlanner,
    unavailable: bool,
}

/// The GPU rasterizer goes before the device it was built on.
///
/// Fields drop in declaration order, and `device` is first — so without this,
/// the last window to close would destroy the `VkDevice` and *then* run
/// `SceneRenderer`'s `Drop`, which waits on and destroys its targets through
/// that device. While `SHARED_DEVICE` held a strong reference the device always
/// outlived every renderer and the order never mattered; since it holds a
/// `Weak`, a renderer can hold the last reference, and the order is the
/// difference between a clean teardown and a use-after-destroy.
impl Drop for NativeRenderer {
    fn drop(&mut self) {
        self.gpu = None;
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        {
            self.metal = None;
        }
        #[cfg(target_os = "windows")]
        {
            self.d3d12 = None;
        }
    }
}

impl fmt::Debug for NativeRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeRenderer")
            .field("cached_fonts", &self.cpu.cached_fonts())
            .finish_non_exhaustive()
    }
}

/// The outcome of a [`NativeRenderer::present_planned`] frame.
#[derive(Debug, Clone, Copy)]
pub struct PlannedFrame {
    /// The CPU rasterizer's report. Zeroed on GPU frames — see
    /// [`present_planned`](NativeRenderer::present_planned) for why zeroes
    /// are the honest value rather than a partial one.
    pub report: SceneReport,
    /// Whether the GPU rasterizer drew this frame. `false` means the planner
    /// had gaps (or the pipelines could not be built), and the CPU drew it.
    pub drawn_on_gpu: bool,
    /// Whether the GPU frame went straight into the swapchain image, with no
    /// readback through host memory. `false` for a CPU frame and for a GPU
    /// frame that took the readback path (a translucent window, or a driver
    /// without the blit support `VulkanDevice::can_blit_scene_frames` asks
    /// for).
    pub presented_directly: bool,
    /// Where this frame's time went. See [`FrameStages`].
    pub stages: FrameStages,
    /// Nothing was handed to the swapchain: the picture on screen is already
    /// this frame's. Such a frame returns at once — no vsync was waited for —
    /// so a loop that paces itself on the present has to pace this one some
    /// other way (`App`'s `about_to_wait`).
    pub presented_nothing: bool,
    /// Device pixels the GPU redrew: the frame's damage when it could keep
    /// the rest of its previous frame, the whole render extent when it could
    /// not. `None` for a CPU frame.
    pub gpu_redrawn: Option<u64>,
}

/// The scene to rasterise at the swapchain's extent: the frame itself when
/// logical and physical sizes agree, the frame lifted into physical pixels
/// through [`Scene::scaled`] when they do not — the same decision, for the
/// same reason, as [`present_damaged`](NativeRenderer::present_damaged)
/// makes (glyph outlines and hairlines scan-converted at the device's own
/// resolution, never magnified).
fn frame_at_device_resolution<'a>(
    scene: &'a Scene,
    logical_size: (u32, u32),
    physical: (u32, u32),
    scale: Scale,
) -> std::borrow::Cow<'a, Scene> {
    if logical_size == physical {
        std::borrow::Cow::Borrowed(scene)
    } else {
        std::borrow::Cow::Owned(scene.scaled(scale.factor()))
    }
}

impl NativeRenderer {
    /// Bytes of an earlier launch's pipeline cache the GPU device started
    /// with (`None` on the CPU present, which has no device).
    #[must_use]
    pub fn pipeline_cache_seed(&self) -> Option<usize> {
        self.device
            .as_ref()
            .map(|device| device.pipeline_cache_seed())
    }

    /// Write the GPU device's pipeline cache to disk — see
    /// `vieww_hal::vulkan::pipeline_cache`. `None` on the CPU present.
    pub fn save_pipeline_cache(&self) -> Option<std::io::Result<usize>> {
        self.device
            .as_ref()
            .map(|device| device.save_pipeline_cache())
    }

    /// Open a window and a renderer to present into it.
    ///
    /// # Errors
    ///
    /// [`NativeError::Device`] if no Vulkan loader is present, or no adapter
    /// supports both a graphics queue and presenting to this window.
    ///
    /// # Panics
    ///
    /// If `width` or `height` is zero.
    /// The name of the GPU this renderer presents through, as the driver
    /// reports it — for the startup trace and for logs, where "which of a
    /// hybrid laptop's GPUs did it pick" is the first question.
    #[must_use]
    pub fn adapter_name(&self) -> String {
        use vieww_hal::Device as _;
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if let Some(metal) = &self.metal {
            return format!("{} (Metal)", metal.device.info().name);
        }
        #[cfg(target_os = "windows")]
        if let Some(d3d12) = &self.d3d12 {
            return format!("{} (D3D12)", d3d12.device.info().name);
        }
        self.device.as_ref().map_or_else(
            || "none (CPU present: no GPU driver loaded)".to_owned(),
            |device| device.info().name,
        )
    }

    pub fn for_window(
        window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
        width: u32,
        height: u32,
    ) -> Result<(Self, NativeSurface), NativeError> {
        Self::for_window_with(window, width, height, CpuRenderer::new())
    }

    /// The same, presenting through a rasterizer the caller configured.
    ///
    /// # Why this exists
    ///
    /// [`for_window`](Self::for_window) constructed `CpuRenderer::new()`, and
    /// that was the only rasterizer a windowed application could ever have. The
    /// consequence was not theoretical: `vieww_paint::native::NativeRenderer`
    /// offers `with_color_pipeline` — the linear-light compositing path, built,
    /// tested and documented at length in `native/linear.rs` as the
    /// colorimetrically correct way to blend a gradient or a translucent
    /// overlay — and `with_glyph_outline_budget_bytes`, for a
    /// memory-constrained target. **Neither could be reached from a real
    /// window.** They were configurable in a unit test and fixed in every
    /// application, which is a worse position than not having them.
    ///
    /// So the rasterizer is a parameter. `for_window` stays as the short form
    /// with the default, which is what almost every caller wants; this is the
    /// one that makes the crate's own options usable.
    ///
    /// # Errors
    ///
    /// As [`for_window`](Self::for_window).
    ///
    /// # Panics
    ///
    /// If `width` or `height` is zero.
    pub fn for_window_with(
        window: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
        width: u32,
        height: u32,
        cpu: CpuRenderer,
    ) -> Result<(Self, NativeSurface), NativeError> {
        let (device, swapchain) = shared_device_for(window, width, height)?;
        Ok((
            Self::with_device(Some(device), cpu),
            NativeSurface {
                kind: SurfaceKind::Vulkan(swapchain),
            },
        ))
    }

    /// Open a window's renderer on `path`: [`PresentPath::Cpu`] presents
    /// without a GPU driver, falling back to Vulkan if the platform's CPU
    /// present cannot open (the error is returned only if both fail).
    ///
    /// # Errors
    ///
    /// As [`for_window`](Self::for_window).
    ///
    /// # Panics
    ///
    /// If `width` or `height` is zero.
    pub fn for_window_on(
        window: &Arc<Window>,
        width: u32,
        height: u32,
        path: PresentPath,
    ) -> Result<(Self, NativeSurface), NativeError> {
        if path == PresentPath::Cpu {
            match CpuPresenter::new(window, width, height) {
                Ok(cpu) => {
                    return Ok((
                        Self::with_device(None, CpuRenderer::new()),
                        NativeSurface {
                            kind: SurfaceKind::Cpu(cpu),
                        },
                    ));
                }
                Err(error) => {
                    eprintln!("vieww: {error}; presenting through Vulkan instead");
                }
            }
        }
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if path == PresentPath::Metal {
            match Self::metal_for_window(window, width, height) {
                Ok(opened) => return Ok(opened),
                Err(error) => {
                    eprintln!("vieww: Metal present: {error}; presenting through Vulkan instead");
                }
            }
        }
        #[cfg(target_os = "windows")]
        if path == PresentPath::D3d12 {
            match Self::d3d12_for_window(window, width, height) {
                Ok(opened) => return Ok(opened),
                // Not Vulkan: on a hybrid laptop its loader wakes the
                // discrete GPU (seconds) and its Intel driver crashed — the
                // reasons D3D12 is the default. The CPU present loads no
                // GPU driver at all; Vulkan only if that fails too.
                Err(error) => match CpuPresenter::new(window, width, height) {
                    Ok(cpu) => {
                        eprintln!("vieww: D3D12 present: {error}; presenting on the CPU instead");
                        return Ok((
                            Self::with_device(None, CpuRenderer::new()),
                            NativeSurface {
                                kind: SurfaceKind::Cpu(cpu),
                            },
                        ));
                    }
                    Err(cpu_error) => eprintln!(
                        "vieww: D3D12 present: {error}; CPU present: {cpu_error}; presenting \
                         through Vulkan instead"
                    ),
                },
            }
        }
        Self::for_window(window.as_ref(), width, height)
    }

    /// A [`PresentPath::D3d12`] window: the first hardware D3D12 adapter
    /// (DXGI's order, which leads with the GPU driving the display) and a
    /// flip swapchain on the window's `HWND`.
    #[cfg(target_os = "windows")]
    fn d3d12_for_window(
        window: &Arc<Window>,
        width: u32,
        height: u32,
    ) -> Result<(Self, NativeSurface), NativeError> {
        use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
        let handle = window
            .window_handle()
            .map_err(|error| NativeError::Device(error.to_string()))?;
        let RawWindowHandle::Win32(win32) = handle.as_raw() else {
            return Err(NativeError::Device("not a Win32 window".to_owned()));
        };
        let device = take_d3d12_prewarm()
            .unwrap_or_else(vieww_hal::d3d12::D3d12Device::new)
            .map_err(|error| NativeError::Device(error.to_string()))?;
        // SAFETY: the window's own HWND from `raw-window-handle`; the window
        // outlives its surface (the app releases surfaces before windows).
        let presenter = unsafe {
            vieww_hal::d3d12::D3d12WindowPresenter::for_hwnd(
                &device,
                win32.hwnd.get(),
                width,
                height,
            )
        }
        .map_err(|error| NativeError::Device(error.to_string()))?;
        let mut renderer = Self::with_device(None, CpuRenderer::new());
        renderer.d3d12 = Some(D3d12Gpu {
            device,
            renderer: None,
            planner: gpu_planner(),
            unavailable: false,
        });
        Ok((
            renderer,
            NativeSurface {
                kind: SurfaceKind::D3d12(presenter),
            },
        ))
    }

    /// A [`PresentPath::Metal`] window: the system Metal device and a
    /// `CAMetalLayer` on the window's view.
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    fn metal_for_window(
        window: &Arc<Window>,
        width: u32,
        height: u32,
    ) -> Result<(Self, NativeSurface), NativeError> {
        use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
        let handle = window
            .window_handle()
            .map_err(|error| NativeError::Device(error.to_string()))?;
        let view = match handle.as_raw() {
            RawWindowHandle::UiKit(uikit) => uikit.ui_view,
            RawWindowHandle::AppKit(appkit) => appkit.ns_view,
            _ => return Err(NativeError::Device("not a UIKit/AppKit window".to_owned())),
        };
        let device = vieww_hal::metal::MetalDevice::new()
            .map_err(|error| NativeError::Device(error.to_string()))?;
        // SAFETY: `view` is the window's own view from `raw-window-handle`;
        // the window outlives its surface (the app releases surfaces before
        // windows), and window creation runs on the main thread.
        let layer = unsafe {
            vieww_hal::metal::MetalLayerPresenter::for_view(
                &device,
                view,
                width,
                height,
                window.scale_factor(),
            )
        }
        .map_err(|error| NativeError::Device(error.to_string()))?;
        let mut renderer = Self::with_device(None, CpuRenderer::new());
        renderer.metal = Some(MetalGpu {
            device,
            renderer: None,
            planner: gpu_planner(),
            unavailable: false,
        });
        Ok((
            renderer,
            NativeSurface {
                kind: SurfaceKind::Metal(layer),
            },
        ))
    }

    fn with_device(device: Option<Rc<VulkanDevice>>, mut cpu: CpuRenderer) -> Self {
        // Time the CPU raster by kind of command (`FrameStages::cpu_kinds`)
        // when asked: two clock reads a command, so off unless measuring.
        if std::env::var("VIEWW_RASTER_PROFILE").is_ok_and(|v| v == "1") {
            cpu.profile_kinds(true);
        }
        Self {
            device,
            cpu,
            gpu: None,
            gpu_unavailable: false,
            stages: FrameStages::default(),
            shadow: None,
            gpu_frame_current: None,
            gpu_route: crate::gpu_route::RouteChooser::new(gpu_route_mode()),
            gpu_resolution: crate::gpu_resolution::ResolutionChooser::new(
                crate::quality::gpu_resolution(),
            ),
            gpu_lane: crate::gpu_resolution::Lane::Flat,
            small_damage: crate::gpu_route::SmallDamage::default(),
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            metal: None,
            #[cfg(target_os = "windows")]
            d3d12: None,
        }
    }

    /// Cached glyph outlines — forwarded from the CPU rasterizer.
    #[must_use]
    pub fn cached_fonts(&self) -> usize {
        self.cpu.cached_fonts()
    }

    /// Where the last presented frame's time went, from either present path.
    #[must_use]
    pub const fn last_stages(&self) -> FrameStages {
        self.stages
    }

    /// Run the hybrid planner in **shadow mode** beside every
    /// [`present_planned`](Self::present_planned) frame, appending one JSON
    /// line per frame to `path`.
    ///
    /// Each line is a `vieww_render_planner::ShadowFrame`: the per-pass
    /// placement the planner would have chosen, its prediction, which
    /// rasterizer actually drew the frame, how long that took
    /// ([`FrameStages::total`]), and why the live path took that rasterizer
    /// when it was not a free choice. Nothing about what is drawn changes.
    /// This is the evidence an authoritative hybrid rollout needs — see that
    /// module's docs.
    ///
    /// The planner plans as this device: a discrete GPU as
    /// `DeviceProfile::DESKTOP_DISCRETE` (an integrated one with its `gpu`
    /// kind set to match), a mobile target as `MOBILE_TILE_BASED`, a CPU
    /// "GPU" (lavapipe, SwiftShader) as `CPU_ONLY_FALLBACK`.
    ///
    /// Only `present_planned` frames are recorded: they are whole-frame
    /// repaints, which is what the planner predicts. A
    /// [`present_damaged`](Self::present_damaged) frame repaints a damaged
    /// region, and comparing it to a whole-frame prediction would teach the
    /// calibration that the CPU is ten times faster than it is.
    ///
    /// **Not free:** planning builds two graphs and allocates per frame, so
    /// leave this off when measuring allocations or frame time for a budget.
    /// Applications enable it with `VIEWW_PLANNER_SHADOW=<file>` (see
    /// `app.rs`).
    ///
    /// # Errors
    ///
    /// The file could not be opened for appending.
    pub fn enable_planner_shadow(&mut self, path: &Path) -> std::io::Result<()> {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        let mut planner = ShadowPlanner::new(self.planner_profile());
        // FW-22, the calibration loop's seed step: `VIEWW_PLANNER_CALIBRATE=1`
        // runs the startup micro-benchmark once and feeds *both halves* —
        // the planning profile the heuristic divides by, and the measured
        // model's `draw` rate the plan an authoritative planner acts on is
        // priced at. One run feeds both; the profile picker above stays a
        // pure pick, and the steady frames past the launch window do the
        // correcting (see `ShadowPlanner::seed_cpu_fill_benchmark`).
        if planner_calibration() {
            planner.seed_cpu_fill_benchmark();
        }
        self.shadow = Some(PlannerShadow {
            planner,
            out: std::io::BufWriter::new(file),
            broken: false,
            authoritative: false,
            pending: None,
        });
        Ok(())
    }

    /// Let the hybrid planner's mode machine run to completion: shadow,
    /// then shadow on the calibrated profile, then — if its gate (the
    /// advisory's "RMSE < 5% over 1000+ frames") clears — whole-frame
    /// executor decisions on frames the planner recommends the CPU for.
    /// The GPU side needs no actuation: the live path already prefers the
    /// GPU whenever `ScenePlan::is_complete` passes, and a `Mixed`
    /// recommendation stays unactionable until a backend can execute a
    /// split frame.
    ///
    /// Requires [`Self::enable_planner_shadow`] first — the gate is fed by
    /// the shadow log's own observations, and an authoritative planner
    /// with no observation loop would be a decision with no evidence
    /// behind it.
    ///
    /// # Errors
    ///
    /// Shadow mode was never enabled, with the reason as the message.
    pub fn enable_planner_authoritative(&mut self) -> Result<(), String> {
        let Some(shadow) = self.shadow.as_mut() else {
            return Err(
                "planner shadow is not enabled; set VIEWW_PLANNER_SHADOW to a log path \
                 so the authoritative gate has something to read"
                    .to_owned(),
            );
        };
        shadow.authoritative = true;
        // Permission is granted to the planner that already runs
        // (`allow_authoritative`), not to a rebuilt one: everything the
        // shadow half accumulated — the launch window already served, the
        // measured history the micro-benchmark seeded, the raw calibration
        // — survives the grant, where a fresh planner would restart the
        // launch window and drop the seed it would then have to re-measure.
        shadow.planner.allow_authoritative();
        Ok(())
    }

    /// The planner's assumed profile for this window's device — a pure pick
    /// from the backend's own adapter type, with no measurement in it.
    /// Calibration is not this function's job: `enable_planner_shadow`
    /// seeds the planner (`ShadowPlanner::seed_cpu_fill_benchmark`, behind
    /// `VIEWW_PLANNER_CALIBRATE=1`), because a measurement belongs to the
    /// planner it feeds — both halves of it, the profile *and* the
    /// measured-cost history — and this function is called per window,
    /// while the seed is once per planner.
    fn planner_profile(&self) -> DeviceProfile {
        use vieww_hal::Device as _;
        // On the CPU present path no device was opened to ask; plan as this
        // kind of machine's usual GPU, which is what the log is for.
        self.device.as_ref().map_or_else(
            || profile_for(""),
            |device| profile_for(&device.info().device_type),
        )
    }

    /// Plan `scene` in shadow and log what actually happened to it.
    ///
    /// On a GPU frame the backend's own timestamp-query buckets
    /// ([`GpuPassTimes`], in `stages.gpu_passes`) are fed into the planner's
    /// measured-cost history first — the connection the planner's audit asked
    /// for: real per-kind GPU timings, per frame, from the live loop. They
    /// only ever refine the plan an *authoritative* planner acts on (see
    /// `ShadowPlanner::note_gpu_pass_kind`), never the logged predictions.
    fn record_shadow(
        &mut self,
        scene: &Scene,
        extent: (u32, u32),
        executor: Executor,
        fallback: Option<String>,
    ) {
        // Read before the mutable shadow borrow: the timings are this
        // frame's, already settled in `stages`.
        let gpu_kinds = self.stages.gpu_passes;
        let Some(shadow) = self.shadow.as_mut().filter(|s| !s.broken) else {
            return;
        };
        // A bucket the timestamps did not touch is a zero: an absence, which
        // `note_gpu_pass_kind` ignores rather than records as free work.
        let note = |planner: &mut ShadowPlanner, kind: &'static str, ms: std::time::Duration| {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a GPU timing in ms fits an f32"
            )]
            planner.note_gpu_pass_kind(kind, (ms.as_secs_f64() * 1000.0) as f32);
        };
        if let Some(kinds) = gpu_kinds {
            note(
                &mut shadow.planner,
                vieww_render_planner::measured_kinds::DRAW,
                kinds.draw,
            );
            note(
                &mut shadow.planner,
                vieww_render_planner::measured_kinds::LAYERS,
                kinds.layers,
            );
            note(
                &mut shadow.planner,
                vieww_render_planner::measured_kinds::FILTERS,
                kinds.filters,
            );
            note(
                &mut shadow.planner,
                vieww_render_planner::measured_kinds::SHADOWS,
                kinds.shadows,
            );
            note(
                &mut shadow.planner,
                vieww_render_planner::measured_kinds::BLIT,
                kinds.blit,
            );
        }
        // The CPU half of the same connection (FW-22): a CPU frame's own
        // raster stage, as a rate over the frame's pixels — the number the
        // startup benchmark seeded and every later CPU frame refines. Only
        // `present_planned` frames are recorded and they are whole-frame
        // repaints, so `cpu_raster` is exactly the whole-frame cost the
        // `draw` rate is priced per pixel of; a split frame rasterises the
        // whole scene on the CPU too (the GPU band only overwrites rows),
        // so it feeds the same rate, while a GPU frame's zero raster stage
        // records nothing. Per-kind CPU rates would need per-kind pixel
        // counts the raster stage does not carry, so `draw` is the whole
        // honest CPU vocabulary today — `note_cpu_pass_kind` refuses the
        // launch window either way.
        if executor != Executor::Gpu && !self.stages.cpu_raster.is_zero() {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a frame extent is a small number of pixels"
            )]
            let pixels = (extent.0 as f32) * (extent.1 as f32);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a raster time in ms fits an f32"
            )]
            let ms = (self.stages.cpu_raster.as_secs_f64() * 1000.0) as f32;
            shadow.planner.note_cpu_pass_kind(
                vieww_render_planner::measured_kinds::DRAW,
                ms,
                pixels,
            );
        }
        // A pending plan (authoritative mode planned this frame *before*
        // it drew, to decide who drew it) is the prediction to record —
        // replanning would measure the model against a different answer
        // than the one it acted on.
        let plan = match shadow.pending.take() {
            Some((_, plan)) => plan,
            None => match shadow.planner.plan(scene, extent.0, extent.1) {
                Some(plan) => plan,
                None => return,
            },
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a frame time in ms fits an f32"
        )]
        let actual_ms = (self.stages.total().as_secs_f64() * 1000.0) as f32;
        let frame = shadow
            .planner
            .observe(plan, "window", extent, executor, actual_ms, fallback);
        if let Err(error) =
            writeln!(shadow.out, "{}", frame.to_json_line()).and_then(|()| shadow.out.flush())
        {
            eprintln!("vieww: planner shadow log stopped: {error}");
            shadow.broken = true;
        }
    }

    /// Rasterise `scene` on the CPU and present it to `surface`. Always a
    /// full repaint (see the module docs on why there is no damage path
    /// yet).
    ///
    /// `scene`'s commands are recorded in *logical* pixels, against
    /// `logical_size`; `surface` is measured in *physical* ones (see
    /// [`crate::Scale`]). At 1:1 the two match and this rasterises straight
    /// into the swapchain's own resolution. Off 1:1 the frame — scene and
    /// damage alike — is lifted into physical pixels through
    /// [`Scene::scaled`](vieww_paint::Scene::scaled) before rasterising, so
    /// glyph outlines and hairlines are scan-converted at device resolution
    /// and never magnified. That is the same door `film_lab`'s `SCALE_FACTOR`
    /// receipts render 4K through, and it replaced the old behaviour —
    /// rasterise at `logical_size`, then nearest-neighbour-upscale — whose
    /// cost was not only the soft edges a HiDPI display made visible but a
    /// full-frame buffer walk and allocation per present.
    ///
    /// # Errors
    ///
    /// [`NativeError::Render`] if rasterising failed, or
    /// [`NativeError::Present`] if the swapchain image could not be acquired
    /// or presented, even after one rebuild attempt.
    pub fn present(
        &mut self,
        surface: &mut NativeSurface,
        scene: &Scene,
        base: Color,
        logical_size: (u32, u32),
        scale: Scale,
    ) -> Result<SceneReport, NativeError> {
        self.present_damaged(surface, scene, None, base, logical_size, scale)
    }

    /// [`present`](Self::present), repainting only what `damage` says changed.
    ///
    /// # What this changes, and what it deliberately does not
    ///
    /// The **rasterisation** becomes incremental: the CPU renderer keeps the
    /// pixels it produced last frame and clears, redraws and converts only
    /// the damaged regions — see
    /// `vieww_paint::native::NativeRenderer::render_retained`, which also
    /// documents why the regions are a write mask rather than a smaller
    /// surface. Measured on the Studio shell at 1440x900: a full frame is
    /// 123 ms, the same frame through `render_damaged` (which culls commands
    /// but still rebuilds the whole framebuffer) is 13 ms, and through the
    /// retained path with nothing changed it is **0.5 ms**.
    ///
    /// The **upload** stays whole. A swapchain hands out a different image
    /// each frame, so the pixels this renderer kept are not the pixels
    /// already on the image being presented into; copying the full buffer is
    /// correct and costs a memcpy of a few megabytes. Narrowing that to the
    /// damaged rectangles needs `VK_KHR_incremental_present` and a per-image
    /// record of what each one already holds — a real follow-up, and a much
    /// smaller one than this, because the expensive half is now gone.
    ///
    /// Passing `None` repaints in full, which is what a resize and a first
    /// frame want.
    ///
    /// # Errors
    ///
    /// As [`present`](Self::present).
    pub fn present_damaged(
        &mut self,
        surface: &mut NativeSurface,
        scene: &Scene,
        damage: Option<&Damage>,
        base: Color,
        logical_size: (u32, u32),
        scale: Scale,
    ) -> Result<SceneReport, NativeError> {
        let (physical_width, physical_height) = surface.extent();
        let (logical_width, logical_height) = logical_size;
        self.stages = FrameStages::default();
        self.gpu_frame_current = None;
        let rasterising = Instant::now();
        // What this frame changes, for a CPU surface that converts only that.
        // A retained render falls back to a full one when the size changed
        // since the last frame; so does this.
        let resized =
            self.cpu.last_frame().len() != physical_width as usize * physical_height as usize * 4;
        // A farm run that asked for a picture of the screen gets the frame
        // the CPU rasteriser last made: one atomic read when it did not ask.
        if !resized {
            crate::farm::tap::offer(self.cpu.last_frame(), physical_width, physical_height);
        }
        let mut changed = Changed::All;

        // **Rasterise at the device's own resolution whenever the two differ.**
        //
        // The old path rasterised at `logical_size` and nearest-neighbour-
        // upscaled into the swapchain: on a phone — where the ratio is ~3, not
        // the 2 a laptop reports — every glyph was drawn at a third of its
        // linear resolution and then tripled, which reads on screen as text
        // nobody sharpened. `Scene::scaled` lifts the whole frame into
        // physical pixels *after* compositing, where there are no repaint
        // boundaries left to lose the ratio, so glyph outlines and hairlines
        // are scan-converted at device resolution rather than magnified —
        // the film lab's `SCALE_FACTOR` receipts render 4K through exactly
        // this door.
        //
        // The comparison is against the sizes rather than `scale.is_one()`
        // alone: a scale that rounds back to the same extent (a 1.25 window
        // dragged onto a 1x monitor mid-transition, say) has nothing to
        // scale and a borrowed buffer to present, and the truncated
        // `logical_size` a caller derived from `physical / scale` can differ
        // from the swapchain by a rounding pixel — that case scales, and the
        // renderer clips the sub-pixel remainder.
        let report = if (logical_width, logical_height) == (physical_width, physical_height) {
            match damage {
                Some(damage) => {
                    if !resized {
                        changed = Changed::from_damage(damage, (physical_width, physical_height));
                    }
                    self.cpu.render_retained_in_place(
                        scene,
                        damage,
                        logical_width,
                        logical_height,
                        base,
                    )?
                }
                None => self
                    .cpu
                    .render_in_place(scene, logical_width, logical_height, base)?,
            }
        } else {
            let factor = scale.factor();
            let scaled = scene.scaled(factor);
            self.stages.scale = rasterising.elapsed();
            #[expect(
                clippy::cast_precision_loss,
                reason = "a swapchain extent is a small number of pixels"
            )]
            let surface_width = physical_width as f32;
            #[expect(
                clippy::cast_precision_loss,
                reason = "a swapchain extent is a small number of pixels"
            )]
            let surface_height = physical_height as f32;
            let physical_surface = Rect::new(0.0, 0.0, surface_width, surface_height);
            match damage {
                // The damage is logical, against a logical surface — `Physical`
                // rebuilds it against the physical one, scaling each region
                // (and its antialiasing bleed) exactly as it scales the ink.
                Some(logical) => {
                    let physical = Physical::new(scene, logical, scale, physical_surface);
                    if !resized {
                        changed = Changed::from_damage(
                            physical.damage(),
                            (physical_width, physical_height),
                        );
                    }
                    self.cpu.render_retained_in_place(
                        &scaled,
                        physical.damage(),
                        physical_width,
                        physical_height,
                        base,
                    )?
                }
                None => self
                    .cpu
                    .render_in_place(&scaled, physical_width, physical_height, base)?,
            }
        };

        self.stages.cpu_raster = rasterising.elapsed() - self.stages.scale;
        self.stages.cpu_core = current_core();
        self.stages.cpu_kinds = self.cpu.last_kind_times();
        self.present_last_cpu_frame(surface, (physical_width, physical_height), changed)?;
        Ok(report)
    }

    /// Present the CPU rasterizer's retained output, timing it into
    /// [`FrameStages::present`].
    fn present_last_cpu_frame(
        &mut self,
        surface: &mut NativeSurface,
        (physical_width, physical_height): (u32, u32),
        changed: Changed,
    ) -> Result<(), NativeError> {
        // In place: the renderer's retained output is read directly, rather
        // than copied into a fresh `Pixels` every frame — that copy was a
        // full-frame allocation per present, which the Vieww standard's
        // steady-state clause counts. The rasterisation already ran at the
        // swapchain's own extent, so there is nothing left to resample.
        // A GPU frame may still be in flight, holding a wait on the swapchain's
        // acquire semaphore that `present_pixels` is about to signal again —
        // see `SceneRenderer::settle`.
        if let Some(gpu) = &mut self.gpu {
            gpu.renderer
                .settle()
                .map_err(|error| NativeError::Render(error.to_string()))?;
        }
        let frame = self.cpu.last_frame();
        debug_assert_eq!(
            frame.len(),
            physical_width as usize * physical_height as usize * 4,
            "the renderer rasterised at the swapchain's extent"
        );

        let presenting = Instant::now();
        // On a CPU surface, getting a buffer from the OS is timed apart from
        // filling and posting it, into `acquire` — the same split the Vulkan
        // path's direct GPU frames have. Waiting for a free buffer (the
        // compositor's pacing) and copying pixels are different problems,
        // and one `present` number could not tell them apart (Galaxy S20,
        // 2026-10-16: 7.1 ms of "present").
        let mut acquired = Duration::ZERO;
        match (&mut surface.kind, &self.device) {
            (SurfaceKind::Cpu(cpu), _) => {
                acquired = cpu.present(frame, (physical_width, physical_height), changed)?;
            }
            (SurfaceKind::Vulkan(swapchain), Some(device)) => device
                .present_pixels(swapchain, frame)
                .map_err(|error| NativeError::Present(error.to_string()))?,
            (SurfaceKind::Vulkan(_), None) => {
                return Err(NativeError::Present(
                    "a Vulkan surface on a renderer with no device".to_owned(),
                ));
            }
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            (SurfaceKind::Metal(layer), _) => {
                layer
                    .present_pixels(frame)
                    .map_err(|error| NativeError::Present(error.to_string()))?;
                acquired = layer.last_timings().acquire;
            }
            #[cfg(target_os = "windows")]
            (SurfaceKind::D3d12(window), _) => {
                window
                    .present_pixels(frame)
                    .map_err(|error| NativeError::Present(error.to_string()))?;
                acquired = window.last_timings().acquire;
            }
        }
        self.stages.acquire = acquired;
        self.stages.present = presenting.elapsed().saturating_sub(acquired);
        Ok(())
    }

    /// Match the surface to a window that changed size. Contents are gone
    /// after this — the next [`present`](Self::present) repaints in full,
    /// which today it always does anyway (see the module docs).
    ///
    /// # Errors
    ///
    /// [`NativeError::Present`] if the swapchain could not be rebuilt at the
    /// new size (the surface was likely invalidated — e.g. the window
    /// closed mid-resize).
    pub fn resize(
        &self,
        surface: &mut NativeSurface,
        width: u32,
        height: u32,
    ) -> Result<(), NativeError> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        match (&mut surface.kind, &self.device) {
            (SurfaceKind::Cpu(cpu), _) => cpu.resize(width, height),
            (SurfaceKind::Vulkan(swapchain), Some(device)) => swapchain
                .recreate(device, width, height)
                .map_err(|error| NativeError::Present(error.to_string())),
            (SurfaceKind::Vulkan(_), None) => Ok(()),
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            (SurfaceKind::Metal(layer), _) => {
                layer.resize(width, height);
                Ok(())
            }
            #[cfg(target_os = "windows")]
            (SurfaceKind::D3d12(window), _) => window
                .resize(width, height)
                .map_err(|error| NativeError::Present(error.to_string())),
        }
    }

    /// The panel's own frame interval, which decides whether a GPU frame is
    /// fast enough — not the rate the window has fallen to. Told before a
    /// frame; a value that has not changed costs nothing.
    pub(crate) fn set_panel_interval(&mut self, interval: Duration) {
        self.gpu_route.set_interval(interval);
        self.gpu_resolution.set_interval(interval);
    }

    /// Rasterise on the GPU when the scene plans complete, on the CPU when it
    /// does not, and present either way through the same swapchain.
    ///
    /// This is the join the worklist called §2.6 and closed on 2026-10-09
    /// (evidence in `TRACKER.md`): `SceneRenderer` could
    /// execute a whole frame as one draw call, and `VulkanSwapchain` could
    /// put pixels on a screen, and nothing connected them — the swapchain
    /// was presenting the CPU rasterizer's buffer, whatever the GPU could
    /// do. Now a frame is planned first ([`GpuPlanner`]), drawn with
    /// [`SceneRenderer`] when the plan is complete, and its pixels take the
    /// same `present_pixels` path the CPU's always took. A frame the planner
    /// cannot express falls back to a full CPU repaint — the plan's gaps and
    /// the fallback are the same agreement [`vieww_gpu::ScenePlan::is_complete`] and
    /// `present_damaged` have always had.
    ///
    /// The GPU path redraws only `damage` when the screen holds its own
    /// previous frame at full resolution — the frame target is kept between
    /// frames (see `SceneRenderer`'s module docs, and `gpu_frame_current`);
    /// otherwise, and for a first frame, a resize or `None`, it repaints in
    /// full. The read-back into host memory it does per frame is a
    /// parity-harness cost a real present would not pay — see
    /// `SceneRenderer::render_planned`'s own docs; the follow-up is rendering
    /// straight into the swapchain image, which needs the scene pipeline to
    /// target `VK_KHR_swapchain` images rather than its own framebuffer.
    ///
    /// Which half drew the frame is returned rather than implied, because
    /// the caller is the one reporting frame stats and pacing, and "the GPU
    /// is doing it" changes what those numbers mean.
    ///
    /// # Errors
    ///
    /// [`NativeError::Device`] if the GPU rasterizer's pipelines could not
    /// be built (once — see `GpuRaster`); after that, as
    /// [`present_damaged`](Self::present_damaged).
    pub fn present_planned(
        &mut self,
        surface: &mut NativeSurface,
        scene: &Scene,
        damage: Option<&Damage>,
        base: Color,
        logical_size: (u32, u32),
        scale: Scale,
    ) -> Result<PlannedFrame, NativeError> {
        let (physical_width, physical_height) = surface.extent();
        let extent = (physical_width, physical_height);
        self.stages = FrameStages::default();
        // Whether the GPU may redraw only this frame's damage is decided
        // from the state *before* this frame; whatever happens below, the
        // frame it leaves on screen sets it again.
        let previous_gpu_scale = self.gpu_frame_current.take();

        // The GPU rasterizer, once. Creation failure is remembered and this
        // becomes a CPU renderer permanently — see `gpu_unavailable`. A CPU
        // surface has no device to build one on, and draws every frame on the
        // CPU.
        let device = match (&surface.kind, &self.device) {
            (SurfaceKind::Vulkan(_), Some(device)) => Some(Rc::clone(device)),
            _ => None,
        };
        if let (None, false, Some(device)) = (&self.gpu, self.gpu_unavailable, &device) {
            match SceneRenderer::new(device) {
                Ok(mut renderer) => {
                    if !gpu_overlap() {
                        renderer
                            .set_overlap(false)
                            .map_err(|error| NativeError::Render(error.to_string()))?;
                    }
                    self.gpu = Some(GpuRaster {
                        planner: gpu_planner(),
                        renderer,
                    });
                    // An earlier launch's answer on this GPU and driver,
                    // so this one starts on it (`crate::gpu_route`).
                    let key = crate::gpu_route::memory_key(&device.driver_key());
                    self.gpu_resolution
                        .remember(crate::gpu_route::memory_file(), key.clone());
                    self.gpu_route.remember(key);
                }
                Err(error) => {
                    self.gpu_unavailable = true;
                    return Err(NativeError::Device(error.to_string()));
                }
            }
        }
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        let on_metal = matches!(surface.kind, SurfaceKind::Metal(_));
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        let on_metal = false;
        #[cfg(target_os = "windows")]
        let on_d3d12 = matches!(surface.kind, SurfaceKind::D3d12(_));
        #[cfg(not(target_os = "windows"))]
        let on_d3d12 = false;
        #[cfg(target_os = "windows")]
        if let (Some(gpu), SurfaceKind::D3d12(window)) = (self.d3d12.as_mut(), &surface.kind) {
            if gpu.renderer.is_none() && !gpu.unavailable {
                match vieww_hal::d3d12::D3d12SceneRenderer::with_queue(
                    &gpu.device,
                    window.queue().clone(),
                ) {
                    Ok(renderer) => gpu.renderer = Some(renderer),
                    Err(error) => {
                        gpu.unavailable = true;
                        return Err(NativeError::Device(error.to_string()));
                    }
                }
            }
        }
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        if let Some(metal) = self
            .metal
            .as_mut()
            .filter(|m| on_metal && m.renderer.is_none() && !m.unavailable)
        {
            match vieww_hal::metal::MetalSceneRenderer::new(&metal.device) {
                Ok(renderer) => metal.renderer = Some(renderer),
                Err(error) => {
                    metal.unavailable = true;
                    return Err(NativeError::Device(error.to_string()));
                }
            }
        }

        // **Lifted to device pixels once, for whichever rasterizer draws.**
        // Until 2026-10-15 a CPU fallback frame was lifted here for the
        // planner and then lifted again inside `present_damaged` — two
        // `Scene::scaled` calls per fallback frame on every HiDPI display.
        // Measuring the stages is what made the second one visible.
        //
        // The resolution scale (`VIEWW_GPU_SCALE`, `crate::quality`) applies
        // only to the direct GPU route: it renders the plan into targets a
        // fraction of the swapchain's size and the final blit enlarges, which
        // needs an opaque frame and a format that filters linearly. The lift
        // goes to the *scaled* extent — the plan's geometry lives in the space
        // the targets render — and the scale multiplies the display's own, so
        // text rasters at the reduced density too. That reduced density is
        // the point; the CPU fallback below re-lifts to full size if the plan
        // comes back with gaps.
        let direct_route = match (&surface.kind, &self.device) {
            (SurfaceKind::Vulkan(swapchain), Some(device)) => {
                base.a == 255 && device.can_scale_scene_frames(swapchain)
            }
            _ => false,
        };
        let render_scale = if direct_route {
            self.gpu_resolution.scale(self.gpu_lane)
        } else {
            1.0
        };
        let full_scene = scene;
        // **The damage, for a GPU frame that redraws only it** — see
        // `SceneRenderer`'s module docs. In device pixels, rounded out, then
        // grown by `GPU_DAMAGE_MARGIN`: the damage is measured against the
        // CPU rasterizer's antialiasing, and the GPU's edge coverage is a
        // different computation that may reach a little further. At a reduced
        // resolution the rectangles shrink with it, rounded outwards. Only
        // when the screen shows the GPU's own last frame at this same scale;
        // anything else redraws everything, as before.
        // At full resolution the GPU carries a scroll's copies itself
        // (`SceneRenderer::set_pending_copies`) and redraws only what
        // changed; at a reduced one the copies' destinations redraw instead.
        // The Metal renderer carries no scroll copies of its own (it has no
        // `set_pending_copies`): its damage includes the copies' destinations.
        let carry = render_scale >= 1.0 && !on_metal && !on_d3d12;
        let mut gpu_copies: Vec<(PixelRect, i32, i32)> = Vec::new();
        let gpu_damage: Option<Vec<PixelRect>> = match damage {
            Some(logical)
                if previous_gpu_scale.map(f32::to_bits) == Some(render_scale.to_bits()) =>
            {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a swapchain extent is a small number of pixels"
                )]
                let surface_rect =
                    Rect::new(0.0, 0.0, physical_width as f32, physical_height as f32);
                let physical = Physical::new(full_scene, logical, scale, surface_rect);
                if carry {
                    gpu_copies = gpu_copies_of(physical.damage());
                }
                match Changed::from_damage_with(physical.damage(), extent, !carry) {
                    Changed::All => None,
                    Changed::Regions(regions) => Some(
                        regions
                            .into_iter()
                            .map(|region| grown_for_gpu(scaled_for_gpu(region, render_scale)))
                            .collect(),
                    ),
                }
            }
            _ => None,
        };
        // **A no-op present for a frame that draws nothing.** `gpu_damage`
        // is `Some` only when the screen shows the GPU's own last frame at
        // exactly this scale (the arm's guard above), so an empty region
        // list with no copies to carry means plan, render and present would
        // all redraw a picture that is already on screen - the direct route
        // by design, the blit route by default, 1.7-5.0 ms of app work plus
        // a GPU woken per idle wake on every phone (the battery regression
        // the CPU path never had: its Android presenter posts nothing).
        //
        // Present nothing and keep the state that licensed the no-op, so
        // consecutive idle frames chain: the next frame's `gpu_damage` arm
        // matches again. Anything else - damage, copies, a first frame, a
        // resize, a mixed frame that reset `gpu_frame_current` - takes the
        // full path as before. `drawn_on_gpu` is true (the GPU route owns
        // the screen, and the stats class on it), and `presented_directly`
        // is true in the sense that counter exists for: this frame reached
        // the screen without host memory, by staying on it. The wait_loop
        // gpu_frame scenario's readback-or-direct assertion holds for a
        // frame that presented nothing, because nothing went through the
        // readback - and the counter must not become a third state the
        // suites have to learn.
        if gpu_damage.as_deref().is_some_and(<[PixelRect]>::is_empty) && gpu_copies.is_empty() {
            self.gpu_frame_current = Some(render_scale);
            return Ok(PlannedFrame {
                report: SceneReport::default(),
                drawn_on_gpu: true,
                presented_directly: true,
                presented_nothing: true,
                stages: self.stages,
                gpu_redrawn: None,
            });
        }
        let lifting = Instant::now();
        let (lifted_extent, lifted_scale) = if render_scale < 1.0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "frame extents are a small number of pixels"
            )]
            let scaled = (
                (physical_width as f32 * render_scale).round().max(1.0) as u32,
                (physical_height as f32 * render_scale).round().max(1.0) as u32,
            );
            let factor = scale.factor() * render_scale;
            (scaled, Scale::new(factor as f64))
        } else {
            (extent, scale)
        };
        let mut scene =
            frame_at_device_resolution(full_scene, logical_size, lifted_extent, lifted_scale);
        self.stages.scale = lifting.elapsed();

        // Why the CPU drew this frame, for the shadow log. Only ever built
        // when shadow mode is on: the frame path does not allocate otherwise.
        let mut fallback: Option<String> = None;

        // **`VIEWW_PLANNER_AUTHORITATIVE`: the hybrid planner, promoted,
        // deciding whole-frame placement.** The one place a planner opinion
        // can change what draws: planned *before* the GPU attempt, and a
        // CPU recommendation (only ever CPU — see `plan_for_frame`) skips
        // the GPU rasterizer entirely. Deliberately not on a
        // resolution-scaled frame: the plan would describe the scaled
        // extent while a CPU fallback draws full size, and feeding the
        // gate a prediction for a picture nobody drew is how a gate rots.
        // The plan is stashed so `record_shadow` records the prediction
        // the decision was made on, not a second one.
        // The planner's actuation, when it has one: a whole-frame CPU
        // recommendation, or — since the split-frame path landed — a
        // `Mixed` one, with the CPU band's fraction read off the plan the
        // decision was made on.
        let mut planner_act: Option<Executor> = None;
        let mut mixed_cpu_fraction: Option<f32> = None;
        if render_scale == 1.0 {
            if let Some(shadow) = self
                .shadow
                .as_mut()
                .filter(|s| !s.broken && s.authoritative)
            {
                let (act, plan) = shadow
                    .planner
                    .plan_for_frame(scene.as_ref(), extent.0, extent.1);
                if let Some(plan) = plan {
                    if act == Some(Executor::Mixed) {
                        mixed_cpu_fraction = Some(plan.mixed_cpu_fraction());
                    }
                    planner_act = act;
                    shadow.pending = Some((act, plan));
                }
            }
        }

        if planner_act == Some(Executor::Cpu) {
            // The planner's decision, not a plan with gaps: the GPU
            // rasterizer is healthy, it was simply told this frame is not
            // worth its overhead. The fallback string says which, so a
            // log analysis can tell a decision from a limitation.
            if self.shadow.is_some() {
                fallback = Some("planner authoritative: cpu".to_owned());
            }
        } else if let Some(frame) =
            self.present_planned_metal(surface, &scene, base, gpu_damage.as_deref(), &mut fallback)?
        {
            return Ok(frame);
        } else if let Some(frame) =
            self.present_planned_d3d12(surface, &scene, base, gpu_damage.as_deref(), &mut fallback)?
        {
            return Ok(frame);
        } else if let (
            Some(GpuRaster { planner, renderer }),
            Some(device),
            SurfaceKind::Vulkan(swapchain),
        ) = (self.gpu.as_mut(), device.as_ref(), &mut surface.kind)
        {
            #[expect(
                clippy::cast_precision_loss,
                reason = "a swapchain extent is a small number of pixels"
            )]
            let (width, height) = (lifted_extent.0 as f32, lifted_extent.1 as f32);
            let planning = Instant::now();
            let plan = planner.plan(scene.as_ref(), width, height);
            self.stages.plan = planning.elapsed();
            self.stages.counts = FrameCounts::of(planner, &plan);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a scale between 0 and 1, in hundredths"
            )]
            {
                self.stages.counts.scale = (render_scale * 100.0).round() as u32;
            }
            // **The split frame: a `Mixed` recommendation, executed.** Both
            // sides render the same frame; a row band decides whose pixels
            // show — see `crate::mixed`. The GPU draws only its band,
            // through the damage path; the CPU rasterises the frame as it
            // always does and supplies the CPU band's rows. A plan with
            // gaps cannot split (the GPU half would be missing pieces), so
            // the whole-frame paths below still arbitrate.
            if let Some(fraction) =
                mixed_cpu_fraction.filter(|_| planner_act == Some(Executor::Mixed))
            {
                if plan.is_complete() {
                    let bands = crate::mixed::Bands::from_fraction(physical_height, fraction);
                    let rasterising = Instant::now();
                    let report = self.cpu.render_in_place(
                        scene.as_ref(),
                        physical_width,
                        physical_height,
                        base,
                    )?;
                    self.stages.cpu_raster = rasterising.elapsed();
                    self.stages.cpu_core = current_core();
                    let band = bands.gpu_band(physical_width, physical_height);
                    let damage: Option<Vec<PixelRect>> = band.map(|b| vec![b]);
                    let (gpu_pixels, _redrawn) = renderer
                        .render_planned_damaged(
                            planner,
                            &plan,
                            physical_width,
                            physical_height,
                            base,
                            damage.as_deref(),
                        )
                        .map_err(|error| NativeError::Render(error.to_string()))?;
                    self.stages.gpu = renderer.last_timings();
                    self.stages.gpu_passes = renderer.last_pass_times();
                    let merged = crate::mixed::merge(
                        self.cpu.last_frame(),
                        &gpu_pixels,
                        &bands,
                        physical_width,
                        physical_height,
                    );
                    let presenting = Instant::now();
                    device
                        .present_pixels(swapchain, &merged)
                        .map_err(|error| NativeError::Present(error.to_string()))?;
                    self.stages.present = presenting.elapsed();
                    let reason = self.shadow.as_ref().map(|_| {
                        format!(
                            "split frame: cpu rows 0..{}, gpu rows {}..{physical_height}",
                            bands.cpu_rows, bands.cpu_rows
                        )
                    });
                    self.record_shadow(&scene, extent, Executor::Mixed, reason);
                    // The GPU's own target does not hold this frame — its
                    // CPU band is the renderer's retained previous content —
                    // so the next GPU frame must not trust it for damage.
                    self.gpu_frame_current = None;
                    return Ok(PlannedFrame {
                        report,
                        drawn_on_gpu: false,
                        presented_directly: false,
                        presented_nothing: false,
                        stages: self.stages,
                        gpu_redrawn: None,
                    });
                }
            }
            if plan.is_complete() {
                // Straight into the swapchain image when the frame is opaque
                // and the driver can blit the scene's RGBA16F into the
                // swapchain's format: the whole frame stays on the GPU. A
                // translucent window keeps the readback path, because the
                // scene targets are premultiplied and a blit cannot divide.
                // (`direct_route` above checked both, plus the linear filter
                // the resolution scale's enlarging blit needs.)
                if base.a == 255 && device.can_blit_scene_frames(swapchain) {
                    // The oldest frame in flight is done with the acquire
                    // semaphore this one will signal and every resource this
                    // one records over; the frame just before stays in flight,
                    // its GPU half overlapping this one's CPU half.
                    // Planning above ran while they drew; this is the
                    // remainder.
                    let flight = renderer
                        .settle_for_next_frame()
                        .map_err(|error| NativeError::Render(error.to_string()))?;
                    let acquiring = Instant::now();
                    let acquired = device
                        .acquire_image(swapchain, extent, flight)
                        .map_err(|error| NativeError::Present(error.to_string()))?;
                    self.stages.acquire = acquiring.elapsed();
                    let Some(image) = acquired else {
                        // The swapchain was rebuilt to a new size under this
                        // frame; the matching resize repaints.
                        return Ok(PlannedFrame {
                            report: SceneReport::default(),
                            drawn_on_gpu: true,
                            presented_directly: true,
                            presented_nothing: true,
                            stages: self.stages,
                            gpu_redrawn: None,
                        });
                    };
                    // Straight into the swapchain image when the frame is
                    // opaque and the driver can blit the scene's RGBA16F into
                    // the swapchain's format: the whole frame stays on the
                    // GPU. A translucent window keeps the readback path,
                    // because the scene targets are premultiplied and a blit
                    // cannot divide. (`direct_route` above checked both, plus
                    // the linear filter the resolution scale's enlarging blit
                    // needs.)
                    //
                    // A **depth-0** plan at full resolution on a swapchain
                    // whose images can be colour attachments skips even the
                    // blit: one render pass into the image the compositor
                    // reads, no RGBA16F intermediate, no carry, no f16→8-bit
                    // conversion — the route that exists for the low-end GPU,
                    // where those dominated the frame. Anything else (layers,
                    // a resolution scale, a surface that refuses the usage,
                    // `VIEWW_GPU_DIRECT=0`) keeps the blit path.
                    //
                    // A frame that *may* go direct goes the way the route
                    // chooser says: direct, unless it is fixed to the blit
                    // route or has measured the blit route clearly faster on
                    // this device — the full pass is the whole frame on a
                    // fill-bound GPU, and the damage is not. See
                    // `crate::gpu_route`.
                    let eligible =
                        image.color_attachment() && plan.target_depth == 0 && render_scale == 1.0;
                    let chosen = self.gpu_route.route();
                    // **Small damage keeps the retained frame**, on a device
                    // whose measured route is direct. Direct redraws every
                    // pixel by design; a three-row tick or a caret is a
                    // sliver of that, which the blit route redraws and copies
                    // alone. Only under `auto` (a pinned route is pinned).
                    //
                    // What a scroll carries counts as damage here: the kept
                    // frame's moved rows are copied out and back in, which is
                    // the same traffic as drawing them. A list's scroll is 2%
                    // new pixels and 69% carried ones, and that took a Redmi
                    // Note 7 15.6 ms of GPU where drawing it all took 13.8.
                    let share = damage_share(gpu_damage.as_deref(), extent)
                        + carried_share(&gpu_copies, extent);
                    let retained_small = eligible
                        && chosen == crate::gpu_route::Route::Direct
                        && self.gpu_route.is_auto()
                        && self.small_damage.prefer_retained(share);
                    let direct =
                        eligible && chosen == crate::gpu_route::Route::Direct && !retained_small;
                    let measured = || {
                        self.gpu_route
                            .compared()
                            .map_or_else(String::new, |(d, b)| {
                                format!(
                                    " (GPU frame medians: direct {:.1} ms, blit {:.1} ms)",
                                    d.as_secs_f64() * 1e3,
                                    b.as_secs_f64() * 1e3
                                )
                            })
                    };
                    let by = if self.gpu_route.is_remembered() {
                        "remembered from an earlier launch's measurement"
                    } else {
                        "chosen by measurement"
                    };
                    if retained_small {
                        // No share in it: it differs every frame, and this
                        // line is printed whenever it changes.
                        note_gpu_route(
                            "blit: small damage on a direct-route device keeps the retained \
                             frame and copies the damage alone",
                        );
                    } else if direct && self.gpu_route.is_auto() {
                        note_gpu_route(&format!(
                            "direct: depth-0 opaque frame rendered into the swapchain image; \
                             {by}{}",
                            measured()
                        ));
                    } else if direct {
                        note_gpu_route(
                            "direct: depth-0 opaque frame rendered into the swapchain image",
                        );
                    } else if eligible && self.gpu_route.is_auto() {
                        note_gpu_route(&format!(
                            "blit: damage into the intermediate; {by}{}",
                            measured()
                        ));
                    } else if eligible {
                        note_gpu_route(
                            "blit: VIEWW_GPU_DIRECT=0, the comparison switch (wait_loop's \
                             damage scenario, or an A/B on one phone)",
                        );
                    } else if !image.color_attachment() {
                        note_gpu_route("blit: the surface reports its swapchain images cannot be colour attachments");
                    } else if plan.target_depth != 0 {
                        note_gpu_route(
                            "blit: the plan has layers, so it renders into the intermediate",
                        );
                    } else {
                        note_gpu_route("blit: a resolution scale is set, so the frame renders small and enlarges");
                    }
                    if !direct {
                        renderer.set_pending_copies(std::mem::take(&mut gpu_copies));
                    }
                    let redrawn = match if direct {
                        renderer.render_planned_direct(planner, &plan, base, &image)
                    } else {
                        renderer.render_planned_to(
                            planner,
                            &plan,
                            base,
                            &image,
                            render_scale,
                            gpu_damage.as_deref(),
                        )
                    } {
                        Ok(redrawn) => redrawn,
                        Err(error) => {
                            let _ = device.abandon_acquired(swapchain, image);
                            return Err(NativeError::Render(error.to_string()));
                        }
                    };
                    self.stages.gpu = renderer.last_timings();
                    self.stages.gpu_passes = renderer.last_pass_times();
                    if eligible && !retained_small {
                        // The latest GPU time the renderer has, for the
                        // route in use; the chooser skips the frames around
                        // a switch, where that time is the other route's.
                        let gpu = self.stages.gpu_passes.map_or(Duration::ZERO, |p| p.total());
                        self.gpu_route.observe(gpu);
                    }
                    // And for the resolution in use, whatever the route: a
                    // whole flat frame at full size counts once its route is
                    // settled, not while the slower one is being tried. A
                    // small-damage frame counts too — small is not cheap on
                    // every phone (Redmi Note 7: 12% of the screen, 19 ms) —
                    // and is marked, since a cheap one is no evidence that a
                    // whole one would be.
                    let lane = if plan.target_depth == 0 {
                        crate::gpu_resolution::Lane::Flat
                    } else {
                        crate::gpu_resolution::Lane::Layered
                    };
                    if retained_small || !eligible || self.gpu_route.is_settled() {
                        let gpu = self.stages.gpu_passes.map_or(Duration::ZERO, |p| p.total());
                        let whole = share > crate::gpu_route::SMALL_SHARE;
                        self.gpu_resolution.observe(lane, render_scale, gpu, whole);
                    }
                    self.gpu_lane = lane;
                    crate::quality::note_gpu_scale(render_scale);
                    let presenting = Instant::now();
                    device
                        .present_acquired(swapchain, image)
                        .map_err(|error| NativeError::Present(error.to_string()))?;
                    self.stages.present = presenting.elapsed();
                    self.record_shadow(&scene, extent, Executor::Gpu, None);
                    self.gpu_frame_current = Some(render_scale);
                    return Ok(PlannedFrame {
                        report: SceneReport::default(),
                        drawn_on_gpu: true,
                        presented_directly: true,
                        presented_nothing: false,
                        stages: self.stages,
                        gpu_redrawn: Some(surface_pixels(
                            redrawn,
                            lifted_extent,
                            extent,
                            render_scale,
                        )),
                    });
                }
                note_gpu_route("readback: the frame came back through host memory");
                let (pixels, redrawn) = renderer
                    .render_planned_damaged(
                        planner,
                        &plan,
                        physical_width,
                        physical_height,
                        base,
                        gpu_damage.as_deref(),
                    )
                    .map_err(|error| NativeError::Render(error.to_string()))?;
                self.stages.gpu = renderer.last_timings();
                self.stages.gpu_passes = renderer.last_pass_times();
                let presenting = Instant::now();
                device
                    .present_pixels(swapchain, &pixels)
                    .map_err(|error| NativeError::Present(error.to_string()))?;
                self.stages.present = presenting.elapsed();
                let reason = self
                    .shadow
                    .is_some()
                    .then(|| "gpu frame read back through host memory".to_owned());
                self.record_shadow(&scene, extent, Executor::Gpu, reason);
                // The CPU report counts the work the CPU did; a GPU frame
                // did none of it, and the plan's own counts — vertices, draw
                // calls — are not those fields. Zeroes say what happened;
                // `drawn_on_gpu` says why.
                self.gpu_frame_current = Some(1.0);
                return Ok(PlannedFrame {
                    report: SceneReport::default(),
                    drawn_on_gpu: true,
                    presented_directly: false,
                    presented_nothing: false,
                    stages: self.stages,
                    gpu_redrawn: Some(redrawn.pixels(physical_width, physical_height)),
                });
            }
            if self.shadow.is_some() {
                let mut kinds: Vec<&str> = plan.unsupported.keys().map(|k| k.name()).collect();
                kinds.sort_unstable();
                fallback = Some(format!("plan incomplete: {}", kinds.join(", ")));
            }
        } else if self.shadow.is_some() {
            fallback = Some("no GPU rasterizer".to_owned());
        }

        // No GPU rasterizer, or the plan had gaps the backend cannot draw.
        // Either way the CPU rasterizes, in full, the frame already lifted to
        // device pixels above — exactly what `present_damaged` with no damage
        // did, minus its second lift. A fallback frame is a first frame.
        // A resolution-scaled lift only made sense for the GPU route, so it is
        // undone here: the CPU renders at the surface's full extent. The
        // extra lift is the scale's own fallback cost, paid on frames the
        // planner could not draw anyway.
        if render_scale < 1.0 {
            let lifting = Instant::now();
            scene = frame_at_device_resolution(full_scene, logical_size, extent, scale);
            self.stages.scale += lifting.elapsed();
        }
        note_gpu_route(&format!(
            "cpu fallback: {}",
            fallback
                .as_deref()
                .unwrap_or("the rasterizer choice said CPU")
        ));
        let rasterising = Instant::now();
        let report =
            self.cpu
                .render_in_place(scene.as_ref(), physical_width, physical_height, base)?;
        self.stages.cpu_raster = rasterising.elapsed();
        self.stages.cpu_core = current_core();
        self.present_last_cpu_frame(surface, extent, Changed::All)?;
        self.record_shadow(&scene, extent, Executor::Cpu, fallback);
        Ok(PlannedFrame {
            report,
            drawn_on_gpu: false,
            presented_directly: false,
            presented_nothing: false,
            stages: self.stages,
            gpu_redrawn: None,
        })
    }
}

impl NativeRenderer {
    /// The [`PresentPath::Metal`] GPU frame: plan, and when the plan is
    /// complete render it into the retained `L[0]` and onto the layer's
    /// drawable in one submission (`render_planned_to_layer`). `Ok(None)`
    /// when this is not a Metal surface or the plan had gaps — the caller's
    /// CPU fallback draws it then, through the same layer. The hybrid
    /// planner's split frame and the resolution scale are Vulkan-only today.
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    fn present_planned_metal(
        &mut self,
        surface: &mut NativeSurface,
        scene: &Scene,
        base: Color,
        damage: Option<&[PixelRect]>,
        fallback: &mut Option<String>,
    ) -> Result<Option<PlannedFrame>, NativeError> {
        let (
            Some(MetalGpu {
                renderer: Some(renderer),
                planner,
                ..
            }),
            SurfaceKind::Metal(layer),
        ) = (self.metal.as_mut(), &mut surface.kind)
        else {
            if matches!(surface.kind, SurfaceKind::Metal(_)) && self.shadow.is_some() {
                *fallback = Some("no Metal rasterizer".to_owned());
            }
            return Ok(None);
        };
        let (width, height) = layer.extent();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a drawable is a small number of pixels"
        )]
        let plan = {
            let planning = Instant::now();
            let plan = planner.plan(scene, width as f32, height as f32);
            self.stages.plan = planning.elapsed();
            plan
        };
        if !plan.is_complete() {
            if self.shadow.is_some() {
                let mut kinds: Vec<&str> = plan.unsupported.keys().map(|k| k.name()).collect();
                kinds.sort_unstable();
                *fallback = Some(format!("plan incomplete: {}", kinds.join(", ")));
            }
            return Ok(None);
        }
        note_gpu_route("metal: rendered into L[0] and copied onto the CAMetalLayer drawable");
        let redrawn = renderer
            .render_planned_to_layer(planner, &plan, base, layer, damage)
            .map_err(|error| NativeError::Render(error.to_string()))?;
        let t = renderer.last_timings();
        self.stages.gpu = GpuFrameTimings {
            upload: t.upload,
            record: t.record,
            submit: t.submit,
            wait: Duration::ZERO,
            readback: Duration::ZERO,
        };
        let presented = layer.last_timings();
        self.stages.acquire = presented.acquire;
        // The GPU's clock for the latest finished frame (one or two frames
        // behind this one): the whole command buffer, so it is reported as
        // `draw` — Metal gives no per-kind split without counter samples.
        self.stages.gpu_passes = layer.last_gpu_time().map(|gpu| GpuPassTimes {
            draw: gpu,
            ..GpuPassTimes::default()
        });
        self.record_shadow(scene, (width, height), Executor::Gpu, None);
        self.gpu_frame_current = Some(1.0);
        Ok(Some(PlannedFrame {
            report: SceneReport::default(),
            drawn_on_gpu: true,
            presented_directly: true,
            presented_nothing: false,
            stages: self.stages,
            gpu_redrawn: Some(redrawn.pixels(width, height)),
        }))
    }

    #[cfg(not(any(target_os = "ios", target_os = "macos")))]
    #[allow(clippy::unnecessary_wraps, clippy::unused_self)]
    fn present_planned_metal(
        &mut self,
        _surface: &mut NativeSurface,
        _scene: &Scene,
        _base: Color,
        _damage: Option<&[PixelRect]>,
        _fallback: &mut Option<String>,
    ) -> Result<Option<PlannedFrame>, NativeError> {
        Ok(None)
    }
}

impl NativeRenderer {
    /// The [`PresentPath::D3d12`] GPU frame — `present_planned_metal`'s
    /// shape on the DXGI swapchain (`render_planned_to_window`). `Ok(None)`
    /// when this is not a D3D12 surface or the plan had gaps.
    #[cfg(target_os = "windows")]
    fn present_planned_d3d12(
        &mut self,
        surface: &mut NativeSurface,
        scene: &Scene,
        base: Color,
        damage: Option<&[PixelRect]>,
        fallback: &mut Option<String>,
    ) -> Result<Option<PlannedFrame>, NativeError> {
        let (
            Some(D3d12Gpu {
                renderer: Some(renderer),
                planner,
                ..
            }),
            SurfaceKind::D3d12(window),
        ) = (self.d3d12.as_mut(), &mut surface.kind)
        else {
            if matches!(surface.kind, SurfaceKind::D3d12(_)) && self.shadow.is_some() {
                *fallback = Some("no D3D12 rasterizer".to_owned());
            }
            return Ok(None);
        };
        let (width, height) = window.extent();
        let planning = Instant::now();
        #[expect(
            clippy::cast_precision_loss,
            reason = "a window is a small number of pixels"
        )]
        let plan = planner.plan(scene, width as f32, height as f32);
        self.stages.plan = planning.elapsed();
        if !plan.is_complete() {
            if self.shadow.is_some() {
                let mut kinds: Vec<&str> = plan.unsupported.keys().map(|k| k.name()).collect();
                kinds.sort_unstable();
                *fallback = Some(format!("plan incomplete: {}", kinds.join(", ")));
            }
            return Ok(None);
        }
        note_gpu_route("d3d12: rendered into L[0] and copied onto the DXGI back buffer");
        // **Every D3D12 window frame redraws in full.** On the reference
        // laptop's HD 620, frames that redrew only their damage into the
        // retained L[0] (region clears, L[0] cycling between render target
        // and shader read, never fully cleared) page-faulted on the tenth
        // frame, every run, at the same address — while the identical
        // scene redrawn in full ran clean (fault matrix, run 45211604020:
        // default FAULT at 9 frames, full redraw OK over 297; neither the
        // constants table, the compute blur nor the shader cache was the
        // cause). The full clear each frame is what the driver needs; an
        // 800x600 redraw is a small fraction of this GPU's frame.
        // `VIEWW_D3D12_RETAINED=1` restores the damage path, for testing it
        // on other drivers.
        let damage = if env_on("VIEWW_D3D12_RETAINED") {
            damage
        } else {
            None
        };
        let redrawn = match renderer.render_planned_to_window(planner, &plan, base, window, damage)
        {
            Ok(redrawn) => redrawn,
            Err(error) => {
                // **A GPU frame that fails ends the GPU renderer, not the
                // window.** The error is reported once, the renderer is
                // dropped and marked unavailable, and this frame and every
                // later one draw on the CPU through the same swapchain. (A
                // removed device fails the CPU present too, and that error
                // does end the window — there is nothing left to draw on.)
                eprintln!(
                    "vieww: the D3D12 GPU renderer failed and is switched off for this window; \
                     drawing on the CPU instead: {error}"
                );
                if let Some(gpu) = self.d3d12.as_mut() {
                    gpu.renderer = None;
                    gpu.unavailable = true;
                }
                self.gpu_frame_current = None;
                if self.shadow.is_some() {
                    *fallback = Some(format!("d3d12 renderer failed: {error}"));
                }
                return Ok(None);
            }
        };
        let t = renderer.last_timings();
        // This backend waits for its fence every frame, so `submit` is the
        // GPU's time plus the submission: reported as `wait`, the field
        // that means "the CPU waited for the GPU".
        self.stages.gpu = GpuFrameTimings {
            upload: t.upload,
            record: t.record,
            submit: Duration::ZERO,
            wait: t.submit,
            readback: Duration::ZERO,
        };
        let presented = window.last_timings();
        self.stages.acquire = presented.acquire;
        self.stages.present = presented.present;
        self.record_shadow(scene, (width, height), Executor::Gpu, None);
        self.gpu_frame_current = Some(1.0);
        Ok(Some(PlannedFrame {
            report: SceneReport::default(),
            drawn_on_gpu: true,
            presented_directly: true,
            presented_nothing: false,
            stages: self.stages,
            gpu_redrawn: Some(redrawn.pixels(width, height)),
        }))
    }

    #[cfg(not(target_os = "windows"))]
    #[allow(clippy::unnecessary_wraps, clippy::unused_self)]
    fn present_planned_d3d12(
        &mut self,
        _surface: &mut NativeSurface,
        _scene: &Scene,
        _base: Color,
        _damage: Option<&[PixelRect]>,
        _fallback: &mut Option<String>,
    ) -> Result<Option<PlannedFrame>, NativeError> {
        Ok(None)
    }
}

/// Whether a GPU frame into the swapchain is left in flight while the
/// application builds the next one (`SceneRenderer::settle`): on unless
/// `VIEWW_GPU_OVERLAP=0` (Android: `debug.vieww.overlap=0`), the switch for
/// comparing a phone whose driver is in doubt. Read once per process.
#[must_use]
pub fn gpu_overlap() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VIEWW_GPU_OVERLAP").map_or(true, |v| v.trim() != "0"))
}

/// Whether depth-0 opaque frames render straight into the swapchain image
/// (the direct route): on unless `VIEWW_GPU_DIRECT=0`, the switch for
/// comparing the two routes on one phone — and for `tests/wait_loop.rs`'s
/// damage scenario, whose subject is the blit route's damage machinery: a
/// direct-route frame redraws in full by design (each swapchain image is one
/// of several, so the kept-`L[0]` model does not describe it), which is
/// cheaper there than tracking damage, not a failure of it. Read once per
/// process.
#[must_use]
pub fn gpu_direct() -> bool {
    gpu_route_mode() != crate::gpu_route::Mode::Fixed(crate::gpu_route::Route::Blit)
}

/// Who picks the route of a frame that may go direct: `VIEWW_GPU_DIRECT=0`
/// fixes the blit route and `=1` the direct one; `=auto` measures both on
/// this device and keeps the faster ([`crate::gpu_route`]). Unset, Android
/// measures — it is where one phone's direct pass is a quarter of another's
/// blit frame and a third's is twice it — and every other platform goes
/// direct, as before. Read once per process.
fn gpu_route_mode() -> crate::gpu_route::Mode {
    use crate::gpu_route::{Mode, Route};
    static MODE: std::sync::OnceLock<Mode> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VIEWW_GPU_DIRECT") {
        Ok(v) if v.trim() == "0" => Mode::Fixed(Route::Blit),
        Ok(v) if v.trim().eq_ignore_ascii_case("auto") => Mode::Auto,
        Ok(_) => Mode::Fixed(Route::Direct),
        Err(_) if cfg!(target_os = "android") => Mode::Auto,
        Err(_) => Mode::Fixed(Route::Direct),
    })
}

/// The share of the surface a frame's scroll copies move, `0..=1`.
fn carried_share(copies: &[(PixelRect, i32, i32)], extent: (u32, u32)) -> f32 {
    if copies.is_empty() {
        return 0.0;
    }
    let moved: Vec<PixelRect> = copies.iter().map(|&(rect, ..)| rect).collect();
    damage_share(Some(&moved), extent)
}

/// The share of the surface `damage` covers: `1.0` for a full redraw
/// (`None`), the regions' summed area otherwise (capped at 1.0 — the regions
/// may overlap, and a share past one is still "everything").
fn damage_share(damage: Option<&[PixelRect]>, extent: (u32, u32)) -> f32 {
    let Some(regions) = damage else {
        return 1.0;
    };
    let total = f64::from(extent.0) * f64::from(extent.1);
    if total <= 0.0 {
        return 1.0;
    }
    let area: f64 = regions
        .iter()
        .map(|r| f64::from((r.x1 - r.x0).max(0)) * f64::from((r.y1 - r.y0).max(0)))
        .sum();
    #[expect(clippy::cast_possible_truncation, reason = "a share in 0..=1")]
    let share = (area / total).min(1.0) as f32;
    share
}

/// The route the last GPU frame took through the renderer, and why —
/// for narration (the market-watch comparison prints it as a `__MW__`
/// event): `direct` rendered the plan straight into the acquired swapchain
/// image, `blit` rendered into the `RGBA16F` intermediate and blitted,
/// `readback` brought the pixels through host memory, and `cpu` fell back
/// to the CPU rasterizer. `None` before the first frame chose one.
#[must_use]
pub fn gpu_route_status() -> Option<String> {
    GPU_ROUTE.lock().expect("gpu route note").clone()
}

/// The last GPU frame's route, for [`gpu_route_status`]. A note, not a
/// datum the renderer depends on: it is written once per frame and read by
/// an app that wants to say which path its numbers came through — the
/// 2026-11-15 Redmi run's stages showed a blit-route frame (a nonzero
/// `gpu_blit_ms`, an idle frame's full-screen restore) where the phone's
/// SurfaceFlinger-era assumption said every Android surface accepts
/// `COLOR_ATTACHMENT`, and the next farm run should not have to guess.
static GPU_ROUTE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn note_gpu_route(route: &str) {
    let mut note = GPU_ROUTE.lock().expect("gpu route note");
    *note = Some(route.to_owned());
}

/// Device pixels a GPU frame's damage is grown by on every side — see
/// `present_planned`. Two, not one: a rounded-out rectangle already covers
/// the CPU's half-pixel antialiasing bleed, and the margin is for the GPU's
/// coverage reaching a pixel past it. Redrawing a pixel that did not change
/// is always correct; missing one that did leaves a stale edge.
const GPU_DAMAGE_MARGIN: i32 = 2;

/// Whether the planner is calibrated against this machine at startup
/// (`VIEWW_PLANNER_CALIBRATE=1`): a one-time CPU fill micro-benchmark plus
/// core-count detection, fed to *both halves* of the planner the shadow log
/// runs — the planning profile and the measured-cost history — by
/// `enable_planner_shadow`'s seed step
/// (`ShadowPlanner::seed_cpu_fill_benchmark`). Off by default, like every
/// planner diagnostic, because the benchmark costs time and the guesses are
/// what every existing log was recorded against. Read once per process.
#[must_use]
fn planner_calibration() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VIEWW_PLANNER_CALIBRATE").is_ok_and(|v| v.trim() == "1"))
}

/// A damage's copies as the GPU renderer carries them: whole device pixels,
/// source and delta.
#[expect(
    clippy::cast_possible_truncation,
    reason = "device pixel coordinates are small"
)]
fn gpu_copies_of(damage: &Damage) -> Vec<(PixelRect, i32, i32)> {
    damage
        .copies()
        .iter()
        .map(|copy| {
            let d = copy.delta();
            let src = PixelRect::round_out(copy.src);
            (src, d.dx.round() as i32, d.dy.round() as i32)
        })
        .collect()
}

/// A damaged region from [`Changed::from_damage`], grown by
/// [`GPU_DAMAGE_MARGIN`]; the renderer clamps it to its frame.
#[expect(clippy::cast_possible_wrap, reason = "surface coordinates")]
const fn grown_for_gpu((left, top, right, bottom): (u32, u32, u32, u32)) -> PixelRect {
    PixelRect {
        x0: left as i32 - GPU_DAMAGE_MARGIN,
        y0: top as i32 - GPU_DAMAGE_MARGIN,
        x1: right as i32 + GPU_DAMAGE_MARGIN,
        y1: bottom as i32 + GPU_DAMAGE_MARGIN,
    }
}

/// A damaged region in surface pixels, as pixels of a frame drawn at
/// `scale` of the surface: shrunk with it and rounded outwards, so a
/// changed surface pixel is never left out of the smaller frame.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "surface coordinates: small, non-negative, and rounded on purpose"
)]
fn scaled_for_gpu(region: (u32, u32, u32, u32), scale: f32) -> (u32, u32, u32, u32) {
    if scale >= 1.0 {
        return region;
    }
    let (left, top, right, bottom) = region;
    let down = |v: u32| (v as f32 * scale).floor() as u32;
    let up = |v: u32| (v as f32 * scale).ceil() as u32;
    (down(left), down(top), up(right), up(bottom))
}

/// What a GPU frame redrew, in pixels *of the surface*: the frame log's
/// repaint figure is a fraction of the surface, so a frame drawn at a
/// reduced resolution counts its redraw at the share of the surface it
/// covers — a full redraw of a smaller frame is still a full repaint.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a pixel count, rounded"
)]
fn surface_pixels(redrawn: Redrawn, frame: (u32, u32), surface: (u32, u32), scale: f32) -> u64 {
    match redrawn {
        Redrawn::Full => u64::from(surface.0) * u64::from(surface.1),
        Redrawn::Damage { pixels } if scale < 1.0 && frame != surface => {
            let surface_area = u64::from(surface.0) * u64::from(surface.1);
            let frame_area = (u64::from(frame.0) * u64::from(frame.1)).max(1);
            ((pixels as f64) * (surface_area as f64) / (frame_area as f64)).round() as u64
        }
        Redrawn::Damage { pixels } => pixels,
    }
}

/// The planner's assumed profile for a Vulkan device type (`AdapterInfo`'s
/// `device_type`, the `Debug` of `VkPhysicalDeviceType`).
fn profile_for(device_type: &str) -> DeviceProfile {
    if device_type.contains("CPU") || device_type.contains("OTHER") {
        return DeviceProfile::CPU_ONLY_FALLBACK;
    }
    if cfg!(any(target_os = "android", target_os = "ios")) {
        return DeviceProfile::MOBILE_TILE_BASED;
    }
    let mut profile = DeviceProfile::DESKTOP_DISCRETE;
    if device_type.contains("INTEGRATED") {
        profile.gpu = GpuKind::Integrated;
    }
    profile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_damage_rounds_outwards_and_full_scale_is_untouched() {
        assert_eq!(scaled_for_gpu((10, 10, 21, 33), 1.0), (10, 10, 21, 33));
        // 0.75: 7.5 -> 7, 15.75 -> 16; a changed pixel is never dropped.
        assert_eq!(scaled_for_gpu((10, 10, 21, 33), 0.75), (7, 7, 16, 25));
        assert_eq!(scaled_for_gpu((0, 0, 1, 1), 0.5), (0, 0, 1, 1));
    }

    #[test]
    fn a_scaled_frame_counts_its_redraw_as_a_share_of_the_surface() {
        let surface = (1080, 2400);
        let frame = (810, 1800); // 0.75
                                 // A full redraw of the smaller frame is a full repaint.
        assert_eq!(
            surface_pixels(Redrawn::Full, frame, surface, 0.75),
            1080 * 2400
        );
        // A tenth of the frame is a tenth of the surface.
        let tenth = 810 * 1800 / 10;
        assert_eq!(
            surface_pixels(Redrawn::Damage { pixels: tenth }, frame, surface, 0.75),
            1080 * 2400 / 10
        );
        // At full resolution, pixels are pixels.
        assert_eq!(
            surface_pixels(Redrawn::Damage { pixels: 500 }, surface, surface, 1.0),
            500
        );
    }

    /// The shadow planner plans as the device it is on: lavapipe is a CPU,
    /// and an integrated GPU is not a discrete one.
    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn the_shadow_profile_follows_the_vulkan_device_type() {
        assert_eq!(profile_for("CPU"), DeviceProfile::CPU_ONLY_FALLBACK);
        assert_eq!(profile_for("DISCRETE_GPU"), DeviceProfile::DESKTOP_DISCRETE);
        assert_eq!(profile_for("INTEGRATED_GPU").gpu, GpuKind::Integrated);
    }

    /// A scroll: the same list changes in each of the frames a buffer
    /// missed, and is written once — every pixel of the union, none twice.
    #[test]
    fn overlapping_changes_are_copied_once() {
        let list = (55, 449, 1025, 2262);
        let strip = (54, 2234, 1027, 2262);
        let cell = (496, 1231, 1005, 1357);
        let got = disjoint_regions(vec![list, strip, cell, list, strip, list]);
        let area = |r: &(u32, u32, u32, u32)| u64::from(r.2 - r.0) * u64::from(r.3 - r.1);
        // Disjoint...
        for (i, a) in got.iter().enumerate() {
            for b in &got[i + 1..] {
                let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        // ...and exactly the union: the list, plus the strip's two columns
        // either side of it and one to its right.
        let union = area(&list) + (2262 - 2234) * (1 + 2);
        assert_eq!(got.iter().map(area).sum::<u64>(), union);
        assert_eq!(got[0], list, "what came first is kept whole");
        // Empty rectangles vanish, disjoint ones pass through in order.
        let (a, b) = ((0, 0, 10, 10), (20, 20, 30, 30));
        assert_eq!(disjoint_regions(vec![a, (5, 5, 5, 9), b]), vec![a, b]);

        // Through the planner: a buffer three frames old, the list changed
        // in every one of them.
        let mut ages = BufferAges::default();
        for address in [0x1000, 0x2000, 0x3000] {
            assert_eq!(ages.plan(address, regions(&[list])), None);
        }
        assert_eq!(
            ages.plan(0x1000, regions(&[list, strip])).map(|p| p.len()),
            Some(3)
        );
    }

    fn regions(r: &[(u32, u32, u32, u32)]) -> Changed {
        Changed::Regions(r.to_vec())
    }

    /// The CPU present converts what the handed-back buffer is missing: this
    /// frame's change, plus every frame since that buffer was last shown.
    #[test]
    fn a_cpu_present_converts_what_the_buffer_missed() {
        let a = (0, 0, 10, 10);
        let b = (20, 20, 30, 30);
        let c = (40, 40, 50, 50);
        let history: VecDeque<Changed> = [regions(&[b]), regions(&[c])].into();

        // Unknown contents: everything.
        assert_eq!(conversion_plan(0, &history, &regions(&[a])), None);
        // The previous frame: only this frame's change.
        assert_eq!(conversion_plan(1, &history, &regions(&[a])), Some(vec![a]));
        // Two frames ago: this frame's and the previous frame's.
        assert_eq!(
            conversion_plan(2, &history, &regions(&[a])),
            Some(vec![a, b])
        );
        assert_eq!(
            conversion_plan(3, &history, &regions(&[a])),
            Some(vec![a, b, c])
        );
        // Older than the history remembers: everything.
        assert_eq!(conversion_plan(4, &history, &regions(&[a])), None);
        // A full repaint anywhere in what was missed: everything.
        let after_full: VecDeque<Changed> = [regions(&[b]), Changed::All].into();
        assert_eq!(
            conversion_plan(2, &after_full, &regions(&[a])),
            Some(vec![a, b])
        );
        assert_eq!(conversion_plan(3, &after_full, &regions(&[a])), None);
        assert_eq!(conversion_plan(1, &history, &Changed::All), None);
        // Nothing changed and the buffer is current: nothing to convert.
        assert_eq!(conversion_plan(1, &history, &regions(&[])), Some(vec![]));
    }

    /// Android hands buffers back by address with no age: a buffer seen two
    /// frames ago needs this frame's change and the previous one's; a new
    /// address, a gap longer than the history, or a full repaint in between
    /// means a full copy.
    #[test]
    fn buffer_ages_copy_what_each_buffer_missed() {
        let a = (0, 0, 10, 10);
        let b = (20, 20, 30, 30);
        let c = (40, 40, 50, 50);
        let mut ages = BufferAges::default();
        // Frame 1 into buffer X, frame 2 into Y: both new, so full copies.
        assert_eq!(ages.plan(0x1000, regions(&[a])), None);
        assert_eq!(ages.plan(0x2000, regions(&[b])), None);
        // Frame 3 back into X (which holds frame 1): frames 2 and 3 changed.
        let mut got = ages.plan(0x1000, regions(&[c])).expect("X is known");
        got.sort_unstable();
        assert_eq!(got, vec![b, c]);
        // Frame 4 into Y (holds frame 2): frames 3 and 4.
        let mut got = ages.plan(0x2000, regions(&[a])).expect("Y is known");
        got.sort_unstable();
        assert_eq!(got, vec![a, c]);
        // A full repaint in frame 5 (X); frame 6 into Y must copy everything.
        assert_eq!(ages.plan(0x1000, Changed::All), None);
        assert_eq!(ages.plan(0x2000, regions(&[a])), None);
        // Then steady again: frame 7 into X (holds 5): frames 6 and 7 only.
        assert_eq!(ages.plan(0x1000, regions(&[b])), Some(vec![b, a]));
        // A buffer at a new address is unknown, whatever came before.
        assert_eq!(ages.plan(0x3000, regions(&[a])), None);
        // After a reset, nothing is known.
        ages.reset();
        assert_eq!(ages.plan(0x1000, regions(&[a])), None);
    }

    /// One buffer, presented every frame (age 1 each time): only the frame's
    /// own change, and nothing at all when nothing changed.
    #[test]
    fn buffer_ages_single_buffer_copies_only_this_frame() {
        let a = (0, 0, 10, 10);
        let mut ages = BufferAges::default();
        assert_eq!(ages.plan(0x1000, regions(&[a])), None);
        assert_eq!(ages.plan(0x1000, regions(&[a])), Some(vec![a]));
        assert_eq!(ages.plan(0x1000, regions(&[])), Some(vec![]));
    }

    /// C-12's plan half: what a buffer missed arrives as a staircase of
    /// fragments — `disjoint_regions` clipped each frame's strip to what
    /// newer frames had not already covered — and the plan now hands back
    /// the runs merged. Overlapping rows (the scroll's strip crossing
    /// itself between frames) and abutting columns (two rectangles on the
    /// same rows) union into the one rectangle that covers exactly both
    /// fragments' pixels; a pair whose union is not a rectangle stays two.
    #[test]
    fn plan_merges_overlapping_and_adjacent_regions_into_their_union() {
        let mut ages = BufferAges::default();
        // Frame 1 into buffer A: a scroll's strip.
        assert_eq!(ages.plan(0x1000, regions(&[(40, 100, 360, 220)])), None);
        // Frames 2 and 3 into other buffers: the strip walks down the
        // screen, overlapping the rows it covered a frame earlier, and
        // frame 3 adds a sidebar to the strip's right that reaches higher
        // up the screen than the strip does.
        assert_eq!(ages.plan(0x2000, regions(&[(40, 180, 360, 300)])), None);
        assert_eq!(
            ages.plan(
                0x3000,
                regions(&[(40, 290, 360, 400), (360, 180, 400, 400)])
            ),
            None
        );
        // Frame 4 back into A, which last held frame 1: it is missing
        // frames 2 and 3. Frame 2's strip overlaps frame 3's in rows
        // 290..300 on the same columns, so `disjoint_regions` hands on two
        // abutting fragments; the sidebar abuts the strips' columns and
        // spans exactly the rows their union covers; frame 4 itself
        // changed a status bar far from all of it.
        let bar = (0, 2000, 100, 2080);
        let got = ages.plan(0x1000, regions(&[bar])).expect("A is known");
        // The union: rows 180..400 across columns 40..400 — one rectangle —
        // and the status bar, which touches nothing.
        assert_eq!(got, vec![bar, (40, 180, 400, 400)]);
        // Golden: the same rows are covered. These are the fragments the
        // history implies before any merging — the clipped frame-2 strip
        // is what `disjoint_regions` hands on — and the write path makes
        // one copy span per rectangle-row, so comparing the rows covered
        // is comparing the copies: no row dropped, none duplicated, none
        // widened.
        let raw = [
            bar,
            (40, 290, 360, 400),
            (360, 180, 400, 400),
            (40, 180, 360, 290),
        ];
        assert_eq!(rows_covered(&got), rows_covered(&raw));
        // Still disjoint — the pool's parallel copy needs no two jobs
        // writing the same bytes, so a merge that overlapped would be a
        // defect, not a saving.
        assert_disjoint(&got);
        // Frame 5 into B, which last held frame 2: it is missing frames 3
        // and 4 — the strip and the sidebar, which abut in columns on
        // shared rows but whose union is an L, not a rectangle. They stay
        // two: merging them would copy rows the plan never named.
        let got = ages.plan(0x2000, regions(&[])).expect("B is known");
        assert_eq!(got, vec![bar, (40, 290, 360, 400), (360, 180, 400, 400)]);
        assert_disjoint(&got);
    }

    /// Every row a list of regions covers, with the columns covered in it
    /// merged into one interval per run — the write path's own shape
    /// (`native_android.rs` flattens a plan into per-row copy spans), so
    /// comparing this is comparing the copies: a dropped row loses an
    /// entry, a widened one changes its interval, a duplicated one is
    /// caught by `assert_disjoint` beside it.
    fn rows_covered(regions: &[(u32, u32, u32, u32)]) -> Vec<(u32, u32, u32)> {
        let mut spans: Vec<(u32, u32, u32)> = Vec::new();
        for &(l, t, r, b) in regions {
            for y in t..b {
                spans.push((y, l, r));
            }
        }
        spans.sort_unstable();
        let mut rows: Vec<(u32, u32, u32)> = Vec::new();
        for &(y, l, r) in &spans {
            if let Some(last) = rows.last_mut() {
                if last.0 == y && l <= last.2 {
                    last.2 = last.2.max(r);
                    continue;
                }
            }
            rows.push((y, l, r));
        }
        rows
    }

    /// No two rectangles share a pixel — the invariant the parallel copy's
    /// SAFETY argument is written on, in both the fill walk and the present.
    fn assert_disjoint(got: &[(u32, u32, u32, u32)]) {
        for (i, a) in got.iter().enumerate() {
            for b in &got[i + 1..] {
                let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    /// A scroll's carried pixels changed on screen: a copy's destination is
    /// in what the presenter converts and the GPU path redraws. Without it,
    /// rows a scroll moved kept last frame's pixels on the phone.
    #[test]
    fn a_copy_destination_counts_as_changed() {
        let surface = Rect::new(0.0, 0.0, 100.0, 100.0);
        let mut damage = Damage::new(surface);
        damage.add_copy(vieww_paint::CopyRegion::new(
            Rect::new(0.0, 20.0, 100.0, 80.0),
            vieww_foundation::Offset::new(0.0, -8.0),
        ));
        let Changed::Regions(got) = Changed::from_damage(&damage, (100, 100)) else {
            panic!("partial damage is regions");
        };
        assert!(got.contains(&(0, 12, 100, 72)), "{got:?}");
    }

    /// Damage rounds out to whole pixels, clamps to the surface, and drops
    /// what lies outside it — the same bounds the retained render writes.
    #[test]
    fn damage_becomes_the_pixels_the_retained_render_writes() {
        let surface = Rect::new(0.0, 0.0, 100.0, 50.0);
        let mut damage = Damage::new(surface);
        damage.add(Rect::new(10.2, 5.7, 20.1, 9.0));
        damage.add(Rect::new(90.0, 40.0, 130.0, 70.0));
        damage.add(Rect::new(200.0, 200.0, 210.0, 210.0));
        let Changed::Regions(mut got) = Changed::from_damage(&damage, (100, 50)) else {
            panic!("partial damage is regions");
        };
        got.sort_unstable();
        // `Damage::add` widens each rect by a pixel of antialiasing bleed
        // before this sees it; the rounding out is this function's.
        assert_eq!(got, vec![(9, 4, 22, 10), (89, 39, 100, 50)]);
        assert_eq!(
            Changed::from_damage(&Damage::everything(surface), (100, 50)),
            Changed::All
        );
    }

    #[test]
    fn conversion_is_rgba_to_0rgb_inside_the_region_only() {
        // 3x2: red, green, blue / white, black, 50%-alpha grey.
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, //
            255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 128,
        ];
        let mut out = [0xDEAD_BEEF_u32; 6];
        convert_rows(&rgba, &mut out, 3, (1, 0, 3, 2));
        assert_eq!(
            out,
            [
                0xDEAD_BEEF,
                0x00_00FF00,
                0x00_0000FF,
                0xDEAD_BEEF,
                0x00_000000,
                0x00_808080
            ]
        );
    }

    #[test]
    fn frame_stages_total_every_stage() {
        let ms = Duration::from_millis;
        let stages = FrameStages {
            scale: ms(1),
            plan: ms(2),
            cpu_raster: ms(3),
            gpu: GpuFrameTimings {
                upload: ms(4),
                record: ms(5),
                submit: ms(6),
                wait: ms(7),
                readback: ms(8),
            },
            acquire: ms(9),
            present: ms(10),
            cpu_core: Some(3),
            cpu_kinds: Some(RasterKindTimes {
                text: ms(200),
                ..RasterKindTimes::default()
            }),
            // The GPU's own clock, overlapping `wait`: not part of the total.
            gpu_passes: Some(GpuPassTimes {
                draw: ms(100),
                ..GpuPassTimes::default()
            }),
            counts: FrameCounts::default(),
        };
        assert_eq!(stages.total(), ms(55));
        assert_eq!(FrameStages::default().total(), Duration::ZERO);
    }

    /// A scene is borrowed unchanged when logical and physical extents agree,
    /// and lifted through `Scene::scaled` when they do not — the same
    /// decision `present_damaged` makes, so the two paths agree about what a
    /// HiDPI frame is. Planning a scene with an open subpath at either
    /// resolution makes no difference to the assertion; what is checked is
    /// *which* frame reaches the planner.
    #[test]
    fn a_frame_is_borrowed_at_1x_and_lifted_off_1x() {
        let mut scene = Scene::default();
        scene.push_command(vieww_paint::Command::FillRect {
            rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            paint: vieww_paint::Paint::solid(Color::BLACK),
            transform: vieww_foundation::Transform::IDENTITY,
            clip: vieww_paint::Clip::NONE,
        });

        // 1:1 — the scene itself, not a copy of it.
        let frame = frame_at_device_resolution(&scene, (100, 80), (100, 80), Scale::new(1.0));
        assert!(matches!(frame, std::borrow::Cow::Borrowed(_)));

        // 2:1 — lifted, and the lift actually scaled: the fill's rect doubles.
        let frame = frame_at_device_resolution(&scene, (100, 80), (200, 160), Scale::new(2.0));
        match frame {
            std::borrow::Cow::Owned(_) => {}
            std::borrow::Cow::Borrowed(_) => panic!("an off-1x frame must be lifted, not borrowed"),
        }
    }

    // ── the Vulkan prewarm (FW-05) ─────────────────────────────────────────

    #[test]
    fn a_window_that_cannot_want_the_gpu_never_prewarms() {
        // Forced either way by VIEWW_PRESENT.
        assert!(!may_want_vulkan(Some("cpu"), true, true));
        assert!(may_want_vulkan(Some("vulkan"), false, false));
        // The native paths never want Vulkan's prewarm.
        assert!(!may_want_vulkan(Some("d3d12"), true, true));
        assert!(!may_want_vulkan(Some("metal"), true, true));
        // Unforced: only a window that asked for the GPU, or one whose
        // auto_rasterizer calibration might still pick it — and never on
        // Windows or iOS, whose GPU windows present natively.
        assert!(!may_want_vulkan(None, false, false));
        let native = cfg!(any(target_os = "windows", target_os = "ios"));
        assert_eq!(may_want_vulkan(None, true, false), !native);
        assert_eq!(may_want_vulkan(None, false, true), !native);
        // A value this crate does not know is the caller's choice, not "no".
        assert_eq!(may_want_vulkan(Some("dx11"), true, false), !native);
    }

    #[test]
    fn prewarm_reports_what_it_read() {
        let dir = std::env::temp_dir().join("vieww-prewarm-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pipelines.bin");
        std::fs::write(&file, [7u8; 4096]).unwrap();
        let (what, _, _) = run(Some(&file), None);
        std::fs::remove_dir_all(&dir).ok();
        // On iOS the loader clause says why it stayed on the main thread;
        // elsewhere it either resolved or said why not — never neither.
        assert!(what.loader.is_some() || what.loader_error.is_some());
        let line = what.line();
        assert!(line.contains("pipeline cache 4.0 KiB read in"), "{line:?}");
    }

    #[test]
    fn a_first_launch_reads_a_cache_that_is_not_there_yet() {
        let missing = std::env::temp_dir().join("vieww-prewarm-test-missing.bin");
        std::fs::remove_file(&missing).ok();
        let (what, _, _) = run(Some(&missing), None);
        assert_eq!(what.cache, Some((0, what.cache.unwrap().1)));
        let line = what.line();
        // The honest reading: zero bytes, not an error — a first launch.
        assert!(line.contains("0 B read in"), "{line:?}");
    }

    #[test]
    fn a_prewarm_without_a_cache_file_only_resolves_the_loader() {
        let (what, _, _) = run(None, None);
        assert!(what.cache.is_none());
        assert!(!what.line().contains("pipeline cache"), "{:?}", what.line());
    }

    #[test]
    fn a_joined_prewarm_says_what_ran_even_when_the_thread_never_spawned() {
        // The degenerate handle: no thread (spawn refused), and a join that
        // still answers — start-up proceeds rather than failing on the thing
        // that was meant to speed it up.
        let what = Prewarm {
            done: Arc::new(Mutex::new((Prewarmed::default(), None, None))),
            thread: None,
        }
        .join();
        assert!(what.1.is_none() && what.2.is_none());
        let what = what.0;
        assert_eq!(what, Prewarmed::default());
        assert_eq!(what.line(), "prewarm not run");
    }

    #[test]
    fn a_real_prewarm_thread_runs_and_joins() {
        // The full path: start, join, and an answer that names the loader and
        // the cache file it read. Whether a loader is present is the
        // machine's business; the line says which.
        let dir = std::env::temp_dir().join("vieww-prewarm-thread-test");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pipelines.bin");
        std::fs::write(&file, [1u8; 2048]).unwrap();
        let (what, _, _) = Prewarm::start(Some(file.clone()), None).join();
        std::fs::remove_dir_all(&dir).ok();
        let line = what.line();
        assert!(
            line.contains("vulkan loader resolved in") || line.contains("no vulkan loader yet ("),
            "{line:?}"
        );
        assert!(line.contains("2.0 KiB read in"), "{line:?}");
    }

    /// FW-05's instance half: given surface extensions, the prewarm makes the
    /// `VkInstance` and hands it back to the thread that will open the window
    /// — or says why it could not. Headless here, so the extensions are the
    /// surface-free set a headless device uses; what is pinned is the
    /// hand-over and the report, not a window.
    #[cfg(not(target_os = "ios"))]
    #[test]
    fn a_prewarm_given_extensions_makes_the_instance_and_hands_it_over() {
        let (what, device, instance) = Prewarm::start(None, Some(Vec::new())).join();
        let line = what.line();
        // The device half: given a loader, the prewarm either made a whole
        // device (adapter picked, queues made — the line names it) or it
        // failed, and the instance survives for the serial path to use.
        match (&what.loader, device, instance) {
            (Some(_), Some(device), instance) => {
                assert!(line.contains("prewarmed device in"), "{line:?}");
                // The device owns the instance it was made from; an instance
                // half cannot also have survived.
                assert!(instance.is_none(), "the device consumed the instance");
                // Unused, its cache write renounced and it is destroyed
                // here, on the joining thread.
                drop(device);
            }
            (Some(_), None, Some(instance)) => {
                assert!(line.contains("vulkan instance ("), "{line:?}");
                assert_eq!(what.instance.map(|(n, _)| n), Some(instance.adapters()));
                // Unused, it is destroyed here, on the joining thread.
                drop(instance);
            }
            (Some(_), None, None) => {
                assert!(line.contains("no prewarmed instance ("), "{line:?}");
            }
            (None, made, _) => {
                assert!(made.is_none(), "no loader, no device");
                assert!(!line.contains("vulkan instance"), "{line:?}");
            }
        }
    }
}

/// Whether a window that does not exist yet might present through Vulkan —
/// the gate for starting [`Prewarm`] before winit builds the window.
///
/// `present_env` is `VIEWW_PRESENT` as read (not resolved) by the caller:
/// `"cpu"` and `"vulkan"` are forced answers, anything else (including a
/// value this crate does not know) leaves the decision to `prefer_gpu` and
/// `auto_rasterizer`, exactly as [`PresentPath::choose`] will when the window
/// exists. A window that cannot want the GPU must not load the loader at all
/// — that is the CPU path's whole contract — so the test of "might" errs on
/// the side of *not* prewarming only when every input says CPU.
pub(crate) fn may_want_vulkan(present_env: Option<&str>, prefer_gpu: bool, auto: bool) -> bool {
    match present_env {
        Some("cpu" | "metal" | "d3d12") => false,
        Some("vulkan") => true,
        // A GPU window on Windows presents through D3D12 and on iOS through
        // Metal (`PresentPath::choose`): a Vulkan prewarm there would load
        // every Vulkan driver for nothing — on a hybrid laptop, waking the
        // discrete GPU the D3D12 path exists to leave asleep. Should the
        // native path fail to open, the Vulkan fallback opens unprewarmed.
        _ if cfg!(any(target_os = "windows", target_os = "ios")) => false,
        _ => prefer_gpu || auto,
    }
}

/// What one [`Prewarm`] did, as one line for the startup trace.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Prewarmed {
    /// How long resolving the Vulkan loader took, when it resolved.
    loader: Option<Duration>,
    /// Why it did not, when it did not.
    loader_error: Option<String>,
    /// `(bytes, how long)` of the pipeline-cache file read, when there was a
    /// file to read.
    cache: Option<(usize, Duration)>,
    /// `(adapters, how long)` of the instance creation, when it was asked
    /// for and succeeded.
    instance: Option<(usize, Duration)>,
    /// Why the instance was not made, when it was asked for and failed.
    instance_error: Option<String>,
    /// How long the device half (adapter pick + `vkCreateDevice`) took,
    /// when it was attempted and succeeded.
    device: Option<Duration>,
    /// Why the device half did not run or failed, when it did not.
    device_error: Option<String>,
}

impl Prewarmed {
    /// The observation, one clause per thing attempted — for
    /// `trace_line` and the receipts.
    #[must_use]
    pub(crate) fn line(&self) -> String {
        let mut parts = Vec::with_capacity(3);
        match (self.loader, &self.loader_error) {
            (Some(took), _) => {
                parts.push(format!(
                    "vulkan loader resolved in {:.1} ms",
                    took.as_secs_f64() * 1000.0
                ));
            }
            (None, Some(why)) => parts.push(format!("no vulkan loader yet ({why})")),
            (None, None) => parts.push("prewarm not run".to_owned()),
        }
        match (self.instance, &self.instance_error) {
            (Some((adapters, took)), _) => parts.push(format!(
                "vulkan instance ({adapters} adapter{}) made in {:.1} ms",
                if adapters == 1 { "" } else { "s" },
                took.as_secs_f64() * 1000.0
            )),
            (None, Some(why)) => parts.push(format!("no prewarmed instance ({why})")),
            (None, None) => {}
        }
        if let Some((bytes, took)) = self.cache {
            parts.push(format!(
                "pipeline cache {} read in {:.1} ms",
                human_bytes(bytes),
                took.as_secs_f64() * 1000.0
            ));
        }
        match (self.device, &self.device_error) {
            (Some(took), _) => parts.push(format!(
                "prewarmed device in {:.1} ms",
                took.as_secs_f64() * 1000.0
            )),
            (None, Some(why)) => parts.push(format!("no prewarmed device ({why})")),
            (None, None) => {}
        }
        parts.join("; ")
    }
}

/// Bytes as a person reads them — only what the prewarm's line needs.
fn human_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    #[expect(clippy::cast_precision_loss, reason = "a byte count fits an f64")]
    let as_kib = bytes as f64 / KIB;
    if as_kib >= 1.0 {
        format!("{as_kib:.1} KiB")
    } else {
        format!("{bytes} B")
    }
}

/// The window-independent prefix of a window's Vulkan bring-up, run on
/// another thread while winit creates the window (FW-05).
///
/// # Why only a prefix
///
/// `VulkanDevice::for_window` needs the window's handles to create the
/// `VkSurfaceKHR`, so everything from `vkCreateInstance` on can only start
/// once the window exists. What does *not* need the window is the two steps
/// before it, and those are not free: resolving the loader is a `dlopen` (on
/// Windows, `LoadLibrary` of `vulkan-1.dll` plus the SDK search on macOS),
/// and the pipeline cache is a file the device reads during bring-up —
/// `PENDING.md` §3.5's 215 ms "device ready" on Windows contains both. So a
/// window that might present through Vulkan starts them before it asks winit
/// for a window, and joins them after the window exists: the cost moves off
/// the critical path rather than disappearing.
///
/// What this deliberately does **not** do is open a headless
/// `VulkanDevice::new()` to warm the driver further: its `Drop` writes the
/// pipeline cache file back (see `vieww_hal::vulkan::pipeline_cache`), so a
/// prewarm device would race the real device's cache, and destroying a
/// device on a side thread is the exact class of teardown this crate's
/// `SHARED_DEVICE` history exists to avoid. What it does make, when the
/// caller passes the display's surface extensions, is the `VkInstance` —
/// `vieww_hal::vulkan::VulkanInstance`, the window-independent half of
/// `VulkanDevice::for_window` (loader, ICDs, adapter enumeration). That has
/// no `Drop`-time side effects beyond `vkDestroyInstance`, is `Send`, and is
/// handed to the window's first device open
/// (`VulkanDevice::for_window_with`); only the surface, the present-capable
/// adapter pick and the device itself stay after the window.
///
/// # Not on iOS
///
/// `load_entry` sets `MVK_CONFIG_USE_METAL_ARGUMENT_BUFFERS` on the simulator
/// before the library loads; doing that from a second thread while the main
/// thread is inside winit would make every `std::env` access on that thread
/// a data race. There the prewarm reports itself as not run and the bring-up
/// stays serial, which on a phone-sized start-up is the smaller loss.
/// What a finished prewarm leaves in its slot: the report, the device half
/// (crossed from the prewarm thread), and the instance half when no device
/// was made.
type PrewarmSlot = (
    Prewarmed,
    Option<DeviceCrossing>,
    Option<vieww_hal::vulkan::VulkanInstance>,
);

pub(crate) struct Prewarm {
    done: Arc<Mutex<PrewarmSlot>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Prewarm {
    /// Start the prewarm for a window that might present through Vulkan,
    /// reading `cache_file` (the file [`vieww_hal::vulkan::set_pipeline_cache_file`]
    /// has named, or will name) into the page cache.
    ///
    /// `extensions` — the display's surface extensions
    /// ([`vieww_hal::vulkan::surface_extensions`], read from the event loop
    /// before any window exists) — also makes the `VkInstance` here, the
    /// bulk of a cold Vulkan start; `None` keeps the prefix to the loader and
    /// the cache.
    pub(crate) fn start(
        cache_file: Option<PathBuf>,
        extensions: Option<Vec<&'static std::ffi::CStr>>,
    ) -> Self {
        let done = Arc::new(Mutex::new((Prewarmed::default(), None, None)));
        let thread = {
            let done = Arc::clone(&done);
            std::thread::Builder::new()
                .name("vieww-vulkan-prewarm".to_owned())
                .spawn(move || {
                    let (what, device, instance) =
                        run(cache_file.as_deref(), extensions.as_deref());
                    let device = device.map(DeviceCrossing);
                    if let Ok(mut slot) = done.lock() {
                        *slot = (what, device, instance);
                    }
                })
                .ok()
        };
        Self { done, thread }
    }

    /// Wait for the prewarm to finish and say what it did. A thread that
    /// could not even spawn (a process out of threads) reports that the
    /// prewarm did not run rather than failing the start-up it was meant to
    /// speed up.
    pub(crate) fn join(
        mut self,
    ) -> (
        Prewarmed,
        Option<vieww_hal::vulkan::VulkanDevice>,
        Option<vieww_hal::vulkan::VulkanInstance>,
    ) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
            self.done
                .lock()
                .map(|mut slot| (slot.0.clone(), slot.1.take().map(|c| c.0), slot.2.take()))
                .unwrap_or_else(|_| (Prewarmed::default(), None, None))
        } else {
            (Prewarmed::default(), None, None)
        }
    }
}

/// The prewarm itself, separate from the handle so it is testable without a
/// thread: the two steps are plain calls.
fn run(
    cache_file: Option<&Path>,
    extensions: Option<&[&'static std::ffi::CStr]>,
) -> (
    Prewarmed,
    Option<vieww_hal::vulkan::VulkanDevice>,
    Option<vieww_hal::vulkan::VulkanInstance>,
) {
    let mut what = Prewarmed::default();

    // Not on iOS: `load_entry` sets an environment variable on the simulator
    // (see the struct docs), and a second thread doing that while the main
    // thread reads the environment is a race. Everywhere else the resolve is
    // thread-safe — a `dlopen` under the loader's own lock — and the `Entry`
    // it returns is dropped here, which is only a `dlclose` of a library the
    // real bring-up is about to `dlopen` again.
    #[cfg(not(target_os = "ios"))]
    {
        let started = Instant::now();
        match vieww_hal::vulkan::load_entry() {
            Ok(_entry) => what.loader = Some(started.elapsed()),
            Err(error) => what.loader_error = Some(error.to_string()),
        }
    }
    #[cfg(target_os = "ios")]
    {
        what.loader_error = Some("iOS: the loader resolve stays on the main thread".to_owned());
    }

    if let Some(file) = cache_file {
        let started = Instant::now();
        // Read and drop: the bytes are not used here, only made resident, so
        // the device's own read of the same file during bring-up is a page
        // cache hit. A file that is not there yet (a first launch) reads as
        // zero bytes, which is the truth about a first launch.
        let bytes = std::fs::read(file).map(|data| data.len()).unwrap_or(0);
        what.cache = Some((bytes, started.elapsed()));
    }

    // The instance last: it is the long step, and the loader above has
    // already been resolved, so its own `load_entry` is a cheap re-open.
    // Not on iOS, for the loader's reason above.
    #[cfg(not(target_os = "ios"))]
    let mut made_instance = None;
    #[cfg(not(target_os = "ios"))]
    if let (Some(extensions), true) = (extensions, what.loader.is_some()) {
        let started = Instant::now();
        match vieww_hal::vulkan::VulkanInstance::for_surfaces(extensions) {
            Ok(instance) => {
                what.instance = Some((instance.adapters(), started.elapsed()));
                made_instance = Some(instance);
            }
            Err(error) => what.instance_error = Some(error.to_string()),
        }
    }
    #[cfg(target_os = "ios")]
    let _ = extensions;

    // **The device half** (PENDING §3.5's "create the device in parallel
    // with the window"): with the instance in hand, the adapter pick and
    // `vkCreateDevice` need nothing the window has. Making them here moves
    // the 215 ms "device ready" slice of a Windows start-up off the serial
    // path; what stays after the window is the surface, the present check
    // and the swapchain. A device that cannot be made leaves the instance —
    // the serial path still starts from it, exactly as before this existed.
    #[cfg(not(target_os = "ios"))]
    let mut made_device = None;
    #[cfg(not(target_os = "ios"))]
    if let Some(instance) = made_instance.take() {
        let started = Instant::now();
        match vieww_hal::vulkan::VulkanDevice::from_instance_headless(instance) {
            Ok(device) => {
                what.device = Some(started.elapsed());
                made_device = Some(device);
            }
            Err(error) => {
                what.device_error = Some(error.to_string());
                // The instance is gone — `from_instance_headless` consumed
                // it — so the serial path re-makes it; the report says why.
                what.instance = None;
            }
        }
    }
    #[cfg(target_os = "ios")]
    let (made_device, made_instance) = (None, None);
    (what, made_device, made_instance)
}

/// The D3D12 device being created beside the window — see
/// [`start_d3d12_prewarm`].
#[cfg(target_os = "windows")]
type D3d12Prewarm =
    std::thread::JoinHandle<Result<vieww_hal::d3d12::D3d12Device, vieww_hal::d3d12::D3d12Error>>;

#[cfg(target_os = "windows")]
static D3D12_PREWARM: std::sync::Mutex<Option<D3d12Prewarm>> = std::sync::Mutex::new(None);

/// Start creating the D3D12 device on a thread, before the window exists.
///
/// `D3D12CreateDevice` is mostly the GPU driver loading — 999 ms of a 1.74 s
/// first frame on the reference laptop's HD 620 (run 45148678530) — and it
/// needs nothing from the window, so it runs beside the window's creation
/// (221 ms there) instead of after it. [`NativeRenderer::for_window_on`]
/// joins it; a window that ends up not presenting through D3D12 simply
/// never collects it, and the device is dropped with the thread's result.
#[cfg(target_os = "windows")]
pub(crate) fn start_d3d12_prewarm() {
    if let Ok(mut slot) = D3D12_PREWARM.lock() {
        if slot.is_none() {
            *slot = std::thread::Builder::new()
                .name("vieww-d3d12-prewarm".into())
                .spawn(vieww_hal::d3d12::D3d12Device::new)
                .ok();
        }
    }
}

#[cfg(target_os = "windows")]
fn take_d3d12_prewarm(
) -> Option<Result<vieww_hal::d3d12::D3d12Device, vieww_hal::d3d12::D3d12Error>> {
    let handle = D3D12_PREWARM.lock().ok()?.take()?;
    handle.join().ok()
}

/// Whether a window about to open will present through D3D12 — the gate
/// for [`start_d3d12_prewarm`], `may_want_vulkan`'s twin.
#[cfg(target_os = "windows")]
pub(crate) fn may_want_d3d12(present_env: Option<&str>, prefer_gpu: bool, auto: bool) -> bool {
    match present_env {
        Some("d3d12") => true,
        Some(_) => false,
        None => prefer_gpu || auto,
    }
}

#[cfg(target_os = "windows")]
fn env_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| v == "1")
}

#[cfg(test)]
mod small_work_tests {
    use super::*;

    /// A market-watch scroll step at the Redmi Note 7's size: a sliver of new
    /// pixels, and most of the screen carried. It is a big frame, and it takes
    /// one step of it to leave the kept picture.
    #[test]
    fn what_a_scroll_carries_is_work() {
        let extent = (1080, 2340);
        let rect = |x0, y0, x1, y1| PixelRect { x0, y0, x1, y1 };
        let new = [rect(50, 2230, 1030, 2262)];
        let carried = [(rect(50, 460, 1030, 2230), 0, -22)];
        let share = damage_share(Some(&new), extent);
        assert!(share < crate::gpu_route::SMALL_SHARE);
        let work = share + carried_share(&carried, extent);
        assert!(work > crate::gpu_route::LEAVE_ABOVE, "{work}");
        assert_eq!(carried_share(&[], extent), 0.0);
    }
}
