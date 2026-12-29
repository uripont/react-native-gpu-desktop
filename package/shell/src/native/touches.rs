//! `RNGPUTouches`: how JavaScript that recognised a gesture takes the press
//! from React Native's own responders, so that a button under a swipe is
//! not pressed when the swipe ends.

use std::cell::Cell;
use std::rc::Rc;

use super::Module;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Touches {
    cancelled: Cell<bool>,
}

impl Touches {
    /// Whether the current touch was cancelled since the last call.
    pub(crate) fn take_cancelled(&self) -> bool {
        self.cancelled.take()
    }
}

pub(super) fn module(touches: &Rc<Touches>) -> Module {
    let touches = touches.clone();
    Module::new().method("cancel", move |_| {
        touches.cancelled.set(true);
        Ok(Value::Null)
    })
}
