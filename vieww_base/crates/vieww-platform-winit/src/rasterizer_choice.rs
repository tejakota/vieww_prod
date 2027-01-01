//! Choosing the CPU or the GPU rasterizer by measuring both on this device.
//!
//! # Why this exists
//!
//! Which rasterizer is faster is a fact about the phone, and Device Farm
//! (2026-10-17) showed it going both ways in one run:
//!
//! | phone | CPU path | GPU path | budget | right choice |
//! |---|---|---|---|---|
//! | LG Stylo 5 | 36.2 ms | 40.1 ms | 16.7 | CPU (both miss; GPU is slower and +57 MB) |
//! | Galaxy A36 | 13.9 ms | 6.8 ms | 8.3 | **GPU** (only GPU passes) |
//! | Galaxy S26 Ultra | 5.6 ms | 2.2 ms | 8.3 | GPU (CPU passes with no room; worst 21 ms) |
//! | iPhone 13 | 7.5 ms | 16.2 ms | 16.7 | CPU |
//! | iPhone 15 Plus | 5.8 ms | 16.3 ms | 16.7 | CPU |
//! | iPhone 17 Pro Max | 4.1 ms | 16.2 ms | 8.3 | **CPU** (only CPU passes) |
//!
//! `App::prefer_gpu` is a constant the application has to pick before it has
//! seen any of these phones, so whichever it picks is wrong on two of them.
//! [`App::auto_rasterizer`](crate::App::auto_rasterizer) measures instead.
//!
//! # How, and why across launches
//!
//! The two rasterizers do not share a way to the screen: the CPU path presents
//! straight to the compositor and never loads a GPU driver, which is most of
//! why it is the lighter one (77–85 MB against 101–171 MB PSS on the three
//! Android phones). Measuring the CPU frame *through Vulkan* to compare with
//! the GPU would be measuring a third path — and a misleading one: on the
//! Qualcomm phones the CPU raster is 1.6× faster when Vulkan is loaded than
//! when it is not (S26: 3.3 against 5.3 ms).
//!
//! So each launch measures the path it actually runs, and the result is kept
//! in a small file:
//!
//! 1. **First launch:** the CPU path. It *settles* if its median frame fits
//!    in [`COMFORTABLE`] of the budget **and** no more than one frame in
//!    twenty misses the budget (`crate::cadence::MAX_OVER_SHARE`).
//! 2. **The next launch** runs the GPU path and measures it — always, since
//!    2026-10-23. The GPU is kept if it fits the budget in at most half the
//!    CPU's time ([`MUCH_FASTER`]), whether or not the CPU settled. Against a
//!    CPU that did not settle it is also kept if it is clearly faster
//!    ([`CLEARLY_FASTER`]) or the only one of the two inside the budget.
//!    Otherwise the CPU stays: it costs less memory.
//! 3. Every launch after that uses the answer without measuring.
//!
//! # An Android phone starts on the GPU
//!
//! That order spends the first launch of every install, and of every update,
//! on the CPU path. On Android it is the wrong path to spend it on: in every
//! run since the direct route landed (2026-10-19) the GPU has drawn the same
//! frames in a half to a twentieth of the CPU's time on all but the oldest
//! phone, and the first launch is the one a person, or a tester with a new
//! build, judges the app by. travelnn on a Galaxy S23 Ultra was "laggy"
//! (2026-12-28) for exactly this.
//!
//! So there the first launch tries the GPU, and if that is comfortable and
//! paced — the bar `after_cpu` holds the CPU path to — it is the answer and
//! nothing else is measured. If it is not, the next launch measures the CPU
//! path and `after_gpu` decides between them as ever. A driver that takes
//! the process down before it has drawn `WARM_UP` frames is given up on
//! after `MAX_TRIES` launches, as before, and after one if it took the
//! application down on the screen (`deaths_allowed`). iPhones and desktops keep the
//! order above: the numbers for them do not say the same.
//!
//! # And an Android phone stays there unless the CPU is faster
//!
//! "Comfortable" is a bar for a time that is work. The GPU's time is not
//! only work: it ends when the frame is on its way to the screen, so on a
//! phone that keeps every refresh it reads just under the budget whatever
//! was drawn. On a Galaxy S23 Ultra (120 Hz, budget 8.33 ms; Firebase run
//! 52732815512, 2026-12-30) it read 8.12 to 8.26 ms for applications that
//! scrolled at 119 and 120 frames a second. That is not under 60% of the
//! budget, so the GPU was never "comfortable"; the CPU was then measured,
//! settled at 3 to 5 ms on its calm first frames, and was kept — for six of
//! the bundle's eight applications, among them U (CPU 36 frames a second
//! scrolling and 20 with a sheet open, GPU 115 and 120) and vavlt (69 with a
//! sheet open against 120). The phone was "laggy" on every launch after the
//! second.
//!
//! The rule that repairs this was written the same day for phones below the
//! high tier ([`leans_gpu`], `after_gpu_leaning`): a GPU that draws the
//! frames and fits the budget is kept, however the CPU's time compares. It
//! now holds for every Android phone ([`prefers_gpu`]), and it is applied on
//! the first launch: a GPU that fits the budget is the answer there and
//! then, since measuring the CPU could not change it and would cost a
//! launch drawn on the slower path.
//!
//! Until 2026-10-23 a settled CPU was the answer and the GPU was never
//! measured, to keep the GPU driver out of memory. Device Farm (42c6d92)
//! showed what that cost on the Galaxy S26 Ultra: a CPU path at 5.5–7.7 ms
//! using 6.2–8.5 ms of CPU a frame, beside a GPU path at 0.39 ms using
//! 0.29 ms — twenty times less work for the battery — and the CPU path's
//! pacing then failed the `auto` gate. The GPU path costs 120 MB more PSS
//! there, which a phone of that tier can afford for that difference; a
//! phone where the GPU is only a little faster keeps the lighter CPU path.
//!
//! The file is keyed by the app's version, an optional build id
//! (`VIEWW_BUILD_ID` at compile time), the OS and kernel release and the
//! surface size, so a new build, an OS update or another screen size measures
//! again. `VIEWW_RENDERER_RECALIBRATE=1` forces it.
//!
//! # What this is not
//!
//! It chooses one rasterizer per window for the whole frame. The per-pass
//! hybrid planner (`vieww_render_planner`) is still in shadow: its cost model
//! is uncalibrated, and the GPU path cannot draw a mixed frame yet.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// The CPU path is kept without trying the GPU when its median frame fits in
/// this share of the budget: 60%, so a 120 Hz phone's 8.3 ms budget keeps the
/// CPU up to 5 ms, and a 60 Hz phone's up to 10 ms.
pub const COMFORTABLE: f64 = 0.60;

/// The GPU is kept only when its median frame is below this share of the CPU
/// path's: 15% faster, so noise between two launches does not load a GPU
/// driver for nothing.
pub const CLEARLY_FASTER: f64 = 0.85;

/// The GPU is kept even against a CPU path that settled when its median frame
/// fits the budget in at most this share of the CPU's: twice as fast. At that
/// margin the GPU driver's memory buys a large cut in CPU work a frame, which
/// is what a phone's battery pays for.
pub const MUCH_FASTER: f64 = 0.5;

/// The share of measured frames the GPU must have drawn to be an option: one
/// whose plan cannot express a frame leaves it to the CPU.
const DRAWS_THE_FRAMES: f64 = 0.9;

/// Frames skipped before measuring: the first frames of a launch compile,
/// warm caches and lay out for the first time.
const WARM_UP: u32 = 20;

/// Frames measured. Forty is enough for a stable median and short enough to
/// finish inside three seconds on a 30 fps phone.
const SAMPLES: usize = 40;

/// Frames after which a launch stops waiting for [`SAMPLES`] demanding
/// frames: ten seconds at 60 Hz.
const GIVE_UP_AFTER: u32 = 600;

/// Frames after which [`FEW_SAMPLES`] demanding ones are enough: three
/// seconds at 60 Hz.
const SOON: u32 = 180;

/// Demanding frames that are enough to answer from past [`SOON`].
const FEW_SAMPLES: usize = 8;

/// The share of the window a frame must change to be measured — see
/// [`Measuring::observe`].
pub(crate) const DEMANDING_SHARE: f64 = 0.05;

/// Which rasterizer draws a window's frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rasterizer {
    Cpu,
    Gpu,
}

impl Rasterizer {
    const fn name(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
        }
    }
}

/// What this launch does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Launch {
    /// The answer is known.
    Use(Rasterizer),
    /// Measure the CPU path (first launch).
    MeasureCpu,
    /// Measure the GPU path with nothing to compare it with: an Android
    /// phone's first launch. `tries` as in [`Self::MeasureGpu`].
    TryGpu { tries: u32 },
    /// Measure the CPU path against a GPU path that was tried first and was
    /// not comfortable: its median, and the share of the frames it drew.
    MeasureCpuAfterGpu { gpu: Duration, share: f64 },
    /// Measure the GPU path, against the CPU median an earlier launch
    /// measured — and whether that CPU path settled ([`after_cpu`]).
    ///
    /// `tries` is how many launches before this one set out to and never
    /// answered. See [`MAX_TRIES`].
    MeasureGpu {
        cpu: Duration,
        cpu_settled: bool,
        tries: u32,
    },
}

/// Launches that may set out to measure the GPU and end without an answer
/// before the CPU is the answer.
///
/// A driver that cannot be opened says so and is settled at once. One that
/// takes the process down says nothing: the file would still read "measure
/// the GPU next launch", and the application would crash every time it was
/// started, for good. So each attempt is written down before it is made, and
/// written off once the GPU has drawn its first [`WARM_UP`] frames. More than
/// one is allowed because closing a window before that leaves the same trace,
/// and is not the driver's fault.
const MAX_TRIES: u32 = 3;

/// Launches in a row that may draw with the GPU and end within [`LIVED`],
/// without the system having put the application away first, before it goes back to the CPU: one
/// while the GPU is being tried, two once it is the answer.
///
/// On a phone an application is always put in the background before it is
/// closed. One that never was died on the screen, and the first thing to
/// suspect is the driver: a Redmi Note 7's took a process down on its second
/// launch, and by [`MAX_TRIES`] alone would have on its third and fourth.
const fn deaths_allowed(launch: Launch) -> u32 {
    match launch {
        Launch::TryGpu { .. } | Launch::MeasureGpu { .. } => 1,
        _ => 2,
    }
}

/// The mark this launch left that it is drawing with the GPU.
static RUNNING: Mutex<Option<PathBuf>> = Mutex::new(None);

/// How long a launch draws with the GPU before its ending is not the
/// driver's doing. What this is for is an application that dies as it opens,
/// every time it is opened; those took under five seconds.
pub(crate) const LIVED: Duration = Duration::from_secs(10);

/// The application was put away, not killed, or has [`LIVED`]: what it drew
/// with is not to blame for its ending.
pub(crate) fn put_away() {
    if let Ok(mut running) = RUNNING.lock() {
        if let Some(mark) = running.take() {
            let _ = std::fs::remove_file(mark);
        }
    }
}

impl Launch {
    /// This launch, having set out to use the GPU `tries` times without an
    /// answer. Launches that do not touch the GPU have nothing to count.
    const fn with_tries(self, tries: u32) -> Self {
        match self {
            Self::TryGpu { .. } => Self::TryGpu { tries },
            Self::MeasureGpu {
                cpu, cpu_settled, ..
            } => Self::MeasureGpu {
                cpu,
                cpu_settled,
                tries,
            },
            other => other,
        }
    }

    const fn tries(self) -> u32 {
        match self {
            Self::TryGpu { tries } | Self::MeasureGpu { tries, .. } => tries,
            _ => 0,
        }
    }

    /// The rasterizer this launch draws with.
    pub(crate) const fn rasterizer(self) -> Rasterizer {
        match self {
            Self::Use(rasterizer) => rasterizer,
            Self::MeasureCpu | Self::MeasureCpuAfterGpu { .. } => Rasterizer::Cpu,
            Self::TryGpu { .. } | Self::MeasureGpu { .. } => Rasterizer::Gpu,
        }
    }
}

/// After the CPU path's median and the share of its frames over the budget:
/// whether it *settles* — comfortable, and paced. The GPU is measured next
/// launch either way (see the module docs); a settled CPU is kept unless the
/// GPU is [`MUCH_FASTER`].
///
/// **A median is not pacing.** The Galaxy S26 Ultra's first launch in Device
/// Farm run 39538891917 measured a 3.52 ms CPU median — under 60% of its
/// 8.33 ms budget — so the GPU was never tried; the CPU path then could not
/// hold 120 Hz, the window fell to 60, and the phone shipped a 60 Hz CPU
/// path beside a GPU path holding 120 Hz at 1.5 ms. The A73 showed the same
/// shape in run 39402544760: a median inside the budget with 22% of frames
/// outside it. So the CPU is kept only if its frames also keep the bar the
/// rest of the framework holds pacing to — no more than one in twenty over
/// the budget (`crate::cadence::MAX_OVER_SHARE`, which drops the rate, and
/// the device suite's `frames_inside_their_budget`).
pub(crate) fn after_cpu(cpu: Duration, over_share: f64, budget: Duration) -> bool {
    let comfortable = cpu.as_secs_f64() <= budget.as_secs_f64() * COMFORTABLE;
    comfortable && over_share <= crate::cadence::MAX_OVER_SHARE
}

/// After the GPU path's median, given the CPU's, the frame budget and the
/// share of measured frames the GPU actually drew (a frame the GPU plan
/// cannot express falls back to the CPU, and a GPU that draws few of the
/// frames is not an option).
///
/// Two ways the GPU wins. It is [`CLEARLY_FASTER`]; or **only it fits the
/// budget** — the CPU misses and the GPU does not. The second rule exists
/// because the margin alone chose wrong on the iPhone 15 Pro in Device Farm
/// run f91d07c (2026-10-19): CPU 8.77 ms, GPU 8.19 ms, budget 8.33 ms. The
/// GPU was only 7% faster, so the margin kept the CPU — the one path that
/// misses a 120 Hz frame — and the `auto` pass then failed at 11.1 ms. The
/// margin is there so launch-to-launch noise does not load a GPU driver for
/// nothing; it is not a reason to prefer a path that misses the deadline.
///
/// Before either: a GPU that fits the budget in at most [`MUCH_FASTER`] of the
/// CPU's time wins outright, even against a CPU path that settled. Against a
/// settled CPU nothing less does — the lighter path stays.
pub(crate) fn after_gpu(
    cpu: Duration,
    cpu_settled: bool,
    gpu: Duration,
    gpu_share: f64,
    budget: Duration,
) -> Rasterizer {
    if gpu_share < 0.9 {
        return Rasterizer::Cpu;
    }
    if gpu <= budget && gpu.as_secs_f64() <= cpu.as_secs_f64() * MUCH_FASTER {
        return Rasterizer::Gpu;
    }
    if cpu_settled {
        return Rasterizer::Cpu;
    }
    let only_gpu_fits = gpu <= budget && cpu > budget;
    if only_gpu_fits || gpu.as_secs_f64() < cpu.as_secs_f64() * CLEARLY_FASTER {
        Rasterizer::Gpu
    } else {
        Rasterizer::Cpu
    }
}

/// Whether this device leans to the GPU: a Low or Medium handheld.
///
/// On the Redmi Note 7 Pro (Medium) the CPU path held 60 fps while the
/// startup frames were calm and fell to 30 fps, 99.6% of frames over budget,
/// once the screen got busy; the GPU path held 60 fps throughout at a third
/// of the CPU time (USB run, 2026-11-24). A calm calibration cannot see
/// that, so on these devices a settled CPU is not a reason to stay on it.
pub(crate) fn leans_gpu(
    tier: crate::device_tier::DeviceTier,
    class: vieww_foundation::DeviceClass,
) -> bool {
    class == vieww_foundation::DeviceClass::Handheld && tier != crate::device_tier::DeviceTier::High
}

/// Whether the choice between the two leans to the GPU here: where
/// [`leans_gpu`] says so, and on every Android phone.
///
/// The high tier was left out of [`leans_gpu`] because its CPU path is fast
/// enough to settle. It settles on a launch's calm first frames; the Galaxy
/// S23 Ultra then kept it for screens it draws at 20 to 70 frames a second
/// that the GPU draws at 120 (the module docs have the run). iPhones are not
/// included: there the CPU path is the faster one at every tier measured.
pub(crate) fn prefers_gpu(
    tier: crate::device_tier::DeviceTier,
    class: vieww_foundation::DeviceClass,
    android: bool,
) -> bool {
    leans_gpu(tier, class) || (android && class == vieww_foundation::DeviceClass::Handheld)
}

/// [`after_gpu`], for a device that may lean to the GPU ([`leans_gpu`]): a
/// GPU that draws the frames and **fits the budget** wins, however the CPU's
/// time compares; one that misses it wins when [`CLEARLY_FASTER`].
///
/// The two times are not the same kind of number. The CPU's is work. The
/// GPU's ends when its frame is on its way to the screen, so it holds the
/// wait for the display too, and one that keeps every refresh reads just
/// under the budget whatever it drew. On a Galaxy A04s (90 Hz, budget
/// 11.1 ms; Firebase run 52593086927, 2026-12-30) comparing them kept the CPU
/// for the slower screen: `upxcale` at 10.28 ms against 10.95 scrolled at 45
/// frames a second where the GPU showed 84, and `vavlt`, 0.53 against 0.51,
/// at 64 where it showed 86. Of eight applications none scrolled more than
/// four frames a second slower on the GPU, and most used less memory there.
///
/// A GPU that misses the budget wins when it is **no slower** than the CPU;
/// a slower one (the LG Stylo 5: 40.1 ms against 36.2) leaves the CPU.
pub(crate) fn after_gpu_leaning(
    cpu: Duration,
    cpu_settled: bool,
    gpu: Duration,
    gpu_share: f64,
    budget: Duration,
    lean: bool,
) -> Rasterizer {
    // When both miss the budget the margin is not asked for either: the
    // GPU's time already holds a wait the CPU's does not, so one that reads
    // no slower is the faster of the two. On a Redmi Note 7 (60 Hz; USB run,
    // 2026-12-31) SnapSearch measured CPU 36.48 ms, GPU 32.24 — 12% apart,
    // inside the margin, so the CPU was kept, and with it a home screen at
    // 4 frames a second that the GPU drew at 26.
    let holds = gpu <= budget || gpu <= cpu;
    if lean && gpu_share >= DRAWS_THE_FRAMES && holds {
        return Rasterizer::Gpu;
    }
    after_gpu(cpu, cpu_settled, gpu, gpu_share, budget)
}

/// The file's first line. The number goes up when an earlier build's answers
/// stop being worth anything: 2 is the GPU path planning large shapes by their
/// edges (2026-12-28), several times faster on exactly the frames an earlier
/// measurement would have kept a phone off it for. 3 is an Android phone of
/// the high tier leaning to the GPU (2027-01-01): the answers kept before it
/// are the CPU path this was written to take those phones off.
const HEADER: &str = "vieww-rasterizer 3";

/// The calibration file: where, and under which key.
#[derive(Debug, Clone)]
pub(crate) struct Calibration {
    file: PathBuf,
    key: String,
    /// What to do with nothing known: see the module docs.
    first: Launch,
    /// Whether the choice leans to the GPU on this device ([`prefers_gpu`]).
    lean: bool,
}

/// What the file said, or would say.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Record {
    launch: Launch,
    cpu: Option<Duration>,
    gpu: Option<Duration>,
}

impl Calibration {
    pub(crate) fn new(file: PathBuf, width: u32, height: u32) -> Self {
        Self {
            file,
            key: key(width, height),
            first: if cfg!(target_os = "android") {
                Launch::TryGpu { tries: 0 }
            } else {
                Launch::MeasureCpu
            },
            lean: prefers_gpu(
                crate::device_tier::device_facts().tier,
                crate::device_tier::device_class(),
                cfg!(target_os = "android"),
            ),
        }
    }

    /// Drop what was kept: this launch is a new install's first.
    fn forget(&self) -> Launch {
        let _ = std::fs::remove_file(&self.file);
        self.first
    }

    /// What this launch should do. Never fails: an unreadable or foreign file
    /// is a first launch.
    pub(crate) fn launch(&self) -> Launch {
        if std::env::var_os("VIEWW_RENDERER_RECALIBRATE").is_some_and(|v| v == "1") {
            let _ = std::fs::remove_file(&self.file);
            // Asked to measure, so both are, whatever the first one says.
            return Launch::MeasureCpu;
        }
        if FRESH.swap(false, std::sync::atomic::Ordering::Relaxed) {
            return self.forget();
        }
        std::fs::read_to_string(&self.file)
            .ok()
            .and_then(|text| parse(&text, &self.key))
            .map_or(self.first, |record| {
                let launch = record.launch;
                let died = launch.rasterizer() == Rasterizer::Gpu
                    && self.deaths() >= deaths_allowed(launch);
                if died || launch.tries() >= MAX_TRIES {
                    Launch::Use(Rasterizer::Cpu)
                } else {
                    launch
                }
            })
    }

    fn mark(&self) -> PathBuf {
        self.file.with_extension("running")
    }

    /// How many launches in a row drew with the GPU and were never put away.
    fn deaths(&self) -> u32 {
        std::fs::read_to_string(self.mark())
            .ok()
            .and_then(|text| {
                let (key, deaths) = text.split_once('\n')?;
                (key == self.key).then(|| deaths.trim().parse().ok())?
            })
            .unwrap_or(0)
    }

    /// Leave the mark of a launch that draws with the GPU, for [`put_away`]
    /// to take back. A phone's only: a desktop application is killed from a
    /// terminal every day.
    fn leave_mark(&self) {
        let mark = self.mark();
        let text = format!("{}\n{}", self.key, self.deaths() + 1);
        if std::fs::write(&mark, text).is_ok() {
            if let Ok(mut running) = RUNNING.lock() {
                *running = Some(mark);
            }
        }
    }

    /// Write down that this launch is about to try the GPU, before it does.
    /// See [`MAX_TRIES`].
    pub(crate) fn attempt(&self, launch: Launch) {
        self.note_tries(launch, launch.tries() + 1);
        if launch.rasterizer() == Rasterizer::Gpu
            && crate::device_tier::device_class() == vieww_foundation::DeviceClass::Handheld
        {
            self.leave_mark();
        }
    }

    /// Keep `launch` for next time, `tries` attempts in.
    fn note_tries(&self, launch: Launch, tries: u32) {
        let cpu = match launch {
            Launch::MeasureGpu { cpu, .. } => Some(cpu),
            Launch::TryGpu { .. } => None,
            _ => return,
        };
        self.store(Record {
            launch: launch.with_tries(tries),
            cpu,
            gpu: None,
        });
    }

    /// Record a settled answer without a measurement — the GPU could not be
    /// opened at all.
    pub(crate) fn settle(&self, rasterizer: Rasterizer) {
        let record = Record {
            launch: Launch::Use(rasterizer),
            cpu: None,
            gpu: None,
        };
        self.store(record);
        announce(&format!("{rasterizer} (the gpu could not be opened)"));
    }

    /// Write what the next launch should do. A write that fails costs a
    /// re-measurement next launch, nothing more.
    fn store(&self, record: Record) {
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let temporary = self.file.with_extension("tmp");
        if std::fs::write(&temporary, render(&self.key, record)).is_ok() {
            let _ = std::fs::rename(&temporary, &self.file);
        }
    }
}

/// One launch's measurement, fed a frame at a time.
#[derive(Debug)]
pub(crate) struct Measuring {
    calibration: Calibration,
    launch: Launch,
    seen: u32,
    samples: Vec<Duration>,
    gpu_drawn: usize,
    /// Every frame after the warm-up, demanding or not, up to [`SAMPLES`]:
    /// what the answer is taken from when the launch never draws enough
    /// demanding ones ([`GIVE_UP_AFTER`]).
    any: Vec<(Duration, bool)>,
}

impl Measuring {
    /// `None` when `launch` measures nothing.
    pub(crate) fn start(calibration: Calibration, launch: Launch) -> Option<Self> {
        match launch {
            Launch::Use(_) => None,
            _ => Some(Self {
                calibration,
                launch,
                seen: 0,
                samples: Vec::with_capacity(SAMPLES),
                gpu_drawn: 0,
                any: Vec::with_capacity(SAMPLES),
            }),
        }
    }

    /// One presented frame's work. Returns `true` once the measurement is
    /// finished and stored, after which the caller drops this.
    ///
    /// `demanding` is whether the frame changed a real share of the window
    /// ([`DEMANDING_SHARE`]). Only those are measured: a frame that redraws a
    /// caret costs either path nothing, and a median over a screen at rest
    /// compared 0.13 ms with 0.10 ms on a Redmi Note 7 and called that a
    /// measurement of two rasterizers.
    pub(crate) fn observe(
        &mut self,
        work: Duration,
        drawn_on_gpu: bool,
        budget: Duration,
        demanding: bool,
    ) -> bool {
        self.seen += 1;
        if self.seen <= WARM_UP {
            if self.seen == WARM_UP && drawn_on_gpu {
                // The driver is alive and drawing: closing the window from
                // here on is somebody closing the window.
                self.calibration.note_tries(self.launch, 0);
            }
            return false;
        }
        if self.any.len() < SAMPLES {
            self.any.push((work, drawn_on_gpu));
        }
        if demanding {
            self.samples.push(work);
            if drawn_on_gpu {
                self.gpu_drawn += 1;
            }
        }
        if self.samples.len() < SAMPLES {
            // **A launch that draws little still answers**, from what it
            // drew. Past [`SOON`] frames a handful of demanding ones is
            // enough: an application whose only heavy moment is a sheet
            // opening has eight such frames and never forty, and a phone
            // measuring its CPU path would stay on it launch after launch.
            if self.seen < SOON || self.samples.len() < FEW_SAMPLES {
                if self.seen < GIVE_UP_AFTER || self.any.len() < SAMPLES {
                    return false;
                }
                // Nothing demanding in ten seconds of frames. A phone that
                // leans to the GPU and tried it first keeps it: frames at
                // rest say nothing against it, and they are not what its
                // GPU figure was measured on. Anything else answers from
                // every frame, as it did before demanding ones were told
                // apart.
                if let Launch::MeasureCpuAfterGpu { gpu, .. } = self.launch {
                    if self.calibration.lean {
                        let record = Record {
                            launch: Launch::Use(Rasterizer::Gpu),
                            cpu: None,
                            gpu: Some(gpu),
                        };
                        self.calibration.store(record);
                        announce(&describe(record, budget, "measured"));
                        return true;
                    }
                }
                self.samples = self.any.iter().map(|(work, _)| *work).collect();
                self.gpu_drawn = self.any.iter().filter(|(_, gpu)| *gpu).count();
            }
        }
        self.samples.sort_unstable();
        let median = self.samples[self.samples.len() / 2];
        #[expect(clippy::cast_precision_loss, reason = "forty samples")]
        let over_share = self.samples.iter().filter(|work| **work > budget).count() as f64
            / self.samples.len() as f64;
        #[expect(clippy::cast_precision_loss, reason = "forty samples")]
        let share = self.gpu_drawn as f64 / self.samples.len() as f64;
        let leans = self.calibration.lean;
        let record = match self.launch {
            Launch::MeasureCpu => Record {
                launch: Launch::MeasureGpu {
                    cpu: median,
                    cpu_settled: after_cpu(median, over_share, budget),
                    tries: 0,
                },
                cpu: Some(median),
                gpu: None,
            },
            Launch::TryGpu { .. } => Record {
                // Where the choice leans to the GPU, one that fits the
                // budget is the answer `after_gpu_leaning` would give
                // whatever the CPU measured: it is given now, and no launch
                // is drawn on the CPU to find it out.
                launch: if share >= DRAWS_THE_FRAMES
                    && (after_cpu(median, over_share, budget) || (leans && median <= budget))
                {
                    Launch::Use(Rasterizer::Gpu)
                } else {
                    Launch::MeasureCpuAfterGpu { gpu: median, share }
                },
                cpu: None,
                gpu: Some(median),
            },
            Launch::MeasureCpuAfterGpu { gpu, share } => Record {
                launch: Launch::Use(after_gpu_leaning(
                    median,
                    after_cpu(median, over_share, budget),
                    gpu,
                    share,
                    budget,
                    leans,
                )),
                cpu: Some(median),
                gpu: Some(gpu),
            },
            Launch::MeasureGpu {
                cpu, cpu_settled, ..
            } => Record {
                launch: Launch::Use(after_gpu_leaning(
                    cpu,
                    cpu_settled,
                    median,
                    share,
                    budget,
                    leans,
                )),
                cpu: Some(cpu),
                gpu: Some(median),
            },
            Launch::Use(_) => return true,
        };
        self.calibration.store(record);
        announce(&describe(record, budget, "measured"));
        true
    }
}

/// The calibration file's key: anything that, when it changes, makes an old
/// measurement worth nothing.
fn key(width: u32, height: u32) -> String {
    let desktop = crate::device_tier::device_class() == vieww_foundation::DeviceClass::Desktop;
    let size = size_key(width, height, desktop);
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!(
        "{} {} {}/{} {} {size}",
        env!("CARGO_PKG_VERSION"),
        option_env!("VIEWW_BUILD_ID").unwrap_or("-"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        kernel.trim(),
    )
}

/// The surface's part of the key.
///
/// A phone's surface is its screen, so a different size is a different screen.
/// A desktop window is whatever size it was left at, and one dragged ten
/// points wider is not a new device: keyed exactly, an application that
/// remembers its window would be measuring for ever. There the size counts by
/// its doublings of area, which is what the two rasterizers' costs turn on.
fn size_key(width: u32, height: u32, desktop: bool) -> String {
    if desktop {
        let area = (f64::from(width) * f64::from(height)).max(1.0);
        #[expect(clippy::cast_possible_truncation, reason = "at most 64")]
        let doublings = area.log2().round() as i32;
        format!("area2^{doublings}")
    } else {
        format!("{width}x{height}")
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn render(key: &str, record: Record) -> String {
    let (state, cpu) = match record.launch {
        Launch::Use(rasterizer) => (rasterizer.name().to_string(), record.cpu),
        Launch::MeasureCpu => ("measure-cpu".to_string(), record.cpu),
        Launch::TryGpu { .. } => ("try-gpu".to_string(), None),
        Launch::MeasureCpuAfterGpu { .. } => ("measure-cpu-after-gpu".to_string(), None),
        Launch::MeasureGpu { cpu, .. } => ("measure-gpu".to_string(), Some(cpu)),
    };
    let mut text = format!("{HEADER}\nkey={key}\nstate={state}\n");
    if let Launch::MeasureGpu {
        cpu_settled: true, ..
    } = record.launch
    {
        text.push_str("cpu_settled=1\n");
    }
    if let Launch::MeasureGpu { tries, .. } | Launch::TryGpu { tries } = record.launch {
        text.push_str(&format!("tries={tries}\n"));
    }
    if let Launch::MeasureCpuAfterGpu { share, .. } = record.launch {
        text.push_str(&format!("gpu_share={share:.3}\n"));
    }
    if let Some(cpu) = cpu {
        text.push_str(&format!("cpu_ms={:.3}\n", ms(cpu)));
    }
    if let Some(gpu) = record.gpu {
        text.push_str(&format!("gpu_ms={:.3}\n", ms(gpu)));
    }
    text
}

fn parse(text: &str, key: &str) -> Option<Record> {
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let mut fields = std::collections::HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once('=') {
            fields.insert(name, value);
        }
    }
    if *fields.get("key")? != key {
        return None;
    }
    let duration = |name: &str| {
        fields
            .get(name)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .map(|v| Duration::from_secs_f64(v / 1000.0))
    };
    let (cpu, gpu) = (duration("cpu_ms"), duration("gpu_ms"));
    let tries = fields
        .get("tries")
        .and_then(|tries| tries.parse().ok())
        .unwrap_or(0);
    let launch = match *fields.get("state")? {
        "try-gpu" => Launch::TryGpu { tries },
        "measure-cpu-after-gpu" => Launch::MeasureCpuAfterGpu {
            gpu: gpu?,
            share: fields.get("gpu_share")?.parse().ok()?,
        },
        "cpu" => Launch::Use(Rasterizer::Cpu),
        "gpu" => Launch::Use(Rasterizer::Gpu),
        "measure-gpu" => Launch::MeasureGpu {
            cpu: cpu?,
            cpu_settled: fields.get("cpu_settled") == Some(&"1"),
            tries,
        },
        _ => return None,
    };
    Some(Record { launch, cpu, gpu })
}

/// A sentence for the log and the device suite.
fn describe(record: Record, budget: Duration, how: &str) -> String {
    let numbers = match (record.cpu, record.gpu) {
        (Some(cpu), Some(gpu)) => format!("cpu {:.2} ms, gpu {:.2} ms", ms(cpu), ms(gpu)),
        (Some(cpu), None) => format!("cpu {:.2} ms", ms(cpu)),
        (None, Some(gpu)) => format!("gpu {:.2} ms", ms(gpu)),
        _ => "no measurement".to_string(),
    };
    let what = match record.launch {
        Launch::Use(rasterizer) => rasterizer.name().to_string(),
        Launch::MeasureCpu => "cpu, measuring".to_string(),
        Launch::TryGpu { .. } => "gpu, measuring".to_string(),
        Launch::MeasureCpuAfterGpu { .. } => {
            "gpu for now; the cpu is measured next launch".to_string()
        }
        Launch::MeasureGpu { .. } => "cpu for now; the gpu is measured next launch".to_string(),
    };
    format!("{what} ({how}: {numbers}; budget {:.2} ms)", ms(budget))
}

static CHOICE: Mutex<Option<String>> = Mutex::new(None);

fn announce(text: &str) {
    log::info!("vieww: rasterizer {text}");
    if let Ok(mut choice) = CHOICE.lock() {
        *choice = Some(text.to_string());
    }
}

/// Note what a launch is doing, before any measurement finishes.
pub(crate) fn announce_launch(calibration: &Calibration, launch: Launch) {
    let text = match launch {
        Launch::Use(rasterizer) => {
            let record = std::fs::read_to_string(&calibration.file)
                .ok()
                .and_then(|text| parse(&text, &calibration.key));
            match record {
                Some(record) => describe_cached(rasterizer, record),
                None => rasterizer.name().to_string(),
            }
        }
        Launch::MeasureCpu => "cpu, measuring (first launch with this build here)".to_string(),
        Launch::TryGpu { .. } => "gpu, measuring (first launch with this build here)".to_string(),
        Launch::MeasureCpuAfterGpu { gpu, .. } => format!(
            "cpu, measuring (the gpu path measured {:.2} ms last launch)",
            ms(gpu)
        ),
        Launch::MeasureGpu { cpu, .. } => format!(
            "gpu, measuring (the cpu path measured {:.2} ms last launch)",
            ms(cpu)
        ),
    };
    announce(&text);
}

fn describe_cached(rasterizer: Rasterizer, record: Record) -> String {
    let numbers = match (record.cpu, record.gpu) {
        (Some(cpu), Some(gpu)) => format!("cpu {:.2} ms, gpu {:.2} ms", ms(cpu), ms(gpu)),
        (Some(cpu), None) => format!("cpu {:.2} ms", ms(cpu)),
        (None, Some(gpu)) => format!("gpu {:.2} ms", ms(gpu)),
        _ => "no numbers".to_string(),
    };
    format!("{} (calibrated earlier: {numbers})", rasterizer.name())
}

/// Set by [`first_launch_again`].
static FRESH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Forget what was measured, so this launch is the first one of a new
/// install: for a farm run, which has to see the choice being made.
///
/// Until 2027-01-01 the farm asked for `VIEWW_RENDERER_RECALIBRATE`'s order
/// instead (the CPU measured, then the GPU). No phone takes that order since
/// Android starts on the GPU, so three launches in the farm showed a choice
/// nobody's phone made, and the one phones did make was never run: the
/// Galaxy S23 Ultra's, which went back to the CPU.
#[cfg_attr(
    not(target_os = "android"),
    allow(dead_code, reason = "the farm's Android half asks")
)]
pub(crate) fn first_launch_again() {
    FRESH.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// What `App::auto_rasterizer` chose for this process, and why — `None` for an
/// application that did not ask for it.
#[must_use]
pub fn rasterizer_choice() -> Option<String> {
    CHOICE.lock().ok()?.clone()
}

/// Where the calibration file lives, given the application's data directory.
pub(crate) fn file_in(dir: &Path) -> PathBuf {
    let stem = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "app".to_string());
    dir.join(format!("rasterizer-{stem}.txt"))
}

impl fmt::Display for Rasterizer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: f64) -> Duration {
        Duration::from_secs_f64(value / 1000.0)
    }

    const HZ60: f64 = 16.67;
    const HZ120: f64 = 8.33;

    /// The six phones of the 2026-10-17 Device Farm run, as the table in the
    /// module docs: (cpu median, gpu median, budget, expected).
    #[test]
    fn the_device_farm_phones_get_the_rasterizer_that_passes() {
        let phones = [
            ("LG Stylo 5", 36.2, 40.1, HZ60, Rasterizer::Cpu),
            ("Galaxy A36", 13.9, 6.8, HZ120, Rasterizer::Gpu),
            ("Galaxy S26 Ultra", 5.6, 2.2, HZ120, Rasterizer::Gpu),
            ("iPhone 13", 7.5, 16.2, HZ60, Rasterizer::Cpu),
            ("iPhone 15 Plus", 5.8, 16.3, HZ60, Rasterizer::Cpu),
            ("iPhone 17 Pro Max", 4.1, 16.2, HZ120, Rasterizer::Cpu),
            // Run f91d07c, 2026-10-19: the calibration's own numbers.
            (
                "iPhone 15 Pro (f91d07c)",
                8.77,
                8.19,
                HZ120,
                Rasterizer::Gpu,
            ),
            ("iPhone 17 (f91d07c)", 5.41, 8.09, HZ120, Rasterizer::Cpu),
            ("Pixel 5a (f91d07c)", 36.12, 8.44, HZ60, Rasterizer::Gpu),
            ("LG Stylo 5 (f91d07c)", 37.20, 40.91, HZ60, Rasterizer::Cpu),
            (
                "Galaxy S26 Ultra (f91d07c)",
                5.98,
                1.70,
                HZ120,
                Rasterizer::Gpu,
            ),
        ];
        for (phone, cpu, gpu, budget, expected) in phones {
            let settled = after_cpu(ms(cpu), 0.0, ms(budget));
            let chosen = after_gpu(ms(cpu), settled, ms(gpu), 1.0, ms(budget));
            assert_eq!(chosen, expected, "{phone}");
        }
    }

    /// The Redmi Note 7 Pro: calm startup frames, a busy screen after.
    #[test]
    fn a_medium_handheld_leaves_a_settled_cpu_for_a_faster_gpu() {
        use crate::device_tier::DeviceTier;
        use vieww_foundation::DeviceClass::{Desktop, Handheld};
        let lean = leans_gpu(DeviceTier::Medium, Handheld);
        assert!(lean && leans_gpu(DeviceTier::Low, Handheld));
        assert!(!leans_gpu(DeviceTier::High, Handheld));
        assert!(!leans_gpu(DeviceTier::Medium, Desktop));
        let settled = after_cpu(ms(5.0), 0.0, ms(HZ60));
        assert!(settled);
        let leaning = after_gpu_leaning(ms(5.0), settled, ms(3.5), 1.0, ms(HZ60), lean);
        assert_eq!(leaning, Rasterizer::Gpu);
        // Without the lean the settled CPU would have stayed...
        assert_eq!(
            after_gpu(ms(5.0), settled, ms(3.5), 1.0, ms(HZ60)),
            Rasterizer::Cpu
        );
        // ...and a GPU that draws too few frames, or misses the budget without
        // being clearly faster, loses: the LG Stylo 5.
        assert_eq!(
            after_gpu_leaning(ms(36.2), false, ms(40.1), 1.0, ms(HZ60), lean),
            Rasterizer::Cpu
        );
        assert_eq!(
            after_gpu_leaning(ms(5.0), settled, ms(3.5), 0.5, ms(HZ60), lean),
            Rasterizer::Cpu
        );
    }

    /// The Redmi Note 7 on 2026-12-31: both miss a 60 Hz frame, the GPU by
    /// less. The 15% margin kept the CPU; the phone then drew every app there.
    #[test]
    fn a_medium_handheld_takes_the_gpu_when_both_miss_and_it_is_no_slower() {
        assert_eq!(
            after_gpu_leaning(ms(36.48), false, ms(32.24), 1.0, ms(HZ60), true),
            Rasterizer::Gpu
        );
        // The margin still stands where the device does not lean.
        assert_eq!(
            after_gpu_leaning(ms(36.48), false, ms(32.24), 1.0, ms(HZ60), false),
            Rasterizer::Cpu
        );
    }

    /// A Galaxy A04s at 90 Hz, eight applications (Firebase run 52593086927):
    /// a GPU reading just under the budget is one that keeps every refresh.
    #[test]
    fn a_medium_handheld_takes_a_gpu_that_holds_the_refresh() {
        const HZ90: f64 = 11.111;
        for (app, cpu, gpu) in [
            ("snapsearch", 36.96, 25.61),
            ("upxcale", 10.28, 10.95),
            ("vavlt", 0.53, 0.51),
            ("twin", 4.96, 10.77),
            ("travelnn", 8.19, 10.94),
        ] {
            let settled = after_cpu(ms(cpu), 0.0, ms(HZ90));
            assert_eq!(
                after_gpu_leaning(ms(cpu), settled, ms(gpu), 1.0, ms(HZ90), true),
                Rasterizer::Gpu,
                "{app}"
            );
        }
    }

    /// Device Farm run 39538891917: the Galaxy S26 Ultra's CPU median was
    /// comfortable, its pacing was not.
    #[test]
    fn a_comfortable_median_with_frames_over_budget_still_tries_the_gpu() {
        // 3.52 ms against 8.33: comfortable by the median alone.
        assert!(after_cpu(ms(3.52), 0.0, ms(HZ120)));
        // One frame in twenty over the budget is the allowance...
        assert!(after_cpu(ms(3.52), 0.05, ms(HZ120)));
        // ...and more is not: the S26's suite had 17 of 240 (7%) over.
        assert!(!after_cpu(ms(3.52), 0.07, ms(HZ120)));
        // Measured next launch, the GPU's 1.5 ms is clearly faster.
        assert_eq!(
            after_gpu(ms(3.52), false, ms(1.5), 1.0, ms(HZ120)),
            Rasterizer::Gpu
        );
    }

    #[test]
    fn a_gpu_that_cannot_draw_most_frames_is_not_chosen() {
        assert_eq!(
            after_gpu(ms(20.0), false, ms(5.0), 0.5, ms(4.0)),
            Rasterizer::Cpu
        );
        // Not even when it is the only one inside the budget.
        assert_eq!(
            after_gpu(ms(20.0), false, ms(5.0), 0.5, ms(HZ60)),
            Rasterizer::Cpu
        );
    }

    #[test]
    fn a_near_tie_goes_to_the_lighter_cpu_path() {
        // Both miss the budget: the margin decides, and a tie stays on the CPU.
        assert_eq!(
            after_gpu(ms(20.0), false, ms(18.0), 1.0, ms(HZ60)),
            Rasterizer::Cpu
        );
        // Both fit: same.
        assert_eq!(
            after_gpu(ms(10.0), false, ms(9.0), 1.0, ms(HZ60)),
            Rasterizer::Cpu
        );
    }

    #[test]
    fn a_near_tie_goes_to_the_gpu_when_only_the_gpu_fits_the_budget() {
        assert_eq!(
            after_gpu(ms(8.77), false, ms(8.19), 1.0, ms(HZ120)),
            Rasterizer::Gpu
        );
        // And never the other way round: a GPU that misses is not preferred
        // to a CPU that fits.
        assert_eq!(
            after_gpu(ms(8.0), false, ms(8.5), 1.0, ms(HZ120)),
            Rasterizer::Cpu
        );
    }

    /// Device Farm 42c6d92 (2026-10-23): the Galaxy S26 Ultra's CPU path
    /// settled at 3.94 ms against 8.33, so the GPU was never measured — and
    /// it drew the same frames in 0.39 ms on a twentieth of the CPU time.
    /// Measured now, a GPU twice as fast wins even against a settled CPU;
    /// one only a little faster does not.
    #[test]
    fn a_much_faster_gpu_wins_even_against_a_settled_cpu() {
        assert!(after_cpu(ms(3.94), 0.0, ms(HZ120)), "the CPU settles");
        assert_eq!(
            after_gpu(ms(3.94), true, ms(0.39), 1.0, ms(HZ120)),
            Rasterizer::Gpu
        );
        // 30% faster is clearly faster, but not enough to load the driver
        // when the CPU path settled.
        assert_eq!(
            after_gpu(ms(4.0), true, ms(2.8), 1.0, ms(HZ120)),
            Rasterizer::Cpu
        );
        // And a much faster GPU that misses the budget does not count.
        assert_eq!(
            after_gpu(ms(40.0), true, ms(18.0), 1.0, ms(HZ60)),
            Rasterizer::Cpu
        );
        // The file carries whether the CPU settled.
        let record = Record {
            launch: Launch::MeasureGpu {
                cpu: ms(3.94),
                cpu_settled: true,
                tries: 0,
            },
            cpu: Some(ms(3.94)),
            gpu: None,
        };
        let back = parse(&render("k", record), "k").expect("parses");
        assert!(matches!(
            back.launch,
            Launch::MeasureGpu {
                cpu_settled: true,
                ..
            }
        ));
    }

    #[test]
    fn the_file_round_trips_and_a_foreign_key_is_a_first_launch() {
        let record = Record {
            launch: Launch::MeasureGpu {
                cpu: ms(13.9),
                cpu_settled: false,
                tries: 0,
            },
            cpu: Some(ms(13.9)),
            gpu: None,
        };
        let text = render("k1", record);
        let back = parse(&text, "k1").expect("parses");
        assert!(
            matches!(back.launch, Launch::MeasureGpu { cpu, cpu_settled: false, tries: 0 } if (cpu.as_secs_f64() - 0.0139).abs() < 1e-6)
        );
        assert_eq!(parse(&text, "k2"), None);
        assert_eq!(parse("garbage", "k1"), None);
    }

    /// Only frames that change a real share of the window are measured, and
    /// a launch that draws few of them still moves on.
    #[test]
    fn frames_at_rest_are_not_the_measurement_and_a_quiet_launch_still_answers() {
        let dir = std::env::temp_dir().join(format!("vieww-raster-quiet-{}", std::process::id()));
        let budget = ms(16.67);
        // Frames at rest between demanding ones: the median is the
        // demanding frames'.
        let file = dir.join("rasterizer-busy.txt");
        let _ = std::fs::remove_file(&file);
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        let mut measuring = Measuring::start(calibration, Launch::MeasureCpu).expect("measures");
        let mut done = false;
        for i in 0..(WARM_UP as usize + 4 * SAMPLES) {
            let demanding = i % 4 == 0;
            let work = if demanding { ms(30.0) } else { ms(0.2) };
            done = measuring.observe(work, false, budget, demanding);
            if done {
                break;
            }
        }
        assert!(done);
        let launch = Calibration::new(file, 1080, 2340).launch();
        assert!(
            matches!(launch, Launch::MeasureGpu { cpu, cpu_settled: false, .. } if cpu > ms(29.0)),
            "{launch:?}"
        );
        // A sheet's worth of demanding frames late in a quiet launch: enough
        // once there are a handful.
        let file = dir.join("rasterizer-sheet.txt");
        let _ = std::fs::remove_file(&file);
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        let mut measuring = Measuring::start(calibration, Launch::MeasureCpu).expect("measures");
        for _ in 0..300 {
            assert!(!measuring.observe(ms(0.2), false, budget, false));
        }
        let answered = (0..FEW_SAMPLES)
            .filter(|_| measuring.observe(ms(120.0), false, budget, true))
            .count();
        assert_eq!(answered, 1);
        let launch = Calibration::new(file, 1080, 2340).launch();
        assert!(
            matches!(launch, Launch::MeasureGpu { cpu, .. } if cpu > ms(100.0)),
            "{launch:?}"
        );
        // Nothing demanding at all: no answer before the wait runs out, and
        // then every frame's.
        let file = dir.join("rasterizer-quiet.txt");
        let _ = std::fs::remove_file(&file);
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        let mut measuring = Measuring::start(calibration, Launch::MeasureCpu).expect("measures");
        for seen in 1..=GIVE_UP_AFTER {
            let done = measuring.observe(ms(0.2), false, budget, false);
            assert_eq!(done, seen == GIVE_UP_AFTER, "frame {seen}");
        }
        let launch = Calibration::new(file, 1080, 2340).launch();
        assert!(
            matches!(launch, Launch::MeasureGpu { cpu, .. } if cpu < ms(1.0)),
            "{launch:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_launches_settle_a_phone_that_needs_the_gpu() {
        let dir = std::env::temp_dir().join(format!("vieww-raster-{}", std::process::id()));
        let file = dir.join("rasterizer-test.txt");
        let _ = std::fs::remove_file(&file);
        let budget = ms(HZ120);

        // Launch 1: the CPU path, too slow to be comfortable.
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        let launch = calibration.launch();
        assert_eq!(launch, Launch::MeasureCpu);
        let mut measuring = Measuring::start(calibration, launch).expect("measures");
        let mut done = false;
        for _ in 0..(WARM_UP as usize + SAMPLES) {
            done = measuring.observe(ms(13.9), false, budget, true);
        }
        assert!(done);

        // Launch 2: the GPU path, clearly faster.
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        let launch = calibration.launch();
        assert!(matches!(launch, Launch::MeasureGpu { .. }), "{launch:?}");
        assert_eq!(launch.rasterizer(), Rasterizer::Gpu);
        let mut measuring = Measuring::start(calibration, launch).expect("measures");
        for _ in 0..(WARM_UP as usize + SAMPLES) {
            done = measuring.observe(ms(6.8), true, budget, true);
        }
        assert!(done);

        // Launch 3 and after: settled, nothing measured.
        let calibration = Calibration::new(file.clone(), 1080, 2340);
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Gpu));
        // Another screen size measures again.
        assert_eq!(
            Calibration::new(file.clone(), 720, 1600).launch(),
            Launch::MeasureCpu
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A driver that takes the process down leaves nothing behind but the
    /// attempt. Three of those and the CPU is the answer.
    #[test]
    fn a_gpu_that_never_lives_to_answer_is_given_up_on() {
        let dir = std::env::temp_dir().join(format!("vieww-raster-tries-{}", std::process::id()));
        let file = dir.join("rasterizer-test.txt");
        let calibration = Calibration::new(file, 1080, 2340);
        calibration.store(Record {
            launch: Launch::MeasureGpu {
                cpu: ms(30.0),
                cpu_settled: false,
                tries: 0,
            },
            cpu: Some(ms(30.0)),
            gpu: None,
        });
        for _ in 0..MAX_TRIES {
            let launch = calibration.launch();
            assert_eq!(launch.rasterizer(), Rasterizer::Gpu, "still trying");
            calibration.attempt(launch);
            // ... and the process dies here.
        }
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An Android phone's launches: a calibration whose first is the GPU, at
    /// 120 Hz, and one launch's sixty frames.
    fn gpu_first(name: &str) -> Calibration {
        let dir = std::env::temp_dir().join(format!("vieww-raster-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Calibration {
            first: Launch::TryGpu { tries: 0 },
            lean: false,
            ..Calibration::new(dir.join("rasterizer-test.txt"), 1080, 2316)
        }
    }

    fn play(calibration: &Calibration, frames: usize, work: f64) -> Launch {
        let launch = calibration.launch();
        calibration.attempt(launch);
        if let Some(mut measuring) = Measuring::start(calibration.clone(), launch) {
            let gpu = launch.rasterizer() == Rasterizer::Gpu;
            for _ in 0..frames {
                measuring.observe(ms(work), gpu, ms(HZ120), true);
            }
        }
        launch
    }

    const LAUNCH: usize = WARM_UP as usize + SAMPLES;

    #[test]
    fn a_phone_whose_gpu_is_comfortable_never_draws_a_frame_on_the_cpu() {
        let calibration = gpu_first("first");
        assert_eq!(play(&calibration, LAUNCH, 2.2), Launch::TryGpu { tries: 0 });
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Gpu));
    }

    /// The Galaxy S23 Ultra, Firebase run 52732815512: the GPU's time reads
    /// just under a 120 Hz budget because it holds the wait for the display,
    /// and the CPU's calm first frames read well under it.
    #[test]
    fn an_android_phone_keeps_a_gpu_that_fits_the_budget_without_a_cpu_launch() {
        use crate::device_tier::DeviceTier::High;
        use vieww_foundation::DeviceClass::{Desktop, Handheld};
        assert!(prefers_gpu(High, Handheld, true));
        assert!(
            !prefers_gpu(High, Handheld, false),
            "an iPhone keeps its CPU path"
        );
        assert!(!prefers_gpu(High, Desktop, true));
        // twin 8.12 ms, travelnn 8.24, upxcale 8.19, snapsearch 8.26.
        for gpu in [8.12, 8.24, 8.19, 8.26] {
            let calibration = Calibration {
                lean: true,
                ..gpu_first("s23-ultra")
            };
            play(&calibration, LAUNCH, gpu);
            assert_eq!(
                calibration.launch(),
                Launch::Use(Rasterizer::Gpu),
                "{gpu} ms"
            );
        }
        // What the same phone did before: the CPU measured next, and kept.
        let calibration = Calibration {
            lean: false,
            ..gpu_first("s23-ultra-before")
        };
        play(&calibration, LAUNCH, 8.24);
        play(&calibration, LAUNCH, 5.33);
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        // A GPU over the budget is still compared, and still loses to a
        // faster CPU (the LG Stylo 5).
        let calibration = Calibration {
            lean: true,
            ..gpu_first("s23-ultra-over")
        };
        play(&calibration, LAUNCH, 40.1);
        assert!(matches!(
            calibration.launch(),
            Launch::MeasureCpuAfterGpu { .. }
        ));
        play(&calibration, LAUNCH, 36.2);
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
    }

    /// A farm run's first automatic launch is a new install's, once.
    #[test]
    fn the_farm_starts_where_a_new_install_does() {
        let calibration = gpu_first("farm-fresh");
        calibration.store(Record {
            launch: Launch::Use(Rasterizer::Cpu),
            cpu: Some(ms(3.0)),
            gpu: Some(ms(8.2)),
        });
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        assert_eq!(calibration.forget(), Launch::TryGpu { tries: 0 });
        assert_eq!(
            calibration.launch(),
            Launch::TryGpu { tries: 0 },
            "the old answer is gone"
        );
    }

    #[test]
    fn a_gpu_that_struggles_first_is_compared_with_the_cpu() {
        // LG Stylo 5's shape: neither is good, and the CPU is no worse.
        let calibration = gpu_first("struggles");
        play(&calibration, LAUNCH, 40.0);
        let second = play(&calibration, LAUNCH, 5.0);
        assert!(
            matches!(second, Launch::MeasureCpuAfterGpu { gpu, share }
                if gpu == ms(40.0) && share > 0.99),
            "{second:?}"
        );
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        // And one where the CPU turns out to be worse still.
        let calibration = gpu_first("struggles-less");
        play(&calibration, LAUNCH, 7.0);
        play(&calibration, LAUNCH, 14.0);
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Gpu));
    }

    #[test]
    fn a_driver_that_crashes_is_given_up_on_and_an_app_closed_early_is_not() {
        // The process dies before twenty frames: three times and no more.
        let calibration = gpu_first("crashes");
        for tries in 0..MAX_TRIES {
            assert_eq!(play(&calibration, 3, 2.0), Launch::TryGpu { tries });
        }
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        // Opened for a glance and closed, as often as somebody likes.
        let calibration = gpu_first("glances");
        for _ in 0..MAX_TRIES * 2 {
            assert_eq!(play(&calibration, 30, 2.0), Launch::TryGpu { tries: 0 });
        }
    }

    /// A process that dies on the screen while the GPU is tried goes back to
    /// the CPU at once; one that is put away first is not counted.
    #[test]
    fn a_death_on_the_screen_while_trying_the_gpu_is_the_last_try() {
        let dir = std::env::temp_dir().join(format!("vieww-raster-mark-{}", std::process::id()));
        let calibration = Calibration::new(dir.join("rasterizer-test.txt"), 1080, 2340);
        let trying = Launch::MeasureGpu {
            cpu: ms(30.0),
            cpu_settled: false,
            tries: 0,
        };
        calibration.store(Record {
            launch: trying,
            cpu: Some(ms(30.0)),
            gpu: None,
        });
        calibration.leave_mark();
        put_away();
        assert_eq!(calibration.launch().rasterizer(), Rasterizer::Gpu);
        calibration.leave_mark();
        // ... and the process dies here.
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        // An Android phone's first launch tries the GPU before the CPU was
        // ever measured, and is held to the same: one.
        put_away();
        calibration.store(Record {
            launch: Launch::TryGpu { tries: 1 },
            cpu: None,
            gpu: None,
        });
        assert_eq!(calibration.launch(), Launch::TryGpu { tries: 1 });
        calibration.leave_mark();
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        // Once it is the answer, one death may be anything's; two are not.
        put_away();
        calibration.store(Record {
            launch: Launch::Use(Rasterizer::Gpu),
            cpu: None,
            gpu: None,
        });
        calibration.leave_mark();
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Gpu));
        calibration.leave_mark();
        assert_eq!(calibration.launch(), Launch::Use(Rasterizer::Cpu));
        put_away();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_desktop_window_dragged_wider_is_not_a_new_device() {
        assert_eq!(size_key(1440, 900, true), size_key(1520, 940, true));
        assert_ne!(size_key(1440, 900, true), size_key(2880, 1800, true));
        assert_ne!(size_key(1080, 2340, false), size_key(1080, 2400, false));
    }
}
