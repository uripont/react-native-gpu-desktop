//! Pure translation of winit input (the upstream event types) into the
//! runner's vocabulary: key events to editing and navigation keys, wheel
//! deltas to logical pixels,
//! and the RN `cursor` style to a winit cursor icon. Nothing here touches
//! a window or the GPU, so the mappings are unit-tested directly.

use winit::{
    event::MouseScrollDelta,
    keyboard::{
        Key as WKey, KeyCode, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey, SmolStr,
    },
    window::CursorIcon,
};

use crate::input::keys::Key;

/// The shortcuts people expect of the system. Only this file reads the
/// modifier keys: everything after it sees `Key`s, so the editing code and
/// its tests are the same everywhere.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // Each system uses one (`platform::SHORTCUTS`); the tests, both.
pub(crate) enum Shortcuts {
    /// macOS: Cmd for commands and for the ends of the line and the text,
    /// Option for words.
    Mac,
    /// Windows and Linux: Ctrl for commands, words and the ends of the text.
    Pc,
}

impl Shortcuts {
    /// The command modifier: copy, paste, undo, select all.
    pub(crate) fn command(self, mods: ModifiersState) -> bool {
        match self {
            Self::Mac => mods.super_key(),
            Self::Pc => mods.control_key(),
        }
    }

    /// Cmd on macOS: Left and Right go to the line's ends, Up and Down to the
    /// text's, and Backspace deletes to the line's start.
    fn cmd_moves(self, mods: ModifiersState) -> bool {
        self == Self::Mac && mods.super_key()
    }

    /// Option on macOS, Ctrl elsewhere: moves and deletes by word.
    fn word(self, mods: ModifiersState) -> bool {
        match self {
            Self::Mac => mods.alt_key(),
            Self::Pc => mods.control_key(),
        }
    }

    /// Home and End with this modifier go to the text's ends: Cmd on macOS,
    /// Ctrl elsewhere.
    fn text_ends(self, mods: ModifiersState) -> bool {
        self.command(mods)
    }
}

/// A key pressed or released, with what winit says of it.
pub(crate) struct KeyInput {
    pub(crate) logical: WKey,
    pub(crate) physical: PhysicalKey,
    pub(crate) text: Option<SmolStr>,
    pub(crate) mods: ModifiersState,
    pub(crate) down: bool,
    pub(crate) repeat: bool,
}

impl KeyInput {
    /// A press by the key's W3C name, after its modifiers: `a`, `Shift+Tab`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        // The last character can be a plus itself.
        let last = name.char_indices().next_back()?.0;
        let (mods, key) = match name[..last].rfind('+') {
            Some(at) => (&name[..at], &name[at + 1..]),
            None => ("", name),
        };
        let mods = mods.split('+').filter(|m| !m.is_empty());
        let mods = mods.map(|m| match m {
            "Shift" => Some(ModifiersState::SHIFT),
            "Ctrl" => Some(ModifiersState::CONTROL),
            "Alt" => Some(ModifiersState::ALT),
            "Meta" => Some(ModifiersState::SUPER),
            _ => None,
        });
        let named = [
            NamedKey::Enter,
            NamedKey::Escape,
            NamedKey::Tab,
            NamedKey::Space,
            NamedKey::Backspace,
            NamedKey::Delete,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::Home,
            NamedKey::End,
            NamedKey::PageUp,
            NamedKey::PageDown,
        ];
        let one = key.chars().count() == 1;
        Some(Self {
            logical: match named.into_iter().find(|n| format!("{n:?}") == key) {
                Some(named) => WKey::Named(named),
                None if one => WKey::Character(key.into()),
                None => return None,
            },
            physical: PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
            text: one.then(|| key.into()),
            mods: mods.collect::<Option<ModifiersState>>()?,
            down: true,
            repeat: false,
        })
    }
}

/// The W3C event of a key: winit names keys and their places as it does.
pub(super) fn key_event(input: &KeyInput) -> serde_json::Value {
    let mods = input.mods;
    let key = match &input.logical {
        WKey::Named(NamedKey::Space) => " ".into(),
        WKey::Named(NamedKey::Super) => "Meta".into(),
        WKey::Named(named) => format!("{named:?}"),
        WKey::Character(text) => text.to_string(),
        WKey::Dead(_) => "Dead".into(),
        WKey::Unidentified(_) => "Unidentified".into(),
    };
    let code = match input.physical {
        PhysicalKey::Code(KeyCode::SuperLeft) => "MetaLeft".into(),
        PhysicalKey::Code(KeyCode::SuperRight) => "MetaRight".into(),
        PhysicalKey::Code(code) => format!("{code:?}"),
        PhysicalKey::Unidentified(_) => String::new(),
    };
    serde_json::json!({
        "key": key,
        "code": code,
        "altKey": mods.alt_key(),
        "ctrlKey": mods.control_key(),
        "metaKey": mods.super_key(),
        "shiftKey": mods.shift_key(),
        "repeat": input.repeat,
        "isComposing": false,
    })
}

/// The keys for one pressed key event. `text` is the event's typed text, and
/// `mods` the modifier state, which `shortcuts` reads.
pub(super) fn key_events(
    logical: &WKey,
    text: Option<&str>,
    mods: ModifiersState,
    shortcuts: Shortcuts,
) -> Vec<Key> {
    match logical {
        WKey::Named(named) => match named_key(named, mods, shortcuts) {
            Some(key) => vec![key],
            None => typed(text),
        },
        WKey::Character(c) if shortcuts.command(mods) => {
            command_key(c.as_str(), mods.shift_key(), shortcuts)
        }
        _ => typed(text),
    }
}

/// The text a key press types: its characters, without control characters.
fn typed(text: Option<&str>) -> Vec<Key> {
    text.map(|t| {
        t.chars()
            .filter(|c| !c.is_control())
            .map(Key::Char)
            .collect()
    })
    .unwrap_or_default()
}

/// The key a named key press means. Shift turns a move into a selection.
fn named_key(named: &NamedKey, mods: ModifiersState, shortcuts: Shortcuts) -> Option<Key> {
    let shift = mods.shift_key();
    let moved = |plain: Key, selecting: Key| if shift { selecting } else { plain };
    let command = shortcuts.cmd_moves(mods);
    let word = shortcuts.word(mods);
    let text_ends = shortcuts.text_ends(mods);
    Some(match named {
        NamedKey::Enter => Key::Enter,
        NamedKey::Escape => Key::Escape,
        NamedKey::Space => Key::Char(' '),
        NamedKey::Tab if shift => Key::BackTab,
        NamedKey::Tab => Key::Tab,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::ArrowLeft if command => moved(Key::Home, Key::SelectHome),
        NamedKey::ArrowLeft if word => moved(Key::WordLeft, Key::SelectWordLeft),
        NamedKey::ArrowLeft => moved(Key::Left, Key::SelectLeft),
        NamedKey::ArrowRight if command => moved(Key::End, Key::SelectEnd),
        NamedKey::ArrowRight if word => moved(Key::WordRight, Key::SelectWordRight),
        NamedKey::ArrowRight => moved(Key::Right, Key::SelectRight),
        NamedKey::ArrowUp if command => moved(Key::TextStart, Key::SelectTextStart),
        NamedKey::ArrowUp => moved(Key::Up, Key::SelectUp),
        NamedKey::ArrowDown if command => moved(Key::TextEnd, Key::SelectTextEnd),
        NamedKey::ArrowDown => moved(Key::Down, Key::SelectDown),
        NamedKey::Home if text_ends => moved(Key::TextStart, Key::SelectTextStart),
        NamedKey::Home => moved(Key::Home, Key::SelectHome),
        NamedKey::End if text_ends => moved(Key::TextEnd, Key::SelectTextEnd),
        NamedKey::End => moved(Key::End, Key::SelectEnd),
        NamedKey::Backspace if command => Key::DeleteToLineStart,
        NamedKey::Backspace if word => Key::DeleteWordBack,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete if word => Key::DeleteWordForward,
        NamedKey::Delete => Key::Delete,
        _ => return None,
    })
}

/// The editing command a letter means with the command modifier. Redo is
/// Shift with Z; Windows and Linux also take Ctrl+Y.
fn command_key(letter: &str, shift: bool, shortcuts: Shortcuts) -> Vec<Key> {
    let key = match letter.to_lowercase().as_str() {
        "a" => Key::SelectAll,
        "c" => Key::Copy,
        "x" => Key::Cut,
        "v" => Key::Paste,
        "z" if shift => Key::Redo,
        "z" => Key::Undo,
        "y" if shortcuts == Shortcuts::Pc => Key::Redo,
        _ => return vec![],
    };
    vec![key]
}

/// A winit wheel delta as `(dx, dy, smooth)` in logical pixels. Wheel
/// notches (line deltas) get 40 px per line and are eased so a tick does
/// not jump; trackpads deliver pixel deltas with the OS's own momentum,
/// applied directly.
pub(crate) fn wheel_delta(delta: MouseScrollDelta, scale: f32) -> (f32, f32, bool) {
    match delta {
        MouseScrollDelta::LineDelta(dx, dy) => (dx * 40.0, dy * 40.0, true),
        MouseScrollDelta::PixelDelta(p) => (p.x as f32 / scale, p.y as f32 / scale, false),
    }
}

/// winit cursor for an RN `cursor` style value (react::Cursor order).
pub(crate) fn cursor_icon(c: u8) -> CursorIcon {
    use winit::window::CursorIcon as I;
    match c {
        1 => I::Alias,
        2 => I::AllScroll,
        3 => I::Cell,
        4 => I::ColResize,
        5 => I::ContextMenu,
        6 => I::Copy,
        7 => I::Crosshair,
        9 => I::EResize,
        10 => I::EwResize,
        11 => I::Grab,
        12 => I::Grabbing,
        13 => I::Help,
        14 => I::Move,
        15 => I::NeResize,
        16 => I::NeswResize,
        17 => I::NResize,
        18 => I::NsResize,
        19 => I::NwResize,
        20 => I::NwseResize,
        21 => I::NoDrop,
        23 => I::NotAllowed,
        24 => I::Pointer,
        25 => I::Progress,
        26 => I::RowResize,
        27 => I::SResize,
        28 => I::SeResize,
        29 => I::SwResize,
        30 => I::Text,
        32 => I::WResize,
        33 => I::Wait,
        34 => I::ZoomIn,
        35 => I::ZoomOut,
        _ => I::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    fn named(key: NamedKey) -> WKey {
        WKey::Named(key)
    }

    fn ch(text: &str) -> WKey {
        WKey::Character(text.into())
    }

    const NONE: ModifiersState = ModifiersState::empty();
    const SHIFT: ModifiersState = ModifiersState::SHIFT;
    const ALT: ModifiersState = ModifiersState::ALT;
    const CTRL: ModifiersState = ModifiersState::CONTROL;
    const CMD: ModifiersState = ModifiersState::SUPER;

    #[test]
    fn a_key_by_its_name() {
        let event = |name| KeyInput::named(name).map(|input| key_event(&input));
        let tab = event("Shift+Tab").unwrap();
        assert_eq!(
            (&tab["key"], &tab["shiftKey"]),
            (&"Tab".into(), &true.into())
        );
        assert_eq!(event("Ctrl++").unwrap()["key"], "+");
        assert_eq!(event("+").unwrap()["key"], "+");
        assert_eq!(event("Space").unwrap()["key"], " ");
        assert_eq!(event("é").unwrap()["key"], "é");
        for bad in ["", "Tabulator", "Hyper+a"] {
            assert_eq!(event(bad), None, "{bad}");
        }
    }

    #[test]
    fn navigation_keys_map_and_shift_selects_or_reverses() {
        let p = Shortcuts::Pc;
        assert_eq!(key_events(&named(NamedKey::Tab), None, NONE, p), [Key::Tab]);
        assert_eq!(
            key_events(&named(NamedKey::Tab), None, SHIFT, p),
            [Key::BackTab]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowLeft), None, NONE, p),
            [Key::Left]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowLeft), None, SHIFT, p),
            [Key::SelectLeft]
        );
        assert_eq!(
            key_events(&named(NamedKey::Home), None, SHIFT, p),
            [Key::SelectHome]
        );
        assert_eq!(key_events(&named(NamedKey::End), None, NONE, p), [Key::End]);
    }

    #[test]
    fn enter_and_space_are_keys_not_typed_text() {
        // Enter's text is a control character; it must not also type.
        let p = Shortcuts::Pc;
        assert_eq!(
            key_events(&named(NamedKey::Enter), Some("\r"), NONE, p),
            [Key::Enter]
        );
        assert_eq!(
            key_events(&named(NamedKey::Space), Some(" "), NONE, p),
            [Key::Char(' ')]
        );
    }

    #[test]
    fn command_letters_are_editing_commands_in_either_case() {
        assert_eq!(
            key_events(&ch("a"), Some("a"), CTRL, Shortcuts::Pc),
            [Key::SelectAll]
        );
        assert_eq!(key_events(&ch("C"), None, CMD, Shortcuts::Mac), [Key::Copy]);
        assert_eq!(key_events(&ch("x"), None, CTRL, Shortcuts::Pc), [Key::Cut]);
        assert_eq!(
            key_events(&ch("V"), None, CMD, Shortcuts::Mac),
            [Key::Paste]
        );
    }

    #[test]
    fn undo_and_redo_follow_each_platforms_shortcuts() {
        assert_eq!(key_events(&ch("z"), None, CMD, Shortcuts::Mac), [Key::Undo]);
        assert_eq!(
            key_events(&ch("Z"), None, CMD | SHIFT, Shortcuts::Mac),
            [Key::Redo]
        );
        assert_eq!(key_events(&ch("z"), None, CTRL, Shortcuts::Pc), [Key::Undo]);
        assert_eq!(
            key_events(&ch("z"), None, CTRL | SHIFT, Shortcuts::Pc),
            [Key::Redo]
        );
        assert_eq!(key_events(&ch("y"), None, CTRL, Shortcuts::Pc), [Key::Redo]);
        // Ctrl+Y is not redo on macOS, where it is not bound.
        assert!(key_events(&ch("y"), Some("y"), CMD, Shortcuts::Mac).is_empty());
    }

    #[test]
    fn letters_without_command_type_their_text() {
        assert_eq!(
            key_events(&ch("a"), Some("a"), NONE, Shortcuts::Mac),
            [Key::Char('a')]
        );
    }

    #[test]
    fn unassigned_command_letter_produces_nothing() {
        assert!(key_events(&ch("q"), Some("q"), CMD, Shortcuts::Mac).is_empty());
    }

    #[test]
    fn word_modifier_is_option_on_macos_and_ctrl_elsewhere() {
        let left = named(NamedKey::ArrowLeft);
        assert_eq!(
            key_events(&left, None, ALT, Shortcuts::Mac),
            [Key::WordLeft]
        );
        assert_eq!(key_events(&left, None, CTRL, Shortcuts::Mac), [Key::Left]);
        assert_eq!(
            key_events(&left, None, CTRL, Shortcuts::Pc),
            [Key::WordLeft]
        );
        assert_eq!(key_events(&left, None, ALT, Shortcuts::Pc), [Key::Left]);
        assert_eq!(
            key_events(
                &named(NamedKey::ArrowRight),
                None,
                ALT | SHIFT,
                Shortcuts::Mac
            ),
            [Key::SelectWordRight]
        );
    }

    #[test]
    fn word_deletes_use_the_word_modifier() {
        let back = named(NamedKey::Backspace);
        let forward = named(NamedKey::Delete);
        assert_eq!(
            key_events(&back, None, ALT, Shortcuts::Mac),
            [Key::DeleteWordBack]
        );
        assert_eq!(
            key_events(&forward, None, ALT, Shortcuts::Mac),
            [Key::DeleteWordForward]
        );
        assert_eq!(
            key_events(&back, None, CTRL, Shortcuts::Pc),
            [Key::DeleteWordBack]
        );
        assert_eq!(
            key_events(&forward, None, CTRL, Shortcuts::Pc),
            [Key::DeleteWordForward]
        );
        assert_eq!(
            key_events(&back, None, NONE, Shortcuts::Mac),
            [Key::Backspace]
        );
    }

    #[test]
    fn cmd_moves_to_line_and_text_ends_on_macos() {
        let p = Shortcuts::Mac;
        assert_eq!(
            key_events(&named(NamedKey::ArrowLeft), None, CMD, p),
            [Key::Home]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowRight), None, CMD | SHIFT, p),
            [Key::SelectEnd]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowUp), None, CMD, p),
            [Key::TextStart]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowDown), None, CMD | SHIFT, p),
            [Key::SelectTextEnd]
        );
        assert_eq!(
            key_events(&named(NamedKey::Backspace), None, CMD, p),
            [Key::DeleteToLineStart]
        );
        // Up and Down keep their meaning without the command.
        assert_eq!(
            key_events(&named(NamedKey::ArrowUp), None, NONE, p),
            [Key::Up]
        );
        assert_eq!(
            key_events(&named(NamedKey::ArrowUp), None, SHIFT, p),
            [Key::SelectUp]
        );
    }

    #[test]
    fn ctrl_home_and_end_reach_the_text_ends_elsewhere() {
        let p = Shortcuts::Pc;
        assert_eq!(
            key_events(&named(NamedKey::Home), None, CTRL, p),
            [Key::TextStart]
        );
        assert_eq!(
            key_events(&named(NamedKey::End), None, CTRL | SHIFT, p),
            [Key::SelectTextEnd]
        );
        assert_eq!(
            key_events(&named(NamedKey::Home), None, NONE, p),
            [Key::Home]
        );
        // Ctrl+Up does nothing special off macOS.
        assert_eq!(
            key_events(&named(NamedKey::ArrowUp), None, CTRL, p),
            [Key::Up]
        );
    }

    #[test]
    fn typed_text_drops_control_characters() {
        assert_eq!(
            key_events(&ch("h"), Some("h\u{7f}i\n"), NONE, Shortcuts::Mac),
            [Key::Char('h'), Key::Char('i')]
        );
    }

    #[test]
    fn line_wheel_deltas_are_scaled_and_eased() {
        assert_eq!(
            wheel_delta(MouseScrollDelta::LineDelta(0.5, -2.0), 2.0),
            (20.0, -80.0, true)
        );
    }

    #[test]
    fn pixel_wheel_deltas_are_logical_and_direct() {
        assert_eq!(
            wheel_delta(
                MouseScrollDelta::PixelDelta(PhysicalPosition::new(30.0, -12.0)),
                2.0
            ),
            (15.0, -6.0, false)
        );
    }

    #[test]
    fn cursor_style_maps_to_icon_with_default_for_unknown() {
        assert_eq!(cursor_icon(0), CursorIcon::Default);
        assert_eq!(cursor_icon(1), CursorIcon::Alias);
        assert_eq!(cursor_icon(24), CursorIcon::Pointer);
        assert_eq!(cursor_icon(30), CursorIcon::Text);
        // 8 is not assigned in react::Cursor.
        assert_eq!(cursor_icon(8), CursorIcon::Default);
        assert_eq!(cursor_icon(200), CursorIcon::Default);
    }
}
