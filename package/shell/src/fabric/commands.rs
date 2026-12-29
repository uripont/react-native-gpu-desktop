//! Component commands: what JS asks of a mounted node through a ref
//! (Fabric's dispatchCommand). They arrive while JS is on the stack, so
//! anything that has to answer with an event queues a `HostEvent`.

use serde_json::Value;

use super::{FabricState, HostEvent};

impl FabricState {
    /// ScrollView: scrollTo(x, y, animated), scrollToEnd(animated),
    /// flashScrollIndicators(). Returns false for any other command.
    pub(super) fn scroll_command(&mut self, tag: i32, name: &str, args: &[Value]) -> bool {
        let number = |i: usize| args.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let animated = |i: usize| args.get(i).and_then(Value::as_bool).unwrap_or(true);
        match name {
            "scrollTo" => self.scroll_to(tag, number(0), number(1), animated(2)),
            "scrollToEnd" => {
                if let Some((content, viewport)) = self.scroll_metrics(tag) {
                    let end = |axis: usize| (content[axis] - viewport[axis]).max(0.0);
                    // A vertical ScrollView ends at the bottom, a
                    // horizontal one at the right.
                    let (x, y) = if end(1) > 0.0 {
                        (0.0, end(1))
                    } else {
                        (end(0), 0.0)
                    };
                    self.scroll_to(tag, x, y, animated(0));
                }
            }
            "flashScrollIndicators" => {
                if let Some(node) = self.nodes.get_mut(&tag) {
                    node.scroll_active_at = Some(std::time::Instant::now());
                }
                self.dirty = true;
            }
            _ => return self.focus_command(tag, name),
        }
        true
    }

    /// TextInput: setTextAndSelection(eventCount, text, start, end), focus
    /// and blur. Returns false for any other command.
    pub(crate) fn input_command(&mut self, tag: i32, name: &str, args: &[Value]) -> bool {
        if name != "setTextAndSelection" {
            return self.focus_command(tag, name);
        }
        let integer = |i: usize| args.get(i).and_then(Value::as_i64);
        // RN sends -1 for "leave the selection alone".
        let index = |i: usize| integer(i).and_then(|v| usize::try_from(v).ok());
        self.set_input_text(
            tag,
            integer(0).unwrap_or(0) as i32,
            args.get(1).and_then(Value::as_str),
            index(2).zip(index(3)),
        );
        true
    }

    /// focus() and blur(), which any host component's ref has.
    pub(super) fn focus_command(&mut self, tag: i32, name: &str) -> bool {
        match name {
            "focus" => self.host_events.push(HostEvent::Focus(tag)),
            "blur" => self.host_events.push(HostEvent::Blur(tag)),
            _ => return false,
        }
        self.dirty = true;
        true
    }
}
