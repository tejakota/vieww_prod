//! An application run inside another one.
//!
//! An app normally owns its process: it builds an [`App`](crate::App), hands
//! it hooks, and runs. A *bundle* — one install holding several apps, so a
//! device farm can test them all in one go — owns the `App` itself and has
//! each application open on the driver it already has. This is the small
//! contract between the two: the application gets a [`hosted::Host`], mounts itself,
//! and gives back a `Hosted` (in `vieww-render`) the bundle forwards its hooks to.
//!
//! Dropping the `Hosted` closes the application. Whatever it owns that would
//! outlive its tree — a sensor, a pacing thread — must stop there.

use std::path::PathBuf;
use std::sync::Arc;

use vieww_render::foundation::task::FrameWaker;

pub use vieww_render::hosted::Hosted;

/// What the host gives an application it opens.
#[derive(Clone)]
pub struct Host {
    /// Asks the shared event loop for a frame, from any thread.
    pub waker: Arc<dyn FrameWaker>,
    /// A private folder for this application alone.
    pub dir: PathBuf,
    /// Nobody is there: a device farm is playing its scenario. An application
    /// that opens on a sign-in opens on what is behind it instead, where it
    /// has a way to be used without an account.
    pub unattended: bool,
    /// The activity everything runs in.
    #[cfg(target_os = "android")]
    pub android: crate::AndroidApp,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}
