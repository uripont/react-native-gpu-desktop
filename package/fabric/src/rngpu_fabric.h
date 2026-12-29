// C ABI between the Fabric host (C++) and the Rust shell.
#pragma once

#include <stddef.h>
#include <stdint.h>

#include "rngpu_text_run.h"

#ifdef __cplusplus
extern "C" {
#endif

enum RnGpuMutationKind {
  RNGPU_MUTATION_CREATE = 0,
  RNGPU_MUTATION_DELETE = 1,
  RNGPU_MUTATION_INSERT = 2,
  RNGPU_MUTATION_REMOVE = 3,
  RNGPU_MUTATION_UPDATE = 4,
};

/* A length in a background gradient: unit 0 absent, 1 px, 2 percent. */
typedef struct RnGpuGradientLength {
  float value;
  int unit;
} RnGpuGradientLength;

/* One color stop of a background gradient. A stop with has_color 0 is a
   transition hint. position_unit is 0 when the stop names no position. */
typedef struct RnGpuGradientStop {
  uint32_t argb;
  int has_color;
  float position;
  int position_unit;
} RnGpuGradientStop;

/* One background-image layer (CSS linear-gradient or radial-gradient),
   with its stops at bg_stops[stop_start .. stop_start + stop_count).
   kind: 0 linear, 1 radial. Linear: angle in degrees, or corner (0 none,
   1 to top right, 2 to bottom right, 3 to top left, 4 to bottom left).
   Radial: circle is 1 for a circle, 0 for an ellipse; size_keyword is 0
   closest-side, 1 farthest-side, 2 closest-corner, 3 farthest-corner, 4
   explicit size_x and size_y; left, top, right and bottom are the
   position's sides (unit 0 when not set). */
typedef struct RnGpuGradientLayer {
  int kind;
  float angle;
  int corner;
  int circle;
  int size_keyword;
  RnGpuGradientLength size_x;
  RnGpuGradientLength size_y;
  RnGpuGradientLength left;
  RnGpuGradientLength top;
  RnGpuGradientLength right;
  RnGpuGradientLength bottom;
  size_t stop_start;
  size_t stop_count;
} RnGpuGradientLayer;

typedef struct RnGpuMutation {
  int kind;
  int tag;
  int parent_tag;
  int index;
  const char* component;
  uint32_t bg_argb;
  /* top, right, bottom, left, as the widths */
  uint32_t border_argb[4];
  /* BorderStyle: 0 solid, 1 dotted, 2 dashed */
  int border_style;
  uint32_t text_argb;
  float opacity;
  /* top, right, bottom, left */
  float border_widths[4];
  /* tl, tr, br, bl */
  float radii[4];
  /* x, y, w, h relative to parent */
  float frame[4];
  /* left, top, right, bottom */
  float content_insets[4];
  int has_text;
  const char* text;
  size_t text_len;
  float font_size;
  int font_weight;
  float line_height;
  /* RN `selectable` */
  int text_selectable;
  int has_image;
  const char* image_uri;
  size_t image_uri_len;
  /* ImageResizeMode: 0 cover, 1 contain, 2 stretch, 3 center, 4 repeat,
     5 none */
  int image_resize_mode;
  uint32_t image_tint_argb;
  /* The request a remote image's download makes (RN's ImageSource):
     the method ("" for GET), the headers as NUL-terminated name and value
     pairs, and the body, which may hold any bytes. */
  const char* image_method;
  size_t image_method_len;
  const char* image_headers;
  size_t image_headers_len;
  const char* image_body;
  size_t image_body_len;
  /* TextInput node: its current value rides the text fields. */
  int has_input;
  const char* placeholder;
  size_t placeholder_len;
  uint32_t placeholder_argb;
  int input_multiline;
  /* secureTextEntry */
  int input_secure;
  /* 0 for editable={false} and readOnly */
  int input_editable;
  int input_auto_focus;
  /* submitBehavior: 0 submit, 1 blurAndSubmit, 2 newline */
  int input_submit;
  /* maxLength in UTF-16 units; -1 for none */
  int input_max_length;
  /* mostRecentEventCount: the change count this value was rendered from */
  int input_event_count;
  /* RNGPUWebView node: the shell owns the engine; only the source URI
     rides the mutation stream (same location rule as images). */
  int has_webview;
  const char* webview_uri;
  size_t webview_uri_len;
  /* Node clips its children to its bounds (overflow: hidden/scroll, or
     a ScrollView, which always clips). */
  int clips_content;
  /* Node is a ScrollView: the shell owns its scroll offset and routes
     wheel input to it. */
  int is_scroll;
  /* Its `contentOffset` prop. */
  float content_offset[2];
  /* RN `pointerEvents`: 0 auto, 1 none, 2 box-none, 3 box-only. */
  int pointer_events;
  /* Accessibility (RN AccessibilityProps), the host's semantic layer.
     `accessible` marks an interactive element (Pressable sets it by
     default; this is how a native host learns a View takes focus,
     since JS handlers never reach the shadow tree). Role and label
     ride as strings (RN's accessibilityRole vocabulary: button, link,
     header, ...). `a11y_hidden` covers accessibilityElementsHidden and
     importantForAccessibility=no-hide-descendants; `a11y_disabled`
     is accessibilityState.disabled. The others of accessibilityState:
     `a11y_checked` 0 not given, 1 no, 2 yes, 3 mixed; `a11y_expanded`
     0 not given, 1 no, 2 yes. */
  int accessible;
  int a11y_hidden;
  int a11y_disabled;
  int a11y_checked;
  int a11y_selected;
  int a11y_expanded;
  const char* a11y_role;
  size_t a11y_role_len;
  const char* a11y_label;
  size_t a11y_label_len;
  /* RN `cursor` style (react::Cursor enum order: 0 auto, 1 alias,
     2 all-scroll, 3 cell, 4 col-resize, 5 context-menu, 6 copy,
     7 crosshair, 8 default, 9 e-resize, 10 ew-resize, 11 grab,
     12 grabbing, 13 help, 14 move, 15 ne-resize, 16 nesw-resize,
     17 n-resize, 18 ns-resize, 19 nw-resize, 20 nwse-resize,
     21 no-drop, 22 none, 23 not-allowed, 24 pointer, 25 progress,
     26 row-resize, 27 s-resize, 28 se-resize, 29 sw-resize, 30 text,
     31 url, 32 w-resize, 33 wait, 34 zoom-in, 35 zoom-out). */
  int cursor;
  /* 2D affine transform (a, b, c, d, tx, ty), the x/y part of RN's
     resolved 4x4 (transform + transformOrigin), applied about the
     node's center in the parent's coordinate space and composed down
     the subtree. has_transform is 0 for the identity. */
  int has_transform;
  float transform[6];
  /* The point it is about, from the center of the frame. `transform` has it
     worked in; an animated one does not. */
  float transform_origin[2];
  /* Drop shadow: the first boxShadow entry when present, else the
     iOS-style shadowColor/Offset/Opacity/Radius (shadow_opacity is 0
     when there is none). Offset and radius in logical px. */
  uint32_t shadow_argb;
  float shadow_offset[2];
  float shadow_opacity;
  float shadow_radius;
  float shadow_spread;
  /* RN `outline*`: a line around the box that takes no room in the layout,
     `outline_offset` px away from it. OutlineStyle counts as BorderStyle. */
  uint32_t outline_argb;
  int outline_style;
  float outline_width;
  float outline_offset;
  /* Host-drawn widgets (native components the shell renders itself):
     0 none, 1 Switch (widget_on = value, widget_flag = disabled,
     widget_color = on-track color, widget_color2 = thumb color,
     widget_color3 = off-track color), 2 ActivityIndicatorView
     (widget_on = animating, widget_flag = hidesWhenStopped,
     widget_color = color, widget_size = size in px), 3 ModalHostView
     (widget_flag = transparent), 4 RNGPUMaskedView (its first child masks
     the others). */
  int widget;
  int widget_on;
  int widget_flag;
  uint32_t widget_color;
  uint32_t widget_color2;
  uint32_t widget_color3;
  float widget_size;
  /* Rich text: one run per AttributedString fragment, in order, together
     covering the whole UTF-8 `text` above. Nested <Text> spans keep
     their own color, size, weight, italic, letterSpacing and decoration
     this way. The first run's values are also mirrored into font_size,
     font_weight and text_argb above, so a consumer that ignores runs
     behaves exactly as before this field existed. Valid only for the
     duration of the mutation callback (the array is a scratch buffer
     reused across mutations, like the string storages). */
  const RnGpuTextRun* text_runs;
  size_t text_run_count;
  /* The paragraph's alignment and line limit. */
  RnGpuParagraph paragraph;
  int has_gpu_viewport;
  const char* gpu_scene;
  size_t gpu_scene_len;
  const char* gpu_command;
  size_t gpu_command_len;
  /* An element of a react-native-svg drawing: its name, and its props as a
     JSON object. */
  int is_svg_element;
  const char* svg_name;
  size_t svg_name_len;
  const char* svg_attributes;
  size_t svg_attributes_len;
  /* Background-image gradients, first layer on top. The arrays are
     scratch buffers valid for the mutation callback, like text_runs. */
  const RnGpuGradientLayer* bg_layers;
  size_t bg_layer_count;
  const RnGpuGradientStop* bg_stops;
  size_t bg_stop_count;
} RnGpuMutation;

enum RnGpuTextEventKind {
  RNGPU_TEXT_FOCUS = 0,
  RNGPU_TEXT_BLUR = 1,
  RNGPU_TEXT_CHANGE = 2,
  RNGPU_TEXT_SUBMIT = 3,
};

typedef struct RnGpuFabricCallbacks {
  void* ctx;
  void (*begin_transaction)(void* ctx);
  void (*mutation)(void* ctx, const RnGpuMutation* m);
  void (*end_transaction)(void* ctx);
  /* A component command dispatched from JS (Fabric dispatchCommand);
     args arrive as a JSON array: focus and blur on any component,
     scrollTo on a ScrollView, setTextAndSelection on a TextInput, goBack
     and the rest on a webview. May be null. */
  void (*component_command)(
      void* ctx,
      int tag,
      const char* name,
      size_t name_len,
      const char* args_json,
      size_t args_len);
  /* Native-driven animation frame: a view's animatable props (JSON
     object: opacity, transform array, backgroundColor int ARGB, border
     colors/radii, shadowOpacity/Radius) changed outside the mutation
     stream (React Native's NativeAnimated direct manipulation). The
     host patches its retained node in place; no commit happens. */
  void (*animated_update)(void* ctx, int tag, const char* props_json, size_t len);
  /* Natural (decoded) pixel size of an image source, answered
     synchronously by the Rust decoder from the file header alone. Fills
     out_w/out_h and returns non-zero on success, 0 when the source
     cannot be read or is not a supported format. The host ImageManager
     calls this from inside Yoga layout (single-threaded: JS, layout and
     mounting share the main thread), so it must not re-enter JS. May be
     null, in which case images without explicit dimensions lay out
     0x0 as they did before. */
  int (*image_size)(
      void* ctx,
      const char* uri,
      size_t uri_len,
      int32_t* out_w,
      int32_t* out_h);
} RnGpuFabricCallbacks;

/* No call below lets a C++ or JS exception out: it is printed to stderr.
   rngpu_fabric_start returns null when the host could not start. */
void* rngpu_fabric_start(void* jsi_runtime, const RnGpuFabricCallbacks* cbs);
/* The version of the react-native package this was compiled from, such
   as "0.86.2". */
const char* rngpu_react_native_version(void);
void rngpu_fabric_start_surface(void* handle, double width, double height, double scale);
void rngpu_fabric_constrain(void* handle, double width, double height, double scale);
typedef enum {
  RNGPU_TOUCH_START = 0,
  RNGPU_TOUCH_MOVE = 1,
  RNGPU_TOUCH_END = 2,
  RNGPU_TOUCH_CANCEL = 3,
} RnGpuTouchPhase;
/* A mouse press as the touch React Native's responders (Pressable,
   PanResponder) expect. (x, y) is in logical px from the root, (local_x,
   local_y) from the target's own corner. */
void rngpu_fabric_dispatch_touch(
    void* handle,
    int tag,
    RnGpuTouchPhase phase,
    double x,
    double y,
    double local_x,
    double local_y);
typedef enum {
  RNGPU_POINTER_MOVE = 0,
  /* It left the surface; React Native tracks the views in between. */
  RNGPU_POINTER_LEAVE = 1,
  RNGPU_POINTER_DOWN = 2,
  RNGPU_POINTER_UP = 3,
  RNGPU_POINTER_CLICK = 4,
  RNGPU_POINTER_CANCEL = 5,
} RnGpuPointerKind;
/* The same mouse as W3C pointer events. `pressed`: its main button is held.
   Coordinates as above. */
void rngpu_fabric_dispatch_pointer(
    void* handle,
    int tag,
    RnGpuPointerKind kind,
    int pressed,
    double x,
    double y,
    double local_x,
    double local_y);
/* End a turn of the event loop. Call it after JavaScript ran: it runs the
   microtasks, then the mounting and the view commands which React Native's
   scheduler keeps for the end of a turn. */
void rngpu_fabric_finish_turn(void* handle);
/* Native animations: 1 while NativeAnimated has active drivers (the
   host must call rngpu_fabric_on_frame once per display frame until it
   returns 0 again). */
int rngpu_fabric_animations_active(void* handle);
/* Step native animations for one display frame (see above). */
void rngpu_fabric_on_frame(void* handle);
/* Dispatch a text-input event (RnGpuTextEventKind) with the field's
   full text through the target's TextInputEventEmitter. */
void rngpu_fabric_dispatch_text(void* handle, int tag, int kind, const char* utf8, size_t len);
/* A ScrollView moved: record the new content offset in its state and
   dispatch onScroll, and with `settled` onMomentumScrollEnd, with the
   content and container sizes (logical px). */
void rngpu_fabric_dispatch_scroll(
    void* handle,
    int tag,
    int settled,
    double offset_x,
    double offset_y,
    double content_w,
    double content_h,
    double container_w,
    double container_h);
/* Dispatch a named component event (e.g. "loadEnd" -> JS onLoadEnd via
   the view config's topLoadEnd) with a JSON payload through the
   target's event emitter. Used by the shell's webview providers. */
void rngpu_fabric_dispatch_component_event(
    void* handle,
    int tag,
    const char* type,
    size_t type_len,
    const char* payload_json,
    size_t payload_len);
/* Dispatch a key press (down != 0) or release as onKeyDown or onKeyUp, which
   bubble up from the target. `event_json` is the W3C event's fields. Runs the
   handlers and returns whether one called preventDefault(). */
int rngpu_fabric_dispatch_key(
    void* handle,
    int tag,
    int down,
    const char* event_json,
    size_t event_len);
void rngpu_fabric_stop(void* handle);

#ifdef __cplusplus
}
#endif
