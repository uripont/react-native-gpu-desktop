//! Desktop shell: runs the bundled React Native app on Hermes with React
//! Native's Fabric C++ core and paints the mutation stream with wgpu
//! (cosmic-text + rounded-quad SDF pipeline).
//!
//! Usage:
//!   shell [app-fabric.hbc]                          open a window (the
//!                                                   packaged app's
//!                                                   Resources/app-fabric.hbc
//!                                                   when no path is given)
//!   shell [app-fabric.hbc] --screenshot out.png \
//!         [--size 1024x720] [--scale 2] \
//!         [--click x,y]                             render headless to PNG
//!
//! Diagnostics go through the `log` crate to stderr, showing warnings and
//! errors by default; set `RUST_LOG` (for example `RUST_LOG=rngpu_shell=debug`)
//! to see more.
//!
//! This file holds startup and mode dispatch; `cli` parses the arguments
//! and the modes live in `app` (window and screenshot runners).
//!
//! The code is grouped by pipeline stage, in the order a frame flows:
//!
//! - `hermes`: the JS engine (Hermes through its C ABI shim) and the host
//!   seam it calls back into (timers, print, frames).
//! - `native`: the native modules JavaScript calls, the host's own and an
//!   application's.
//! - `fabric`: the C++ Fabric core's FFI boundary, mutation decoding and
//!   the retained shadow-tree mirror.
//! - `scene`: the retained tree flattened into a paint list (quads, text,
//!   images, hit rects) plus the host-drawn widgets.
//! - `text`: shaped-text cache, measurement and font loading
//!   (cosmic-text underneath).
//! - `paint`: the wgpu side (device, quad and image pipelines, glyph
//!   drawing, PNG capture).
//! - `input`: winit events turned into pointer, key, focus, scroll and
//!   text-edit actions on the retained tree.
//! - `a11y`: the retained tree mapped to an AccessKit tree.
//! - `viewport`: GPU viewports and the scene-provider embedding seam.
//! - `webview`: the system-browser provider overlaid on the window.
//! - `app`: boot, frame loop, the window runner and the screenshot runner.
//! - `platform`: what differs between macOS, Windows and Linux.
//! - `testing`: headless driver, probes and the env-var test hooks.
//! - `dev`: the development loop, with the `dev` feature only (tools/start.mjs).

#![deny(clippy::undocumented_unsafe_blocks, clippy::missing_safety_doc)]

// The binary (main.rs) calls run(); an embedding application's binary
// registers its scene provider first (see viewport/scene_provider.rs) and then
// calls run().

mod a11y;
mod app;
mod assets;
mod cli;
#[cfg(feature = "dev")]
mod dev;
mod fabric;
mod file_url;
mod hermes;
mod input;
mod native;
mod paint;
mod platform;
mod scene;
mod testing;
mod text;
mod viewport;
mod webview;

// The two seams embedders use: `rngpu_shell::native_module` and
// `rngpu_shell::scene_provider`.
/// Native modules written in Rust.
pub mod native_module {
    pub use crate::native::{register, CallResult, Host, Module, Promise};
    /// The JSON values modules exchange with JavaScript.
    pub use serde_json;
}
pub use viewport::scene_provider;

use std::path::PathBuf;

/// Starts logging to stderr. Without `RUST_LOG`, this crate shows
/// warnings and errors. An embedder that installed its own logger first
/// keeps it.
fn init_logging() {
    let env = env_logger::Env::default().default_filter_or("rngpu_shell=warn");
    // Err only when a logger is already installed.
    let _ = env_logger::Builder::from_env(env).try_init();
}

/// Reads the bundle: the explicit path, else Resources/app-fabric.hbc next
/// to the executable. Returns the path used and its bytes, which are mapped
/// for the life of the process: only the pages Hermes reads are loaded, and
/// the system can drop them again.
fn load_bundle(input_path: Option<&str>) -> Result<(PathBuf, &'static [u8]), String> {
    let path = match input_path {
        Some(p) => PathBuf::from(p),
        None => {
            let default = assets::resources_dir().map(|dir| dir.join("app-fabric.hbc"));
            match default {
                Some(p) if p.exists() => p,
                Some(p) => {
                    return Err(format!(
                        "no bundle given and {} does not exist; pass the path of an \
                         app-fabric.hbc",
                        p.display()
                    ))
                }
                None => {
                    return Err(
                        "no bundle given and the executable's location is unknown; pass the \
                         path of an app-fabric.hbc"
                            .into(),
                    )
                }
            }
        }
    };
    let map = std::fs::File::open(&path)
        // SAFETY: as with the executable itself, nothing changes a package's
        // files in place while it runs; the packager replaces whole files.
        .and_then(|file| unsafe { memmap2::Mmap::map(&file) })
        .map_err(|e| format!("cannot read bundle {}: {e}", path.display()))?;
    Ok((path, Box::leak(Box::new(map))))
}

/// The shell's whole program: argument parsing and mode dispatch.
pub fn run() {
    platform::prepare_process();
    init_logging();
    let args = match cli::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            // The command line is this program's interface, so its
            // errors go to stderr unconditionally, whatever RUST_LOG says.
            eprintln!("shell: {e}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    if args.help {
        println!("{}", cli::USAGE);
        return;
    }

    let (path, bundle) = load_bundle(args.input_path.as_deref()).unwrap_or_else(|e| app::fatal(e));
    // Relative image URIs resolve next to the bundle.
    if let Some(dir) = path
        .canonicalize()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        assets::set_base_dir(dir);
    }
    log::info!("engine: hermes + fabric, bundle {}", path.display());
    if let Some(out) = &args.screenshot {
        app::screenshot(bundle, out, &args);
    } else {
        let handed_over = args.url.as_deref().is_some_and(platform::hand_over_link);
        if !handed_over {
            app::run(bundle, args.url);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_bundle_reports_the_path_it_could_not_read() {
        let missing = std::env::temp_dir().join("rngpu-no-such-bundle.hbc");
        let e = load_bundle(Some(missing.to_str().unwrap())).unwrap_err();
        assert!(e.contains("rngpu-no-such-bundle.hbc"), "{e}");
    }

    #[test]
    fn load_bundle_reads_an_existing_file() {
        let path = std::env::temp_dir().join(format!("rngpu-lib-test-{}.hbc", std::process::id()));
        std::fs::write(&path, [1u8, 2, 3]).unwrap();
        let (used, bytes) = load_bundle(Some(path.to_str().unwrap())).unwrap();
        assert_eq!(used, path);
        assert_eq!(bytes, [1, 2, 3]);
        // Windows keeps a mapped file, so this may fail there.
        let _ = std::fs::remove_file(&path);
    }
}
