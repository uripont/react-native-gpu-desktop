//! Selecting the text of a `<Text selectable>`. No GPU, window or Hermes.

use crate::fabric::test_support::*;
use crate::fabric::{FabricState, MutInput, MutText, Mutation, ROOT_TAG};

const FRAME: [f32; 4] = [10.0, 10.0, 300.0, 60.0];
/// Past the end of every line.
const FAR: f32 = 900.0;

/// Two texts (tags 30 and 31) and a TextInput (32).
fn page(content: &str) -> FabricState {
    let mut s = state();
    let text = |content: &str| MutText {
        selectable: true,
        ..text(content)
    };
    s.apply_owned(&Mutation {
        text: Some(text(content)),
        ..view(30, FRAME)
    });
    s.apply_owned(&Mutation {
        text: Some(text("Another")),
        ..view(31, [10.0, 100.0, 300.0, 20.0])
    });
    s.apply_owned(&Mutation {
        input: Some(MutInput::default()),
        text: Some(text("field")),
        ..view(32, [10.0, 200.0, 300.0, 20.0])
    });
    for (i, tag) in [30, 31, 32].into_iter().enumerate() {
        s.apply_owned(&insert(ROOT_TAG, tag, i as i32));
    }
    s.ensure_provider_layout();
    s
}

fn selected(s: &FabricState) -> Option<String> {
    s.selected_text()
}

#[test]
fn a_drag_selects_what_is_between_its_ends() {
    let mut s = page("first line\nsecond");
    let drag = s.press_text(Some(30), [10.0, 15.0], 1, false).unwrap();
    assert_eq!(selected(&s), None);
    s.drag_text(drag, [FAR, 15.0]);
    assert_eq!(selected(&s).as_deref(), Some("first line"));
    s.drag_text(drag, [FAR, 40.0]);
    assert_eq!(selected(&s).as_deref(), Some("first line\nsecond"));

    // One box behind each line, under the text.
    s.ensure_provider_layout();
    let flat = s.flat.as_ref().unwrap();
    assert_eq!(flat.quad_tags, [30, 30]);
    let [first, second] = [0, 1].map(|i| flat.paint.quads[i].rect);
    assert_eq!((first[0], first[1]), (10.0, 10.0));
    assert!(first[2] > second[2] && second[1] == first[1] + first[3]);

    // Shift-click moves the end, a click elsewhere ends it.
    s.press_text(Some(30), [FAR, 15.0], 1, true);
    assert_eq!(selected(&s).as_deref(), Some("first line"));
    assert_eq!(s.press_text(Some(ROOT_TAG), [0.0, 0.0], 1, false), None);
    assert_eq!(selected(&s), None);
    assert!(!s.select_all_text());
}

#[test]
fn a_double_click_selects_a_word_and_a_triple_click_a_paragraph() {
    let mut s = page("first line\nsecond");
    s.press_text(Some(30), [12.0, 15.0], 2, false);
    assert_eq!(selected(&s).as_deref(), Some("first"));
    s.press_text(Some(30), [12.0, 15.0], 3, false);
    assert_eq!(selected(&s).as_deref(), Some("first line"));
    assert!(s.select_all_text());
    assert_eq!(selected(&s).as_deref(), Some("first line\nsecond"));
}

#[test]
fn a_drag_after_a_double_click_selects_whole_words() {
    let mut s = page("first line\nsecond");
    let drag = s.press_text(Some(30), [12.0, 15.0], 2, false).unwrap();
    s.drag_text(drag, [12.0, 15.0]);
    assert_eq!(selected(&s).as_deref(), Some("first"));
    s.drag_text(drag, [FAR, 40.0]);
    assert_eq!(selected(&s).as_deref(), Some("first line\nsecond"));

    s.clear_text_selection();
    s.drag_text(drag, [FAR, 15.0]);
    assert_eq!(selected(&s), None, "the text changed under the drag");
}

#[test]
fn one_text_has_a_selection_at_a_time() {
    let mut s = page("first");
    s.press_text(Some(30), [12.0, 15.0], 2, false);
    s.press_text(Some(31), [12.0, 105.0], 2, false);
    assert_eq!(selected(&s).as_deref(), Some("Another"));
    s.set_focused(Some(32));
    assert_eq!(selected(&s), None);
}

#[test]
fn a_selection_goes_when_its_text_changes_and_stays_when_it_does_not() {
    let mut s = page("first");
    let update = |content: &str, selectable: bool| Mutation {
        text: Some(MutText {
            selectable,
            ..text(content)
        }),
        ..update(30, FRAME)
    };
    s.press_text(Some(30), [12.0, 15.0], 2, false);
    s.apply_owned(&update("first", true));
    assert_eq!(selected(&s).as_deref(), Some("first"));
    s.apply_owned(&update("other", true));
    assert_eq!(selected(&s), None);
    s.press_text(Some(30), [12.0, 15.0], 2, false);
    s.apply_owned(&update("other", false));
    assert_eq!(selected(&s), None);
    assert_eq!(s.press_text(Some(30), [12.0, 15.0], 2, false), None);
}

#[test]
fn a_turned_text_is_selected_where_it_is_drawn() {
    let mut s = page("first line");
    // Upside down: its start is at its right.
    s.apply_owned(&Mutation {
        text: Some(MutText {
            selectable: true,
            ..text("first line")
        }),
        transform: Some([-1.0, 0.0, 0.0, -1.0, 0.0, 0.0]),
        ..update(30, FRAME)
    });
    s.ensure_provider_layout();
    s.press_text(Some(30), [308.0, 65.0], 2, false);
    assert_eq!(selected(&s).as_deref(), Some("first"));
}

#[test]
fn the_mouse_shows_a_text_cursor_over_it_unless_the_style_names_another() {
    let mut s = page("first");
    assert_eq!(s.cursor_for(30), 30);
    s.nodes.get_mut(&30).unwrap().cursor = 24;
    assert_eq!(s.cursor_for(30), 24);
}
