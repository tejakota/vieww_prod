//! `three-app` — the 3 app: a social feed where every post is a real 3D
//! model you can walk all the way round.
//!
//! Screens ([`screens`]): the feed (each post spins on its own; drag
//! sideways to turn it, double-tap to like), the full-screen viewer
//! (Blender-style orbit, pinch zoom, two-finger pan, double-tap home, the
//! front "moment" playing when seen from the front), comments, explore and
//! search, profiles, activity, and the create flow — the guided capture,
//! building the model, caption and share.
//!
//! State lives in [`state::Ui`]; the capture runs on a worker thread
//! ([`capture`]). `three-app <store> --snapshot <dir>` renders every screen
//! to PNG with no window.

pub mod capture;
pub mod kit;
pub mod screens;
pub mod shell;
pub mod state;
