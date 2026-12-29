//! Wire decoding of the C++ host's mounting mutations: the `repr(C)` layout
//! of one mutation and its text runs, `(pointer, length)` string reads and
//! the conversion into the owned `Mutation` the apply path consumes.
//! Pure data conversion; no calls into the C++ core happen here.

use std::ffi::{c_char, c_int};

use accesskit::Toggled;

use super::{
    MutA11y, MutDirection, MutGpuViewport, MutGradient, MutImage, MutInput, MutLength, MutOutline,
    MutRadialPosition, MutRadialSize, MutShadow, MutStop, MutText, MutWebView, MutWidget, Mutation,
    MutationKind, PointerEvents, SubmitBehavior, SvgElement,
};
use crate::paint::color::Color;
use crate::scene::{BorderStyle, ImageSource};
use crate::text::{
    EllipsisAt, Fit, FontFamily, Paragraph, TextAlign, TextRun, TextShadow, TextStyle,
};

/// One mounting mutation as the C++ host lays it out.
///
/// Invariant: the fields are private and there is no constructor, so the
/// only values are the ones the host passes to `cb_mutation`. Every
/// `(pointer, length)` pair in one is null or valid for reads of
/// `length` bytes until that callback returns.
#[repr(C)]
pub(super) struct RnGpuMutation {
    kind: c_int,
    tag: c_int,
    parent_tag: c_int,
    index: c_int,
    component: *const c_char,
    bg_argb: u32,
    border_argb: [u32; 4],
    border_style: c_int,
    text_argb: u32,
    opacity: f32,
    border_widths: [f32; 4],
    radii: [f32; 4],
    frame: [f32; 4],
    content_insets: [f32; 4],
    has_text: c_int,
    text: *const c_char,
    text_len: usize,
    font_size: f32,
    font_weight: c_int,
    line_height: f32,
    text_selectable: c_int,
    has_image: c_int,
    image_uri: *const c_char,
    image_uri_len: usize,
    image_resize_mode: c_int,
    image_tint_argb: u32,
    image_method: *const c_char,
    image_method_len: usize,
    image_headers: *const c_char,
    image_headers_len: usize,
    image_body: *const c_char,
    image_body_len: usize,
    has_input: c_int,
    placeholder: *const c_char,
    placeholder_len: usize,
    placeholder_argb: u32,
    input_multiline: c_int,
    input_secure: c_int,
    input_editable: c_int,
    input_auto_focus: c_int,
    input_submit: c_int,
    input_max_length: c_int,
    input_event_count: c_int,
    has_webview: c_int,
    webview_uri: *const c_char,
    webview_uri_len: usize,
    clips_content: c_int,
    is_scroll: c_int,
    content_offset: [f32; 2],
    pointer_events: c_int,
    accessible: c_int,
    a11y_hidden: c_int,
    a11y_disabled: c_int,
    a11y_checked: c_int,
    a11y_selected: c_int,
    a11y_expanded: c_int,
    a11y_role: *const c_char,
    a11y_role_len: usize,
    a11y_label: *const c_char,
    a11y_label_len: usize,
    cursor: c_int,
    has_transform: c_int,
    transform: [f32; 6],
    transform_origin: [f32; 2],
    shadow_argb: u32,
    shadow_offset: [f32; 2],
    shadow_opacity: f32,
    shadow_radius: f32,
    shadow_spread: f32,
    outline_argb: u32,
    outline_style: c_int,
    outline_width: f32,
    outline_offset: f32,
    widget: c_int,
    widget_on: c_int,
    widget_flag: c_int,
    widget_color: u32,
    widget_color2: u32,
    widget_color3: u32,
    widget_size: f32,
    text_runs: *const RnGpuTextRun,
    text_run_count: usize,
    paragraph: RnGpuParagraph,
    has_gpu_viewport: c_int,
    gpu_scene: *const c_char,
    gpu_scene_len: usize,
    gpu_command: *const c_char,
    gpu_command_len: usize,
    is_svg_element: c_int,
    svg_name: *const c_char,
    svg_name_len: usize,
    svg_attributes: *const c_char,
    svg_attributes_len: usize,
    bg_layers: *const RnGpuGradientLayer,
    bg_layer_count: usize,
    bg_stops: *const RnGpuGradientStop,
    bg_stop_count: usize,
}

/// A length in a gradient: a value and its unit (rngpu_fabric.h).
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct RnGpuGradientLength {
    value: f32,
    unit: c_int,
}

/// One color stop of a gradient (rngpu_fabric.h).
#[repr(C)]
pub(super) struct RnGpuGradientStop {
    argb: u32,
    has_color: c_int,
    position: f32,
    position_unit: c_int,
}

/// One background-image layer and its stops (rngpu_fabric.h).
#[repr(C)]
pub(super) struct RnGpuGradientLayer {
    kind: c_int,
    angle: f32,
    corner: c_int,
    circle: c_int,
    size_keyword: c_int,
    size_x: RnGpuGradientLength,
    size_y: RnGpuGradientLength,
    left: RnGpuGradientLength,
    top: RnGpuGradientLength,
    right: RnGpuGradientLength,
    bottom: RnGpuGradientLength,
    stop_start: usize,
    stop_count: usize,
}

/// A length from its value and unit codes (1 px, 2 percent; else none).
fn length_from_ffi(value: f32, unit: c_int) -> Option<MutLength> {
    match unit {
        1 => Some(MutLength::Px(value)),
        2 => Some(MutLength::Percent(value)),
        _ => None,
    }
}

/// An ARGB color, transparent ones included (a stop may be transparent;
/// argb_to_color would drop it).
fn color_from_argb(argb: u32) -> Color {
    let channel = |shift: u32| ((argb >> shift) & 0xff) as f32 / 255.0;
    Color([channel(16), channel(8), channel(0), channel(24)])
}

fn stop_from_ffi(s: &RnGpuGradientStop) -> MutStop {
    MutStop {
        color: (s.has_color != 0).then(|| color_from_argb(s.argb)),
        position: length_from_ffi(s.position, s.position_unit),
    }
}

/// One layer from its record and stops. None for a kind it does not know.
fn gradient_from_ffi(layer: &RnGpuGradientLayer, stops: Vec<MutStop>) -> Option<MutGradient> {
    let owned = |l: &RnGpuGradientLength| length_from_ffi(l.value, l.unit);
    match layer.kind {
        0 => {
            let direction = match layer.corner {
                1 => MutDirection::ToTopRight,
                2 => MutDirection::ToBottomRight,
                3 => MutDirection::ToTopLeft,
                4 => MutDirection::ToBottomLeft,
                _ => MutDirection::Angle(layer.angle),
            };
            Some(MutGradient::Linear { direction, stops })
        }
        1 => {
            let size = match layer.size_keyword {
                0 => MutRadialSize::ClosestSide,
                1 => MutRadialSize::FarthestSide,
                2 => MutRadialSize::ClosestCorner,
                4 => match (owned(&layer.size_x), owned(&layer.size_y)) {
                    (Some(x), Some(y)) => MutRadialSize::Explicit(x, y),
                    _ => MutRadialSize::FarthestCorner,
                },
                _ => MutRadialSize::FarthestCorner,
            };
            Some(MutGradient::Radial {
                circle: layer.circle != 0,
                size,
                position: MutRadialPosition {
                    left: owned(&layer.left),
                    top: owned(&layer.top),
                    right: owned(&layer.right),
                    bottom: owned(&layer.bottom),
                },
                stops,
            })
        }
        _ => None,
    }
}

/// The background gradients of a mutation, first layer on top. A layer
/// whose stop range is out of bounds is dropped.
///
/// # Safety
///
/// `m.bg_layers` and `m.bg_stops` must be null, or valid for their counts
/// for the duration of the mutation callback (rngpu_fabric.h).
unsafe fn gradients_from_ffi(m: &RnGpuMutation) -> Vec<MutGradient> {
    if m.bg_layers.is_null() || m.bg_layer_count == 0 {
        return Vec::new();
    }
    // SAFETY: non-null with a nonzero count, valid per this function's
    // contract.
    let layers = unsafe { std::slice::from_raw_parts(m.bg_layers, m.bg_layer_count) };
    let stops: &[RnGpuGradientStop] = if m.bg_stops.is_null() {
        &[]
    } else {
        // SAFETY: as above, for the stop array.
        unsafe { std::slice::from_raw_parts(m.bg_stops, m.bg_stop_count) }
    };
    layers
        .iter()
        .filter_map(|layer| {
            let range = stops.get(layer.stop_start..)?.get(..layer.stop_count)?;
            gradient_from_ffi(layer, range.iter().map(stop_from_ffi).collect())
        })
        .collect()
}

/// A paragraph's layout (rngpu_text_run.h documents each code).
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct RnGpuParagraph {
    align: c_int,
    max_lines: c_int,
    ellipsize: c_int,
    fit: c_int,
    minimum_font_scale: f32,
    minimum_font_size: f32,
}

impl RnGpuParagraph {
    pub(super) fn owned(self) -> Paragraph {
        Paragraph {
            align: match self.align {
                1 => TextAlign::Left,
                2 => TextAlign::Center,
                3 => TextAlign::Right,
                4 => TextAlign::Justify,
                _ => TextAlign::Natural,
            },
            max_lines: usize::try_from(self.max_lines).unwrap_or(0),
            ellipsis: match self.ellipsize {
                1 => EllipsisAt::Head,
                2 => EllipsisAt::Tail,
                3 => EllipsisAt::Middle,
                _ => EllipsisAt::Nowhere,
            },
            one_line: false,
        }
    }

    pub(super) fn fit(self) -> Option<Fit> {
        (self.fit != 0).then_some(Fit {
            min_scale: self.minimum_font_scale,
            min_size: self.minimum_font_size,
        })
    }
}

/// One attribute run of a paragraph (rngpu_text_run.h): a nested <Text>
/// span's own styling over a byte range of the mutation's text. Also
/// carried by the measurement callback so wrapping matches painting.
#[repr(C)]
pub(super) struct RnGpuTextRun {
    offset: usize,
    length: usize,
    font_size: f32,
    font_weight: c_int,
    italic: c_int,
    argb: u32,
    letter_spacing: f32,
    decoration: c_int,
    decoration_argb: u32,
    family: *const c_char,
    family_len: usize,
    transform: c_int,
    font_variant: c_int,
    background_argb: u32,
    shadow_argb: u32,
    shadow_offset: [f32; 2],
    shadow_radius: f32,
    attachment: c_int,
    attachment_size: [f32; 2],
}

/// A text to measure (rngpu_text_measure.h).
#[repr(C)]
pub(super) struct RnGpuText {
    utf8: *const c_char,
    len: usize,
    font_size: f32,
    font_weight: c_int,
    line_height: f32,
    runs: *const RnGpuTextRun,
    run_count: usize,
    paragraph: RnGpuParagraph,
}

impl RnGpuText {
    /// The text, its style and its runs, trimmed as the mount pass trims
    /// them: measurement shapes the identical buffer (and hits the same
    /// cache entry), so a paragraph wraps where it is drawn.
    ///
    /// # Safety
    ///
    /// Every pointer in it must be null, or valid for its count.
    pub(super) unsafe fn owned(&self) -> (String, TextStyle, Vec<TextRun>) {
        let style = TextStyle {
            font_size: self.font_size,
            weight: self.font_weight as u16,
            line_height: (self.line_height > 0.0).then_some(self.line_height),
            color: Color([0.0, 0.0, 0.0, 1.0]),
            paragraph: self.paragraph.owned(),
            fit: self.paragraph.fit(),
        };
        // SAFETY: forwarded from this function's contract.
        let (content, runs) = unsafe {
            text_from_ffi(
                string_at(self.utf8, self.len),
                self.runs,
                self.run_count,
                style.font_size,
                style.weight,
            )
        };
        (content, style, runs)
    }
}

/// A byte slice from a C `(pointer, length)` pair; empty for a null
/// pointer or zero length (C++ may pass null for an empty string, and
/// `slice::from_raw_parts` forbids null).
///
/// # Safety
///
/// `ptr` must be null, or valid for reads of `len` bytes for the whole
/// of `'a`, with no writes to that memory during `'a`.
pub(super) unsafe fn bytes_at<'a>(ptr: *const c_char, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: non-null and `len > 0` here; validity for `len` bytes and
    // the lifetime are the caller's contract. `c_char` and `u8` have the
    // same size and alignment.
    unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }
}

/// Request headers as the C++ side lays them out: NUL-terminated name and
/// value pairs (HTTP header text has no NUL to clash with).
fn header_pairs(text: &str) -> Vec<(String, String)> {
    text.split_terminator('\0')
        .collect::<Vec<_>>()
        .chunks_exact(2)
        .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
        .collect()
}

/// A `String` copied from a C `(pointer, length)` pair, replacing invalid
/// UTF-8 with U+FFFD.
///
/// # Safety
///
/// Same contract as [`bytes_at`].
pub(super) unsafe fn string_at(ptr: *const c_char, len: usize) -> String {
    // SAFETY: forwarded from this function's contract.
    String::from_utf8_lossy(unsafe { bytes_at(ptr, len) }).into_owned()
}

/// The owned text and runs of a paragraph, with `textTransform` applied.
/// A single run that says nothing the flat text fields do not already say
/// is dropped, so plain paragraphs (the overwhelming majority) carry none.
/// Color is not part of that test: a lone run and the flat fields are
/// filled from the same TextAttributes, and the mount and measure seams
/// must trim identically or they would shape (and cache) the same
/// paragraph twice.
///
/// # Safety
///
/// `ptr` must be null, or point to `count` valid `RnGpuTextRun`s that
/// stay valid and unmodified for the call, font family names included.
pub(super) unsafe fn text_from_ffi(
    content: String,
    ptr: *const RnGpuTextRun,
    count: usize,
    size: f32,
    weight: u16,
) -> (String, Vec<TextRun>) {
    if ptr.is_null() || count == 0 {
        return (content, Vec::new());
    }
    // SAFETY: non-null with `count > 0`; the array is valid for `count`
    // elements per this function's contract, and `RnGpuTextRun` is
    // `repr(C)`, mirroring the C struct field for field.
    let raw = unsafe { std::slice::from_raw_parts(ptr, count) };
    let transforms: Vec<c_int> = raw.iter().map(|r| r.transform).collect();
    let mut runs: Vec<TextRun> = raw
        .iter()
        .map(|r| TextRun {
            at: r.offset,
            len: r.length,
            size: r.font_size,
            weight: r.font_weight as u16,
            italic: r.italic != 0,
            argb: r.argb,
            letter_spacing: r.letter_spacing,
            deco: r.decoration as u8,
            deco_argb: r.decoration_argb,
            // SAFETY: null or valid for its length, per the contract.
            family: FontFamily::named(&unsafe { string_at(r.family, r.family_len) }),
            variant: r.font_variant as u32,
            background: r.background_argb,
            shadow: (r.shadow_argb >> 24 != 0).then_some(TextShadow {
                argb: r.shadow_argb,
                offset: r.shadow_offset,
                radius: r.shadow_radius,
            }),
            attachment: (r.attachment != 0).then_some(r.attachment_size),
        })
        .collect();
    let content = transform_text(content, &mut runs, &transforms);
    (content, trim_plain_run(runs, size, weight))
}

/// Applies each run's `textTransform` and moves the runs along with the
/// text's new length (`ß` becomes `SS`).
fn transform_text(content: String, runs: &mut [TextRun], transforms: &[c_int]) -> String {
    if transforms.iter().all(|t| *t == 0) {
        return content;
    }
    let mut out = String::with_capacity(content.len());
    for (run, transform) in runs.iter_mut().zip(transforms) {
        let text = content.get(run.at..run.at + run.len).unwrap_or_default();
        run.at = out.len();
        match transform {
            1 => out.push_str(&text.to_uppercase()),
            2 => out.push_str(&text.to_lowercase()),
            // The first letter of every word; a word may span two runs.
            3 => {
                for ch in text.chars() {
                    if out.chars().next_back().is_none_or(char::is_whitespace) {
                        out.extend(ch.to_uppercase());
                    } else {
                        out.push(ch);
                    }
                }
            }
            _ => out.push_str(text),
        }
        run.len = out.len() - run.at;
    }
    out
}

/// Drops a lone run that only repeats the flat text fields (see
/// [`text_from_ffi`]).
fn trim_plain_run(runs: Vec<TextRun>, size: f32, weight: u16) -> Vec<TextRun> {
    let plain = runs.len() == 1 && {
        let r = &runs[0];
        *r == TextRun {
            at: r.at,
            len: r.len,
            size,
            weight,
            argb: r.argb,
            ..TextRun::default()
        }
    };
    if plain {
        Vec::new()
    } else {
        runs
    }
}

/// The host-drawn widget a mutation carries (rngpu_fabric.h: 1 Switch,
/// 2 ActivityIndicator, 3 Modal, 4 masked view; anything else is none).
fn widget_from_ffi(m: &RnGpuMutation) -> Option<MutWidget> {
    match m.widget {
        1 => Some(MutWidget::Switch {
            on: m.widget_on != 0,
            disabled: m.widget_flag != 0,
            on_color: m.widget_color,
            thumb_color: m.widget_color2,
            off_color: m.widget_color3,
        }),
        2 => Some(MutWidget::Spinner {
            animating: m.widget_on != 0,
            hides_when_stopped: m.widget_flag != 0,
            color: m.widget_color,
            size: m.widget_size,
        }),
        3 => Some(MutWidget::Modal {
            transparent: m.widget_flag != 0,
        }),
        4 => Some(MutWidget::Masked),
        _ => None,
    }
}

/// The drop shadow, or none when it would be invisible.
fn shadow_from_ffi(m: &RnGpuMutation) -> Option<MutShadow> {
    (m.shadow_opacity > 0.0 && m.shadow_argb != 0).then_some(MutShadow {
        argb: m.shadow_argb,
        offset: m.shadow_offset,
        opacity: m.shadow_opacity,
        radius: m.shadow_radius,
        spread: m.shadow_spread,
    })
}

/// The outline, or none when it would be invisible.
fn outline_from_ffi(m: &RnGpuMutation) -> Option<MutOutline> {
    (m.outline_width > 0.0 && m.outline_argb >> 24 != 0).then_some(MutOutline {
        argb: m.outline_argb,
        style: line_style(m.outline_style),
        width: m.outline_width,
        offset: m.outline_offset,
    })
}

/// React Native's `BorderStyle`, and its `OutlineStyle`.
fn line_style(style: c_int) -> BorderStyle {
    match style {
        1 => BorderStyle::Dotted,
        2 => BorderStyle::Dashed,
        _ => BorderStyle::Solid,
    }
}

/// The accessibility info, or none when the node says nothing.
fn a11y_from_parts(
    focus: bool,
    hidden: bool,
    disabled: bool,
    role: String,
    label: String,
) -> Option<MutA11y> {
    let any = focus || hidden || disabled || !role.is_empty() || !label.is_empty();
    any.then_some(MutA11y {
        focus,
        hidden,
        disabled,
        role,
        label,
        ..Default::default()
    })
}

/// `RnGpuMutationKind`, or none for a value this build does not know.
fn kind_from_ffi(kind: c_int) -> Option<MutationKind> {
    Some(match kind {
        0 => MutationKind::Create,
        1 => MutationKind::Delete,
        2 => MutationKind::Insert,
        3 => MutationKind::Remove,
        4 => MutationKind::Update,
        _ => return None,
    })
}

/// The TextInput props (rngpu_fabric.h documents each code).
fn input_from_ffi(m: &RnGpuMutation, placeholder: String) -> MutInput {
    MutInput {
        placeholder,
        placeholder_argb: m.placeholder_argb,
        multiline: m.input_multiline != 0,
        secure: m.input_secure != 0,
        editable: m.input_editable != 0,
        auto_focus: m.input_auto_focus != 0,
        submit: match m.input_submit {
            0 => SubmitBehavior::Submit,
            2 => SubmitBehavior::Newline,
            _ => SubmitBehavior::BlurAndSubmit,
        },
        max_length: usize::try_from(m.input_max_length).ok(),
        event_count: m.input_event_count,
    }
}

impl Mutation {
    /// The owned mutation, or none when its kind is unknown.
    pub(super) fn from_ffi(m: &RnGpuMutation) -> Option<Self> {
        let kind = kind_from_ffi(m.kind)?;
        // SAFETY: `RnGpuMutation` values only come from the host's
        // `mutation` callback, which keeps every (pointer, length) pair
        // null or valid until it returns; `m` is borrowed for less than
        // that.
        let str_at = |p: *const c_char, len: usize| unsafe { string_at(p, len) };
        let text = (m.has_text != 0).then(|| {
            // SAFETY: `text_runs` is null or `text_run_count` valid runs
            // for the duration of the mutation callback (rngpu_fabric.h).
            let (content, runs) = unsafe {
                text_from_ffi(
                    str_at(m.text, m.text_len),
                    m.text_runs,
                    m.text_run_count,
                    m.font_size,
                    m.font_weight as u16,
                )
            };
            MutText {
                content,
                runs,
                size: m.font_size,
                weight: m.font_weight as u16,
                line_height: m.line_height.max(0.0),
                argb: m.text_argb,
                paragraph: m.paragraph.owned(),
                fit: m.paragraph.fit(),
                selectable: m.text_selectable != 0,
            }
        });
        let input =
            (m.has_input != 0).then(|| input_from_ffi(m, str_at(m.placeholder, m.placeholder_len)));
        let image = (m.has_image != 0).then(|| MutImage {
            source: ImageSource {
                uri: str_at(m.image_uri, m.image_uri_len),
                headers: header_pairs(&str_at(m.image_headers, m.image_headers_len)),
                method: str_at(m.image_method, m.image_method_len),
                // SAFETY: as for the strings above.
                body: unsafe { bytes_at(m.image_body, m.image_body_len) }.to_vec(),
            },
            resize_mode: m.image_resize_mode as u8,
            tint: m.image_tint_argb,
        });
        let webview = (m.has_webview != 0).then(|| MutWebView {
            uri: str_at(m.webview_uri, m.webview_uri_len),
        });
        Some(Mutation {
            kind,
            tag: m.tag,
            parent: m.parent_tag,
            index: m.index,
            bg: m.bg_argb,
            border_colors: m.border_argb,
            border_style: line_style(m.border_style),
            opacity: m.opacity,
            border_widths: m.border_widths,
            radii: m.radii,
            frame: m.frame,
            content_insets: m.content_insets,
            text,
            image,
            input,
            webview,
            gpu: (m.has_gpu_viewport != 0).then(|| MutGpuViewport {
                scene: str_at(m.gpu_scene, m.gpu_scene_len),
                command: str_at(m.gpu_command, m.gpu_command_len),
            }),
            svg: (m.is_svg_element != 0).then(|| {
                SvgElement::new(
                    &str_at(m.svg_name, m.svg_name_len),
                    &str_at(m.svg_attributes, m.svg_attributes_len),
                )
            }),
            clips: m.clips_content != 0,
            is_scroll: m.is_scroll != 0,
            content_offset: m.content_offset,
            pointer_events: match m.pointer_events {
                1 => PointerEvents::None,
                2 => PointerEvents::BoxNone,
                3 => PointerEvents::BoxOnly,
                _ => PointerEvents::Auto,
            },
            cursor: m.cursor as u8,
            transform: (m.has_transform != 0).then_some(m.transform),
            transform_origin: m.transform_origin,
            widget: widget_from_ffi(m),
            shadow: shadow_from_ffi(m),
            outline: outline_from_ffi(m),
            // SAFETY: `m` comes from the host's mutation callback, which
            // keeps the gradient arrays valid until it returns.
            gradients: unsafe { gradients_from_ffi(m) },
            a11y: a11y_from_parts(
                m.accessible != 0,
                m.a11y_hidden != 0,
                m.a11y_disabled != 0,
                str_at(m.a11y_role, m.a11y_role_len),
                str_at(m.a11y_label, m.a11y_label_len),
            )
            .map(|a11y| MutA11y {
                checked: match m.a11y_checked {
                    1 => Some(Toggled::False),
                    2 => Some(Toggled::True),
                    3 => Some(Toggled::Mixed),
                    _ => None,
                },
                selected: m.a11y_selected != 0,
                expanded: (m.a11y_expanded != 0).then_some(m.a11y_expanded == 2),
                ..a11y
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    fn blank() -> RnGpuMutation {
        // SAFETY: every field is an integer, a float, an array of those,
        // or a raw pointer, for all of which the all-zero bit pattern is
        // valid (null pointers, zero lengths and flags).
        unsafe { std::mem::zeroed() }
    }

    fn run(font_size: f32, weight: u16) -> TextRun {
        TextRun {
            len: 3,
            size: font_size,
            weight,
            argb: 0xFF00_0000,
            ..TextRun::default()
        }
    }

    #[test]
    fn bytes_at_treats_null_and_empty_as_empty() {
        // SAFETY: a null pointer is allowed, and a zero length reads nothing.
        unsafe {
            assert!(bytes_at(ptr::null(), 5).is_empty());
            assert_eq!(string_at(ptr::null(), 0), "");
            assert_eq!(string_at(b"x".as_ptr() as *const c_char, 0), "");
        }
    }

    #[test]
    fn string_at_copies_and_replaces_invalid_utf8() {
        let ok = "héllo";
        let bad = [b'a', 0xFF, b'b'];
        // SAFETY: both pointers are valid for their lengths for the call.
        unsafe {
            assert_eq!(string_at(ok.as_ptr() as *const c_char, ok.len()), "héllo");
            assert_eq!(
                string_at(bad.as_ptr() as *const c_char, bad.len()),
                "a\u{FFFD}b"
            );
        }
    }

    #[test]
    fn lone_run_matching_flat_fields_is_dropped() {
        assert!(trim_plain_run(vec![run(14.0, 400)], 14.0, 400).is_empty());
    }

    #[test]
    fn color_alone_does_not_keep_a_lone_run() {
        let mut r = run(14.0, 400);
        r.argb = 0xFFFF_0000;
        assert!(trim_plain_run(vec![r], 14.0, 400).is_empty());
    }

    #[test]
    fn styled_or_multiple_runs_are_kept() {
        let mut italic = run(14.0, 400);
        italic.italic = true;
        assert_eq!(trim_plain_run(vec![italic], 14.0, 400).len(), 1);
        assert_eq!(trim_plain_run(vec![run(20.0, 400)], 14.0, 400).len(), 1);
        assert_eq!(trim_plain_run(vec![run(14.0, 700)], 14.0, 400).len(), 1);
        let two = vec![run(14.0, 400), run(14.0, 400)];
        assert_eq!(trim_plain_run(two, 14.0, 400).len(), 2);
    }

    #[test]
    fn text_from_ffi_reads_the_c_array() {
        // SAFETY: integers, floats and null pointers, all valid as zeros.
        let zero = || unsafe { std::mem::zeroed::<RnGpuTextRun>() };
        let family = "Menlo";
        let raw = [
            RnGpuTextRun {
                length: 3,
                font_size: 14.0,
                font_weight: 400,
                transform: 1,
                ..zero()
            },
            RnGpuTextRun {
                offset: 3,
                length: 4,
                font_size: 20.0,
                font_weight: 700,
                italic: 1,
                letter_spacing: 1.5,
                decoration: 2,
                family: family.as_ptr() as *const c_char,
                family_len: family.len(),
                shadow_argb: 0xFF00_0000,
                shadow_radius: 2.0,
                ..zero()
            },
        ];
        // SAFETY: `raw` is a valid array of 2 runs for the call.
        let read = |text: &str, count| unsafe {
            text_from_ffi(text.to_string(), raw.as_ptr(), count, 14.0, 400)
        };
        let (content, runs) = read("aßbold", 2);
        // The first run is one byte longer than it was: ß is two bytes,
        // and so is SS.
        assert_eq!(content, "ASSbold");
        assert_eq!((runs[0].at, runs[0].len), (0, 3));
        assert_eq!((runs[1].at, runs[1].len), (3, 4));
        assert_eq!(runs[1].weight, 700);
        assert!(runs[1].italic);
        assert_eq!(runs[1].letter_spacing, 1.5);
        assert_eq!(runs[1].deco, 2);
        assert_eq!(runs[1].family.name(), Some(family));
        assert_eq!(runs[1].shadow.map(|s| s.radius), Some(2.0));
        assert_eq!(runs[0].shadow, None);
        let (_, runs) = read("abc", 1);
        assert!(runs.is_empty(), "a transform needs no run of its own");
        // SAFETY: a null array is allowed.
        let none = unsafe { text_from_ffi("x".into(), ptr::null(), 3, 14.0, 400) };
        assert_eq!(none, ("x".to_string(), Vec::new()));
    }

    #[test]
    fn capitalize_starts_every_word_even_across_runs() {
        let mut runs = [run(14.0, 400), run(14.0, 700)];
        (runs[0].at, runs[0].len) = (0, 5);
        (runs[1].at, runs[1].len) = (5, 8);
        let out = transform_text("the ligHt one".into(), &mut runs, &[3, 3]);
        assert_eq!(out, "The LigHt One");
    }

    #[test]
    fn widget_codes_map_to_variants() {
        let mut m = blank();
        assert!(widget_from_ffi(&m).is_none());
        m.widget = 1;
        m.widget_on = 1;
        m.widget_color = 7;
        match widget_from_ffi(&m) {
            Some(MutWidget::Switch {
                on,
                disabled,
                on_color,
                ..
            }) => assert!(on && !disabled && on_color == 7),
            _ => panic!("widget 1 must map to Switch"),
        }
        m.widget = 2;
        m.widget_size = 24.0;
        assert!(matches!(
            widget_from_ffi(&m),
            Some(MutWidget::Spinner { size, animating: true, .. }) if size == 24.0
        ));
        m.widget = 3;
        m.widget_flag = 1;
        assert!(matches!(
            widget_from_ffi(&m),
            Some(MutWidget::Modal { transparent: true })
        ));
        m.widget = 4;
        assert!(matches!(widget_from_ffi(&m), Some(MutWidget::Masked)));
        m.widget = 99;
        assert!(widget_from_ffi(&m).is_none());
    }

    #[test]
    fn shadow_needs_opacity_and_color() {
        let mut m = blank();
        m.shadow_argb = 0xFF00_0000;
        assert!(shadow_from_ffi(&m).is_none());
        m.shadow_opacity = 0.5;
        m.shadow_radius = 4.0;
        let s = shadow_from_ffi(&m).expect("opacity and color set");
        assert_eq!((s.opacity, s.radius), (0.5, 4.0));
        m.shadow_argb = 0;
        assert!(shadow_from_ffi(&m).is_none());
    }

    #[test]
    fn outline_needs_width_and_color() {
        let mut m = blank();
        m.outline_width = 2.0;
        assert!(outline_from_ffi(&m).is_none());
        m.outline_argb = 0xFF00_0000;
        m.outline_style = 2;
        m.outline_offset = 3.0;
        let outline = outline_from_ffi(&m).expect("width and color set");
        assert_eq!((outline.width, outline.offset), (2.0, 3.0));
        assert_eq!(outline.style, BorderStyle::Dashed);
        m.outline_width = 0.0;
        assert!(outline_from_ffi(&m).is_none());
    }

    #[test]
    fn a11y_is_none_unless_something_is_said() {
        assert!(a11y_from_parts(false, false, false, String::new(), String::new()).is_none());
        let a = a11y_from_parts(false, false, false, "button".into(), String::new())
            .expect("a role counts");
        assert_eq!(a.role, "button");
        assert!(a11y_from_parts(true, false, false, String::new(), String::new()).is_some());
        assert!(a11y_from_parts(false, true, false, String::new(), String::new()).is_some());
        assert!(a11y_from_parts(false, false, true, String::new(), String::new()).is_some());
    }

    #[test]
    fn from_ffi_converts_a_mutation() {
        let text = "Hello";
        let label = "Greeting";
        let mut m = blank();
        m.kind = 4;
        m.tag = 9;
        m.parent_tag = 1;
        m.opacity = 0.5;
        m.frame = [1.0, 2.0, 30.0, 40.0];
        m.has_text = 1;
        m.text = text.as_ptr() as *const c_char;
        m.text_len = text.len();
        m.font_size = 16.0;
        m.font_weight = 700;
        m.line_height = -1.0;
        m.a11y_label = label.as_ptr() as *const c_char;
        m.a11y_label_len = label.len();
        let out = Mutation::from_ffi(&m).expect("a known kind");
        assert_eq!(
            (out.kind, out.tag, out.parent),
            (MutationKind::Update, 9, 1)
        );
        assert_eq!(out.opacity, 0.5);
        assert_eq!(out.frame, [1.0, 2.0, 30.0, 40.0]);
        let t = out.text.expect("has_text set");
        assert_eq!(t.content, "Hello");
        assert_eq!((t.size, t.weight), (16.0, 700));
        assert_eq!(t.line_height, 0.0, "negative line height clamps to 0");
        assert!(t.runs.is_empty());
        assert_eq!(out.a11y.expect("label set").label, "Greeting");
        assert!(out.image.is_none() && out.input.is_none() && out.webview.is_none());
        assert!(out.gpu.is_none() && out.transform.is_none() && out.shadow.is_none());
    }

    fn gradient_layer(kind: c_int, stop_start: usize, stop_count: usize) -> RnGpuGradientLayer {
        // SAFETY: integers and floats only, for which all zeros is valid.
        let mut layer: RnGpuGradientLayer = unsafe { std::mem::zeroed() };
        layer.kind = kind;
        layer.stop_start = stop_start;
        layer.stop_count = stop_count;
        layer
    }

    #[test]
    fn background_gradients_convert_with_their_stops() {
        let stop = |argb, has_color, position, position_unit| RnGpuGradientStop {
            argb,
            has_color,
            position,
            position_unit,
        };
        // A hint (no color) at 40%, and a radial layer's stop after it.
        let stops = [
            stop(0xFF00_00FF, 1, 0.0, 0),
            stop(0, 0, 40.0, 2),
            stop(0xFF00_FF00, 1, 0.0, 0),
        ];
        let length = |value, unit| RnGpuGradientLength { value, unit };
        let mut linear = gradient_layer(0, 0, 2);
        linear.angle = 90.0;
        let mut radial = gradient_layer(1, 2, 1);
        radial.circle = 1;
        radial.size_keyword = 4;
        radial.size_x = length(10.0, 1);
        radial.size_y = length(5.0, 1);
        radial.left = length(20.0, 1);
        // Its stops run past the end, so it is dropped.
        let layers = [linear, radial, gradient_layer(1, 9, 1)];
        let mut m = blank();
        m.bg_layers = layers.as_ptr();
        m.bg_layer_count = layers.len();
        m.bg_stops = stops.as_ptr();
        m.bg_stop_count = stops.len();
        let out = Mutation::from_ffi(&m).expect("a known kind");

        assert_eq!(out.gradients.len(), 2);
        let MutGradient::Linear { direction, stops } = &out.gradients[0] else {
            panic!("a linear layer first");
        };
        assert!(matches!(direction, MutDirection::Angle(a) if *a == 90.0));
        assert_eq!(stops.len(), 2);
        assert!(stops[0].color.is_some() && stops[0].position.is_none());
        assert!(stops[1].color.is_none());
        assert!(matches!(stops[1].position, Some(MutLength::Percent(p)) if p == 40.0));
        let MutGradient::Radial {
            circle,
            size,
            position,
            stops,
        } = &out.gradients[1]
        else {
            panic!("a radial layer second");
        };
        assert!(*circle);
        assert!(matches!(
            size,
            MutRadialSize::Explicit(MutLength::Px(x), MutLength::Px(y)) if *x == 10.0 && *y == 5.0
        ));
        assert!(matches!(position.left, Some(MutLength::Px(v)) if v == 20.0));
        assert!(position.top.is_none());
        assert_eq!(stops.len(), 1);
    }

    #[test]
    fn an_unknown_kind_is_not_a_mutation() {
        let mut m = blank();
        m.kind = 99;
        assert!(Mutation::from_ffi(&m).is_none());
    }

    #[test]
    fn input_props_and_pointer_events_convert() {
        let mut m = blank();
        m.has_input = 1;
        m.input_secure = 1;
        m.input_submit = 2;
        m.input_max_length = -1;
        m.pointer_events = 2;
        let out = Mutation::from_ffi(&m).expect("a known kind");
        assert_eq!(out.pointer_events, PointerEvents::BoxNone);
        let input = out.input.expect("has_input set");
        assert!(input.secure && !input.multiline && !input.editable);
        assert_eq!(input.submit, SubmitBehavior::Newline);
        assert_eq!(input.max_length, None);
    }

    #[test]
    fn header_pairs_keep_empty_values_and_drop_a_dangling_name() {
        assert_eq!(
            header_pairs("Authorization\0Bearer x\0X-Empty\0\0"),
            [
                ("Authorization".to_owned(), "Bearer x".to_owned()),
                ("X-Empty".to_owned(), String::new()),
            ]
        );
        assert!(header_pairs("").is_empty());
        assert!(header_pairs("Dangling\0").is_empty());
    }

    #[test]
    fn from_ffi_carries_an_image_request() {
        let (uri, headers, method) = (
            "https://example.com/a.png",
            "Authorization\0Bearer x\0",
            "POST",
        );
        let body = b"a\0b";
        let mut m = blank();
        m.has_image = 1;
        m.image_uri = uri.as_ptr().cast();
        m.image_uri_len = uri.len();
        m.image_headers = headers.as_ptr().cast();
        m.image_headers_len = headers.len();
        m.image_method = method.as_ptr().cast();
        m.image_method_len = method.len();
        m.image_body = body.as_ptr().cast();
        m.image_body_len = body.len();
        let source = Mutation::from_ffi(&m)
            .expect("a known kind")
            .image
            .expect("image")
            .source;
        assert_eq!(source.uri, uri);
        assert_eq!(
            source.headers,
            [("Authorization".to_owned(), "Bearer x".to_owned())]
        );
        assert_eq!(
            (source.method.as_str(), source.body.as_slice()),
            (method, &body[..])
        );
    }

    #[test]
    fn from_ffi_tolerates_flagged_but_null_strings() {
        let mut m = blank();
        m.has_text = 1;
        m.has_image = 1;
        m.has_input = 1;
        let out = Mutation::from_ffi(&m).expect("a known kind");
        assert_eq!(out.text.expect("text").content, "");
        assert_eq!(out.image.expect("image").source.uri, "");
        assert_eq!(out.input.expect("input").placeholder, "");
    }
}
