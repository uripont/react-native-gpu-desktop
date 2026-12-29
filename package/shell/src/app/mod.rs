//! App runners: the winit window and the headless screenshot, both
//! painting the retained Fabric tree (Yoga frames from the C++ core).
//!
//! Submodules: `boot` (runtime and surface startup), `frame` (the shared
//! per-frame paint path), `window` (winit app, Fifo-paced presentation) and
//! `screenshot` (headless PNG).

mod boot;
mod frame;
mod screenshot;
mod window;
mod window_state;

pub use screenshot::screenshot;
pub use window::run;
pub(crate) use window_state::WindowState;

pub(crate) use boot::{boot, fatal, wait_mount, Shared, SIZE};
pub(crate) use frame::{deliver_host_events, host_frame, paint_frame, wants_frames};
