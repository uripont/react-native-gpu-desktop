//! The sample app's desktop binary: the stock shell with a native module and
//! a scene provider registered. It is the reference for the embedding pattern
//! in docs/embedding.md: register them, then call `run()`.
//!
//! The provider draws a spinning cube into every `<GPUViewport scene="cube">`
//! of the sample app (src/showcase/ViewportDemo.tsx). `primes.rs` is the
//! native module. `acceptance.rs` is the
//! app's headless acceptance run, started by `dev/acceptance-macos.sh`.

// As the stock shell: no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod acceptance;
mod cube;
mod primes;

use rngpu_shell::native_module;
use rngpu_shell::scene_provider::{self as scenes, wgpu};

fn main() {
    native_module::register("Primes", primes::module);
    scenes::register(scenes::Registration {
        device_requirements: |adapter| scenes::DeviceRequirements {
            features: wgpu::Features::empty(),
            limits: adapter.limits(),
        },
        create: || Box::new(cube::CubeScenes::default()),
        headless: Some(acceptance::headless),
    });
    rngpu_shell::run();
}
