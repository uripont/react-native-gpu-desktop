//! Editing a TextInput: the host owns the value, and JS answers through
//! props or `setTextAndSelection`. No GPU, window or Hermes.

use crate::input::InputState;
use serde_json::json;

use crate::fabric::test_support::*;
use crate::fabric::{FabricState, MutInput, Mutation, SubmitBehavior, ROOT_TAG};
use crate::input::keys::Key;

const FRAME: [f32; 4] = [0.0, 0.0, 200.0, 30.0];

fn editable() -> MutInput {
    MutInput {
        editable: true,
        ..MutInput::default()
    }
}

/// A focused TextInput (tag 30) with these props, showing `value`.
fn focused(input: MutInput, value: &str) -> FabricState {
    let mut s = state();
    s.apply_owned(&Mutation {
        input: Some(input),
        text: Some(text(value)),
        ..view(30, FRAME)
    });
    s.apply_owned(&insert(ROOT_TAG, 30, 0));
    s.set_focused(Some(30));
    s
}

fn focused_input(value: &str) -> FabricState {
    focused(editable(), value)
}

/// The props JS renders after `event_count` changes.
fn rerender(s: &mut FabricState, value: &str, event_count: i32) {
    s.apply_owned(&Mutation {
        input: Some(MutInput {
            event_count,
            ..editable()
        }),
        text: Some(text(value)),
        ..update(30, FRAME)
    });
}

fn type_text(s: &mut FabricState, typed: &str) {
    for c in typed.chars() {
        s.edit_input(30, &Key::Char(c)).expect("a text key");
    }
}

fn painted(s: &FabricState) -> String {
    s.nodes[&30].text.as_ref().unwrap().content().to_string()
}

fn selection(s: &FabricState) -> Option<(usize, usize)> {
    s.nodes[&30].input.as_ref().unwrap().selection()
}

fn value(s: &FabricState) -> String {
    s.input_text(30).unwrap()
}

fn caret(s: &FabricState) -> usize {
    s.nodes[&30].input.as_ref().unwrap().caret
}

#[test]
fn typing_inserts_at_the_caret_and_moves_it() {
    let mut s = focused_input("hello");
    let edit = s.edit_input(30, &Key::Char('!')).unwrap();
    assert_eq!(edit.text.as_deref(), Some("hello!"));
    assert_eq!(caret(&s), 6, "the caret moves past the inserted character");
    assert_eq!(painted(&s), "hello!", "before JS has answered");
    // The JS round trip echoes the new value back as a prop update.
    rerender(&mut s, "hello!", 1);
    assert_eq!(caret(&s), 6, "a controlled prop echo keeps the caret");
}

#[test]
fn backspace_deletes_before_the_caret() {
    let mut s = focused_input("hello");
    assert!(s.edit_input(30, &Key::Left).is_some());
    assert_eq!(caret(&s), 4);
    let edit = s.edit_input(30, &Key::Backspace).unwrap();
    assert_eq!(edit.text.as_deref(), Some("helo"));
}

#[test]
fn select_all_then_type_replaces_the_value() {
    let mut s = focused_input("hello");
    s.edit_input(30, &Key::SelectAll);
    let edit = s.edit_input(30, &Key::Char('x')).unwrap();
    assert_eq!(edit.text.as_deref(), Some("x"));
}

#[test]
fn copy_returns_the_selection_without_changing_the_value() {
    let mut s = focused_input("hello");
    s.edit_input(30, &Key::SelectAll);
    let edit = s.edit_input(30, &Key::Copy).unwrap();
    assert_eq!(edit.text, None);
    assert_eq!(edit.copy.as_deref(), Some("hello"));
    assert_eq!(value(&s), "hello");
}

#[test]
fn paste_replaces_the_selection() {
    let mut s = focused_input("hello");
    s.edit_input(30, &Key::SelectAll);
    assert_eq!(s.insert_input_text(30, "bye").as_deref(), Some("bye"));
}

#[test]
fn caret_moves_over_whole_multibyte_characters() {
    let mut s = focused_input("aé");
    assert_eq!(caret(&s), 3);
    s.edit_input(30, &Key::Left);
    assert_eq!(caret(&s), 1, "left steps over the two-byte é");
    s.edit_input(30, &Key::Right);
    assert_eq!(caret(&s), 3);
    let edit = s.edit_input(30, &Key::Backspace).unwrap();
    assert_eq!(edit.text.as_deref(), Some("a"));
}

#[test]
fn keys_that_are_not_text_editing_are_not_consumed() {
    let mut s = focused_input("hello");
    assert!(s.edit_input(30, &Key::Enter).is_none());
    assert!(s.edit_input(99, &Key::Char('a')).is_none());
    assert_eq!(value(&s), "hello");
}

#[test]
fn an_uncontrolled_field_keeps_its_edits_across_renders() {
    let mut s = focused_input("");
    type_text(&mut s, "abc");
    // `text` keeps repeating defaultValue; other props may change.
    rerender(&mut s, "", 3);
    assert_eq!(value(&s), "abc");
    assert_eq!(painted(&s), "abc");
}

#[test]
fn a_value_rendered_before_the_latest_edit_is_ignored() {
    let mut s = focused_input("");
    type_text(&mut s, "ab");
    rerender(&mut s, "A", 1);
    assert_eq!(value(&s), "ab");
    rerender(&mut s, "AB", 2);
    assert_eq!(value(&s), "AB");
}

#[test]
fn js_can_refuse_an_edit() {
    let mut s = focused_input("12");
    type_text(&mut s, "x");
    let args = [json!(1), json!("12"), json!(-1), json!(-1)];
    assert!(s.input_command(30, "setTextAndSelection", &args));
    assert_eq!(value(&s), "12");
    assert_eq!(painted(&s), "12");
    // An answer to an older edit does not undo a newer one.
    type_text(&mut s, "34");
    s.input_command(30, "setTextAndSelection", &args);
    assert_eq!(value(&s), "1234");
}

#[test]
fn js_places_the_selection_in_utf16_units() {
    let mut s = focused_input("a😀b");
    let args = [json!(0), json!(null), json!(1), json!(3)];
    s.input_command(30, "setTextAndSelection", &args);
    assert_eq!(selection(&s), Some((1, 5)), "the emoji, in bytes");
    assert_eq!(value(&s), "a😀b");
}

#[test]
fn a_secure_field_paints_bullets_and_keeps_its_text_off_the_clipboard() {
    let input = MutInput {
        secure: true,
        ..editable()
    };
    let mut s = focused(input, "pàss");
    assert_eq!(painted(&s), "••••");
    s.edit_input(30, &Key::SelectAll);
    assert!(s.edit_input(30, &Key::Copy).unwrap().copy.is_none());
    let cut = s.edit_input(30, &Key::Cut).unwrap();
    assert!(cut.copy.is_none() && cut.text.is_none());
    // The caret counts characters, whatever their byte length.
    s.edit_input(30, &Key::Left);
    s.edit_input(30, &Key::Right);
    s.edit_input(30, &Key::Right);
    assert_eq!(caret(&s), 3);
}

#[test]
fn max_length_cuts_typing_and_pasting_in_utf16_units() {
    let input = MutInput {
        max_length: Some(4),
        ..editable()
    };
    let mut s = focused(input, "abc");
    assert!(
        s.insert_input_text(30, "😀").is_none(),
        "needs two units, has one"
    );
    assert_eq!(s.insert_input_text(30, "xyz").as_deref(), Some("abcx"));
    assert!(s.edit_input(30, &Key::Char('!')).unwrap().text.is_none());
    s.edit_input(30, &Key::SelectAll);
    assert_eq!(s.insert_input_text(30, "12345").as_deref(), Some("1234"));
}

#[test]
fn a_read_only_field_can_be_copied_but_not_edited() {
    let mut s = focused(MutInput::default(), "hello");
    assert!(s.edit_input(30, &Key::Backspace).unwrap().text.is_none());
    assert!(s.insert_input_text(30, "x").is_none());
    s.edit_input(30, &Key::SelectAll);
    let cut = s.edit_input(30, &Key::Cut).unwrap();
    assert_eq!((cut.copy.as_deref(), cut.text), (Some("hello"), None));
}

#[test]
fn a_grapheme_moves_and_deletes_as_one() {
    let mut s = focused_input("a👩‍👧e\u{301}");
    s.edit_input(30, &Key::Backspace);
    assert_eq!(value(&s), "a👩‍👧");
    s.edit_input(30, &Key::Left);
    assert_eq!(caret(&s), 1);
    s.edit_input(30, &Key::Delete);
    assert_eq!(value(&s), "a");
}

#[test]
fn only_a_multiline_field_takes_line_breaks() {
    let mut s = focused_input("");
    assert_eq!(s.insert_input_text(30, "a\nb").as_deref(), Some("ab"));
    let input = MutInput {
        multiline: true,
        submit: SubmitBehavior::Newline,
        ..editable()
    };
    let mut s = focused(input, "");
    assert_eq!(s.input_submit(30), Some(SubmitBehavior::Newline));
    assert_eq!(s.insert_input_text(30, "a\nb").as_deref(), Some("a\nb"));
}

#[test]
fn line_keys_follow_the_laid_out_lines() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\ntwo\nthree");
    let mut press = |key: Key| {
        s.edit_input(30, &key);
        caret(&s)
    };
    assert_eq!(press(Key::Home), 8, "start of the last line");
    assert_eq!(press(Key::Up), 4);
    assert_eq!(press(Key::End), 7);
    assert_eq!(press(Key::Up), 3);
    assert_eq!(press(Key::Up), 0, "above the first line");
    press(Key::Down);
    press(Key::Down);
    assert_eq!(press(Key::Down), 13, "below the last line");
    press(Key::SelectUp);
    assert_eq!(
        selection(&s),
        Some((7, 13)),
        "from the line above to the end"
    );
}

#[test]
fn the_caret_stands_on_the_line_it_belongs_to() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\n");
    let (geometry, line_height) = s.input_caret(30).unwrap();
    assert_eq!(geometry.caret, (0.0, line_height), "after a line break");
    s.edit_input(30, &Key::SelectAll);
    let (geometry, _) = s.input_caret(30).unwrap();
    assert_eq!(geometry.selection.len(), 1);
    assert!(geometry.selection[0][2] > 0.0);
}

#[test]
fn a_click_places_the_caret_at_the_nearest_character() {
    let mut s = focused_input("hello");
    s.prepare_frame();
    s.place_caret(30, [1000.0, 5.0], false);
    assert_eq!(caret(&s), 5);
    s.ensure_provider_layout();
    s.place_caret(30, [0.0, 5.0], false);
    assert_eq!(caret(&s), 0);
}

#[test]
fn composed_text_shows_underlined_and_counts_only_once_committed() {
    let mut s = focused_input("ab");
    s.edit_input(30, &Key::Left);
    s.compose(30, "に", Some((3, 3)));
    assert_eq!(painted(&s), "aにb");
    assert_eq!(s.input_text(30).unwrap(), "ab", "JS sees nothing yet");
    let runs = &s.nodes[&30].text.as_ref().unwrap().runs;
    let underlined: Vec<_> = runs
        .iter()
        .filter(|run| run.deco & 1 != 0)
        .map(|run| (run.at, run.len))
        .collect();
    assert_eq!(underlined, [(1, 3)]);

    // The input method clears what it composed, then commits.
    s.compose(30, "", None);
    assert_eq!(painted(&s), "ab");
    assert_eq!(s.insert_input_text(30, "日").as_deref(), Some("a日b"));
    assert_eq!(caret(&s), 4);
}

#[test]
fn composed_text_stands_in_for_the_selection() {
    let mut s = focused_input("abc");
    s.edit_input(30, &Key::SelectAll);
    s.compose(30, "nihao", Some((0, 2)));
    assert_eq!(painted(&s), "nihao");
    // The part the input method points out is marked.
    let (geometry, _) = s.input_caret(30).unwrap();
    assert_eq!(geometry.selection.len(), 1);
    assert_eq!(s.finish_composing(30).as_deref(), Some("nihao"));
    assert_eq!(s.finish_composing(30), None);
}

#[test]
fn an_empty_field_shows_what_is_composed_instead_of_its_placeholder() {
    let input = MutInput {
        placeholder: "name".into(),
        ..editable()
    };
    let mut s = focused(input, "");
    assert_eq!(painted(&s), "name");
    s.compose(30, "´", Some((2, 2)));
    assert_eq!(painted(&s), "´");
    s.compose(30, "", None);
    assert_eq!(painted(&s), "name");
}

#[test]
fn only_a_field_that_shows_its_text_takes_an_input_method() {
    let area = |input| {
        let mut s = focused(input, "a");
        s.ensure_provider_layout();
        s.composition_target()
    };
    let (tag, [x, _, _, h]) = area(editable()).unwrap();
    assert_eq!(tag, 30);
    assert!(x > 0.0 && h > 0.0, "at the caret, after the text");
    assert!(area(MutInput::default()).is_none(), "read-only");
    assert!(area(MutInput {
        secure: true,
        ..editable()
    })
    .is_none());
}

#[test]
fn a_value_javascript_sets_keeps_the_caret_s_distance_from_the_end() {
    let input = |value: &str, caret| {
        let mut state = InputState::default();
        state.raw = value.into();
        state.caret = caret;
        state
    };
    let set = |state: InputState, value: &str| {
        let next = InputState::from_props(&MutInput::default(), Some(&text(value)), Some(state));
        (next.raw.clone(), next.caret)
    };
    assert_eq!(set(input("", 0), "ada@example.com").1, 15);
    // A formatter that adds a character before the caret.
    assert_eq!(set(input("1234", 4), "123-4"), ("123-4".into(), 5));
    assert_eq!(set(input("abxcd", 3), "abcd"), ("abcd".into(), 2));
    assert_eq!(set(input("abc", 0), "é").1, 0);
}

const LONG: &str = "a value much longer than the two hundred pixels of its field";

/// Prepares a frame and gives the text back, as the painter does.
fn frame(s: &mut FabricState) {
    let (texts, tags, ..) = s.prepare_frame();
    s.restore_texts(texts, &tags);
}

/// Where the text of the focused field starts, relative to its box, and the
/// caret's rect.
fn shown(s: &mut FabricState) -> ([f32; 2], [f32; 4]) {
    frame(s);
    let flat = s.flat.as_ref().unwrap();
    (flat.paint.texts[0].origin(), flat.caret.unwrap())
}

#[test]
fn a_long_value_stays_on_one_line_and_moves_with_the_caret() {
    let mut s = focused_input("");
    s.insert_input_text(30, LONG);
    let ([x, _], caret) = shown(&mut s);
    assert!(x < -50.0, "the end shows, not the start: {x}");
    assert!((caret[0] + caret[2] - FRAME[2]).abs() < 0.01, "{caret:?}");
    assert!(caret[1] + caret[3] <= FRAME[3], "in the field: {caret:?}");

    // Back a little: the caret moves, the text does not.
    s.edit_input(30, &Key::Left);
    let ([same, _], caret) = shown(&mut s);
    assert_eq!(same, x);
    assert!(caret[0] < FRAME[2] - 2.0);

    s.edit_input(30, &Key::Home);
    assert_eq!(shown(&mut s).0[0], 0.0);

    s.edit_input(30, &Key::End);
    shown(&mut s);
    s.set_focused(None);
    frame(&mut s);
    let texts = &s.flat.as_ref().unwrap().paint.texts;
    assert_eq!(texts[0].origin()[0], 0.0, "the start, without the focus");
}

#[test]
fn a_single_line_sits_in_the_middle_of_its_box() {
    let mut s = focused_input("hello");
    let ([_, y], caret) = shown(&mut s);
    let below = FRAME[3] - (y + caret[3]);
    assert!(
        y > 1.0 && (y - below).abs() <= 1.0,
        "{y} above, {below} below"
    );
}

#[test]
fn a_drag_selects_and_a_click_drops_the_selection() {
    let mut s = focused_input("hello");
    s.prepare_frame();
    s.place_caret(30, [0.0, 5.0], false);
    s.place_caret(30, [1000.0, 5.0], true);
    let selection = |s: &FabricState| s.nodes[&30].input.as_ref().unwrap().selection();
    assert_eq!(selection(&s), Some((0, 5)));
    s.prepare_frame();
    s.place_caret(30, [0.0, 5.0], true);
    assert_eq!(selection(&s), None);
    s.place_caret(30, [1000.0, 5.0], false);
    assert_eq!(selection(&s), None);
}

fn undo(s: &mut FabricState) -> Option<String> {
    s.edit_input(30, &Key::Undo).and_then(|edit| edit.text)
}

fn redo(s: &mut FabricState) -> Option<String> {
    s.edit_input(30, &Key::Redo).and_then(|edit| edit.text)
}

#[test]
fn undo_takes_back_a_run_of_typing_and_redo_restores_it() {
    let mut s = focused_input("");
    type_text(&mut s, "hello");
    assert_eq!(undo(&mut s).as_deref(), Some(""));
    assert_eq!(undo(&mut s), None, "the run was one step");
    assert_eq!(redo(&mut s).as_deref(), Some("hello"));
    assert_eq!(caret(&s), 5, "redo leaves the caret where the edit left it");
}

#[test]
fn a_space_after_a_word_starts_the_next_step() {
    let mut s = focused_input("");
    type_text(&mut s, "hello world");
    assert_eq!(undo(&mut s).as_deref(), Some("hello"));
    assert_eq!(undo(&mut s).as_deref(), Some(""));
}

#[test]
fn a_caret_move_ends_a_run_of_typing() {
    let mut s = focused_input("");
    type_text(&mut s, "ab");
    s.edit_input(30, &Key::Left);
    type_text(&mut s, "c");
    assert_eq!(value(&s), "acb");
    assert_eq!(
        undo(&mut s).as_deref(),
        Some("ab"),
        "the step after the move"
    );
    assert_eq!(undo(&mut s).as_deref(), Some(""), "the run before it");
}

#[test]
fn paste_and_typing_are_steps_of_their_own() {
    let mut s = focused_input("");
    s.insert_input_text(30, "ab");
    s.insert_input_text(30, "cd");
    type_text(&mut s, "e");
    assert_eq!(undo(&mut s).as_deref(), Some("abcd"));
    assert_eq!(undo(&mut s).as_deref(), Some("ab"));
    assert_eq!(undo(&mut s).as_deref(), Some(""));
}

#[test]
fn a_run_of_deleting_is_one_step_apart_from_typing() {
    let mut s = focused_input("");
    type_text(&mut s, "abc");
    s.edit_input(30, &Key::Backspace);
    s.edit_input(30, &Key::Backspace);
    assert_eq!(value(&s), "a");
    assert_eq!(undo(&mut s).as_deref(), Some("abc"));
    assert_eq!(undo(&mut s).as_deref(), Some(""));
}

#[test]
fn a_new_edit_after_undo_discards_the_redo_steps() {
    let mut s = focused_input("");
    type_text(&mut s, "ab");
    assert_eq!(undo(&mut s).as_deref(), Some(""));
    type_text(&mut s, "x");
    assert_eq!(redo(&mut s), None);
    assert_eq!(value(&s), "x");
}

#[test]
fn undo_keeps_at_most_one_hundred_steps() {
    let mut s = focused_input("");
    for _ in 0..120 {
        s.insert_input_text(30, "x");
    }
    let mut steps = 0;
    while undo(&mut s).is_some() {
        steps += 1;
    }
    assert_eq!(steps, 100);
    assert_eq!(value(&s), "x".repeat(20));
}

#[test]
fn a_controlled_echo_of_the_value_keeps_the_history() {
    let mut s = focused_input("ab");
    type_text(&mut s, "c");
    rerender(&mut s, "abc", 1);
    assert_eq!(undo(&mut s).as_deref(), Some("ab"));
    rerender(&mut s, "ab", 2);
    assert_eq!(value(&s), "ab");
}

#[test]
fn a_value_javascript_sets_clears_the_history() {
    let mut s = focused_input("ab");
    type_text(&mut s, "c");
    rerender(&mut s, "XYZ", 1);
    assert_eq!(value(&s), "XYZ");
    assert_eq!(undo(&mut s), None);
}

#[test]
fn a_secure_field_keeps_no_undo_history() {
    let input = MutInput {
        secure: true,
        ..editable()
    };
    let mut s = focused(input, "");
    type_text(&mut s, "abc");
    assert_eq!(undo(&mut s), None);
    assert_eq!(value(&s), "abc");
}

#[test]
fn composed_text_makes_a_step_only_once_committed() {
    let mut s = focused_input("ab");
    s.compose(30, "に", None);
    assert_eq!(undo(&mut s), None, "nothing is committed yet");
    assert_eq!(s.finish_composing(30).as_deref(), Some("abに"));
    assert_eq!(undo(&mut s).as_deref(), Some("ab"));
}

#[test]
fn word_moves_step_over_accents_emoji_and_cjk() {
    // Byte offsets: "café" 0..5, "日" 6..9, "本" 9..12, "😀" 13..17, "ok" 18..20.
    let mut s = focused_input("café 日本 😀 ok");
    assert_eq!(caret(&s), 20);
    s.edit_input(30, &Key::WordLeft);
    assert_eq!(caret(&s), 18, "the emoji and spaces are skipped");
    s.edit_input(30, &Key::WordLeft);
    assert_eq!(caret(&s), 9, "one ideograph is one word");
    s.edit_input(30, &Key::WordLeft);
    assert_eq!(caret(&s), 6);
    s.edit_input(30, &Key::WordLeft);
    assert_eq!(caret(&s), 0, "the accented word is one word");
    s.edit_input(30, &Key::WordRight);
    assert_eq!(caret(&s), 5, "a move right lands at a word's end");
    s.edit_input(30, &Key::WordRight);
    assert_eq!(caret(&s), 9);
    s.edit_input(30, &Key::WordRight);
    assert_eq!(caret(&s), 12);
}

#[test]
fn word_selection_and_deletion_use_the_same_boundaries() {
    let mut s = focused_input("café 日本 😀 ok");
    s.edit_input(30, &Key::SelectWordLeft);
    assert_eq!(selection(&s), Some((18, 20)));
    s.edit_input(30, &Key::DeleteWordBack);
    assert_eq!(value(&s), "café 日本 😀 ");
    s.edit_input(30, &Key::DeleteWordBack);
    assert_eq!(value(&s), "café 日");
    s.edit_input(30, &Key::Home);
    s.edit_input(30, &Key::DeleteWordForward);
    assert_eq!(
        value(&s),
        " 日",
        "forward to the end of the word after the caret"
    );
}

#[test]
fn a_secure_field_has_one_word_the_whole_value() {
    let input = MutInput {
        secure: true,
        ..editable()
    };
    let mut s = focused(input, "two words");
    s.edit_input(30, &Key::WordLeft);
    assert_eq!(caret(&s), 0);
    s.edit_input(30, &Key::WordRight);
    assert_eq!(caret(&s), 9);
    s.edit_input(30, &Key::SelectWordLeft);
    assert_eq!(selection(&s), Some((0, 9)));
    s.edit_input(30, &Key::DeleteWordBack);
    assert_eq!(value(&s), "");
}

#[test]
fn cmd_backspace_deletes_to_the_line_start() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\ntwo");
    s.edit_input(30, &Key::DeleteToLineStart);
    assert_eq!(value(&s), "one\n");
    s.edit_input(30, &Key::TextStart);
    assert_eq!(caret(&s), 0);
    s.edit_input(30, &Key::TextEnd);
    assert_eq!(caret(&s), 4);
}

#[test]
fn a_double_click_selects_the_word_under_the_pointer() {
    let mut s = focused_input("hello world");
    s.prepare_frame();
    s.press_text(Some(30), [1000.0, 5.0], 2, false);
    assert_eq!(selection(&s), Some((6, 11)), "the last word");
    s.press_text(Some(30), [0.0, 5.0], 2, false);
    assert_eq!(selection(&s), Some((0, 5)), "the first word");
}

#[test]
fn a_drag_after_a_double_click_selects_whole_words() {
    let mut s = focused_input("hello world");
    s.prepare_frame();
    let first = [0.0, 5.0];
    let drag = s.press_text(Some(30), first, 2, false).unwrap();
    // macOS reports a move with the release, where the press was.
    s.drag_text(drag, first);
    assert_eq!(selection(&s), Some((0, 5)));
    s.drag_text(drag, [1000.0, 5.0]);
    assert_eq!(selection(&s), Some((0, 11)));
    s.drag_text(drag, first);
    assert_eq!(selection(&s), Some((0, 5)), "back to the word clicked");

    let drag = s.press_text(Some(30), [1000.0, 5.0], 2, false).unwrap();
    s.drag_text(drag, first);
    assert_eq!(selection(&s), Some((0, 11)), "the word clicked stays in");
    assert_eq!(caret(&s), 0);

    // A value set meanwhile may be shorter.
    rerender(&mut s, "hé", 0);
    s.prepare_frame();
    s.drag_text(drag, [1000.0, 5.0]);
    assert_eq!(selection(&s), Some((0, "hé".len())));
}

#[test]
fn a_triple_click_selects_the_line_or_the_whole_one_line_value() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\ntwo");
    s.prepare_frame();
    s.press_text(Some(30), [1000.0, 1000.0], 3, false);
    assert_eq!(selection(&s), Some((4, 7)), "the last line");

    let mut s = focused_input("hello world");
    s.prepare_frame();
    s.press_text(Some(30), [0.0, 5.0], 3, false);
    assert_eq!(selection(&s), Some((0, 11)));
}

#[test]
fn a_multiline_field_scrolls_its_text_by_the_wheel_then_hands_over() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\ntwo\nthree\nfour\nfive\nsix");
    // The focused field first shows its caret, at the end of the text.
    frame(&mut s);
    assert!(s.scroll_input_by(30, -1000.0), "back to the start");
    assert!(
        !s.scroll_input_by(30, -10.0),
        "at the start the wheel goes on"
    );
    assert!(s.scroll_input_by(30, 1000.0), "down to the end");
    assert!(!s.scroll_input_by(30, 10.0), "at the end the wheel goes on");
}

#[test]
fn a_single_line_field_does_not_take_the_wheel() {
    let mut s = focused_input("hello");
    frame(&mut s);
    assert!(!s.scroll_input_by(30, 10.0));
}

#[test]
fn a_wheel_scroll_is_not_undone_until_the_caret_moves() {
    let input = MutInput {
        multiline: true,
        ..editable()
    };
    let mut s = focused(input, "one\ntwo\nthree\nfour\nfive\nsix");
    let (at_caret, _) = shown(&mut s);
    assert!(s.scroll_input_by(30, -20.0));
    let (wheeled, _) = shown(&mut s);
    assert!(wheeled[1] > at_caret[1], "the text moved down, not back");
    s.edit_input(30, &Key::Char('!'));
    let (typed, _) = shown(&mut s);
    assert_eq!(typed, at_caret, "typing brings the caret back into view");
}
