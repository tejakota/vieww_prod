//! The iPhone's depth camera: ARKit's world tracking with LiDAR scene depth.
//!
//! An `ARSession` runs without any view of its own; the capture worker asks
//! for the newest frame, copies it out as a [`SensorFrame`] and lets it go at
//! once (ARKit stops delivering when a client holds more than a handful).
//! The conversion to the app's own frame is `device.rs`, tested on the host.
//!
//! Needs a LiDAR iPhone or iPad — [`available`] asks the device, not a list
//! of models — and `NSCameraUsageDescription` in the bundle
//! (`ios/Info.extra.plist`), without which iOS ends the app.

use std::arch::aarch64::float32x4_t;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use objc2::encode::{Encode, Encoding};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, msg_send_id};
use three_core::{DepthSource, RgbdFrame, Tracking};

use crate::device::{upright, SensorFrame};

#[link(name = "ARKit", kind = "framework")]
extern "C" {}

#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetPlaneCount(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *const u8;
    fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetBaseAddressOfPlane(buffer: *mut c_void, plane: usize) -> *const u8;
    fn CVPixelBufferGetBytesPerRowOfPlane(buffer: *mut c_void, plane: usize) -> usize;
    fn CVPixelBufferGetHeightOfPlane(buffer: *mut c_void, plane: usize) -> usize;
}

const READ_ONLY: u64 = 1;
/// `ARFrameSemanticSceneDepth`.
const SCENE_DEPTH: usize = 1 << 3;

/// `simd_float4x4` / `simd_float3x3`: columns in vector registers. Rust
/// passes a struct of vectors the way C does, so these cross `msg_send!`
/// unchanged.
#[repr(C)]
#[derive(Clone, Copy)]
struct Float4x4([float32x4_t; 4]);
#[repr(C)]
#[derive(Clone, Copy)]
struct Float3x3([float32x4_t; 3]);

// SAFETY: the layouts are the C ones. The runtime has no encoding for vector
// types and records them as an anonymous struct; only debug builds compare.
unsafe impl Encode for Float4x4 {
    const ENCODING: Encoding = Encoding::Struct("?", &[Encoding::Array(4, &Encoding::Unknown)]);
}
// SAFETY: as above.
unsafe impl Encode for Float3x3 {
    const ENCODING: Encoding = Encoding::Struct("?", &[Encoding::Array(3, &Encoding::Unknown)]);
}

fn lanes(v: float32x4_t) -> [f32; 4] {
    // SAFETY: both are sixteen plain bytes.
    unsafe { std::mem::transmute(v) }
}

fn xyz(v: float32x4_t) -> [f32; 3] {
    let [x, y, z, _] = lanes(v);
    [x, y, z]
}

/// Whether this device has world tracking with a depth sensor.
#[must_use]
pub fn available() -> bool {
    let Some(class) = AnyClass::get("ARWorldTrackingConfiguration") else {
        return false;
    };
    // SAFETY: both are class methods of `ARConfiguration`. The second exists
    // from iOS 13; asking for scene depth before iOS 14 answers no.
    unsafe {
        let tracks: Bool = msg_send![class, isSupported];
        if !tracks.as_bool() {
            return false;
        }
        let depth: Bool = msg_send![class, supportsFrameSemantics: SCENE_DEPTH];
        depth.as_bool()
    }
}

/// A running session.
pub struct ArCamera {
    session: Retained<AnyObject>,
    first: Option<f64>,
    last: f64,
}

impl ArCamera {
    /// Start tracking. iOS asks for the camera the first time.
    pub fn start() -> Result<Self, String> {
        let get = |name: &str| AnyClass::get(name).ok_or("ARKit is not on this device");
        let (config, session) = (get("ARWorldTrackingConfiguration")?, get("ARSession")?);
        // SAFETY: `+new` and property setters, per ARKit.h.
        // `Retained` owns each result.
        unsafe {
            let config: Option<Retained<AnyObject>> = msg_send_id![config, new];
            let config = config.ok_or("ARKit would not configure")?;
            let () = msg_send![&*config, setFrameSemantics: SCENE_DEPTH];
            let session: Option<Retained<AnyObject>> = msg_send_id![session, new];
            let session = session.ok_or("ARKit would not start")?;
            let () = msg_send![&*session, runWithConfiguration: &*config];
            Ok(Self {
                session,
                first: None,
                last: 0.0,
            })
        }
    }

    /// The next frame with depth, waiting up to `patience` for it.
    pub fn next_frame(&mut self, patience: Duration) -> Option<RgbdFrame> {
        let until = Instant::now() + patience;
        loop {
            if let Some(frame) = autoreleasepool(|_| self.newest()) {
                return Some(frame);
            }
            if Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn newest(&mut self) -> Option<RgbdFrame> {
        // SAFETY: property reads per ARKit.h, on objects the pool above keeps
        // alive until this returns; every pixel is copied out before then.
        unsafe {
            let frame: *mut AnyObject = msg_send![&*self.session, currentFrame];
            if frame.is_null() {
                return None;
            }
            let t: f64 = msg_send![frame, timestamp];
            if t <= self.last {
                return None;
            }
            let depth: *mut AnyObject = msg_send![frame, sceneDepth];
            if depth.is_null() {
                return None;
            }
            let camera: *mut AnyObject = msg_send![frame, camera];
            let image: *mut c_void = msg_send![frame, capturedImage];
            let map: *mut c_void = msg_send![depth, depthMap];
            let sure: *mut c_void = msg_send![depth, confidenceMap];
            if camera.is_null() || image.is_null() || map.is_null() {
                return None;
            }
            self.last = t;
            let first = *self.first.get_or_insert(t);

            let state: isize = msg_send![camera, trackingState];
            let transform: Float4x4 = msg_send![camera, transform];
            let k: Float3x3 = msg_send![camera, intrinsics];
            let (kx, ky, kc) = (lanes(k.0[0]), lanes(k.0[1]), lanes(k.0[2]));

            let image = Locked::new(image)?;
            let map = Locked::new(map)?;
            let sure = if sure.is_null() {
                None
            } else {
                Locked::new(sure)
            };
            if CVPixelBufferGetPlaneCount(image.0) < 2 {
                return None;
            }
            let (luma, luma_stride) = image.plane(0)?;
            let (chroma, chroma_stride) = image.plane(1)?;
            let (dw, dh) = map.size();
            let depth = map.rows::<4, f32>(dw, dh, f32::from_ne_bytes)?;
            let confidence = sure
                .filter(|s| s.size() == (dw, dh))
                .and_then(|s| s.rows::<1, u8>(dw, dh, |[b]| b))
                .unwrap_or_default();
            let (width, height) = image.size();

            Some(upright(&SensorFrame {
                t: t - first,
                width,
                height,
                luma,
                luma_stride,
                chroma,
                chroma_stride,
                k: [kx[0], ky[1], kc[0], kc[1]],
                depth: &depth,
                confidence: &confidence,
                depth_size: (dw, dh),
                axes: [
                    xyz(transform.0[0]),
                    xyz(transform.0[1]),
                    xyz(transform.0[2]),
                ],
                position: xyz(transform.0[3]),
                tracking: match state {
                    2 => Tracking::Normal,
                    1 => Tracking::Limited,
                    _ => Tracking::NotAvailable,
                },
                source: DepthSource::Lidar,
            }))
        }
    }
}

impl Drop for ArCamera {
    fn drop(&mut self) {
        // SAFETY: `pause` takes nothing and may be sent from any thread.
        unsafe {
            let () = msg_send![&*self.session, pause];
        }
    }
}

/// A pixel buffer locked for reading, unlocked on drop.
struct Locked(*mut c_void);

impl Locked {
    unsafe fn new(buffer: *mut c_void) -> Option<Self> {
        (CVPixelBufferLockBaseAddress(buffer, READ_ONLY) == 0).then_some(Self(buffer))
    }

    fn size(&self) -> (usize, usize) {
        // SAFETY: the buffer outlives the lock.
        unsafe {
            (
                CVPixelBufferGetWidth(self.0),
                CVPixelBufferGetHeight(self.0),
            )
        }
    }

    fn plane(&self, i: usize) -> Option<(&[u8], usize)> {
        // SAFETY: locked, and the length is the plane's own stride × rows.
        unsafe {
            let base = CVPixelBufferGetBaseAddressOfPlane(self.0, i);
            let stride = CVPixelBufferGetBytesPerRowOfPlane(self.0, i);
            let rows = CVPixelBufferGetHeightOfPlane(self.0, i);
            (!base.is_null()).then(|| (std::slice::from_raw_parts(base, stride * rows), stride))
        }
    }

    /// A one-plane buffer of `N`-byte values, copied out without its padding.
    fn rows<const N: usize, T>(
        &self,
        w: usize,
        h: usize,
        read: impl Fn([u8; N]) -> T,
    ) -> Option<Vec<T>> {
        // SAFETY: locked, and the length is the buffer's own stride × rows.
        let (bytes, stride) = unsafe {
            let base = CVPixelBufferGetBaseAddress(self.0);
            let stride = CVPixelBufferGetBytesPerRow(self.0);
            if base.is_null() || stride < w * N {
                return None;
            }
            (std::slice::from_raw_parts(base, stride * h), stride)
        };
        let mut out = Vec::with_capacity(w * h);
        for row in bytes.chunks(stride) {
            out.extend(row[..w * N].as_chunks::<N>().0.iter().map(|b| read(*b)));
        }
        Some(out)
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // SAFETY: balances the lock taken in `new`.
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.0, READ_ONLY);
        }
    }
}
