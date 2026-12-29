//! The sample app's headless acceptance run: the real Hermes, Fabric and
//! wgpu path through the registered cube provider.
//!
//! `dev/acceptance-macos.sh` starts the packaged app with
//! `RNGPU_VIEWPORT_TEST=1 --screenshot ...`; `Registration::headless` calls
//! [`headless`] once every provider surface is ready. The run clicks the
//! sample's own controls through Fabric's hit regions (no synthetic OS input
//! and no injected state), reads the provider's diagnostics, and compares
//! the pixels the host composed. Any failed check panics, so the app exits
//! non-zero; the script wants the `ALL PASS` line.

use crate::cube;
use rngpu_shell::scene_provider::{Headless, HeadlessStage};
use std::time::{Duration, Instant};

/// The `Registration::headless` hook.
pub(crate) fn headless(stage: HeadlessStage, h: &mut Headless) {
    if stage == HeadlessStage::Ready && std::env::var("RNGPU_VIEWPORT_TEST").as_deref() == Ok("1") {
        run(h);
    }
}

/// The sample's one viewport, as the cube provider reports it.
struct Cube {
    size: [u32; 2],
    angle: f32,
    animated: bool,
    yaw: f32,
}
fn cubes(h: &Headless) -> Vec<Cube> {
    h.scene_diagnostics()
        .iter()
        .map(|d| Cube {
            size: [
                d["size"][0].as_u64().expect("cube width") as u32,
                d["size"][1].as_u64().expect("cube height") as u32,
            ],
            angle: d["angle"].as_f64().expect("cube angle") as f32,
            animated: d["animated"].as_bool().expect("cube animated"),
            yaw: d["yaw"].as_f64().expect("cube yaw") as f32,
        })
        .collect()
}
fn cube(h: &Headless) -> Cube {
    let mut all = cubes(h);
    assert_eq!(all.len(), 1, "exactly one cube viewport expected");
    all.remove(0)
}

/// Frames until `predicate` holds, within three seconds.
fn wait(h: &mut Headless, what: &str, predicate: impl Fn(&Headless) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        h.host_frame();
        if predicate(h) {
            return;
        }
        assert!(Instant::now() < deadline, "viewport test timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Reads back the last painted frame as RGBA bytes (also left beside the
/// screenshot as `<out>.viewport-<label>.png`).
fn capture(h: &Headless, label: &str) -> Vec<u8> {
    let path = format!("{}.viewport-{label}.png", h.out_path());
    h.capture_png(&path);
    let bytes = std::fs::read(&path).expect("read acceptance image");
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .expect("decode acceptance PNG");
    let mut pixels = vec![0; reader.output_buffer_size().expect("PNG output size")];
    let info = reader
        .next_frame(&mut pixels)
        .expect("decode acceptance pixels");
    pixels.truncate(info.buffer_size());
    pixels
}

fn has_text(h: &Headless, label: &str) -> bool {
    h.texts().iter().any(|text| text == label)
}

fn run(h: &mut Headless) {
    assert_eq!(cube::SCENE, "cube");
    let (width, _) = h.size();
    let scale = h.scale();

    h.host_frame();
    let first = cube(h);
    assert!(first.animated, "start with the actual GPU demo, animated");
    let image = capture(h, "animated-before");
    std::thread::sleep(Duration::from_millis(60));
    h.host_frame();
    assert!(
        cube(h).angle > first.angle,
        "animation phase failed to advance"
    );
    assert_ne!(
        capture(h, "animated-after"),
        image,
        "real GPU output failed to animate"
    );
    println!("viewport-test animation: PASS");

    h.click("Pause");
    wait(h, "Pause prop", |h| !cube(h).animated);
    let phase = cube(h).angle;
    let paused = capture(h, "paused");
    std::thread::sleep(Duration::from_millis(60));
    h.host_frame();
    assert_eq!(cube(h).angle, phase, "paused phase changed");
    assert_eq!(
        capture(h, "paused-repeat"),
        paused,
        "paused rendered image changed"
    );
    println!("viewport-test Pause: PASS");

    let yaw = cube(h).yaw;
    h.click("Rotate");
    wait(h, "Rotate prop", |h| cube(h).yaw != yaw);
    assert_ne!(
        capture(h, "rotated"),
        paused,
        "Rotate didn't change actual image"
    );
    assert_eq!(cube(h).angle, phase, "Rotate incorrectly resumes animation");
    println!("viewport-test Rotate prop/image: PASS");

    let size = cube(h).size;
    h.click("Resize");
    wait(h, "Resize physical target", |h| cube(h).size != size);
    let resized = cube(h);
    let rects = h.gpu_viewport_rects();
    assert_eq!(rects.len(), 1, "one mounted viewport expected");
    assert_eq!(
        resized.size,
        [
            (rects[0][2] * scale).ceil() as u32,
            (rects[0][3] * scale).ceil() as u32
        ],
        "physical target doesn't follow Fabric layout/device scale"
    );
    assert_eq!(resized.angle, phase, "resize reset phase");
    let plain = capture(h, "resized");
    println!(
        "viewport-test Resize: PASS ({:?} -> {:?})",
        size, resized.size
    );

    // The sample rotates the viewport 8 degrees and scales it 1.1x about its
    // centre. Only pixels inside the box that covers both placements may
    // change between the two captures.
    h.click("Transform");
    wait(h, "Transform prop", |h| {
        h.gpu_viewport_rects().len() == 1 && capture(h, "transform-probe") != plain
    });
    let transformed = capture(h, "transformed");
    let [x, y, w, hh] = h.gpu_viewport_rects()[0];
    let (cx, cy) = (x + w / 2., y + hh / 2.);
    let (sin, cos) = 8f32.to_radians().sin_cos();
    let reach = (
        1.1 * (w * cos + hh * sin) / 2.,
        1.1 * (w * sin + hh * cos) / 2.,
    );
    let bounds = (
        cx - reach.0.max(w / 2.) - 1.,
        cx + reach.0.max(w / 2.) + 1.,
        cy - reach.1.max(hh / 2.) - 1.,
        cy + reach.1.max(hh / 2.) + 1.,
    );
    let mut changed = 0;
    for (index, (before, after)) in plain
        .chunks_exact(4)
        .zip(transformed.chunks_exact(4))
        .enumerate()
    {
        if before != after {
            changed += 1;
            let px = (index as u32 % width) as f32 / scale;
            let py = (index as u32 / width) as f32 / scale;
            assert!(
                px >= bounds.0 && px <= bounds.1 && py >= bounds.2 && py <= bounds.3,
                "transformed GPU output escaped the viewport's reach at ({px},{py})"
            );
        }
    }
    assert!(changed > 0, "no actual transformed GPU pixels changed");
    println!("viewport-test Transform/composed-image: PASS");

    h.click("Unmount");
    wait(h, "Unmount cleanup", |h| {
        cubes(h).is_empty() && h.gpu_viewport_rects().is_empty()
    });
    capture(h, "unmounted");
    println!("viewport-test Unmount/texture cleanup: PASS");

    h.click("Mount");
    wait(h, "Mount restores the target", |h| cubes(h).len() == 1);
    let remounted = cube(h);
    assert_eq!(remounted.angle, 0., "remount inherited disposed phase");
    assert!(!remounted.animated);
    capture(h, "remounted");
    h.click("Resume");
    wait(h, "Resume", |h| cube(h).animated);
    let phase = cube(h).angle;
    std::thread::sleep(Duration::from_millis(30));
    h.host_frame();
    assert!(cube(h).angle > phase, "remounted target failed to animate");
    println!("viewport-test Mount/Resume: PASS");

    if has_text(h, "Activity") {
        h.click("Activity");
        wait(h, "activity releases the viewport", |h| {
            has_text(h, "Pause feed") && cubes(h).is_empty()
        });
        h.click("Pause feed");
        wait(h, "feed paused", |h| has_text(h, "Resume feed"));
        capture(h, "activity");
        h.click("Resume feed");
        wait(h, "feed resumed", |h| has_text(h, "Pause feed"));
        h.click("GPU viewport");
        wait(h, "return to the animating viewport", |h| {
            cubes(h).len() == 1
        });
        println!("viewport-test Activity navigation/feed controls: PASS");
    }
    println!(
        "viewport-test ALL PASS: real Fabric events, commits, wgpu frames, composition and resource lifecycle"
    );
}
