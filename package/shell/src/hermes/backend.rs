//! The Hermes C ABI boundary: raw `rngpu_hermes_*` calls into the shim
//! (`shim.cpp`, which wraps Hermes' JSI runtime), the host callbacks it
//! makes back (print, timers, frames, errors), and the `HermesBackend`
//! handle that owns one runtime.

use super::HostState;
use crate::native::Modules;
use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Returns text to the shim; valid only during the callback it came with.
type Reply = extern "C" fn(*mut c_void, *const c_char, usize);

/// Mirrors `RnGpuHostCallbacks` in shim.cpp.
#[repr(C)]
struct RnGpuHostCallbacks {
    ctx: *mut c_void,
    print: extern "C" fn(*mut c_void, *const c_char, usize),
    schedule_timer: extern "C" fn(*mut c_void, u32, f64),
    cancel_timer: extern "C" fn(*mut c_void, u32),
    request_frame: extern "C" fn(*mut c_void),
    report_error: extern "C" fn(*mut c_void, *const c_char, usize, *const c_char, usize),
    native_module: extern "C" fn(*mut c_void, *const c_char, usize, Reply, *mut c_void),
    native_call: extern "C" fn(
        *mut c_void,
        *const c_char,
        usize,
        *const c_char,
        usize,
        *const c_char,
        usize,
        u32,
        Reply,
        *mut c_void,
    ) -> bool,
    blob_collected: extern "C" fn(*const c_char, usize),
    /// Compiles a development update for `evalSource` (dev.rs).
    #[cfg(feature = "dev")]
    compile_source: extern "C" fn(
        *mut c_void,
        *const c_char,
        usize,
        *const c_char,
        usize,
        Reply,
        *mut c_void,
    ) -> bool,
}

extern "C" {
    fn rngpu_hermes_new(cbs: *const RnGpuHostCallbacks) -> *mut c_void;
    fn rngpu_hermes_get_jsi(rt: *mut c_void) -> *mut c_void;
    fn rngpu_hermes_free(rt: *mut c_void);
    fn rngpu_hermes_eval(
        rt: *mut c_void,
        data: *const u8,
        len: usize,
        source_url: *const c_char,
    ) -> bool;
    fn rngpu_hermes_fire_timer(rt: *mut c_void, id: u32);
    fn rngpu_hermes_frame(rt: *mut c_void);
    fn rngpu_hermes_settle(
        rt: *mut c_void,
        promise: u32,
        ok: bool,
        utf8: *const c_char,
        len: usize,
    );
    fn rngpu_hermes_emit(
        rt: *mut c_void,
        event: *const c_char,
        event_len: usize,
        json: *const c_char,
        json_len: usize,
    );
}

/// Callback context handed to C: kept alive for the runtime's life.
struct CbCtx {
    state: Rc<RefCell<HostState>>,
    modules: Rc<Modules>,
    /// The most recent JS error the shim reported, as `label: message`.
    last_error: RefCell<Option<String>>,
}

/// The callback context behind a `ctx` pointer.
///
/// # Safety
///
/// `p` must be the `ctx` registered in `HermesBackend::new_empty`,
/// and the runtime that calls back with it must still be alive.
unsafe fn ctx<'a>(p: *mut c_void) -> &'a CbCtx {
    // SAFETY: per this function's contract `p` points to the boxed
    // `CbCtx` owned by the live `HermesBackend`. Callbacks only take
    // shared references; mutation goes through `RefCell`.
    unsafe { &*(p as *const CbCtx) }
}

/// A lossy `String` from a C `(pointer, length)` pair.
///
/// # Safety
///
/// `msg` must be null, or valid for reads of `len` bytes for the call.
unsafe fn str_from(msg: *const c_char, len: usize) -> String {
    if msg.is_null() || len == 0 {
        return String::new();
    }
    // SAFETY: non-null, `len > 0`, and valid per this function's
    // contract; `c_char` and `u8` share size and alignment.
    let bytes = unsafe { std::slice::from_raw_parts(msg.cast::<u8>(), len) };
    String::from_utf8_lossy(bytes).into_owned()
}

/// JS `__host.print`: the app's console output, which is this
/// program's own output, so it goes to stdout.
extern "C" fn cb_print(_ctx: *mut c_void, msg: *const c_char, len: usize) {
    // SAFETY: the shim passes a valid `(msg, len)` for this call.
    let text = unsafe { str_from(msg, len) };
    // Not `println!`, which panics once the reader of a pipe has gone.
    let _ = writeln!(std::io::stdout(), "{text}");
}
extern "C" fn cb_schedule_timer(p: *mut c_void, id: u32, ms: f64) {
    // SAFETY: Hermes calls back on this thread, inside a
    // `rngpu_hermes_*` call, with the `ctx` registered at creation.
    let c = unsafe { ctx(p) };
    // `as u64` saturates: NaN and negative delays become 0.
    c.state
        .borrow_mut()
        .timers
        .insert(id, Instant::now() + Duration::from_millis(ms as u64));
}
extern "C" fn cb_cancel_timer(p: *mut c_void, id: u32) {
    // SAFETY: as in `cb_schedule_timer`.
    let c = unsafe { ctx(p) };
    c.state.borrow_mut().timers.remove(&id);
}
extern "C" fn cb_request_frame(p: *mut c_void) {
    // SAFETY: as in `cb_schedule_timer`.
    let c = unsafe { ctx(p) };
    c.state.borrow_mut().frame_requested = true;
}
/// A JS exception or engine error caught by the shim, with the JS
/// message and stack.
extern "C" fn cb_report_error(
    p: *mut c_void,
    label: *const c_char,
    label_len: usize,
    msg: *const c_char,
    msg_len: usize,
) {
    // SAFETY: as in `cb_schedule_timer`.
    let c = unsafe { ctx(p) };
    // SAFETY: the shim passes valid `(pointer, length)` pairs for
    // this call.
    let (label, msg) = unsafe { (str_from(label, label_len), str_from(msg, msg_len)) };
    log::error!("hermes [{label}]: {msg}");
    *c.last_error.borrow_mut() = Some(format!("{label}: {msg}"));
}

extern "C" fn cb_native_module(
    p: *mut c_void,
    name: *const c_char,
    name_len: usize,
    reply: Reply,
    reply_ctx: *mut c_void,
) {
    // SAFETY: as in `cb_schedule_timer`; `(name, name_len)` is valid for
    // this call.
    let (c, name) = unsafe { (ctx(p), str_from(name, name_len)) };
    if let Some(description) = c.modules.describe(&name) {
        reply(reply_ctx, description.as_ptr().cast(), description.len());
    }
}

#[allow(clippy::too_many_arguments)]
extern "C" fn cb_native_call(
    p: *mut c_void,
    module: *const c_char,
    module_len: usize,
    method: *const c_char,
    method_len: usize,
    args: *const c_char,
    args_len: usize,
    promise: u32,
    reply: Reply,
    reply_ctx: *mut c_void,
) -> bool {
    // SAFETY: as in `cb_native_module`, for all three strings.
    let (c, module, method, args) = unsafe {
        (
            ctx(p),
            str_from(module, module_len),
            str_from(method, method_len),
            str_from(args, args_len),
        )
    };
    let result = c.modules.call(&module, &method, &args, promise);
    let ok = result.is_ok();
    if let Some(text) = result.unwrap_or_else(Some) {
        reply(reply_ctx, text.as_ptr().cast(), text.len());
    }
    ok
}

/// Runs in a garbage collector finalizer, on any thread, so it takes no
/// context: the blob store is a process-wide, locked table.
extern "C" fn cb_blob_collected(id: *const c_char, len: usize) {
    // SAFETY: the shim passes a valid `(id, len)` for this call.
    crate::native::blobs::release(&unsafe { str_from(id, len) });
}

/// Compiles an update's source for `evalSource`. Its bytecode, or the message
/// of the failure, comes back through `reply`.
#[cfg(feature = "dev")]
extern "C" fn cb_compile_source(
    _ctx: *mut c_void,
    code: *const c_char,
    code_len: usize,
    url: *const c_char,
    url_len: usize,
    reply: Reply,
    reply_ctx: *mut c_void,
) -> bool {
    // SAFETY: the shim passes a valid `(pointer, length)` pair for each string.
    let (code, url) = unsafe { (str_from(code, code_len), str_from(url, url_len)) };
    match crate::dev::compile(&code, &url) {
        Ok(bytecode) => {
            reply(reply_ctx, bytecode.as_ptr().cast(), bytecode.len());
            true
        }
        Err(message) => {
            reply(reply_ctx, message.as_ptr().cast(), message.len());
            false
        }
    }
}

pub(super) struct HermesBackend {
    /// Owned `Shim*` from `rngpu_hermes_new`: non-null, freed only in
    /// `Drop`. Raw, so the type is neither `Send` nor `Sync`.
    rt: *mut c_void,
    /// Owns the callback context the C side points at. Boxed so its
    /// address is stable when the backend moves.
    ctx: Box<CbCtx>,
}

impl HermesBackend {
    pub(super) fn new_empty(state: Rc<RefCell<HostState>>, modules: Rc<Modules>) -> Self {
        let cb_ctx = Box::new(CbCtx {
            state,
            modules,
            last_error: RefCell::new(None),
        });
        let cbs = RnGpuHostCallbacks {
            ctx: &*cb_ctx as *const CbCtx as *mut c_void,
            print: cb_print,
            schedule_timer: cb_schedule_timer,
            cancel_timer: cb_cancel_timer,
            request_frame: cb_request_frame,
            report_error: cb_report_error,
            native_module: cb_native_module,
            native_call: cb_native_call,
            blob_collected: cb_blob_collected,
            #[cfg(feature = "dev")]
            compile_source: cb_compile_source,
        };
        // SAFETY: `cbs` is valid for the call (the shim copies the
        // struct); its function pointers match shim.cpp and
        // its `ctx` points into `cb_ctx`, which the returned backend
        // owns for as long as the runtime lives.
        let rt = unsafe { rngpu_hermes_new(&cbs) };
        // Not recoverable: nothing can run without the engine, and
        // the shim has already logged the cause through `report_error`.
        assert!(
            !rt.is_null(),
            "Hermes runtime failed to initialise (see the hermes [init] error above)"
        );
        Self { rt, ctx: cb_ctx }
    }

    pub(super) fn eval(&self, bundle: &'static [u8]) -> Result<(), String> {
        self.ctx.last_error.borrow_mut().take();
        // SAFETY: `self.rt` is the live runtime; `bundle` is valid for
        // `bundle.len()` bytes for good, as Hermes needs, which runs it in
        // place; the URL is a NUL-terminated literal.
        let ok =
            unsafe { rngpu_hermes_eval(self.rt, bundle.as_ptr(), bundle.len(), c"app".as_ptr()) };
        if ok {
            Ok(())
        } else {
            Err(self
                .ctx
                .last_error
                .borrow_mut()
                .take()
                .unwrap_or_else(|| "Hermes rejected the bundle without a message".into()))
        }
    }

    pub(super) fn jsi_ptr(&self) -> *mut c_void {
        // SAFETY: `self.rt` is the live runtime.
        unsafe { rngpu_hermes_get_jsi(self.rt) }
    }

    pub(super) fn fire_timer(&self, id: u32) {
        // SAFETY: `self.rt` is the live runtime; main thread.
        unsafe { rngpu_hermes_fire_timer(self.rt, id) };
    }

    pub(super) fn settle(&self, promise: u32, ok: bool, text: &str) {
        // SAFETY: `self.rt` is the live runtime; main thread; the shim
        // copies `text`.
        unsafe { rngpu_hermes_settle(self.rt, promise, ok, text.as_ptr().cast(), text.len()) };
    }

    pub(super) fn emit(&self, event: &str, json: &str) {
        // SAFETY: as in `settle`, for both strings.
        unsafe {
            rngpu_hermes_emit(
                self.rt,
                event.as_ptr().cast(),
                event.len(),
                json.as_ptr().cast(),
                json.len(),
            )
        };
    }

    pub(super) fn frame(&self) {
        // SAFETY: `self.rt` is the live runtime; main thread.
        unsafe { rngpu_hermes_frame(self.rt) };
    }
}

impl Drop for HermesBackend {
    fn drop(&mut self) {
        // SAFETY: `self.rt` came from `rngpu_hermes_new`, is freed
        // exactly once here, and `self.ctx` (dropped after this body)
        // outlives the call, so teardown callbacks still see it.
        unsafe { rngpu_hermes_free(self.rt) };
    }
}
