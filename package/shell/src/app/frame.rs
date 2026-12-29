//! The per-frame path both runners share: step host animations before JS's
//! frame callbacks, then paint the retained tree (flatten, text prepare,
//! wgpu draw) and report hit rects.

use std::cell::RefCell;
use std::time::Instant;

use crate::fabric::{FabricHost, FabricState, HostEvent};
use crate::hermes::JsRuntime;
use crate::input::set_focus;
use crate::paint::painter::{FrameJob, Painter};

use super::Shared;

/// Any host-driven animation (native Animated drivers, spinners,
/// smooth scrolls and scrollbar fades) wants display-rate frames;
/// runners poll this to keep the loop turning.
pub(crate) fn wants_frames(fabric: &FabricHost) -> bool {
    fabric.animations_active() || {
        let st = fabric.state.borrow();
        st.spinners_animating()
            || st.scroll_animating()
            || st.flat.as_ref().is_some_and(|flat| {
                flat.paint
                    .gpu_viewports
                    .iter()
                    .any(|v| !v.scene.is_empty() && v.rect[2] > 0.0 && v.rect[3] > 0.0)
            })
    }
}

/// Deliver what callbacks from the C++ core queued: focus moves JS asked
/// for, and the onScroll of a jump.
pub(crate) fn deliver_host_events(fabric: &FabricHost, rt: &JsRuntime) {
    let events = std::mem::take(&mut fabric.state.borrow_mut().host_events);
    for event in events {
        match event {
            HostEvent::Focus(tag) => {
                if fabric.state.borrow().nodes.contains_key(&tag) {
                    set_focus(fabric, rt, Some(tag));
                }
            }
            HostEvent::Blur(tag) => {
                if fabric.state.borrow().focused() == Some(tag) {
                    set_focus(fabric, rt, None);
                }
            }
            HostEvent::Scrolled(event) => {
                fabric.dispatch_scroll(&event);
                rt.finish_turn();
            }
        }
    }
}

/// Per display frame, before JS's rAF callbacks: step native
/// animations, spinner phases, and smooth scrolls (dispatching
/// onScroll for each ScrollView that moved).
pub(crate) fn host_frame(fabric: &FabricHost, rt: &JsRuntime) {
    if fabric.animations_active() {
        fabric.animation_frame();
    }
    let events = {
        let mut st = fabric.state.borrow_mut();
        st.tick_spinners();
        st.step_scrolls()
    };
    for event in &events {
        fabric.dispatch_scroll(event);
    }
    rt.finish_turn();
    deliver_host_events(fabric, rt);
}

pub(crate) fn paint_frame(
    shared: &mut Shared,
    dst: &wgpu::TextureView,
    width_px: u32,
    height_px: u32,
    scale: f32,
) -> Vec<crate::scene::HitRect> {
    let result = paint_fabric_state(
        &shared.fabric.state,
        &mut shared.painter,
        &shared.device,
        &shared.queue,
        dst,
        width_px,
        height_px,
        scale,
    );
    if crate::viewport::scene_provider::registered() {
        for event in shared.painter.take_scene_events() {
            shared.rt.emit("RNGPUSceneMessage", &event);
        }
    }
    let image_events = {
        let state = shared.fabric.state.borrow();
        shared
            .painter
            .image_pipeline
            .take_events(|tag| state.nodes.contains_key(&tag))
    };
    if !image_events.is_empty() {
        for event in image_events {
            shared.fabric.dispatch_component_event(
                event.tag,
                event.kind,
                &event.payload.to_string(),
            );
        }
        shared.rt.finish_turn();
    }
    result
}

/// Paint the retained Fabric tree behind a FabricHost.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_fabric_state(
    state_cell: &RefCell<FabricState>,
    painter: &mut Painter,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    dst: &wgpu::TextureView,
    width_px: u32,
    height_px: u32,
    scale: f32,
) -> Vec<crate::scene::HitRect> {
    painter.set_clear(state_cell.borrow().root_bg());
    let prepare_start = Instant::now();
    let (mut texts, text_tags, texts_unchanged) = state_cell.borrow_mut().prepare_frame();
    let prepared = Instant::now();
    {
        let state = state_cell.borrow();
        let flat = state
            .flat
            .as_ref()
            .expect("invariant: prepare_frame always leaves a flat cache");
        painter.render_gpu_viewports(device, &flat.paint.gpu_viewports, scale);
        painter.image_pipeline.receive(device, queue);
        painter.paint(
            device,
            queue,
            FrameJob {
                dst,
                paint: &flat.paint,
                texts: &mut texts,
                width_px,
                height_px,
                scale,
                texts_unchanged,
                timing: std::env::var_os("RNGPU_PROFILE")
                    .is_some()
                    .then_some((prepare_start, prepared)),
            },
        );
    }
    let mut state = state_cell.borrow_mut();
    state.restore_texts(texts, &text_tags);
    state.dirty = false;
    state
        .flat
        .as_ref()
        .map(|f| f.paint.hits.clone())
        .unwrap_or_default()
}
