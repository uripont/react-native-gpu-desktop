//! Opt-in bounded validation of the host's own runtime; no OS input synthesis.
//!
//! `RNGPU_WINDOW_PROBE=plan.json` runs a plan against the live window:
//!
//! ```json
//! {"deadline_ms": 5000, "steps": [
//!   {"at_ms": 500, "expect": "Gallery"},
//!   {"at_ms": 800, "press": "Open"},
//!   {"at_ms": 1500, "absent": "Loading"},
//!   {"at_ms": 2000, "script": "document.title"}]}
//! ```
//!
//! `expect`/`absent` check rendered text, `press` activates the node whose
//! text equals the label, and `script` injects JavaScript into the first
//! WebView. At the deadline a `probe-result` line summarises the run and
//! the process exits non-zero if any step failed.
//!
//! The `probe-*` lines are this tool's result, one JSON object per check,
//! so they are written to stderr as they are rather than through `log`:
//! a run's pass/fail record must not depend on the log filter.
use crate::app::WindowState;
use std::time::{Duration, Instant};
#[derive(serde::Deserialize)]
struct Step {
    at_ms: u64,
    press: Option<String>,
    expect: Option<String>,
    script: Option<String>,
    absent: Option<String>,
}
#[derive(serde::Deserialize)]
struct Plan {
    deadline_ms: u64,
    #[serde(default)]
    steps: Vec<Step>,
}
pub(crate) struct Probe {
    start: Instant,
    plan: Plan,
    next: usize,
    failed: bool,
    completed: bool,
}
impl Probe {
    /// The probe named by RNGPU_WINDOW_PROBE, or None when it is unset.
    /// A plan that cannot be read or does not validate ends the process:
    /// the probe cannot run, and nothing else would report why.
    pub(crate) fn from_env() -> Option<Self> {
        let path = std::env::var("RNGPU_WINDOW_PROBE").ok()?;
        let bytes = std::fs::read(&path).unwrap_or_else(|e| {
            crate::app::fatal(format!("window probe: cannot read plan {path}: {e}"))
        });
        let plan: Plan = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            crate::app::fatal(format!("window probe: plan {path} is not valid JSON: {e}"))
        });
        if plan.deadline_ms == 0 || plan.deadline_ms > 180_000 {
            crate::app::fatal(format!(
                "window probe: deadline_ms is {}, must be within 1..=180000",
                plan.deadline_ms
            ));
        }
        if !plan.steps.windows(2).all(|s| s[0].at_ms <= s[1].at_ms) {
            crate::app::fatal("window probe: steps must be ordered by at_ms");
        }
        Some(Self {
            start: Instant::now(),
            plan,
            next: 0,
            failed: false,
            completed: false,
        })
    }
    pub(crate) fn tick(&mut self, state: &mut WindowState) -> bool {
        if self.completed {
            return true;
        }
        let elapsed = self.start.elapsed().as_millis() as u64;
        while let Some(step) = self
            .plan
            .steps
            .get(self.next)
            .filter(|s| elapsed >= s.at_ms)
        {
            let texts: Vec<(i32, String)> = state
                .shared
                .fabric
                .state
                .borrow()
                .nodes
                .iter()
                .filter_map(|(tag, n)| n.text.as_ref().map(|t| (*tag, t.content().to_owned())))
                .collect();
            if let Some(expected) = &step.expect {
                let passed = texts.iter().any(|(_, t)| t.contains(expected));
                self.failed |= !passed;
                eprintln!(
                    "probe-expect: {}",
                    serde_json::json!({
                        "text": expected,
                        "passed": passed,
                        "observed": if passed { Vec::new() } else { texts.iter().map(|(_, text)| text.clone()).collect() },
                    })
                );
            }
            if let Some(forbidden) = &step.absent {
                let passed = !texts.iter().any(|(_, text)| text.contains(forbidden));
                self.failed |= !passed;
                eprintln!(
                    "probe-absent: {}",
                    serde_json::json!({"text": forbidden, "passed": passed})
                );
            }
            if let Some(script) = &step.script {
                let mut fabric = state.shared.fabric.state.borrow_mut();
                let tag = fabric
                    .nodes
                    .iter()
                    .find(|(_, node)| node.webview.is_some())
                    .map(|(tag, _)| *tag);
                if let Some(tag) = tag {
                    fabric.webview_commands.push(crate::fabric::WebViewCommand {
                        tag,
                        name: "injectJavaScript".into(),
                        args_json: serde_json::json!([script]).to_string(),
                    });
                } else {
                    self.failed = true;
                }
                eprintln!(
                    "probe-script: {}",
                    serde_json::json!({"queued": tag.is_some(), "bytes": script.len()})
                );
            }
            if let Some(label) = &step.press {
                let tag = super::click::text_tag(&state.shared.fabric.state.borrow(), label);
                let activated = tag.is_some_and(|tag| {
                    crate::input::activate(&state.shared.fabric, &state.shared.rt, &state.hits, tag)
                });
                self.failed |= !activated;
                eprintln!(
                    "probe-press: {}",
                    serde_json::json!({"text": label, "activated": activated})
                );
                if activated {
                    state.window.request_redraw();
                }
            }
            self.next += 1;
        }
        if elapsed >= self.plan.deadline_ms {
            let texts: Vec<String> = state
                .shared
                .fabric
                .state
                .borrow()
                .nodes
                .values()
                .filter_map(|n| n.text.as_ref().map(|t| t.content().to_owned()))
                .collect();
            let fabric_state = state.shared.fabric.state.borrow();
            let webviews: Vec<_> = fabric_state
                .nodes
                .iter()
                .filter_map(|(tag, n)| {
                    let w = n.webview.as_ref()?;
                    Some(serde_json::json!({"tag": tag, "uri": w.uri.as_ref(), "frame": n.frame}))
                })
                .collect();
            let painted_views = fabric_state
                .flat
                .as_ref()
                .map_or(0, |f| f.paint.webviews.len());
            eprintln!(
                "probe-result: {}",
                serde_json::json!({
                    "passed": !self.failed,
                    "texts": texts,
                    "steps": self.next,
                    "webviews": webviews,
                    "painted_views": painted_views,
                    "flat": fabric_state.flat.is_some(),
                    "draw_count": state.draw_count,
                    "surface_timeouts": state.surface_timeouts,
                    "surface_occlusions": state.surface_occlusions,
                    "occluded": state.occluded,
                    "visible": state.window.is_visible(),
                })
            );
            self.completed = true;
            return true;
        }
        false
    }
    pub(crate) fn failed(&self) -> bool {
        self.failed
    }
    pub(crate) fn next_tick(&self) -> Instant {
        Instant::now() + Duration::from_millis(20)
    }
}

/// Logged by the window runner the first time it prepares layout for
/// webviews: whether the retained tree had been flattened yet and whether
/// the window is occluded. Silent unless `RNGPU_WINDOW_PROBE` is set.
pub(crate) fn log_initial_layout(flat_missing: bool, occluded: bool) {
    if flat_missing && std::env::var_os("RNGPU_WINDOW_PROBE").is_some() {
        log::info!("probe-initial-layout: flat=false occluded={occluded}");
    }
}
