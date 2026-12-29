//! Test and acceptance support that ships in the binary: the headless
//! driver embedders script against, the opt-in window probe, and the
//! env-var hooks the screenshot runner honours.
//! Nothing here runs unless a test flag, env var or `--screenshot` asks.

pub(crate) mod click;
pub(crate) mod headless;
pub(crate) mod hooks;
pub(crate) mod window_probe;

pub use headless::Headless;
