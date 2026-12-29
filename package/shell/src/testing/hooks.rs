//! Env-var test hooks of the headless runner, run after the optional click
//! and before the final capture:
//!
//! - `RNGPU_TYPE`: type text into the focused input (newline = Enter,
//!   tab and escape as themselves), exercising key -> onChange -> JS state -> prop update headless.
//! - `RNGPU_WHEEL="x,y,dy"`: scroll the ScrollView under a point.
//!
//! An application's own acceptance runs go through
//! `scene_provider::Registration::headless`, not an env var here.

use std::time::{Duration, Instant};

use crate::app::{host_frame, paint_frame, Shared};
use crate::input::{handle_key_input, handle_wheel, KeyInput};

/// Runs whichever hooks the environment asks for, in the order above.
pub(crate) fn run(shared: &mut Shared, view: &wgpu::TextureView, w: u32, h: u32, scale: f32) {
    // Test hook: type RNGPU_TYPE into the focused input (newline =
    // Enter), exercising the full key -> onChange -> JS state -> prop
    // mutation round trip headless.
    if let Ok(typed) = std::env::var("RNGPU_TYPE") {
        for c in typed.chars() {
            let input = match c {
                '\n' => KeyInput::named("Enter"),
                '\t' => KeyInput::named("Tab"),
                '\u{8}' => KeyInput::named("Backspace"),
                '\u{1b}' => KeyInput::named("Escape"),
                c => KeyInput::named(c.encode_utf8(&mut [0; 4])),
            };
            let hits = paint_frame(shared, view, w, h, scale);
            if let Some(input) = input {
                handle_key_input(&shared.fabric, &shared.rt, &hits, &input);
            }
            shared.rt.pump();
            host_frame(&shared.fabric, &shared.rt);
        }
        let deadline = Instant::now() + Duration::from_millis(300);
        while Instant::now() < deadline {
            shared.rt.pump();
            host_frame(&shared.fabric, &shared.rt);
            std::thread::sleep(Duration::from_millis(1));
        }
        paint_frame(shared, view, w, h, scale);
    }

    // Test hook: scroll the ScrollView under a point by a delta
    // (RNGPU_WHEEL="x,y,dy"), exercising offset, clipping, and the
    // onScroll dispatch headless.
    if let Ok(spec) = std::env::var("RNGPU_WHEEL") {
        let parts: Vec<f32> = spec
            .split(',')
            .filter_map(|p| p.trim().parse().ok())
            .collect();
        if let [wx, wy, dy] = parts[..] {
            let hits2 = paint_frame(shared, view, w, h, scale);
            if handle_wheel(
                &shared.fabric,
                &shared.rt,
                &hits2,
                (wx, wy),
                (0.0, dy),
                false,
            ) {
                log::info!("scrolled at ({wx},{wy}) by {dy}");
            } else {
                log::warn!("no scrollable at ({wx},{wy})");
            }
            let deadline = Instant::now() + Duration::from_millis(200);
            while Instant::now() < deadline {
                shared.rt.pump();
                std::thread::sleep(Duration::from_millis(1));
            }
            paint_frame(shared, view, w, h, scale);
        }
    }
}
