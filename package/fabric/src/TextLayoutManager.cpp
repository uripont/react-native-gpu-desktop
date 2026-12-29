// Host-backed implementation of facebook::react::TextLayoutManager.
//
// Replaces RN's stock cxx variant (which measures every text as {0,0})
// with callbacks into the Rust host, where cosmic-text shapes the
// paragraph with the same fonts the renderer paints with. Same pattern
// react-native-linux uses with Pango. CMake excludes the stock .cpp and
// puts our header first, so these definitions win.

#include <react/renderer/attributedstring/AttributedString.h>
#include <react/renderer/textlayoutmanager/TextLayoutManager.h>

#include "rngpu_text_measure.h"
#include "text_runs.h"

#include <string>
#include <vector>

namespace {
RnGpuMeasureTextFn gMeasureText = nullptr;
RnGpuMeasureLinesFn gMeasureLines = nullptr;
void* gMeasureCtx = nullptr;
} // namespace

extern "C" void rngpu_set_text_measure(
    RnGpuMeasureTextFn text, RnGpuMeasureLinesFn lines, void* ctx) {
  gMeasureText = text;
  gMeasureLines = lines;
  gMeasureCtx = ctx;
}

namespace facebook::react {

namespace {

// Hands `use` the text as the host takes it. Every fragment's attributes
// become a run, so the host shapes the same rich text it will paint: a
// nested <Text> with a bigger font or its own letterSpacing changes where
// the paragraph wraps, and measurement has to see it.
template <typename Use>
void withText(
    const AttributedString& attributedString,
    const ParagraphAttributes& paragraphAttributes,
    Use use) {
  std::string utf8;
  std::vector<RnGpuTextRun> runs;
  rngpu::flattenAttributedString(attributedString, utf8, runs);
  const auto& fragments = attributedString.getFragments();
  const auto& attrs = fragments.empty() ? TextAttributes{}
                                        : fragments.front().textAttributes;
  RnGpuText text{};
  text.utf8 = utf8.c_str();
  text.len = utf8.size();
  text.font_size =
      attrs.fontSize > 0 ? static_cast<float>(attrs.fontSize) : 14.0f;
  text.font_weight = attrs.fontWeight.has_value()
      ? static_cast<int>(attrs.fontWeight.value())
      : 400;
  text.line_height = !std::isnan(attrs.lineHeight) && attrs.lineHeight > 0
      ? static_cast<float>(attrs.lineHeight)
      : 0.0f;
  text.runs = runs.data();
  text.run_count = runs.size();
  text.paragraph = rngpu::paragraphFrom(attrs, paragraphAttributes);
  use(text);
}

} // namespace

TextLayoutManager::TextLayoutManager(
    const std::shared_ptr<const ContextContainer>& contextContainer)
    : contextContainer_(contextContainer), textMeasureCache_() {}

TextMeasurement TextLayoutManager::measure(
    const AttributedStringBox& attributedStringBox,
    const ParagraphAttributes& paragraphAttributes,
    const TextLayoutContext& layoutContext,
    const LayoutConstraints& layoutConstraints) const {
  auto& attributedString = attributedStringBox.getValue();

  auto measurement = textMeasureCache_.get(
      {attributedString, paragraphAttributes, layoutConstraints},
      [&]() -> TextMeasurement {
        // Only a TextInput with no value and no placeholder measures an
        // empty string: it is still one line tall.
        const bool empty = attributedString.isEmpty();
        AttributedString measured = attributedString;
        if (empty) {
          measured.appendFragment(
              {.string = " ",
               .textAttributes = attributedString.getBaseTextAttributes(),
               .parentShadowView = {}});
        }
        // React Native expects one entry per attachment, whatever happens.
        std::vector<Size> boxes;
        for (const auto& fragment : measured.getFragments()) {
          if (fragment.isAttachment()) {
            boxes.push_back(fragment.parentShadowView.layoutMetrics.frame.size);
          }
        }
        std::vector<RnGpuAttachmentPlace> places(boxes.size());
        float width = 0;
        float height = 0;
        if (gMeasureText != nullptr) {
          withText(measured, paragraphAttributes, [&](const RnGpuText& text) {
            gMeasureText(
                gMeasureCtx,
                &text,
                static_cast<float>(layoutConstraints.maximumSize.width),
                static_cast<float>(layoutConstraints.maximumSize.height),
                &width,
                &height,
                places.data());
          });
        }
        TextMeasurement::Attachments attachments;
        for (size_t i = 0; i < boxes.size(); i++) {
          attachments.push_back(TextMeasurement::Attachment{
              .frame = {{places[i].x, places[i].y}, boxes[i]},
              .isClipped = places[i].visible == 0});
        }
        return TextMeasurement{
            {empty ? 0 : static_cast<Float>(width), static_cast<Float>(height)},
            std::move(attachments)};
      });

  measurement.size = layoutConstraints.clamp(measurement.size);
  return measurement;
}

LinesMeasurements TextLayoutManager::measureLines(
    const AttributedStringBox& attributedStringBox,
    const ParagraphAttributes& paragraphAttributes,
    const Size& size) const {
  LinesMeasurements lines;
  if (gMeasureLines == nullptr) {
    return lines;
  }
  withText(
      attributedStringBox.getValue(),
      paragraphAttributes,
      [&](const RnGpuText& text) {
        gMeasureLines(
            gMeasureCtx,
            &text,
            static_cast<float>(size.width),
            static_cast<float>(size.height),
            [](void* out, const RnGpuTextLine* line) {
              static_cast<LinesMeasurements*>(out)->emplace_back(
                  std::string(line->utf8, line->len),
                  Rect{{line->x, line->y}, {line->width, line->height}},
                  line->height - line->baseline,
                  line->cap_height,
                  line->baseline,
                  line->x_height);
            },
            &lines);
      });
  return lines;
}

} // namespace facebook::react
