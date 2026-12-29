//! Finding a node by its text and clicking it through the real touch path:
//! what `--click` and the headless driver's `click(label)` do.

use crate::fabric::{FabricHost, FabricState};
use crate::hermes::JsRuntime;
use crate::input::{click, hit_at, hit_of};

/// The tag of the text node whose content is exactly `label` (the oldest
/// when several match).
pub(crate) fn text_tag(state: &FabricState, label: &str) -> Option<i32> {
    state
        .nodes
        .iter()
        .filter(|(_, n)| n.text.as_ref().is_some_and(|t| t.content() == label))
        .map(|(tag, _)| *tag)
        .min()
}

/// Press and release the topmost hit region over the centre of the text
/// node whose content is `label`, through Fabric's touch dispatch (the
/// same geometric hit selection as the window runner). Returns the
/// pressed tag and the point, or why nothing could be pressed. Needs a
/// painted frame.
pub(crate) fn click_label(
    fabric: &FabricHost,
    rt: &JsRuntime,
    label: &str,
) -> Result<(i32, f32, f32), String> {
    let hits = {
        let state = fabric.state.borrow();
        let flat = state.flat.as_ref().ok_or("no painted frame to hit-test")?;
        flat.paint.hits.clone()
    };
    let label_tag = text_tag(&fabric.state.borrow(), label)
        .ok_or_else(|| format!("no text node reads {label:?}"))?;
    let label_hit =
        hit_of(&hits, label_tag).ok_or_else(|| format!("{label:?} has no hit region"))?;
    let x = label_hit.rect[0] + label_hit.rect[2] / 2.;
    let y = label_hit.rect[1] + label_hit.rect[3] / 2.;
    let hit =
        hit_at(&hits, x, y).ok_or_else(|| format!("no hit region at the centre of {label:?}"))?;
    let tag = hit.id as i32;
    click(fabric, rt, &hits, tag, [x, y]);
    Ok((tag, x, y))
}
