// Mounting: React's mounting transactions (create, insert, update, remove,
// delete) turned into flat RnGpuMutation records and delivered through the
// host's callbacks. fillFromShadowView and the fill* helpers above it are
// the one place that reads a ShadowView's props and state into the C ABI
// record the Rust side mirrors.

#include <react/renderer/components/FBReactNativeSpec/Props.h>
#include <react/renderer/components/image/ImageProps.h>
#include <react/renderer/components/iostextinput/TextInputProps.h>
#include <react/renderer/components/modal/ModalHostViewComponentDescriptor.h>
#include <react/renderer/components/scrollview/BaseScrollViewProps.h>
#include <react/renderer/components/text/ParagraphProps.h>
#include <react/renderer/components/text/ParagraphState.h>
#include <react/renderer/components/view/AccessibilityProps.h>
#include <react/renderer/components/view/BaseViewEventEmitter.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/mounting/MountingCoordinator.h>
#include <react/renderer/mounting/MountingTransaction.h>
#include <react/renderer/mounting/ShadowViewMutation.h>

#include <folly/json.h>

#include <algorithm>
#include <cmath>
#include <iterator>
#include <limits>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

#include "fabric_host_internal.h"
#include "text_runs.h"

namespace rngpu::fabric_host {

namespace {

uint32_t toArgb(const SharedColor& color) {
  if (!color) {
    return 0;
  }
  return static_cast<uint32_t>(*color);
}

// An image's tint is optional from React Native 0.87 on.
[[maybe_unused]] uint32_t toArgb(const std::optional<SharedColor>& color) {
  return color ? toArgb(*color) : 0;
}

// onLayout: the mount layer's job on every platform (iOS emits from
// updateLayoutMetrics). Fires on insert and whenever layout metrics
// change, only for views that declared the handler.
void emitLayout(const ShadowView& view) {
  const auto* props = dynamic_cast<const BaseViewProps*>(view.props.get());
  if (props == nullptr || !props->onLayout || view.eventEmitter == nullptr) {
    return;
  }
  auto emitter =
      std::dynamic_pointer_cast<const BaseViewEventEmitter>(view.eventEmitter);
  if (emitter) {
    emitter->onLayout(view.layoutMetrics);
  }
}

// The strings and runs one mutation record points into, reused across a
// transaction. A record is valid until the next one is filled.
struct MutationStorage {
  std::string text;
  std::string uri;
  std::string method;
  std::string headers;
  std::string body;
  std::string placeholder;
  std::string role;
  std::string label;
  // The font family of a TextInput's run, whose attributes are temporary.
  std::string family;
  std::vector<RnGpuTextRun> runs;
  std::vector<RnGpuGradientLayer> gradient_layers;
  std::vector<RnGpuGradientStop> gradient_stops;
};

void fillBox(RnGpuMutation& m, const ShadowView& view) {
  const auto& lm = view.layoutMetrics;
  m.frame[0] = lm.frame.origin.x;
  m.frame[1] = lm.frame.origin.y;
  m.frame[2] = lm.frame.size.width;
  m.frame[3] = lm.frame.size.height;

  m.content_insets[0] = lm.contentInsets.left;
  m.content_insets[1] = lm.contentInsets.top;
  m.content_insets[2] = lm.contentInsets.right;
  m.content_insets[3] = lm.contentInsets.bottom;

  if (const auto* viewProps = dynamic_cast<const ViewProps*>(view.props.get())) {
    m.bg_argb = toArgb(viewProps->backgroundColor);
    m.opacity = viewProps->opacity;
    auto borderMetrics = viewProps->resolveBorderMetrics(lm);
    // React Native draws a side that names no color in black. The resolved
    // metrics cannot tell that from a transparent one, both being 0.
    const auto borderColors = viewProps->borderColors.resolve(
        lm.layoutDirection == LayoutDirection::RightToLeft,
        SharedColor(static_cast<Color>(0xff000000)));
    m.border_argb[0] = toArgb(borderColors.top);
    m.border_argb[1] = toArgb(borderColors.right);
    m.border_argb[2] = toArgb(borderColors.bottom);
    m.border_argb[3] = toArgb(borderColors.left);
    m.border_style = static_cast<int>(borderMetrics.borderStyles.top);
    m.border_widths[0] = static_cast<float>(borderMetrics.borderWidths.top);
    m.border_widths[1] = static_cast<float>(borderMetrics.borderWidths.right);
    m.border_widths[2] = static_cast<float>(borderMetrics.borderWidths.bottom);
    m.border_widths[3] = static_cast<float>(borderMetrics.borderWidths.left);
    m.radii[0] = static_cast<float>(borderMetrics.borderRadii.topLeft.horizontal);
    m.radii[1] = static_cast<float>(borderMetrics.borderRadii.topRight.horizontal);
    m.radii[2] = static_cast<float>(borderMetrics.borderRadii.bottomRight.horizontal);
    m.radii[3] = static_cast<float>(borderMetrics.borderRadii.bottomLeft.horizontal);
  } else {
    m.opacity = 1.0f;
  }
}

// The resolved matrix (operations composed, origin folded in) is a
// column-major 4x4; take the 2D affine part.
void fillTransform(
    RnGpuMutation& m, const BaseViewProps& props, const LayoutMetrics& lm) {
  const float size[2] = {
      static_cast<float>(lm.frame.size.width), static_cast<float>(lm.frame.size.height)};
  for (size_t i = 0; i < 2; i++) {
    const auto& origin = props.transformOrigin.xy[i];
    if (origin.unit == UnitType::Point) {
      m.transform_origin[i] = origin.value - size[i] / 2;
    } else if (origin.unit == UnitType::Percent) {
      m.transform_origin[i] = size[i] * (origin.value / 100 - 0.5f);
    }
  }
  const auto& t = props.transform;
  if (t.operations.empty() && t.matrix == Transform{}.matrix) {
    return;
  }
  const auto resolved = props.resolveTransform(lm);
  const auto& mm = resolved.matrix;
  const float affine[6] = {
      static_cast<float>(mm[0]),
      static_cast<float>(mm[1]),
      static_cast<float>(mm[4]),
      static_cast<float>(mm[5]),
      static_cast<float>(mm[12]),
      static_cast<float>(mm[13])};
  const float identity[6] = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
  std::copy(std::begin(affine), std::end(affine), m.transform);
  m.has_transform =
      std::equal(std::begin(affine), std::end(affine), identity) ? 0 : 1;
}

// CSS boxShadow's first entry, else the iOS-style props.
void fillShadow(RnGpuMutation& m, const BaseViewProps& props) {
  if (!props.boxShadow.empty()) {
    const auto& bs = props.boxShadow.front();
    if (!bs.inset) {
      m.shadow_argb = toArgb(bs.color);
      m.shadow_offset[0] = static_cast<float>(bs.offsetX);
      m.shadow_offset[1] = static_cast<float>(bs.offsetY);
      m.shadow_radius = static_cast<float>(bs.blurRadius);
      m.shadow_spread = static_cast<float>(bs.spreadDistance);
      m.shadow_opacity = m.shadow_argb != 0 ? 1.0f : 0.0f;
    }
  } else if (props.shadowOpacity > 0 && props.shadowColor) {
    m.shadow_argb = toArgb(props.shadowColor);
    m.shadow_offset[0] = static_cast<float>(props.shadowOffset.width);
    m.shadow_offset[1] = static_cast<float>(props.shadowOffset.height);
    m.shadow_opacity = static_cast<float>(props.shadowOpacity);
    m.shadow_radius = static_cast<float>(props.shadowRadius);
  }
}

void fillOutline(RnGpuMutation& m, const BaseViewProps& props) {
  m.outline_argb = toArgb(props.outlineColor);
  m.outline_style = static_cast<int>(props.outlineStyle);
  m.outline_width = static_cast<float>(props.outlineWidth);
  m.outline_offset = static_cast<float>(props.outlineOffset);
}

// A length as the shell reads it: a px or percent value, or unit 0 when
// the value is absent.
RnGpuGradientLength gradientLength(const ValueUnit& value) {
  RnGpuGradientLength out{};
  out.value = value.value;
  switch (value.unit) {
    case UnitType::Point:
      out.unit = 1;
      break;
    case UnitType::Percent:
      out.unit = 2;
      break;
    case UnitType::Undefined:
      break;
  }
  return out;
}

// The stops of one gradient, copied into the storage its layer points at.
void appendGradientStops(
    const std::vector<ColorStop>& stops,
    RnGpuGradientLayer& layer,
    MutationStorage& storage) {
  layer.stop_start = storage.gradient_stops.size();
  for (const auto& stop : stops) {
    RnGpuGradientStop out{};
    out.argb = toArgb(stop.color);
    out.has_color = stop.color ? 1 : 0;
    out.position = stop.position.value;
    out.position_unit = gradientLength(stop.position).unit;
    storage.gradient_stops.push_back(out);
  }
  layer.stop_count = storage.gradient_stops.size() - layer.stop_start;
}

// CSS background-image gradients, first layer on top. The shell resolves
// their geometry and stop positions against the box it paints them in.
void fillGradients(
    RnGpuMutation& m, const ShadowView& view, MutationStorage& storage) {
  storage.gradient_layers.clear();
  storage.gradient_stops.clear();
  const auto* props = dynamic_cast<const BaseViewProps*>(view.props.get());
  if (props != nullptr) {
    for (const auto& image : props->backgroundImage) {
      if (const auto* linear = std::get_if<LinearGradient>(&image)) {
        RnGpuGradientLayer layer{};
        layer.kind = 0;
        if (const auto* angle = std::get_if<Float>(&linear->direction)) {
          layer.angle = *angle;
        } else if (const auto* keyword = std::get_if<GradientKeyword>(&linear->direction)) {
          // The enum runs 0..3; the record reserves 0 for "no keyword".
          layer.corner = static_cast<int>(*keyword) + 1;
        }
        appendGradientStops(linear->colorStops, layer, storage);
        storage.gradient_layers.push_back(layer);
      } else if (const auto* radial = std::get_if<RadialGradient>(&image)) {
        RnGpuGradientLayer layer{};
        layer.kind = 1;
        layer.circle = radial->shape == RadialGradientShape::Circle ? 1 : 0;
        if (const auto* keyword = std::get_if<RadialGradientSize::SizeKeyword>(&radial->size.value)) {
          layer.size_keyword = static_cast<int>(*keyword);
        } else if (const auto* dims = std::get_if<RadialGradientSize::Dimensions>(&radial->size.value)) {
          layer.size_keyword = 4;
          layer.size_x = gradientLength(dims->x);
          layer.size_y = gradientLength(dims->y);
        }
        const auto& position = radial->position;
        if (position.left) {
          layer.left = gradientLength(*position.left);
        }
        if (position.top) {
          layer.top = gradientLength(*position.top);
        }
        if (position.right) {
          layer.right = gradientLength(*position.right);
        }
        if (position.bottom) {
          layer.bottom = gradientLength(*position.bottom);
        }
        appendGradientStops(radial->colorStops, layer, storage);
        storage.gradient_layers.push_back(layer);
      }
    }
  }
  m.bg_layers = storage.gradient_layers.data();
  m.bg_layer_count = storage.gradient_layers.size();
  m.bg_stops = storage.gradient_stops.data();
  m.bg_stop_count = storage.gradient_stops.size();
}

// Clipping, scrolling, pointer and visual effects. A ScrollView always
// clips, and the shell owns its scroll offset; any view with overflow
// hidden/scroll clips.
void fillView(RnGpuMutation& m, const ShadowView& view) {
  m.is_scroll = std::string_view{m.component} == "ScrollView" ? 1 : 0;
  m.clips_content = m.is_scroll;
  if (const auto* scroll = dynamic_cast<const BaseScrollViewProps*>(view.props.get())) {
    m.content_offset[0] = static_cast<float>(scroll->contentOffset.x);
    m.content_offset[1] = static_cast<float>(scroll->contentOffset.y);
  }
  const auto* props = dynamic_cast<const BaseViewProps*>(view.props.get());
  if (props == nullptr) {
    return;
  }
  if (props->getClipsContentToBounds()) {
    m.clips_content = 1;
  }
  m.cursor = static_cast<int>(props->cursor);
  // PointerEventsMode declares the order rngpu_fabric.h documents.
  m.pointer_events = static_cast<int>(props->pointerEvents);
  fillTransform(m, *props, view.layoutMetrics);
  fillShadow(m, *props);
  fillOutline(m, *props);
}

// The semantic layer the host adapts (keyboard traversal order and the
// platform accessibility tree). Pressable/TextInput set `accessible`;
// that is the only signal a host has that a View is interactive.
void fillAccessibility(
    RnGpuMutation& m, const ShadowView& view, MutationStorage& storage) {
  if (const auto* a11y = dynamic_cast<const AccessibilityProps*>(view.props.get())) {
    m.accessible = a11y->accessible ? 1 : 0;
    m.a11y_hidden = (a11y->accessibilityElementsHidden ||
                     a11y->importantForAccessibility ==
                         ImportantForAccessibility::NoHideDescendants)
        ? 1
        : 0;
    m.a11y_disabled =
        (a11y->accessibilityState.has_value() && a11y->accessibilityState->disabled) ? 1 : 0;
    if (const auto& state = a11y->accessibilityState) {
      switch (state->checked) {
        case AccessibilityState::Unchecked: m.a11y_checked = 1; break;
        case AccessibilityState::Checked: m.a11y_checked = 2; break;
        case AccessibilityState::Mixed: m.a11y_checked = 3; break;
        case AccessibilityState::None: break;
      }
      m.a11y_selected = state->selected ? 1 : 0;
      m.a11y_expanded = state->expanded.has_value() ? (*state->expanded ? 2 : 1) : 0;
    }
    storage.role = a11y->accessibilityRole;
    m.a11y_role = storage.role.c_str();
    m.a11y_role_len = storage.role.size();
    storage.label = a11y->accessibilityLabel;
    m.a11y_label = storage.label.c_str();
    m.a11y_label_len = storage.label.size();
  }
}

// Host-drawn widgets.
void fillWidget(RnGpuMutation& m, const ShadowView& view) {
  if (const auto* sw = dynamic_cast<const SwitchProps*>(view.props.get())) {
    m.widget = 1;
    m.widget_on = sw->value ? 1 : 0;
    m.widget_flag = sw->disabled ? 1 : 0;
    m.widget_color = toArgb(sw->onTintColor ? sw->onTintColor : sw->trackColorForTrue);
    m.widget_color2 = toArgb(sw->thumbTintColor ? sw->thumbTintColor : sw->thumbColor);
    m.widget_color3 = toArgb(sw->tintColor ? sw->tintColor : sw->trackColorForFalse);
  } else if (const auto* ai = dynamic_cast<const ActivityIndicatorViewProps*>(view.props.get())) {
    m.widget = 2;
    m.widget_on = ai->animating ? 1 : 0;
    m.widget_flag = ai->hidesWhenStopped ? 1 : 0;
    m.widget_color = toArgb(ai->color);
    m.widget_size = ai->size == ActivityIndicatorViewSize::Large ? 36.0f : 20.0f;
  } else if (const auto* md = dynamic_cast<const ModalHostViewProps*>(view.props.get())) {
    m.widget = 3;
    m.widget_flag = md->transparent ? 1 : 0;
  } else if (view.componentName == RNGPUMaskedViewComponentName) {
    m.widget = 4;
  }
}

// The record's text fields: `storage.text` styled by `attrs`, with
// `storage.runs` covering it.
void fillText(
    RnGpuMutation& m,
    const TextAttributes& attrs,
    const ParagraphAttributes& paragraph,
    const MutationStorage& storage) {
  m.has_text = 1;
  m.paragraph = rngpu::paragraphFrom(attrs, paragraph);
  m.text = storage.text.c_str();
  m.text_len = storage.text.size();
  m.text_runs = storage.runs.data();
  m.text_run_count = storage.runs.size();
  m.font_size = !std::isnan(attrs.fontSize) && attrs.fontSize > 0
      ? static_cast<float>(attrs.fontSize)
      : 14.0f;
  m.font_weight = attrs.fontWeight.has_value()
      ? static_cast<int>(attrs.fontWeight.value())
      : 400;
  m.line_height = !std::isnan(attrs.lineHeight) && attrs.lineHeight > 0
      ? static_cast<float>(attrs.lineHeight)
      : 0.0f;
  m.text_argb = toArgb(attrs.foregroundColor);
}

// A paragraph: every fragment keeps its own attributes as a run, so a
// nested <Text> span's color, size, weight, italic, letterSpacing and
// decoration survive to the renderer. The flat fields hold the first
// run's values (the paragraph's own attributes).
void fillParagraph(
    RnGpuMutation& m, const ShadowView& view, MutationStorage& storage) {
  const auto state =
      std::dynamic_pointer_cast<const ConcreteState<ParagraphState>>(view.state);
  if (state == nullptr) {
    return;
  }
  const auto* props = dynamic_cast<const ParagraphProps*>(view.props.get());
  m.text_selectable = props != nullptr && props->isSelectable ? 1 : 0;
  const auto& attributedString = state->getData().attributedString;
  rngpu::flattenAttributedString(attributedString, storage.text, storage.runs);
  const auto& fragments = attributedString.getFragments();
  fillText(
      m,
      fragments.empty() ? TextAttributes{} : fragments.front().textAttributes,
      state->getData().paragraphAttributes,
      storage);
}

int submitBehaviorCode(const TextInputProps& props) {
  switch (props.submitBehavior) {
    case SubmitBehavior::Submit:
      return 0;
    case SubmitBehavior::Newline:
      return 2;
    case SubmitBehavior::BlurAndSubmit:
      return 1;
    case SubmitBehavior::Default:
      return props.multiline ? 2 : 1;
  }
  return 1;
}

// TextInput: the current value (through the text fields, so it renders
// exactly like Paragraph text) and the props the shell acts on. The shell
// owns focus, key routing and the edited value.
void fillTextInput(
    RnGpuMutation& m, const TextInputProps& props, MutationStorage& storage) {
  m.has_input = 1;
  storage.placeholder = props.placeholder;
  m.placeholder = storage.placeholder.c_str();
  m.placeholder_len = storage.placeholder.size();
  m.placeholder_argb = toArgb(props.placeholderTextColor);
  m.input_multiline = props.multiline ? 1 : 0;
  m.input_secure = props.traits.secureTextEntry ? 1 : 0;
  m.input_editable =
      props.traits.editable && props.editable && !props.readOnly ? 1 : 0;
  m.input_auto_focus = props.autoFocus ? 1 : 0;
  m.input_submit = submitBehaviorCode(props);
  m.input_max_length =
      props.maxLength == std::numeric_limits<int>::max() ? -1 : props.maxLength;
  m.input_event_count = props.mostRecentEventCount;

  // A field's value is one run (its effective attributes), so
  // letterSpacing on a TextInput reaches the renderer too.
  const auto attrs = props.getEffectiveTextAttributes(/*fontSizeMultiplier*/ 1.0f);
  storage.text = props.text;
  storage.runs = {rngpu::runFromTextAttributes(attrs, 0, storage.text.size())};
  // An edited value is shown as typed, and its box paints the background.
  storage.family = attrs.fontFamily;
  storage.runs[0].family = storage.family.data();
  storage.runs[0].transform = 0;
  storage.runs[0].background_argb = 0;
  fillText(m, attrs, ParagraphAttributes{}, storage);
}

// The request headers as the shell reads them: NUL-terminated name and
// value pairs.
std::string encodeHeaders(
    const std::vector<std::pair<std::string, std::string>>& headers) {
  std::string out;
  for (const auto& [name, value] : headers) {
    out += name;
    out += '\0';
    out += value;
    out += '\0';
  }
  return out;
}

// Core <Image> (and anything that renders through it, e.g.
// react-strict-dom's html.img): the first usable source, with the request
// its download makes. The renderer resolves and decodes the URI on the
// painting side.
void fillImage(RnGpuMutation& m, const ImageProps& props, MutationStorage& storage) {
  for (const auto& source : props.sources) {
    if (source.type == ImageSource::Type::Invalid || source.uri.empty()) {
      continue;
    }
    storage.uri = source.uri;
    storage.method = source.method;
    storage.headers = encodeHeaders(source.headers);
    storage.body = source.body;
    m.has_image = 1;
    m.image_uri = storage.uri.c_str();
    m.image_uri_len = storage.uri.size();
    m.image_resize_mode = static_cast<int>(props.resizeMode);
    m.image_tint_argb = toArgb(props.tintColor);
    m.image_method = storage.method.c_str();
    m.image_method_len = storage.method.size();
    m.image_headers = storage.headers.c_str();
    m.image_headers_len = storage.headers.size();
    m.image_body = storage.body.c_str();
    m.image_body_len = storage.body.size();
    return;
  }
}

// What a node shows inside its box, by component.
void fillContent(
    RnGpuMutation& m, const ShadowView& view, MutationStorage& storage) {
  const auto* props = view.props.get();
  if (std::string_view{m.component} == "Paragraph") {
    fillParagraph(m, view, storage);
  } else if (const auto* input = dynamic_cast<const TextInputProps*>(props)) {
    fillTextInput(m, *input, storage);
  } else if (const auto* image = dynamic_cast<const ImageProps*>(props)) {
    fillImage(m, *image, storage);
  } else if (const auto* gpu = dynamic_cast<const RNGPUGPUViewportProps*>(props)) {
    m.has_gpu_viewport = 1;
    m.gpu_scene = gpu->scene.c_str();
    m.gpu_scene_len = gpu->scene.size();
    m.gpu_command = gpu->command.c_str();
    m.gpu_command_len = gpu->command.size();
  } else if (const auto* svg = dynamic_cast<const RNGPUSvgElementProps*>(props)) {
    m.is_svg_element = 1;
    m.svg_name = svg->name.c_str();
    m.svg_name_len = svg->name.size();
    m.svg_attributes = svg->attributes.c_str();
    m.svg_attributes_len = svg->attributes.size();
  } else if (const auto* web = dynamic_cast<const RNGPUWebViewProps*>(props)) {
    // Only the source URI: the shell's webview manager owns the engine
    // instance, keyed by tag.
    storage.uri = web->sourceUri;
    m.has_webview = 1;
    m.webview_uri = storage.uri.c_str();
    m.webview_uri_len = storage.uri.size();
  }
}

// Fill a zeroed record from a ShadowView.
void fillFromShadowView(
    RnGpuMutation& m, const ShadowView& view, MutationStorage& storage) {
  m.component = view.componentName != nullptr ? view.componentName : "";
  fillBox(m, view);
  fillView(m, view);
  fillGradients(m, view, storage);
  fillAccessibility(m, view, storage);
  fillWidget(m, view);
  fillContent(m, view, storage);
}

class HostSchedulerDelegate : public SchedulerDelegate {
 public:
  HostSchedulerDelegate(RnGpuFabricCallbacks cbs, MountedMap* mounted)
      : cbs_(cbs), mounted_(mounted) {}

  void schedulerDidFinishTransaction(
      const std::shared_ptr<const MountingCoordinator>& coordinator) override {
    // Single-threaded: pull and deliver immediately.
    auto tx = coordinator->pullTransaction();
    if (!tx.has_value()) {
      return;
    }
    cbs_.begin_transaction(cbs_.ctx);
    MutationStorage storage;
    for (const auto& mutation : tx->getMutations()) {
      RnGpuMutation m{};
      switch (mutation.type) {
        case ShadowViewMutation::Create:
          m.kind = RNGPU_MUTATION_CREATE;
          m.tag = mutation.newChildShadowView.tag;
          fillFromShadowView(m, mutation.newChildShadowView, storage);
          remember(mutation.newChildShadowView);
          break;
        case ShadowViewMutation::Delete:
          m.kind = RNGPU_MUTATION_DELETE;
          m.tag = mutation.oldChildShadowView.tag;
          mounted_->erase(m.tag);
          break;
        case ShadowViewMutation::Insert:
          m.kind = RNGPU_MUTATION_INSERT;
          m.tag = mutation.newChildShadowView.tag;
          m.parent_tag = mutation.parentTag;
          m.index = mutation.index;
          // The Create before it carried the props.
          emitLayout(mutation.newChildShadowView);
          break;
        case ShadowViewMutation::Remove:
          m.kind = RNGPU_MUTATION_REMOVE;
          m.tag = mutation.oldChildShadowView.tag;
          m.parent_tag = mutation.parentTag;
          m.index = mutation.index;
          break;
        case ShadowViewMutation::Update:
          m.kind = RNGPU_MUTATION_UPDATE;
          m.tag = mutation.newChildShadowView.tag;
          fillFromShadowView(m, mutation.newChildShadowView, storage);
          remember(mutation.newChildShadowView);
          if (mutation.oldChildShadowView.layoutMetrics !=
              mutation.newChildShadowView.layoutMetrics) {
            emitLayout(mutation.newChildShadowView);
          }
          break;
        default:
          continue;
      }
      cbs_.mutation(cbs_.ctx, &m);
    }
    cbs_.end_transaction(cbs_.ctx);
  }

  void schedulerShouldRenderTransactions(
      const std::shared_ptr<const MountingCoordinator>& coordinator) override {
    schedulerDidFinishTransaction(coordinator);
  }

  void schedulerDidRequestPreliminaryViewAllocation(
      const ShadowNode& /*shadowNode*/) override {}

  void schedulerDidDispatchCommand(
      const ShadowView& shadowView,
      const std::string& commandName,
      const folly::dynamic& args) override {
    if (cbs_.component_command == nullptr) {
      return;
    }
    auto json = folly::toJson(args);
    cbs_.component_command(
        cbs_.ctx,
        shadowView.tag,
        commandName.c_str(),
        commandName.size(),
        json.c_str(),
        json.size());
  }

  void schedulerDidSendAccessibilityEvent(
      const ShadowView& /*shadowView*/,
      const std::string& /*eventType*/) override {}

  void schedulerDidSetIsJSResponder(
      const ShadowView& /*shadowView*/,
      bool /*isJSResponder*/,
      bool /*blockNativeResponder*/) override {}

  // NativeAnimated direct manipulation: animatable props for one view
  // changed on the render loop, outside any commit. Forward to the
  // host as JSON; it patches the retained node in place.
  void schedulerShouldSynchronouslyUpdateViewOnUIThread(
      Tag tag, const folly::dynamic& props) override {
    if (cbs_.animated_update == nullptr) {
      return;
    }
    auto json = folly::toJson(props);
    cbs_.animated_update(cbs_.ctx, static_cast<int>(tag), json.c_str(), json.size());
  }

  void schedulerDidUpdateShadowTree(
      const std::unordered_map<Tag, folly::dynamic>& /*tagToProps*/) override {}

  void schedulerShouldMergeReactRevision(SurfaceId /*surfaceId*/) override {}

  void schedulerDidCaptureViewSnapshot(Tag /*tag*/, SurfaceId /*surfaceId*/) override {}

  void schedulerDidSetViewSnapshot(
      Tag /*sourceTag*/, Tag /*targetTag*/, SurfaceId /*surfaceId*/) override {}

  void schedulerDidClearPendingSnapshots() override {}

 private:
  void remember(const ShadowView& view) {
    (*mounted_)[view.tag] = {view.eventEmitter, view.state};
  }

  RnGpuFabricCallbacks cbs_;
  MountedMap* mounted_;
};

} // namespace

std::unique_ptr<SchedulerDelegate> makeHostSchedulerDelegate(
    RnGpuFabricCallbacks cbs, MountedMap* mounted) {
  return std::make_unique<HostSchedulerDelegate>(cbs, mounted);
}

} // namespace rngpu::fabric_host
