//! The C++ boundary: the `rngpu_fabric_*` calls into the Fabric core
//! (package/fabric), the callbacks it makes back (mutations, animated
//! props, component commands, image sizes, the text-measurement callback
//! answered with cosmic-text), and the FabricHost handle that owns the
//! embed's lifecycle. Mutation layout and decoding live in `wire`.
//!
//! Threading: JS, Fabric, layout and the callbacks below all run on the
//! main thread, synchronously inside the `rngpu_fabric_*` call that
//! triggered them. `FabricHost` holds a raw pointer and an `Rc`, so it
//! is neither `Send` nor `Sync`. The callbacks borrow `FabricState`
//! mutably, so no caller may hold a `state` borrow across a call into
//! the host (a double borrow would panic, which aborts at this boundary).

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void};
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

use super::wire::{bytes_at, string_at, RnGpuMutation, RnGpuText};
use super::{FabricState, PointerKind, TextEvent, TouchPhase, WebViewCommand};
use crate::input::ScrollEvent;
use crate::text::{measure_block, measure_lines, place_attachments, TextBlock};
use cosmic_text::FontSystem;

#[repr(C)]
struct RnGpuFabricCallbacks {
    ctx: *mut c_void,
    begin_transaction: extern "C" fn(*mut c_void),
    mutation: extern "C" fn(*mut c_void, *const RnGpuMutation),
    end_transaction: extern "C" fn(*mut c_void),
    component_command:
        extern "C" fn(*mut c_void, c_int, *const c_char, usize, *const c_char, usize),
    animated_update: extern "C" fn(*mut c_void, c_int, *const c_char, usize),
    image_size: extern "C" fn(*mut c_void, *const c_char, usize, *mut i32, *mut i32) -> c_int,
}

/// Where a view inside a text goes (rngpu_text_measure.h).
#[repr(C)]
struct RnGpuAttachmentPlace {
    x: f32,
    y: f32,
    visible: c_int,
}

/// A line of laid-out text (rngpu_text_measure.h).
#[repr(C)]
struct RnGpuTextLine {
    utf8: *const c_char,
    len: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    baseline: f32,
    cap_height: f32,
    x_height: f32,
}

/// The callbacks the C++ TextLayoutManager calls from inside Yoga layout.
type MeasureFn = extern "C" fn(
    *mut c_void,
    *const RnGpuText,
    f32,
    f32,
    *mut f32,
    *mut f32,
    *mut RnGpuAttachmentPlace,
);
type LineFn = extern "C" fn(*mut c_void, *const RnGpuTextLine);
type MeasureLinesFn = extern "C" fn(*mut c_void, *const RnGpuText, f32, f32, LineFn, *mut c_void);

extern "C" {
    fn rngpu_fabric_start(
        jsi_runtime: *mut c_void,
        cbs: *const RnGpuFabricCallbacks,
    ) -> *mut c_void;
    fn rngpu_fabric_start_surface(handle: *mut c_void, width: f64, height: f64, scale: f64);
    fn rngpu_fabric_constrain(handle: *mut c_void, width: f64, height: f64, scale: f64);
    fn rngpu_fabric_dispatch_touch(
        handle: *mut c_void,
        tag: c_int,
        phase: c_int,
        x: f64,
        y: f64,
        local_x: f64,
        local_y: f64,
    );
    fn rngpu_fabric_dispatch_pointer(
        handle: *mut c_void,
        tag: c_int,
        kind: c_int,
        pressed: c_int,
        x: f64,
        y: f64,
        local_x: f64,
        local_y: f64,
    );
    fn rngpu_fabric_animations_active(handle: *mut c_void) -> c_int;
    fn rngpu_fabric_finish_turn(handle: *mut c_void);
    fn rngpu_fabric_on_frame(handle: *mut c_void);
    fn rngpu_fabric_dispatch_text(
        handle: *mut c_void,
        tag: c_int,
        kind: c_int,
        utf8: *const c_char,
        len: usize,
    );
    fn rngpu_fabric_dispatch_scroll(
        handle: *mut c_void,
        tag: c_int,
        settled: c_int,
        offset_x: f64,
        offset_y: f64,
        content_w: f64,
        content_h: f64,
        container_w: f64,
        container_h: f64,
    );
    fn rngpu_fabric_dispatch_component_event(
        handle: *mut c_void,
        tag: c_int,
        type_: *const c_char,
        type_len: usize,
        payload_json: *const c_char,
        payload_len: usize,
    );
    fn rngpu_fabric_dispatch_key(
        handle: *mut c_void,
        tag: c_int,
        down: c_int,
        event_json: *const c_char,
        event_len: usize,
    ) -> c_int;
    fn rngpu_fabric_stop(handle: *mut c_void);
    /// Registers (or, with `None`, clears) the process-wide measurement
    /// callbacks and their context.
    fn rngpu_set_text_measure(
        text: Option<MeasureFn>,
        lines: Option<MeasureLinesFn>,
        ctx: *mut c_void,
    );
}

// ---------- Callbacks ----------

/// The `FabricState` behind a callback's `ctx`.
///
/// # Safety
///
/// `ctx` must be the pointer `FabricHost::start` registered
/// (`Rc::as_ptr` of its state), and the host must still be alive.
unsafe fn state_from<'a>(ctx: *mut c_void) -> &'a RefCell<FabricState> {
    // SAFETY: per this function's contract `ctx` points to the live
    // `RefCell<FabricState>` inside the host's `Rc`.
    unsafe { &*(ctx as *const RefCell<FabricState>) }
}

extern "C" fn cb_begin(_ctx: *mut c_void) {}

extern "C" fn cb_mutation(ctx: *mut c_void, m: *const RnGpuMutation) {
    // SAFETY: the host passes back the `ctx` from `RnGpuFabricCallbacks`
    // (the state `Rc` that `FabricHost` keeps alive until after
    // `rngpu_fabric_stop`), on the main thread.
    let state = unsafe { state_from(ctx) };
    // SAFETY: `m` is null or points to a mutation valid for this call.
    let Some(m) = (unsafe { m.as_ref() }) else {
        log::error!("fabric host sent a null mutation");
        return;
    };
    state.borrow_mut().apply(m);
}

extern "C" fn cb_end(_ctx: *mut c_void) {}

/// NativeAnimated direct manipulation: patch one node's animatable
/// props outside the mutation stream (see FabricState::apply_animated).
extern "C" fn cb_animated_update(ctx: *mut c_void, tag: c_int, json: *const c_char, len: usize) {
    // SAFETY: as in `cb_mutation`.
    let state = unsafe { state_from(ctx) };
    // SAFETY: the host passes `json` as null or valid for `len` bytes
    // for this call.
    let bytes = unsafe { bytes_at(json, len) };
    log::debug!(
        "animated update tag={tag} {}",
        String::from_utf8_lossy(bytes)
    );
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(props) => state.borrow_mut().apply_animated(tag, &props),
        Err(e) => log::warn!("animated update for tag {tag}: invalid JSON: {e}"),
    }
}

extern "C" fn cb_component_command(
    ctx: *mut c_void,
    tag: c_int,
    name: *const c_char,
    name_len: usize,
    args_json: *const c_char,
    args_len: usize,
) {
    // SAFETY: as in `cb_mutation`.
    let state = unsafe { state_from(ctx) };
    // SAFETY: the host passes each (pointer, length) pair as null or
    // valid for this call.
    let (name, args_json) = unsafe { (string_at(name, name_len), string_at(args_json, args_len)) };
    let args: Vec<serde_json::Value> = if args_json.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(&args_json).unwrap_or_else(|e| {
            log::warn!("command {name} on tag {tag}: bad args {args_json:?}: {e}");
            Vec::new()
        })
    };
    let mut state = state.borrow_mut();
    let Some(node) = state.nodes.get(&tag) else {
        log::debug!("ignoring command {name} on unknown tag {tag}");
        return;
    };
    if node.webview.is_some() {
        state.webview_commands.push(WebViewCommand {
            tag,
            name,
            args_json,
        });
        return;
    }
    let known = match (node.scroll.is_some(), node.input.is_some()) {
        (true, _) => state.scroll_command(tag, &name, &args),
        (_, true) => state.input_command(tag, &name, &args),
        _ => state.focus_command(tag, &name),
    };
    if !known {
        log::debug!("ignoring unknown command {name} on tag {tag}");
    }
}

/// Natural pixel size of an image source, for Fabric's ImageManager.
/// Called from inside Yoga layout, so it only reads the header; the
/// pixels are decoded later (and separately) by the paint side.
extern "C" fn cb_image_size(
    _ctx: *mut c_void,
    uri: *const c_char,
    uri_len: usize,
    out_w: *mut i32,
    out_h: *mut i32,
) -> c_int {
    if out_w.is_null() || out_h.is_null() {
        return 0;
    }
    // SAFETY: the host passes `uri` as null or valid for `uri_len` bytes
    // for this call.
    let uri = String::from_utf8_lossy(unsafe { bytes_at(uri, uri_len) });
    match crate::paint::images::header_size(&uri) {
        Some((w, h)) if w > 0 && h > 0 => {
            // SAFETY: both out-pointers are non-null (checked above) and
            // the host passes pointers to live, writable `i32`s.
            unsafe {
                *out_w = w as i32;
                *out_h = h as i32;
            }
            1
        }
        _ => 0,
    }
}

/// Shapes `text` as the mount pass will for a box of the size `room`, and
/// hands it to `use_block`.
///
/// # Safety
///
/// `ctx` as in [`state_from`]; `text` must be valid, with every pointer in
/// it null or valid for its count.
unsafe fn with_text<T>(
    ctx: *mut c_void,
    text: *const RnGpuText,
    room: [f32; 2],
    use_block: impl FnOnce(&mut TextBlock, &mut FontSystem) -> T,
) -> T {
    // SAFETY: forwarded from this function's contract.
    let (state, (content, style, runs)) = unsafe { (state_from(ctx), (*text).owned()) };
    let mut state = state.borrow_mut();
    let fonts = state.font_system.clone().expect(
        "FabricHost::start always sets FabricState::font_system before the host can measure",
    );
    let fonts = &mut fonts.borrow_mut();
    let (style, runs) = state.cache.fit(fonts, &content, style, &runs, room);
    let mut block = state.cache.make_block(fonts, &content, style, &runs);
    let result = use_block(&mut block, fonts);
    state.cache.put_block(block);
    result
}

extern "C" fn cb_measure(
    ctx: *mut c_void,
    text: *const RnGpuText,
    max_width: f32,
    max_height: f32,
    out_width: *mut f32,
    out_height: *mut f32,
    out_attachments: *mut RnGpuAttachmentPlace,
) {
    // SAFETY: `ctx` is the pointer registered with `rngpu_set_text_measure`
    // in `FabricHost::start`, cleared in its `Drop`, so the state is alive
    // whenever the host calls this; `text` is valid for the call.
    let ((width, height), places) = unsafe {
        with_text(ctx, text, [max_width, max_height], |block, fonts| {
            let size = measure_block(block, fonts, max_width);
            (size, place_attachments(block, fonts, max_width))
        })
    };
    // SAFETY: the host passes pointers to two live, writable `f32`s, and
    // one writable place per run that is an attachment, which is how many
    // `place_attachments` returns.
    unsafe {
        *out_width = width;
        *out_height = height;
        for (i, place) in places.into_iter().enumerate() {
            let [x, y] = place.unwrap_or_default();
            out_attachments.add(i).write(RnGpuAttachmentPlace {
                x,
                y,
                visible: place.is_some().into(),
            });
        }
    }
}

extern "C" fn cb_measure_lines(
    ctx: *mut c_void,
    text: *const RnGpuText,
    width: f32,
    height: f32,
    emit: LineFn,
    emit_ctx: *mut c_void,
) {
    // SAFETY: as in `cb_measure`.
    let lines = unsafe {
        with_text(ctx, text, [width, height], |block, fonts| {
            measure_lines(block, fonts, width)
        })
    };
    for line in lines {
        let [x, y, width, height] = line.rect;
        let line = RnGpuTextLine {
            utf8: line.text.as_ptr().cast(),
            len: line.text.len(),
            x,
            y,
            width,
            height,
            baseline: line.baseline,
            cap_height: line.cap_height,
            x_height: line.x_height,
        };
        emit(emit_ctx, &line);
    }
}

// ---------- Host handle ----------

/// The context the process-wide measurement callback currently points
/// at (null when none), so a dropping host clears only its own.
static MEASURE_CTX: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// Owns the C++ Fabric host. Drop it before the `JsRuntime` it was
/// started on (the host keeps a raw pointer to that runtime and releases
/// JS objects while stopping).
pub struct FabricHost {
    handle: *mut c_void,
    pub state: Rc<RefCell<FabricState>>,
}

impl FabricHost {
    /// Starts the Fabric core on a Hermes runtime.
    ///
    /// `rt` must outlive this host (drop the host first) and both stay on
    /// this thread; `app::boot` returns them together for that.
    pub fn start(
        rt: &crate::hermes::JsRuntime,
        font_system: Rc<RefCell<cosmic_text::FontSystem>>,
    ) -> Self {
        let jsi_runtime = rt.jsi_ptr();
        let state = Rc::new(RefCell::new(FabricState {
            font_system: Some(font_system),
            ..FabricState::default()
        }));
        let ctx = Rc::as_ptr(&state) as *mut c_void;
        // SAFETY: `ctx` points into `state`, which this host keeps
        // alive until `Drop` has stopped the C++ side and unregistered
        // the callbacks, which match their types.
        unsafe { rngpu_set_text_measure(Some(cb_measure), Some(cb_measure_lines), ctx) };
        MEASURE_CTX.store(ctx, Ordering::Release);
        let cbs = RnGpuFabricCallbacks {
            ctx,
            begin_transaction: cb_begin,
            mutation: cb_mutation,
            end_transaction: cb_end,
            component_command: cb_component_command,
            animated_update: cb_animated_update,
            image_size: cb_image_size,
        };
        // SAFETY: `jsi_runtime` comes from a live `JsRuntime` that
        // outlives this host per this function's contract; `cbs` is only read during the call (the host copies
        // it); the callbacks are `extern "C"` fns with the signatures in
        // rngpu_fabric.h and `ctx` stays valid as above.
        let handle = unsafe { rngpu_fabric_start(jsi_runtime, &cbs) };
        assert!(
            !handle.is_null(),
            "rngpu_fabric_start returned null: the Fabric core failed to initialise"
        );
        // SAFETY: `handle` is live for as long as JavaScript runs: the host
        // is dropped just before the runtime.
        rt.on_finish_turn(move || unsafe { rngpu_fabric_finish_turn(handle) });
        let fonts = state.clone();
        rt.modules()
            .fonts
            .on_add(move |name, bytes| fonts.borrow_mut().add_font(name, bytes));
        Self { handle, state }
    }

    pub fn start_surface(&self, width: f64, height: f64, scale: f64) {
        // SAFETY: `self.handle` is the live host from `start`, stopped
        // only in `Drop`; main thread.
        unsafe { rngpu_fabric_start_surface(self.handle, width, height, scale) };
    }

    /// Lay the surface out again after a resize.
    pub fn constrain(&self, width: f64, height: f64, scale: f64) {
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe { rngpu_fabric_constrain(self.handle, width, height, scale) };
    }

    /// NativeAnimated has live drivers: the runner must call
    /// `animation_frame` once per display frame until this is false.
    pub fn animations_active(&self) -> bool {
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe { rngpu_fabric_animations_active(self.handle) != 0 }
    }

    /// Step native animations one frame (direct-manipulation updates
    /// land through the animated_update callback during the call).
    pub fn animation_frame(&self) {
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe { rngpu_fabric_on_frame(self.handle) };
    }

    /// Dispatch a mouse press as an RN touch on a node: `at` from the
    /// root, `local` from the node's own corner.
    pub fn dispatch_touch(&self, tag: i32, phase: TouchPhase, at: [f32; 2], local: [f32; 2]) {
        let ([x, y], [local_x, local_y]) = (at.map(f64::from), local.map(f64::from));
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe {
            rngpu_fabric_dispatch_touch(self.handle, tag, phase as c_int, x, y, local_x, local_y);
        }
    }

    /// Dispatch a W3C pointer event on a node; coordinates as above.
    pub fn dispatch_pointer(
        &self,
        tag: i32,
        kind: PointerKind,
        pressed: bool,
        at: [f32; 2],
        local: [f32; 2],
    ) {
        let ([x, y], [local_x, local_y]) = (at.map(f64::from), local.map(f64::from));
        let (kind, pressed) = (kind as c_int, c_int::from(pressed));
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe {
            rngpu_fabric_dispatch_pointer(self.handle, tag, kind, pressed, x, y, local_x, local_y);
        }
    }

    /// Tell React Native that a ScrollView moved.
    pub(crate) fn dispatch_scroll(&self, event: &ScrollEvent) {
        let ScrollEvent {
            tag,
            offset,
            content,
            viewport,
            settled,
        } = *event;
        // SAFETY: `self.handle` is the live host from `start`; main thread.
        unsafe {
            rngpu_fabric_dispatch_scroll(
                self.handle,
                tag,
                c_int::from(settled),
                offset[0] as f64,
                offset[1] as f64,
                content[0] as f64,
                content[1] as f64,
                viewport[0] as f64,
                viewport[1] as f64,
            )
        };
    }

    /// Dispatch a text-input event with the field's full text through
    /// the target's TextInputEventEmitter.
    pub fn dispatch_text(&self, tag: i32, event: TextEvent, text: &str) {
        // SAFETY: `self.handle` is live; `text` is a `&str` valid for
        // the call and the host copies it; `event` is `repr(i32)`
        // mirroring RnGpuTextEventKind.
        unsafe {
            rngpu_fabric_dispatch_text(
                self.handle,
                tag,
                event as c_int,
                text.as_ptr() as *const c_char,
                text.len(),
            )
        };
    }

    /// Dispatch a named component event ("loadEnd" -> JS onLoadEnd) with
    /// a JSON payload through the target's event emitter. Used to feed
    /// webview navigation/page events back into the app.
    pub fn dispatch_component_event(&self, tag: i32, event_type: &str, payload_json: &str) {
        // SAFETY: `self.handle` is live; both `&str`s are valid for the
        // call and the host copies them.
        unsafe {
            rngpu_fabric_dispatch_component_event(
                self.handle,
                tag,
                event_type.as_ptr() as *const c_char,
                event_type.len(),
                payload_json.as_ptr() as *const c_char,
                payload_json.len(),
            )
        };
    }

    /// Runs `onKeyDown` or `onKeyUp`, up from the target. True when a handler
    /// called `preventDefault()`.
    pub(crate) fn dispatch_key(&self, tag: i32, down: bool, event_json: &str) -> bool {
        // SAFETY: as in `dispatch_component_event`.
        let prevented = unsafe {
            rngpu_fabric_dispatch_key(
                self.handle,
                tag,
                down.into(),
                event_json.as_ptr() as *const c_char,
                event_json.len(),
            )
        };
        prevented != 0
    }
}

impl Drop for FabricHost {
    fn drop(&mut self) {
        // SAFETY: `self.handle` came from `rngpu_fabric_start`, is
        // stopped exactly once here, and is not used afterwards.
        unsafe { rngpu_fabric_stop(self.handle) };
        // The host is gone, but the measurement callback is process-wide
        // and holds a pointer into `self.state`, which is freed once
        // this struct is: clear it so a stray call can never reach freed
        // memory. A newer host may already have replaced the
        // registration; leave that one alone.
        let ours = Rc::as_ptr(&self.state) as *mut c_void;
        if MEASURE_CTX
            .compare_exchange(
                ours,
                std::ptr::null_mut(),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
        {
            // SAFETY: `None` and a null context are the documented "no
            // callback" registration.
            unsafe { rngpu_set_text_measure(None, None, std::ptr::null_mut()) };
        }
    }
}
