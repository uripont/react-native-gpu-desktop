//! NativeBench: writes one line to standard output and flushes it. A release
//! build drops console.log, so the first-frame-ready and bench-paused lines go
//! through here. The module runs `log` on its own thread, in call order.

use std::io::Write;

use crate::NativeBenchSpec;

pub struct Bench;

impl NativeBenchSpec for Bench {
    fn new(_events: crate::NativeBenchEvents) -> Self {
        Self
    }

    fn log(&self, line: String) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}
