//! Embedded JS runtime running the bundled React app on Hermes (React
//! Native's engine) behind one host seam (print, timers, frames).
//! Desktop runs the exact same engine and bytecode pipeline as RN
//! mobile. Hermes itself is upstream; this module adds the host seam:
//! `shim.cpp` (a C ABI over Hermes' JSI runtime), `backend` (its Rust
//! boundary), `unicode` (the text functions Hermes asks its platform for)
//! and the timer and frame bookkeeping here.
//!
//! Everything here runs on the main thread: the Hermes runtime is not
//! thread-safe, and the host callbacks fire synchronously inside the
//! `rngpu_hermes_*` call that caused them.

mod backend;
pub(crate) mod unicode;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use crate::native::{Message, Modules};

#[derive(Default)]
pub(crate) struct HostState {
    /// Armed native timers: JS timer id -> deadline.
    timers: HashMap<u32, Instant>,
    /// A requestAnimationFrame callback is waiting.
    frame_requested: bool,
}

/// What a [`JsRuntime::pump`] did.
#[derive(Default)]
pub struct Pumped {
    /// JavaScript ran.
    pub any: bool,
    /// An image finished loading, so the last frame is out of date.
    pub repaint: bool,
}

pub struct JsRuntime {
    backend: backend::HermesBackend,
    modules: Rc<Modules>,
    state: Rc<RefCell<HostState>>,
    finish_turn: RefCell<Option<Box<dyn Fn()>>>,
}

impl JsRuntime {
    /// Construct the engine without evaluating a bundle yet: the Fabric
    /// host installs nativeFabricUIManager between these two steps.
    pub fn new_without_eval() -> Self {
        let state = Rc::new(RefCell::new(HostState::default()));
        let modules = Rc::new(Modules::new());
        let backend = backend::HermesBackend::new_empty(state.clone(), modules.clone());
        Self {
            backend,
            modules,
            state,
            finish_turn: RefCell::new(None),
        }
    }

    /// Evaluates a Hermes bytecode bundle, which Hermes goes on reading for as
    /// long as the runtime lives. A JS exception (or a bundle
    /// Hermes rejects) is an error: its message and stack were already
    /// logged by the shim's error callback, so the caller only decides
    /// what to do about it.
    pub fn eval(&self, bundle: &'static [u8]) -> Result<(), String> {
        let result = self.backend.eval(bundle);
        self.finish_turn();
        result.map_err(|_| "the bundle threw while evaluating (see the error above)".to_string())
    }

    /// Raw jsi::Runtime pointer for the Fabric host. Valid while this
    /// `JsRuntime` is alive; the host must be dropped first.
    pub fn jsi_ptr(&self) -> *mut std::ffi::c_void {
        self.backend.jsi_ptr()
    }

    /// What ends a turn of the event loop. The Fabric host sets it once it
    /// has started, before any JavaScript of the app runs.
    pub(crate) fn on_finish_turn(&self, finish: impl Fn() + 'static) {
        *self.finish_turn.borrow_mut() = Some(Box::new(finish));
    }

    /// Ends a turn of the event loop, as after every call into JavaScript:
    /// runs the microtasks, then what React Native keeps for the end of a
    /// turn (mounting, commands to views).
    pub fn finish_turn(&self) {
        if let Some(finish) = &*self.finish_turn.borrow() {
            finish();
        }
    }

    /// The native modules JavaScript sees, and what they report.
    pub(crate) fn modules(&self) -> &Modules {
        &self.modules
    }

    /// Emit a device event into JavaScript now. From inside a callback or
    /// another thread, use `Modules::host` instead.
    pub(crate) fn emit(&self, event: &str, payload: &serde_json::Value) {
        self.backend.emit(event, &payload.to_string());
        self.finish_turn();
    }

    /// Hand JavaScript what native modules finished since the last call.
    fn deliver(&self) -> Pumped {
        let mut pumped = Pumped::default();
        while let Some(message) = self.modules.next_message() {
            match message {
                Message::Settle { promise, result } => {
                    let ok = result.is_ok();
                    let text = result.map_or_else(|e| e, |value| value.to_string());
                    self.backend.settle(promise, ok, &text);
                }
                Message::Emit { event, payload } => self.backend.emit(&event, &payload.to_string()),
                Message::Repaint => pumped.repaint = true,
                Message::Font {
                    name,
                    bytes,
                    promise,
                } => promise.settle(
                    self.modules
                        .fonts
                        .add(name, bytes)
                        .map(|()| serde_json::Value::Null),
                ),
            }
            pumped.any = true;
            self.finish_turn();
        }
        pumped
    }

    /// Deliver what native modules finished and fire the timers that are
    /// due.
    pub fn pump(&self) -> Pumped {
        let mut pumped = self.deliver();
        let now = Instant::now();
        let due = due_timers(&self.state.borrow().timers, now);
        if due.is_empty() {
            return pumped;
        }
        for id in due {
            self.state.borrow_mut().timers.remove(&id);
            self.backend.fire_timer(id);
        }
        self.finish_turn();
        pumped.any = true;
        pumped
    }

    /// Run pending rAF callbacks, if any were requested.
    pub fn frame(&self) -> bool {
        if !self.state.borrow().frame_requested {
            return false;
        }
        self.state.borrow_mut().frame_requested = false;
        self.backend.frame();
        self.finish_turn();
        true
    }

    pub fn frame_requested(&self) -> bool {
        self.state.borrow().frame_requested
    }

    pub fn next_timer_deadline(&self) -> Option<Instant> {
        self.state.borrow().timers.values().min().copied()
    }
}

/// The timers due at `now`, first the one that was due first, and those of
/// one moment in the order they were set.
fn due_timers(timers: &HashMap<u32, Instant>, now: Instant) -> Vec<u32> {
    let due = timers.iter().filter(|(_, deadline)| **deadline <= now);
    let mut due: Vec<_> = due.map(|(id, deadline)| (*deadline, *id)).collect();
    due.sort_unstable();
    due.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn due_timers_fire_in_order() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut timers: HashMap<u32, Instant> = (10..40).map(|id| (id, at(5))).collect();
        timers.extend([(40, at(1)), (41, at(9))]);
        let expected: Vec<u32> = std::iter::once(40).chain(10..40).collect();
        assert_eq!(due_timers(&timers, at(5)), expected);
    }
}
