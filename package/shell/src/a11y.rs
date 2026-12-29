//! Platform accessibility for the window runner: the retained Fabric
//! tree mapped to an AccessKit tree (NSAccessibility on macOS, UIA on
//! Windows, AT-SPI on Linux), fed from the same `MutA11y` semantics
//! that drive keyboard traversal.
//!
//! Built only while an assistive technology is attached: AccessKit's
//! adapter asks for the tree lazily and `update_if_active` skips the
//! builder otherwise, so a window nobody inspects pays nothing.
//!
//! The mapping follows React Native's iOS semantics, the ones an RN app
//! is already written against: an `accessible` view is one element
//! whose label defaults to its descendants' text (and whose subtree is
//! not exposed separately), `accessibilityElementsHidden` removes a
//! subtree, and `accessibilityRole` picks the platform role.

use accesskit::{Action, Affine, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

use crate::fabric::{FNode, FabricState, MutWidget};
use crate::text::{TextBlock, ATTACHMENT};

/// The window's own node. Fabric tags are positive i32, so this cannot
/// collide with one.
const WINDOW_ID: NodeId = NodeId(u64::MAX);

fn node_id(tag: i32) -> NodeId {
    NodeId(tag as u64)
}

/// The Fabric tag an AccessKit node id names (None for the window).
pub(crate) fn tag_of(id: NodeId) -> Option<i32> {
    (id != WINDOW_ID).then_some(id.0 as i32)
}

/// Full tree for the current retained state. `scale` maps the logical
/// points every frame is in to the window's physical pixels.
pub(crate) fn tree(state: &FabricState, title: &str, scale: f64) -> TreeUpdate {
    let mut b = Builder {
        state,
        out: Vec::new(),
    };
    let mut window = Node::new(Role::Window);
    window.set_label(title);
    window.set_transform(Affine::scale(scale));
    let mut children = Vec::new();
    if let Some(root) = state.nodes.get(&crate::fabric::ROOT_TAG) {
        let [x, y, w, h] = root.frame;
        window.set_bounds(Rect::new(
            x as f64,
            y as f64,
            (x + w) as f64,
            (y + h) as f64,
        ));
        for &child in &root.children {
            b.visit(child, [x, y], &mut children);
        }
    }
    window.set_children(children);
    b.out.push((WINDOW_ID, window));

    let focus = state
        .focused()
        .map(node_id)
        .filter(|id| b.out.iter().any(|(n, _)| n == id))
        .unwrap_or(WINDOW_ID);
    TreeUpdate {
        nodes: b.out,
        tree: Some(TreeInfo::new(WINDOW_ID)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

struct Builder<'a> {
    state: &'a FabricState,
    out: Vec<(NodeId, Node)>,
}

impl Builder<'_> {
    /// Emit `tag` (or, for a node that adds nothing, its children) into
    /// `siblings`. `origin` is the parent's content origin in window
    /// points, already shifted by any scroll offset.
    fn visit(&mut self, tag: i32, origin: [f32; 2], siblings: &mut Vec<NodeId>) {
        let Some(n) = self.state.nodes.get(&tag) else {
            return;
        };
        let a = n.a11y.clone().unwrap_or_default();
        if a.hidden || n.opacity <= 0.0 {
            return;
        }
        let [fx, fy, w, h] = n.frame;
        let (x, y) = (origin[0] + fx, origin[1] + fy);
        let child_origin = match n.scroll {
            Some([sx, sy]) => [x - sx, y - sy],
            None => [x, y],
        };

        let role = role_of(n, &a.role);
        // An accessible element is a leaf, as on iOS: its descendants
        // speak through its label rather than as separate elements.
        // Inputs and scroll containers stay containers regardless.
        let leaf = a.focus && n.input.is_none() && n.scroll.is_none();
        let mut children = Vec::new();
        if !leaf {
            for &child in &n.children {
                self.visit(child, child_origin, &mut children);
            }
        }

        let text = n.text.as_ref().map(spoken).filter(|s| !s.is_empty());
        let meaningful = a.focus
            || !a.label.is_empty()
            || !a.role.is_empty()
            || text.is_some()
            || n.img.is_some()
            || n.input.is_some()
            || n.scroll.is_some()
            || n.widget.is_some();
        if !meaningful {
            // A plain layout wrapper: hoist its children, as RN does for
            // views that are not accessibility elements.
            siblings.extend(children);
            return;
        }

        let mut node = Node::new(role);
        node.set_bounds(Rect::new(
            x as f64,
            y as f64,
            (x + w) as f64,
            (y + h) as f64,
        ));
        // RN's <Text> is `accessible` by default; it is static text, not
        // an activatable element, unless its role says it acts (a
        // pressable Text is a "link"). Keyboard traversal uses the same
        // rule (MutA11y::takes_focus).
        let is_text = n.text.is_some() && n.input.is_none();
        let label = if !a.label.is_empty() {
            Some(a.label.clone())
        } else if leaf && !is_text {
            let mut parts = Vec::new();
            self.collect_text(tag, &mut parts);
            (!parts.is_empty()).then(|| parts.join(" "))
        } else {
            None
        };
        if let Some(label) = label {
            node.set_label(label);
        }
        match (&n.input, text) {
            (Some(input), _) => {
                // A password is announced by length only.
                node.set_value(input.shown_value());
            }
            // Static text is the element's value on every platform
            // adapter; a label would be read twice.
            (None, Some(t)) => node.set_value(t.to_string()),
            _ => {}
        }
        if let Some(checked) = a.checked {
            node.set_toggled(checked);
        }
        if a.selected {
            node.set_selected(true);
        }
        if let Some(expanded) = a.expanded {
            node.set_expanded(expanded);
        }
        if let Some(MutWidget::Switch { on, disabled, .. }) = n.widget {
            node.set_toggled(if on { Toggled::True } else { Toggled::False });
            if disabled {
                node.set_disabled();
            }
        }
        if a.disabled {
            node.set_disabled();
        } else if a.takes_focus(is_text)
            || n.input.is_some()
            || matches!(
                n.widget,
                Some(MutWidget::Switch {
                    disabled: false,
                    ..
                })
            )
        {
            node.add_action(Action::Focus);
            if n.input.is_none() {
                node.add_action(Action::Click);
            }
        }
        node.set_children(children);
        self.out.push((node_id(tag), node));
        siblings.push(node_id(tag));
    }

    /// Descendant text in paint order, for an accessible element's
    /// default label.
    fn collect_text(&self, tag: i32, parts: &mut Vec<String>) {
        let Some(n) = self.state.nodes.get(&tag) else {
            return;
        };
        if n.opacity <= 0.0 || n.a11y.as_ref().is_some_and(|a| a.hidden) {
            return;
        }
        if let Some(t) = n.text.as_ref().map(spoken).filter(|s| !s.is_empty()) {
            parts.push(t);
        }
        for &child in &n.children {
            self.collect_text(child, parts);
        }
    }
}

/// A text as it is read out: a view inside it says something itself, or
/// nothing.
fn spoken(text: &TextBlock) -> String {
    text.content().replace(ATTACHMENT, "")
}

/// RN accessibilityRole to the platform role, else inferred from what
/// the node is.
fn role_of(n: &FNode, rn_role: &str) -> Role {
    let explicit = match rn_role {
        "button" | "togglebutton" => Some(Role::Button),
        "link" => Some(Role::Link),
        "header" => Some(Role::Heading),
        "image" => Some(Role::Image),
        "imagebutton" => Some(Role::Button),
        "text" | "summary" => Some(Role::Label),
        "search" => Some(Role::SearchInput),
        "switch" => Some(Role::Switch),
        "checkbox" => Some(Role::CheckBox),
        "radio" => Some(Role::RadioButton),
        "radiogroup" => Some(Role::RadioGroup),
        "tab" => Some(Role::Tab),
        "tablist" => Some(Role::TabList),
        "menu" => Some(Role::Menu),
        "menubar" => Some(Role::MenuBar),
        "menuitem" => Some(Role::MenuItem),
        "progressbar" => Some(Role::ProgressIndicator),
        "adjustable" => Some(Role::Slider),
        "spinbutton" => Some(Role::SpinButton),
        "scrollbar" => Some(Role::ScrollBar),
        "combobox" => Some(Role::ComboBox),
        "list" => Some(Role::List),
        "grid" => Some(Role::Grid),
        "alert" => Some(Role::Alert),
        "timer" => Some(Role::Timer),
        "toolbar" => Some(Role::Toolbar),
        _ => None,
    };
    if let Some(role) = explicit {
        return role;
    }
    if let Some(input) = &n.input {
        return if input.props.secure {
            Role::PasswordInput
        } else {
            Role::TextInput
        };
    }
    match n.widget {
        Some(MutWidget::Switch { .. }) => return Role::Switch,
        Some(MutWidget::Spinner { .. }) => return Role::ProgressIndicator,
        Some(MutWidget::Modal { .. }) => return Role::Dialog,
        Some(MutWidget::Masked) | None => {}
    }
    if n.img.is_some() {
        return Role::Image;
    }
    if n.scroll.is_some() {
        return Role::ScrollView;
    }
    if n.text.is_some() {
        return Role::Label;
    }
    if n.a11y.as_ref().is_some_and(|a| a.focus) {
        // Pressable and friends set `accessible` without a role; an
        // activatable element is what they are.
        return Role::Button;
    }
    Role::GenericContainer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fabric::{FNode, InputState, MutA11y, MutInput, MutWidget, ROOT_TAG};

    /// A node with no semantics, at `frame`.
    fn node(frame: [f32; 4]) -> FNode {
        FNode {
            frame,
            ..FNode::empty()
        }
    }

    /// An `accessible` node (what RN's Pressable sets) with a label.
    fn accessible(frame: [f32; 4], label: &str) -> FNode {
        let mut n = node(frame);
        n.a11y = Some(MutA11y {
            focus: true,
            label: label.into(),
            ..Default::default()
        });
        n
    }

    /// A root (tag ROOT_TAG) holding `children`, plus the given nodes.
    fn state(children: &[i32], nodes: Vec<(i32, FNode)>) -> FabricState {
        let mut root = node([0.0, 0.0, 400.0, 300.0]);
        root.children = children.to_vec();
        let mut all = nodes;
        all.push((ROOT_TAG, root));
        FabricState {
            nodes: all.into_iter().collect(),
            ..Default::default()
        }
    }

    fn find(update: &TreeUpdate, id: NodeId) -> Option<&Node> {
        update
            .nodes
            .iter()
            .find(|(n, _)| *n == id)
            .map(|(_, node)| node)
    }

    fn window_children(update: &TreeUpdate) -> Vec<NodeId> {
        find(update, WINDOW_ID)
            .expect("the window node is always present")
            .children()
            .to_vec()
    }

    #[test]
    fn explicit_rn_roles_map_to_platform_roles() {
        let plain = node([0.0; 4]);
        assert_eq!(role_of(&plain, "button"), Role::Button);
        assert_eq!(role_of(&plain, "togglebutton"), Role::Button);
        assert_eq!(role_of(&plain, "link"), Role::Link);
        assert_eq!(role_of(&plain, "header"), Role::Heading);
        assert_eq!(role_of(&plain, "switch"), Role::Switch);
        assert_eq!(role_of(&plain, "adjustable"), Role::Slider);
        assert_eq!(role_of(&plain, "progressbar"), Role::ProgressIndicator);
        assert_eq!(role_of(&plain, "search"), Role::SearchInput);
        assert_eq!(role_of(&plain, "tablist"), Role::TabList);
    }

    #[test]
    fn unknown_role_falls_back_to_what_the_node_is() {
        assert_eq!(
            role_of(&node([0.0; 4]), "not-a-role"),
            Role::GenericContainer
        );
        let mut input = node([0.0; 4]);
        input.input = Some(InputState::default());
        assert_eq!(role_of(&input, "not-a-role"), Role::TextInput);
    }

    #[test]
    fn roles_are_inferred_from_node_kind_without_a_role() {
        let mut input = node([0.0; 4]);
        input.input = Some(InputState::default());
        assert_eq!(role_of(&input, ""), Role::TextInput);

        let mut scroll = node([0.0; 4]);
        scroll.scroll = Some([0.0, 0.0]);
        assert_eq!(role_of(&scroll, ""), Role::ScrollView);

        let mut switch = node([0.0; 4]);
        switch.widget = Some(MutWidget::Switch {
            on: false,
            disabled: false,
            on_color: 0,
            thumb_color: 0,
            off_color: 0,
        });
        assert_eq!(role_of(&switch, ""), Role::Switch);

        let mut modal = node([0.0; 4]);
        modal.widget = Some(MutWidget::Modal { transparent: false });
        assert_eq!(role_of(&modal, ""), Role::Dialog);

        // A Pressable sets `accessible` without a role: an activatable button.
        assert_eq!(role_of(&accessible([0.0; 4], ""), ""), Role::Button);

        assert_eq!(role_of(&node([0.0; 4]), ""), Role::GenericContainer);
    }

    #[test]
    fn window_takes_its_title_and_the_focus_defaults_to_it() {
        let update = tree(&state(&[], vec![]), "Demo", 2.0);
        assert_eq!(update.focus, WINDOW_ID);
        assert_eq!(
            find(&update, WINDOW_ID).and_then(|n| n.label()),
            Some("Demo")
        );
        assert_eq!(update.tree.map(|t| t.root), Some(WINDOW_ID));
    }

    #[test]
    fn tag_of_round_trips_and_excludes_the_window() {
        assert_eq!(tag_of(node_id(7)), Some(7));
        assert_eq!(tag_of(WINDOW_ID), None);
    }

    #[test]
    fn hidden_subtrees_and_transparent_nodes_are_omitted() {
        let mut hidden = accessible([0.0, 0.0, 10.0, 10.0], "Secret");
        hidden.a11y.as_mut().unwrap().hidden = true;
        let mut transparent = accessible([0.0, 20.0, 10.0, 10.0], "Faded");
        transparent.opacity = 0.0;
        let visible = accessible([0.0, 40.0, 10.0, 10.0], "Shown");
        let st = state(
            &[2, 3, 4],
            vec![(2, hidden), (3, transparent), (4, visible)],
        );
        let update = tree(&st, "T", 1.0);
        assert_eq!(window_children(&update), vec![node_id(4)]);
        assert!(find(&update, node_id(2)).is_none());
        assert!(find(&update, node_id(3)).is_none());
    }

    #[test]
    fn plain_layout_wrappers_are_hoisted_into_their_parent() {
        // Root -> wrapper (no semantics) -> button: the button is the
        // window's child and the wrapper has no node of its own.
        let mut wrapper = node([0.0, 0.0, 100.0, 100.0]);
        wrapper.children = vec![5];
        let button = accessible([0.0, 0.0, 10.0, 10.0], "Go");
        let st = state(&[4], vec![(4, wrapper), (5, button)]);
        let update = tree(&st, "T", 1.0);
        assert_eq!(window_children(&update), vec![node_id(5)]);
        assert!(find(&update, node_id(4)).is_none());
    }

    #[test]
    fn accessible_element_is_a_leaf_labelled_by_its_own_label() {
        // RN: an accessible view is one element; its descendants do not
        // surface separately.
        let mut parent = accessible([0.0, 0.0, 100.0, 100.0], "Card");
        parent.children = vec![6];
        let inner = accessible([0.0, 0.0, 10.0, 10.0], "Inner");
        let st = state(&[5], vec![(5, parent), (6, inner)]);
        let update = tree(&st, "T", 1.0);
        assert!(find(&update, node_id(6)).is_none());
        let card = find(&update, node_id(5)).expect("the accessible parent is exposed");
        assert_eq!(card.label(), Some("Card"));
        assert!(card.children().is_empty());
    }

    #[test]
    fn pressable_offers_focus_and_click_disabled_offers_neither() {
        let pressable = accessible([0.0, 0.0, 10.0, 10.0], "Go");
        let mut disabled = accessible([0.0, 20.0, 10.0, 10.0], "Off");
        disabled.a11y.as_mut().unwrap().disabled = true;
        let st = state(&[2, 3], vec![(2, pressable), (3, disabled)]);
        let update = tree(&st, "T", 1.0);

        let go = find(&update, node_id(2)).unwrap();
        assert!(go.supports_action(Action::Focus));
        assert!(go.supports_action(Action::Click));
        assert!(!go.is_disabled());

        let off = find(&update, node_id(3)).unwrap();
        assert!(off.is_disabled());
        assert!(!off.supports_action(Action::Focus));
        assert!(!off.supports_action(Action::Click));
    }

    #[test]
    fn text_input_takes_focus_but_not_click_and_reports_its_value() {
        let mut field = node([0.0, 0.0, 100.0, 20.0]);
        field.input = Some(InputState::from_props(
            &MutInput::default(),
            Some(&crate::fabric::test_support::text("hello")),
            None,
        ));
        let st = state(&[2], vec![(2, field)]);
        let update = tree(&st, "T", 1.0);
        let input = find(&update, node_id(2)).unwrap();
        assert_eq!(input.role(), Role::TextInput);
        assert!(input.supports_action(Action::Focus));
        assert!(!input.supports_action(Action::Click));
        assert_eq!(input.value(), Some("hello"));
    }

    #[test]
    fn switch_reports_its_on_state() {
        let mut switch = accessible([0.0, 0.0, 40.0, 20.0], "Wifi");
        switch.widget = Some(MutWidget::Switch {
            on: true,
            disabled: false,
            on_color: 0,
            thumb_color: 0,
            off_color: 0,
        });
        let st = state(&[2], vec![(2, switch)]);
        let update = tree(&st, "T", 1.0);
        let node = find(&update, node_id(2)).unwrap();
        assert_eq!(node.toggled(), Some(Toggled::True));
        assert!(node.supports_action(Action::Focus));
    }

    #[test]
    fn the_accessibility_state_reaches_the_platform() {
        let mut row = accessible([0.0, 0.0, 40.0, 20.0], "Row");
        let a11y = row.a11y.as_mut().unwrap();
        a11y.checked = Some(Toggled::Mixed);
        a11y.selected = true;
        a11y.expanded = Some(false);
        let plain = accessible([0.0, 20.0, 40.0, 20.0], "Plain");
        let update = tree(&state(&[2, 3], vec![(2, row), (3, plain)]), "T", 1.0);
        let node = find(&update, node_id(2)).unwrap();
        assert_eq!(node.toggled(), Some(Toggled::Mixed));
        assert_eq!(node.is_selected(), Some(true));
        assert_eq!(node.is_expanded(), Some(false));
        let plain = find(&update, node_id(3)).unwrap();
        assert_eq!(plain.toggled(), None);
        assert_eq!(plain.is_selected(), None);
        assert_eq!(plain.is_expanded(), None);
    }

    #[test]
    fn focused_element_becomes_the_tree_focus() {
        let button = accessible([0.0, 0.0, 10.0, 10.0], "Go");
        let mut st = state(&[2], vec![(2, button)]);
        st.set_focused(Some(2));
        assert_eq!(tree(&st, "T", 1.0).focus, node_id(2));
        // A focused tag that is not in the tree falls back to the window.
        st.set_focused(Some(99));
        assert_eq!(tree(&st, "T", 1.0).focus, WINDOW_ID);
    }
}
