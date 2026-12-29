//! Headless runner (`--screenshot`): render one frame to a texture,
//! take the command line's steps through the real hit-test path, save the
//! PNG. Builds the wgpu device and `Painter` itself; the env-var test hooks
//! it honours live in `testing::hooks`.

use std::time::{Duration, Instant};

use crate::paint::painter::Painter;
use crate::viewport::scene_provider::HeadlessStage;

use super::{boot, deliver_host_events, host_frame, paint_frame, wait_mount, Shared};
use crate::cli::{Args, Step};
use crate::input::{self, hit_at, set_focus};
use crate::scene::HitRect;
use crate::testing::Headless;

pub fn screenshot(bundle: &'static [u8], out_path: &str, args: &Args) {
    let Args {
        size, scale, steps, ..
    } = args;
    let scale = *scale;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (adapter, device, queue) = pollster::block_on(crate::paint::gpu::open(
        &instance,
        wgpu::PowerPreference::LowPower,
        None,
    ))
    .unwrap_or_else(|e| super::fatal(format!("no GPU device: {e}")));
    let format = crate::paint::gpu::TARGET_FORMAT;
    let (w, h) = (
        (size.0 as f32 * scale) as u32,
        (size.1 as f32 * scale) as u32,
    );
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("screenshot target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let mut painter = Painter::new(&device, format);
    // Without a wait, a picture must not depend on how long it took.
    if !steps.iter().any(|step| matches!(step, Step::Wait(_))) {
        painter.image_pipeline.hold_first_frames();
    }
    painter.install_scene_device(
        device.clone(),
        queue.clone(),
        adapter.clone(),
        instance.clone(),
    );
    let (rt, fabric) = boot(
        bundle,
        painter.font_system.clone(),
        size.0 as f64,
        size.1 as f64,
        scale as f64,
        |modules| {
            if let Some(dir) = crate::assets::data_dir_override() {
                modules.keep_data_in(dir);
            }
            *modules.system.initial_url.borrow_mut() = args.url.clone();
        },
    )
    .unwrap_or_else(|e| super::fatal(format!("screenshot: {e}")));
    wait_mount(&rt, &fabric).unwrap_or_else(|e| super::fatal(format!("screenshot: {e}")));

    let mut shared = Shared {
        rt,
        fabric,
        painter,
        device,
        queue,
    };
    deliver_host_events(&shared.fabric, &shared.rt);
    let mut hits = paint_frame(&mut shared, &view, w, h, scale);
    // Remote images arrive when they do: wait, so that the capture has them.
    let deadline = Instant::now() + Duration::from_secs(20);
    while shared.painter.image_pipeline.loading() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        hits = frame(&mut shared, &view, w, h, scale);
    }
    // Wait for the real mounted scene surfaces before a headless capture.
    if crate::viewport::scene_provider::registered() {
        let deadline = Instant::now() + Duration::from_secs(150);
        loop {
            let scenes = shared.painter.diagnostic_scenes();
            if scenes.is_empty() || scenes.iter().all(|scene| scene["ready"] == true) {
                break;
            }
            if Instant::now() >= deadline {
                super::fatal(format!("scene provider readiness timeout: {scenes:?}"));
            }
            frame(&mut shared, &view, w, h, scale);
            std::thread::sleep(Duration::from_millis(5));
        }
        for _ in 0..20 {
            if shared.painter.diagnostic_scenes().is_empty() {
                break;
            }
            frame(&mut shared, &view, w, h, scale);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    crate::viewport::scene_provider::run_headless(
        HeadlessStage::Ready,
        &mut Headless {
            shared: &mut shared,
            view: &view,
            texture: &texture,
            width: w,
            height: h,
            scale,
            out_path,
        },
    );

    for step in steps {
        take(step, &mut shared, &mut hits, |shared| {
            frame(shared, &view, w, h, scale)
        });
    }

    crate::testing::hooks::run(&mut shared, &view, w, h, scale);
    crate::viewport::scene_provider::run_headless(
        HeadlessStage::BeforeCapture,
        &mut Headless {
            shared: &mut shared,
            view: &view,
            texture: &texture,
            width: w,
            height: h,
            scale,
            out_path,
        },
    );
    crate::paint::capture::save_png(&shared.device, &shared.queue, &texture, w, h, out_path)
        .unwrap_or_else(|e| super::fatal(e));
}

/// What a window does for one frame.
fn frame(
    shared: &mut Shared,
    view: &wgpu::TextureView,
    width: u32,
    height: u32,
    scale: f32,
) -> Vec<HitRect> {
    shared.rt.pump();
    host_frame(&shared.fabric, &shared.rt);
    shared.rt.frame();
    paint_frame(shared, view, width, height, scale)
}

/// Takes the app through one step.
fn take(
    step: &Step,
    shared: &mut Shared,
    hits: &mut Vec<HitRect>,
    mut frame: impl FnMut(&mut Shared) -> Vec<HitRect>,
) {
    let mut run_for = |shared: &mut Shared, hits: &mut Vec<HitRect>, ms| {
        let deadline = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < deadline {
            *hits = frame(shared);
            std::thread::sleep(Duration::from_millis(8));
        }
    };
    let (from, to, held) = match *step {
        Step::Wait(ms) => return run_for(shared, hits, ms),
        Step::Hover(at) => {
            let under = hit_at(hits, at[0], at[1]).map(|hit| hit.id as i32);
            input::pointer_moved(&shared.fabric, &shared.rt, hits, under, None, at);
            settle(shared);
            *hits = frame(shared);
            return;
        }
        Step::Key(ref name) => {
            let (fabric, rt) = (&shared.fabric, &shared.rt);
            if let Some(mut key) = input::KeyInput::named(name) {
                input::handle_key_input(fabric, rt, hits, &key);
                key.down = false;
                input::handle_key_input(fabric, rt, hits, &key);
            }
            settle(shared);
            *hits = frame(shared);
            return;
        }
        Step::Click(at) => (at, at, 0),
        Step::Hold(at, ms) => (at, at, ms),
        Step::Drag(from, to) => (from, to, 0),
    };
    let Some(hit) = hit_at(hits, from[0], from[1]) else {
        log::warn!("{step:?} hit no node");
        return;
    };
    let tag = hit.id as i32;
    log::info!("{step:?} on tag {tag}");
    if hit.input {
        set_focus(&shared.fabric, &shared.rt, Some(tag));
    }
    let selecting = {
        let mut fabric = shared.fabric.state.borrow_mut();
        fabric.press_text(Some(tag), from, 1, false)
    };
    let mut press = input::Press::start(&shared.fabric, &shared.rt, hits, tag, from);
    run_for(shared, hits, held);
    if to != from {
        for i in 1..=10 {
            let part = i as f32 / 10.0;
            let at = [0, 1].map(|axis| from[axis] + (to[axis] - from[axis]) * part);
            let under = hit_at(hits, at[0], at[1]).map(|hit| hit.id as i32);
            if let Some(drag) = selecting {
                shared.fabric.state.borrow_mut().drag_text(drag, at);
            }
            input::pointer_moved(
                &shared.fabric,
                &shared.rt,
                hits,
                under,
                Some(&mut press),
                at,
            );
            *hits = frame(shared);
        }
    }
    let under = hit_at(hits, to[0], to[1]).map(|hit| hit.id as i32);
    press.release(&shared.fabric, &shared.rt, hits, under, to);
    settle(shared);
    *hits = frame(shared);
}

/// Waits a moment for what an event changes on screen.
fn settle(shared: &Shared) {
    let deadline = Instant::now() + Duration::from_millis(500);
    while !shared.fabric.state.borrow().dirty && Instant::now() < deadline {
        shared.rt.pump();
        std::thread::sleep(Duration::from_millis(1));
    }
}
