//! Builders for the fabric unit tests. A `FabricState` built here runs
//! without a GPU, a window or Hermes: mutations go in as plain structs
//! and the tests read the retained arena and the flattened paint list.

use std::cell::RefCell;
use std::rc::Rc;

use super::{FabricState, MutText, Mutation, MutationKind};

pub const RED: u32 = 0xffff_0000;
pub const BLUE: u32 = 0xff00_00ff;
pub const BLACK: u32 = 0xff00_0000;

/// A headless state with the root view laid out at 800x600, shaping with
/// the bundled fonts.
pub fn state() -> FabricState {
    let fonts = crate::text::fonts::bundled_fonts();
    let mut s = FabricState {
        font_system: Some(Rc::new(RefCell::new(fonts))),
        ..FabricState::default()
    };
    s.apply_owned(&view(super::ROOT_TAG, [0.0, 0.0, 800.0, 600.0]));
    s
}

/// Create mutation for a plain view.
pub fn view(tag: i32, frame: [f32; 4]) -> Mutation {
    Mutation {
        kind: MutationKind::Create,
        tag,
        frame,
        ..Mutation::default()
    }
}

/// Update mutation: same fields as a create, applied to an existing node.
pub fn update(tag: i32, frame: [f32; 4]) -> Mutation {
    Mutation {
        kind: MutationKind::Update,
        ..view(tag, frame)
    }
}

/// Insert `child` under `parent` at `index`.
pub fn insert(parent: i32, child: i32, index: i32) -> Mutation {
    Mutation {
        kind: MutationKind::Insert,
        tag: child,
        parent,
        index,
        ..Mutation::default()
    }
}

/// Remove `child` from `parent` (the node stays until deleted).
pub fn remove(parent: i32, child: i32) -> Mutation {
    Mutation {
        kind: MutationKind::Remove,
        tag: child,
        parent,
        ..Mutation::default()
    }
}

/// Delete a node from the arena.
pub fn delete(tag: i32) -> Mutation {
    Mutation {
        kind: MutationKind::Delete,
        tag,
        ..Mutation::default()
    }
}

/// A paragraph of one uniform run.
pub fn text(s: &str) -> MutText {
    MutText {
        content: s.to_string(),
        size: 14.0,
        weight: 400,
        line_height: 0.0,
        argb: BLACK,
        runs: Vec::new(),
        paragraph: Default::default(),
        fit: None,
        selectable: false,
    }
}

/// The same mutation with another opacity.
pub fn with_opacity(m: Mutation, opacity: f32) -> Mutation {
    Mutation { opacity, ..m }
}

/// Whether two floats agree to a loose tolerance (trig in transforms).
pub fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// Whether four rect components agree to a loose tolerance.
pub fn rect_approx(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b.iter()).all(|(x, y)| approx(*x, *y))
}
