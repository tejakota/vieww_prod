//! The phone's motion sensors, behind [`Sensors`](vieww_foundation::capability::Sensors).
//!
//! # Status: compiled for both phones, not yet run on either
//!
//! The same standing as [`mobile_services`](crate::mobile_services): the native
//! calls type-check for `aarch64-linux-android` and `aarch64-apple-ios` and
//! have not executed on a device. A sensor that is missing or refuses answers
//! `Unsupported`, so an app keeps working without it.
//!
//! | [`Sensor`] | Android (`ASensorManager`) | iOS (`CMMotionManager`) |
//! |---|---|---|
//! | accelerometer | yes | yes |
//! | linear acceleration | yes | yes, from device motion |
//! | gyroscope | yes | yes |
//! | orientation | rotation vector, as pitch / roll / yaw | device motion's attitude |
//! | magnetometer, proximity, light | yes | no |
//! | step counter | no (health permission) | no |
//!
//! # How a reading reaches the app
//!
//! Each subscription owns a thread that sleeps on the sensor. The thread
//! leaves the newest reading in an inbox and wakes the event loop. The frame
//! that follows calls [`pump`] before it builds, and `pump` runs the app's
//! callback on the UI thread, as the trait promises.
//!
//! # A phone lying still costs no frames
//!
//! A wake is a frame, and an accelerometer reports noise for ever. So a
//! reading is delivered only when it differs from the last one delivered by
//! more than the sensor's noise ([`Quiet`]). Sensors also stop while the app
//! is in the background ([`set_paused`]).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use vieww_foundation::capability::{MotionReading, Sensor, SensorRate, Vector3};
use vieww_foundation::task::FrameWaker;

use crate::Waker;

type Callback = Rc<dyn Fn(MotionReading)>;

/// The newest undelivered reading of each subscription.
static INBOX: Mutex<BTreeMap<u64, MotionReading>> = Mutex::new(BTreeMap::new());
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);
static PAUSED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static LIVE: RefCell<BTreeMap<u64, Callback>> = const { RefCell::new(BTreeMap::new()) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// The loop to wake when a reading lands.
pub(crate) fn set_waker(waker: Waker) {
    *WAKER.lock().unwrap_or_else(PoisonError::into_inner) = Some(waker);
}

/// Whether the app is in the background, where no sensor should run.
pub(crate) fn set_paused(paused: bool) {
    PAUSED.store(paused, Ordering::Release);
}

/// Run the callbacks for everything that arrived since the last frame.
pub(crate) fn pump() {
    let arrived = {
        let mut inbox = INBOX.lock().unwrap_or_else(PoisonError::into_inner);
        if inbox.is_empty() {
            return;
        }
        std::mem::take(&mut *inbox)
    };
    for (id, reading) in arrived {
        // Cloned out first: a callback may drop its own subscription.
        let callback = LIVE.with(|live| live.borrow().get(&id).cloned());
        if let Some(callback) = callback {
            callback(reading);
        }
    }
}

#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
fn register(callback: Callback) -> u64 {
    let id = NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    LIVE.with(|live| live.borrow_mut().insert(id, callback));
    id
}

#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
fn unregister(id: u64) {
    LIVE.with(|live| live.borrow_mut().remove(&id));
    INBOX
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
}

/// Leave a reading for the UI thread and ask for a frame. From any thread.
#[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
fn post(id: u64, reading: MotionReading) {
    INBOX
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id, reading);
    let waker = WAKER.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(waker) = waker {
        waker.wake();
    }
}

/// How long between samples. `Fastest` still stops at 120 Hz: no frame can
/// show more, and Android 12 asks for a permission above 200 Hz.
#[must_use]
pub const fn interval_micros(rate: SensorRate) -> i32 {
    match rate {
        SensorRate::Ui => 66_000,
        SensorRate::Game => 20_000,
        SensorRate::Fastest => 8_333,
    }
}

/// Holds back readings that say nothing new.
#[derive(Debug, Clone, Copy)]
pub struct Quiet {
    last: Option<Vector3>,
    threshold: f32,
}

impl Quiet {
    /// The noise floor of `sensor`, in its own units.
    #[must_use]
    pub const fn for_sensor(sensor: Sensor) -> Self {
        let threshold = match sensor {
            Sensor::Accelerometer | Sensor::LinearAcceleration => 0.12,
            Sensor::Gyroscope => 0.02,
            Sensor::Orientation => 0.006,
            Sensor::Magnetometer => 1.0,
            Sensor::Light => 5.0,
            Sensor::Proximity | Sensor::StepCounter => 0.0,
        };
        Self {
            last: None,
            threshold,
        }
    }

    /// `true` if `values` is worth a frame; it is then what the next reading
    /// is compared with.
    pub fn admits(&mut self, values: Vector3) -> bool {
        let new = self.last.is_none_or(|last| {
            Vector3::new(values.x - last.x, values.y - last.y, values.z - last.z).magnitude()
                > self.threshold
        });
        if new {
            self.last = Some(values);
        }
        new
    }
}

/// Pitch, roll and yaw in radians from a rotation vector: the vector part of a
/// unit quaternion, which is how Android reports orientation.
#[must_use]
pub fn euler_from_rotation_vector(v: Vector3) -> Vector3 {
    let (x, y, z) = (v.x, v.y, v.z);
    let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    let pitch = (2.0 * (w * x + y * z)).atan2(1.0 - 2.0 * (x * x + y * y));
    let roll = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin();
    let yaw = (2.0 * (w * z + x * y)).atan2(1.0 - 2.0 * (y * y + z * z));
    Vector3::new(pitch, roll, yaw)
}

// ─── both phones ─────────────────────────────────────────────────────────

#[cfg(any(target_os = "android", target_os = "ios"))]
mod phone {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use vieww_foundation::capability::{SensorSubscription, Sensors};
    use vieww_foundation::permission::Grant;
    use vieww_foundation::ServiceError;

    use super::{native, register, unregister, Callback, Sensor, SensorRate};

    /// The device's own motion sensors.
    #[derive(Debug, Clone, Copy, Default)]
    pub struct PhoneSensors;

    impl Sensors for PhoneSensors {
        fn available(&self) -> Vec<Sensor> {
            [
                Sensor::Accelerometer,
                Sensor::LinearAcceleration,
                Sensor::Gyroscope,
                Sensor::Magnetometer,
                Sensor::Orientation,
                Sensor::Proximity,
                Sensor::Light,
            ]
            .into_iter()
            .filter(|sensor| native::has(*sensor))
            .collect()
        }

        fn subscribe(
            &self,
            sensor: Sensor,
            rate: SensorRate,
            each: Callback,
        ) -> Result<SensorSubscription, ServiceError> {
            if sensor.needs_permission() || !native::has(sensor) {
                return Err(ServiceError::unsupported("this sensor"));
            }
            let id = register(each);
            let stop = Arc::new(AtomicBool::new(false));
            let told = Arc::clone(&stop);
            let started = std::thread::Builder::new()
                .name("vieww-sensor".to_owned())
                .spawn(move || native::run(id, sensor, rate, &told));
            if let Err(error) = started {
                unregister(id);
                return Err(ServiceError::failed(format!("sensor thread: {error}")));
            }
            Ok(SensorSubscription::new(move || {
                stop.store(true, Ordering::Release);
                unregister(id);
            }))
        }

        fn subscribe_guarded(
            &self,
            sensor: Sensor,
            rate: SensorRate,
            each: Callback,
            _grant: &Grant<'_, dyn Sensors>,
        ) -> Result<SensorSubscription, ServiceError> {
            self.subscribe(sensor, rate, each)
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub use phone::PhoneSensors;

/// This device's motion sensors: the phone's own, and none on a desktop or in
/// a browser. For an app that wants them without building a whole registry.
#[must_use]
pub fn device() -> Rc<dyn vieww_foundation::capability::Sensors> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Rc::new(PhoneSensors)
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        Rc::new(vieww_foundation::capability::NoSensors)
    }
}

// ─── Android ─────────────────────────────────────────────────────────────

#[cfg(target_os = "android")]
mod native {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use ndk_sys as ffi;

    use super::{
        euler_from_rotation_vector, interval_micros, post, MotionReading, Quiet, Sensor,
        SensorRate, Vector3, PAUSED,
    };

    /// How long the thread sleeps before it looks at `stop` and `PAUSED` again.
    const NAP: Duration = Duration::from_millis(200);

    const fn kind(sensor: Sensor) -> Option<i32> {
        Some(match sensor {
            Sensor::Accelerometer => ffi::ASENSOR_TYPE_ACCELEROMETER,
            Sensor::LinearAcceleration => ffi::ASENSOR_TYPE_LINEAR_ACCELERATION,
            Sensor::Gyroscope => ffi::ASENSOR_TYPE_GYROSCOPE,
            Sensor::Magnetometer => ffi::ASENSOR_TYPE_MAGNETIC_FIELD,
            Sensor::Orientation => ffi::ASENSOR_TYPE_ROTATION_VECTOR,
            Sensor::Proximity => ffi::ASENSOR_TYPE_PROXIMITY,
            Sensor::Light => ffi::ASENSOR_TYPE_LIGHT,
            Sensor::StepCounter => return None,
        })
    }

    /// The manager and the default sensor, or `None` where the phone has none.
    fn find(sensor: Sensor) -> Option<(*mut ffi::ASensorManager, *const ffi::ASensor)> {
        let kind = kind(sensor)?;
        // `getInstanceForPackage` is API 26 and the apps' floor is 24.
        // SAFETY: both calls take and return pointers the system owns for the
        // life of the process.
        unsafe {
            let manager = ffi::ASensorManager_getInstance();
            if manager.is_null() {
                return None;
            }
            let found = ffi::ASensorManager_getDefaultSensor(manager, kind);
            (!found.is_null()).then_some((manager, found))
        }
    }

    pub(super) fn has(sensor: Sensor) -> bool {
        find(sensor).is_some()
    }

    fn reading(sensor: Sensor, event: &ffi::ASensorEvent) -> MotionReading {
        // SAFETY: every sensor type `kind` names fills at least the first
        // three floats of the event's data.
        let data = unsafe { event.__bindgen_anon_1.__bindgen_anon_1.data };
        let raw = Vector3::new(data[0], data[1], data[2]);
        let values = match sensor {
            Sensor::Orientation => euler_from_rotation_vector(raw),
            // Centimetres, and on most phones only "near" or "the maximum".
            Sensor::Proximity => Vector3::new(f32::from(u8::from(raw.x < 4.0)), 0.0, 0.0),
            Sensor::Light => Vector3::new(raw.x, 0.0, 0.0),
            _ => raw,
        };
        MotionReading {
            sensor,
            values,
            timestamp_ns: u64::try_from(event.timestamp).unwrap_or(0),
        }
    }

    pub(super) fn run(id: u64, sensor: Sensor, rate: SensorRate, stop: &AtomicBool) {
        let Some((manager, found)) = find(sensor) else {
            return;
        };
        let micros = interval_micros(rate);
        let mut quiet = Quiet::for_sensor(sensor);
        // SAFETY: the looper and the queue belong to this thread, are used only
        // on it, and the queue is destroyed before the thread ends.
        unsafe {
            let looper = ffi::ALooper_prepare(0);
            let queue = ffi::ASensorManager_createEventQueue(
                manager,
                looper,
                1,
                None,
                std::ptr::null_mut(),
            );
            if queue.is_null() {
                log::warn!("no sensor event queue for {sensor:?}");
                return;
            }
            let mut running = false;
            while !stop.load(Ordering::Acquire) {
                let wanted = !PAUSED.load(Ordering::Acquire);
                if wanted && !running {
                    if ffi::ASensorEventQueue_enableSensor(queue, found) < 0 {
                        log::warn!("{sensor:?} would not start");
                        break;
                    }
                    ffi::ASensorEventQueue_setEventRate(queue, found, micros);
                    running = true;
                } else if !wanted && running {
                    ffi::ASensorEventQueue_disableSensor(queue, found);
                    running = false;
                }
                if !running {
                    std::thread::sleep(NAP);
                    continue;
                }
                ffi::ALooper_pollOnce(
                    i32::try_from(NAP.as_millis()).unwrap_or(200),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                // Only the newest matters: a frame shows one position.
                let mut newest = None;
                let mut event = std::mem::MaybeUninit::<ffi::ASensorEvent>::uninit();
                while ffi::ASensorEventQueue_getEvents(queue, event.as_mut_ptr(), 1) > 0 {
                    newest = Some(reading(sensor, event.assume_init_ref()));
                }
                if let Some(newest) = newest {
                    if quiet.admits(newest.values) && !stop.load(Ordering::Acquire) {
                        post(id, newest);
                    }
                }
            }
            if running {
                ffi::ASensorEventQueue_disableSensor(queue, found);
            }
            ffi::ASensorManager_destroyEventQueue(manager, queue);
        }
    }
}

// ─── iOS ─────────────────────────────────────────────────────────────────

#[cfg(target_os = "ios")]
mod native {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use objc2::encode::{Encode, Encoding};
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2::{msg_send, msg_send_id};

    use super::{interval_micros, post, MotionReading, Quiet, Sensor, SensorRate, Vector3, PAUSED};

    #[link(name = "CoreMotion", kind = "framework")]
    extern "C" {}

    /// `CMAcceleration` and `CMRotationRate`: three doubles, anonymous structs
    /// in the headers.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Triple {
        x: f64,
        y: f64,
        z: f64,
    }

    // SAFETY: the layout and encoding of the C structs named above.
    unsafe impl Encode for Triple {
        const ENCODING: Encoding =
            Encoding::Struct("?", &[Encoding::Double, Encoding::Double, Encoding::Double]);
    }

    /// Core Motion counts in g and points the other way from Android.
    const G: f32 = -9.806_65;

    fn manager() -> Option<Retained<NSObject>> {
        let class = AnyClass::get("CMMotionManager")?;
        // SAFETY: a plain `[[CMMotionManager alloc] init]`.
        unsafe { msg_send_id![msg_send_id![class, alloc], init] }
    }

    pub(super) fn has(sensor: Sensor) -> bool {
        let Some(manager) = manager() else {
            return false;
        };
        // SAFETY: three BOOL properties of CMMotionManager.
        unsafe {
            match sensor {
                Sensor::Accelerometer => msg_send![&manager, isAccelerometerAvailable],
                Sensor::Gyroscope => msg_send![&manager, isGyroAvailable],
                Sensor::LinearAcceleration | Sensor::Orientation => {
                    msg_send![&manager, isDeviceMotionAvailable]
                }
                _ => false,
            }
        }
    }

    /// The newest sample, or `None` before the first.
    unsafe fn sample(manager: &NSObject, sensor: Sensor) -> Option<MotionReading> {
        let data: *mut AnyObject = match sensor {
            Sensor::Accelerometer => msg_send![manager, accelerometerData],
            Sensor::Gyroscope => msg_send![manager, gyroData],
            _ => msg_send![manager, deviceMotion],
        };
        if data.is_null() {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let vector =
            |t: Triple, k: f32| Vector3::new(t.x as f32 * k, t.y as f32 * k, t.z as f32 * k);
        let values = match sensor {
            Sensor::Accelerometer => vector(msg_send![data, acceleration], G),
            Sensor::Gyroscope => vector(msg_send![data, rotationRate], 1.0),
            Sensor::LinearAcceleration => vector(msg_send![data, userAcceleration], G),
            _ => {
                let attitude: *mut AnyObject = msg_send![data, attitude];
                if attitude.is_null() {
                    return None;
                }
                let (x, y, z): (f64, f64, f64) = (
                    msg_send![attitude, pitch],
                    msg_send![attitude, roll],
                    msg_send![attitude, yaw],
                );
                vector(Triple { x, y, z }, 1.0)
            }
        };
        let seconds: f64 = msg_send![data, timestamp];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let timestamp_ns = (seconds.max(0.0) * 1e9) as u64;
        Some(MotionReading {
            sensor,
            values,
            timestamp_ns,
        })
    }

    pub(super) fn run(id: u64, sensor: Sensor, rate: SensorRate, stop: &AtomicBool) {
        let Some(manager) = manager() else { return };
        let micros = interval_micros(rate);
        let seconds = f64::from(micros) / 1e6;
        let nap = Duration::from_micros(u64::from(micros.unsigned_abs()));
        let mut quiet = Quiet::for_sensor(sensor);
        let mut last_stamp = 0;
        // SAFETY: documented CMMotionManager calls, in its polling mode, all on
        // this thread. iOS stops the hardware itself while the app is
        // suspended.
        unsafe {
            match sensor {
                Sensor::Accelerometer => {
                    let () = msg_send![&manager, setAccelerometerUpdateInterval: seconds];
                    let () = msg_send![&manager, startAccelerometerUpdates];
                }
                Sensor::Gyroscope => {
                    let () = msg_send![&manager, setGyroUpdateInterval: seconds];
                    let () = msg_send![&manager, startGyroUpdates];
                }
                _ => {
                    let () = msg_send![&manager, setDeviceMotionUpdateInterval: seconds];
                    let () = msg_send![&manager, startDeviceMotionUpdates];
                }
            }
            while !stop.load(Ordering::Acquire) {
                std::thread::sleep(nap);
                if PAUSED.load(Ordering::Acquire) {
                    continue;
                }
                let newest = autoreleasepool(|_| sample(&manager, sensor));
                if let Some(newest) = newest {
                    if newest.timestamp_ns != last_stamp && quiet.admits(newest.values) {
                        last_stamp = newest.timestamp_ns;
                        post(id, newest);
                    }
                }
            }
            match sensor {
                Sensor::Accelerometer => {
                    let () = msg_send![&manager, stopAccelerometerUpdates];
                }
                Sensor::Gyroscope => {
                    let () = msg_send![&manager, stopGyroUpdates];
                }
                _ => {
                    let () = msg_send![&manager, stopDeviceMotionUpdates];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(x: f32) -> MotionReading {
        MotionReading {
            sensor: Sensor::Accelerometer,
            values: Vector3::new(x, 0.0, 9.8),
            timestamp_ns: 1,
        }
    }

    #[test]
    fn a_phone_lying_still_is_quiet_and_a_tilt_is_not() {
        let mut quiet = Quiet::for_sensor(Sensor::Accelerometer);
        assert!(quiet.admits(Vector3::new(0.0, 0.0, 9.80)), "the first one");
        for noise in [0.03, -0.04, 0.05, 0.0] {
            assert!(!quiet.admits(Vector3::new(noise, -noise, 9.80)));
        }
        assert!(quiet.admits(Vector3::new(0.9, 0.0, 9.75)));
    }

    #[test]
    fn a_slow_tilt_is_not_lost_to_the_noise_floor() {
        let mut quiet = Quiet::for_sensor(Sensor::Accelerometer);
        let delivered = (0..100_u8)
            .filter(|step| quiet.admits(Vector3::new(f32::from(*step) * 0.02, 0.0, 9.8)))
            .count();
        assert!(delivered > 10, "only {delivered} of a 2 m/s² drift");
    }

    #[test]
    fn a_frame_delivers_the_newest_reading_once_and_never_after_the_drop() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = Rc::clone(&seen);
        let id = register(Rc::new(move |r| log.borrow_mut().push(r.values.x)));
        post(id, reading(1.0));
        post(id, reading(2.0));
        pump();
        pump();
        assert_eq!(*seen.borrow(), vec![2.0]);

        post(id, reading(3.0));
        unregister(id);
        pump();
        assert_eq!(*seen.borrow(), vec![2.0]);
    }

    #[test]
    fn a_rotation_vector_reads_as_the_angle_it_was_made_from() {
        let half = 0.4_f32 / 2.0;
        let pitched = euler_from_rotation_vector(Vector3::new(half.sin(), 0.0, 0.0));
        assert!((pitched.x - 0.4).abs() < 1e-4 && pitched.y.abs() < 1e-4);
        let rolled = euler_from_rotation_vector(Vector3::new(0.0, half.sin(), 0.0));
        assert!((rolled.y - 0.4).abs() < 1e-4 && rolled.x.abs() < 1e-4);
    }
}
