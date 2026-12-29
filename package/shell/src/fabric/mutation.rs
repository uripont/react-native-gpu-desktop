//! Owned form of a mounting mutation: the input to the apply path. One
//! struct mirrors the C ABI record (`RnGpuMutation`); `wire` converts.

use accesskit::Toggled;

use super::SvgElement;
use crate::paint::color::Color;
use crate::scene::BorderStyle;
use crate::text::{Fit, Paragraph, TextRun};

/// What a mutation does to the retained tree (RnGpuMutationKind).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum MutationKind {
    #[default]
    Create,
    Delete,
    Insert,
    Remove,
    Update,
}

#[derive(Clone)]
pub struct Mutation {
    pub kind: MutationKind,
    pub tag: i32,
    /// Insert and Remove: the parent, and the child's index in it.
    pub parent: i32,
    pub index: i32,
    /// Colors are ARGB; a zero alpha paints nothing.
    pub bg: u32,
    /// Top, right, bottom, left, like the widths.
    pub border_colors: [u32; 4],
    pub border_style: BorderStyle,
    pub opacity: f32,
    /// Top, right, bottom, left.
    pub border_widths: [f32; 4],
    /// Top left, top right, bottom right, bottom left.
    pub radii: [f32; 4],
    /// x, y, width, height relative to the parent.
    pub frame: [f32; 4],
    /// Left, top, right, bottom.
    pub content_insets: [f32; 4],
    pub text: Option<MutText>,
    pub image: Option<MutImage>,
    pub input: Option<MutInput>,
    pub webview: Option<MutWebView>,
    pub gpu: Option<MutGpuViewport>,
    pub svg: Option<SvgElement>,
    /// Node clips its children to its bounds (overflow hidden/scroll,
    /// or a ScrollView, which always clips).
    pub clips: bool,
    /// Node is a ScrollView: the render side owns its scroll offset.
    pub is_scroll: bool,
    /// A ScrollView's `contentOffset` prop.
    pub content_offset: [f32; 2],
    pub pointer_events: PointerEvents,
    /// Accessibility semantics (RN AccessibilityProps); absent for the
    /// common decorative node.
    pub a11y: Option<MutA11y>,
    /// RN `cursor` style (react::Cursor enum order; 0 = auto).
    pub cursor: u8,
    /// 2D affine (a, b, c, d, tx, ty) about the node's center; None for
    /// the identity.
    pub transform: Option<[f32; 6]>,
    /// `transformOrigin`, from the node's center: `transform` has it already.
    pub transform_origin: [f32; 2],
    /// Drop shadow (boxShadow or the iOS-style props).
    pub shadow: Option<MutShadow>,
    /// A line around the box, outside the layout.
    pub outline: Option<MutOutline>,
    /// Host-drawn widget (Switch, ActivityIndicator) or the modal layer.
    pub widget: Option<MutWidget>,
    /// Background-image gradients, first layer on top. Painted over the
    /// background color.
    pub gradients: Vec<MutGradient>,
}

impl Default for Mutation {
    /// An opaque, empty, undecorated view.
    fn default() -> Self {
        Mutation {
            kind: MutationKind::default(),
            tag: 0,
            parent: 0,
            index: 0,
            bg: 0,
            border_colors: [0; 4],
            border_style: BorderStyle::Solid,
            opacity: 1.0,
            border_widths: [0.0; 4],
            radii: [0.0; 4],
            frame: [0.0; 4],
            content_insets: [0.0; 4],
            text: None,
            image: None,
            input: None,
            webview: None,
            gpu: None,
            svg: None,
            clips: false,
            is_scroll: false,
            content_offset: [0.0; 2],
            pointer_events: PointerEvents::Auto,
            a11y: None,
            cursor: 0,
            transform: None,
            transform_origin: [0.0; 2],
            shadow: None,
            outline: None,
            widget: None,
            gradients: Vec::new(),
        }
    }
}

/// A CSS length in a gradient: px, or a percent of the box side it is
/// measured against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MutLength {
    Px(f32),
    Percent(f32),
}

/// One CSS color stop. A stop with no color is a transition hint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MutStop {
    pub color: Option<Color>,
    pub position: Option<MutLength>,
}

/// Which way a linear gradient runs: an angle in degrees (0 points up) or
/// one of the four corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MutDirection {
    Angle(f32),
    ToTopRight,
    ToBottomRight,
    ToTopLeft,
    ToBottomLeft,
}

/// The ending shape's size of a radial gradient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MutRadialSize {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
    Explicit(MutLength, MutLength),
}

/// Where a radial gradient is centered, from the sides it is set against.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MutRadialPosition {
    pub left: Option<MutLength>,
    pub top: Option<MutLength>,
    pub right: Option<MutLength>,
    pub bottom: Option<MutLength>,
}

/// One background-image layer.
#[derive(Clone, Debug, PartialEq)]
pub enum MutGradient {
    Linear {
        direction: MutDirection,
        stops: Vec<MutStop>,
    },
    Radial {
        circle: bool,
        size: MutRadialSize,
        position: MutRadialPosition,
        stops: Vec<MutStop>,
    },
}

/// RN `pointerEvents`: which part of a subtree the pointer can hit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PointerEvents {
    #[default]
    Auto,
    /// Neither the view nor its children.
    None,
    /// The children but not the view.
    BoxNone,
    /// The view but not its children.
    BoxOnly,
}

#[derive(Clone)]
pub struct MutGpuViewport {
    pub scene: String,
    pub command: String,
}

/// Native components the shell renders itself, plus those that change how
/// their children paint: the modal host, whose subtree is a layer above
/// everything, and the masked view.
#[derive(Clone, Copy, PartialEq)]
pub enum MutWidget {
    Switch {
        on: bool,
        disabled: bool,
        /// ARGB; 0 = platform default.
        on_color: u32,
        thumb_color: u32,
        off_color: u32,
    },
    Spinner {
        animating: bool,
        hides_when_stopped: bool,
        color: u32,
        size: f32,
    },
    Modal {
        transparent: bool,
    },
    /// Shows its other children only where the first one paints.
    Masked,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct MutShadow {
    pub argb: u32,
    pub offset: [f32; 2],
    pub opacity: f32,
    pub radius: f32,
    pub spread: f32,
}

/// RN `outline*`: a line `offset` px away from the box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MutOutline {
    pub argb: u32,
    pub style: BorderStyle,
    pub width: f32,
    pub offset: f32,
}

/// The semantic layer a host adapts per surface: keyboard traversal
/// (keyboard focus traversal), platform accessibility trees later.
#[derive(Clone, Default, PartialEq)]
pub struct MutA11y {
    /// RN `accessible`: an interactive element (Pressable, TextInput
    /// set it by default). Takes keyboard focus in traversal.
    pub focus: bool,
    /// accessibilityElementsHidden or importantForAccessibility=
    /// no-hide-descendants: the subtree is skipped by traversal.
    pub hidden: bool,
    /// accessibilityState.disabled: focusable but skipped.
    pub disabled: bool,
    /// The rest of accessibilityState; none where the app gives nothing.
    pub checked: Option<Toggled>,
    pub selected: bool,
    pub expanded: Option<bool>,
    /// RN accessibilityRole vocabulary (button, link, header, ...).
    pub role: String,
    pub label: String,
}

impl MutA11y {
    /// Whether `accessible` makes the node a keyboard stop. RN's
    /// <Text> is accessible by default (the bundle resolves as iOS,
    /// where static text is an element a screen reader reads), which
    /// marks it readable, not activatable: a text node is a stop only
    /// when its role says it acts. A pressable Text without a role gets
    /// "link" from RN, so links stay reachable.
    pub fn takes_focus(&self, is_text: bool) -> bool {
        self.focus && (!is_text || interactive_role(&self.role))
    }
}

/// RN accessibilityRole values that name something a user activates.
fn interactive_role(role: &str) -> bool {
    matches!(
        role,
        "button"
            | "link"
            | "togglebutton"
            | "imagebutton"
            | "checkbox"
            | "radio"
            | "switch"
            | "tab"
            | "menuitem"
            | "combobox"
            | "adjustable"
            | "spinbutton"
            | "search"
            | "keyboardkey"
    )
}

#[derive(Clone)]
pub struct MutText {
    pub content: String,
    pub size: f32,
    pub weight: u16,
    pub line_height: f32,
    pub argb: u32,
    /// Rich text: one run per nested <Text> span (Fabric
    /// AttributedString fragment), in order, covering `content`. Empty when
    /// the paragraph is one uniform run, which is the common case: the
    /// fields above then describe the whole string.
    pub runs: Vec<TextRun>,
    pub paragraph: Paragraph,
    /// `adjustsFontSizeToFit`.
    pub fit: Option<Fit>,
    /// The mouse selects it, for the clipboard.
    pub selectable: bool,
}

/// TextInput props the host acts on. The value rides `Mutation::text`.
#[derive(Clone, Default)]
pub struct MutInput {
    /// Placeholder text shown while the value is empty.
    pub placeholder: String,
    pub placeholder_argb: u32,
    pub multiline: bool,
    /// `secureTextEntry`: the value is painted as bullets and never leaves
    /// through the clipboard or the accessibility tree.
    pub secure: bool,
    /// False for `editable={false}` and `readOnly`.
    pub editable: bool,
    pub auto_focus: bool,
    pub submit: SubmitBehavior,
    /// `maxLength` in UTF-16 units, as JS counts them.
    pub max_length: Option<usize>,
    /// The native change count JS had seen when it rendered this value.
    pub event_count: i32,
}

/// What Enter does in a TextInput (`submitBehavior`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SubmitBehavior {
    Submit,
    #[default]
    BlurAndSubmit,
    Newline,
}

#[derive(Clone)]
pub struct MutImage {
    pub source: crate::scene::ImageSource,
    /// ImageResizeMode: 0 cover, 1 contain, 2 stretch, 3 center,
    /// 4 repeat, 5 none.
    pub resize_mode: u8,
    pub tint: u32,
}

#[derive(Clone)]
pub struct MutWebView {
    /// Source URI. The webview manager owns the engine.
    pub uri: String,
}

#[cfg(test)]
mod tests {
    use super::MutA11y;

    #[test]
    fn plain_text_is_not_a_tab_stop() {
        let accessible = |role: &str| MutA11y {
            focus: true,
            role: role.into(),
            ..Default::default()
        };
        // RN <Text> (accessible by default, no role): readable only.
        assert!(!accessible("").takes_focus(true));
        assert!(!accessible("header").takes_focus(true));
        // A pressable Text (RN gives it "link"), and a Pressable view.
        assert!(accessible("link").takes_focus(true));
        assert!(accessible("").takes_focus(false));
        assert!(!MutA11y::default().takes_focus(false));
    }
}
