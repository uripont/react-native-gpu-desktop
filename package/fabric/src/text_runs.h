// Flatten a Fabric AttributedString into UTF-8 text plus one attribute
// run per fragment.
//
// Both text seams call this so the measurement pass
// (TextLayoutManager.cpp, which decides where lines wrap) and the mount
// pass (mount.cpp, which decides what gets painted) derive the
// runs from the same code. A divergence here shows up as text that
// wraps at a different place than it paints.
#pragma once

#include <react/renderer/attributedstring/AttributedString.h>
#include <react/renderer/attributedstring/ParagraphAttributes.h>
#include <react/renderer/attributedstring/TextAttributes.h>

#include <algorithm>
#include <cmath>
#include <string>
#include <vector>

#include "rngpu_text_run.h"

namespace rngpu {

inline uint32_t argbOf(const facebook::react::SharedColor& color) {
  return color ? static_cast<uint32_t>(*color) : 0;
}

// The run points into `attrs` for the font family.
inline RnGpuTextRun runFromTextAttributes(
    const facebook::react::TextAttributes& attrs,
    size_t offset,
    size_t length) {
  RnGpuTextRun run{};
  run.offset = offset;
  run.length = length;
  run.font_size = !std::isnan(attrs.fontSize) && attrs.fontSize > 0
      ? static_cast<float>(attrs.fontSize)
      : 14.0f;
  run.font_weight = attrs.fontWeight.has_value()
      ? static_cast<int>(attrs.fontWeight.value())
      : 400;
  run.italic = attrs.fontStyle.has_value() &&
          attrs.fontStyle.value() == facebook::react::FontStyle::Italic
      ? 1
      : 0;
  run.argb = argbOf(attrs.foregroundColor);
  run.letter_spacing = !std::isnan(attrs.letterSpacing)
      ? static_cast<float>(attrs.letterSpacing)
      : 0.0f;
  run.decoration = 0;
  if (attrs.textDecorationLineType.has_value()) {
    using facebook::react::TextDecorationLineType;
    switch (attrs.textDecorationLineType.value()) {
      case TextDecorationLineType::Underline:
        run.decoration = RNGPU_TEXT_DECORATION_UNDERLINE;
        break;
      case TextDecorationLineType::Strikethrough:
        run.decoration = RNGPU_TEXT_DECORATION_LINE_THROUGH;
        break;
      case TextDecorationLineType::UnderlineStrikethrough:
        run.decoration = RNGPU_TEXT_DECORATION_UNDERLINE |
            RNGPU_TEXT_DECORATION_LINE_THROUGH;
        break;
      default:
        break;
    }
  }
  run.decoration_argb = argbOf(attrs.textDecorationColor);
  if (!attrs.fontFamily.empty()) {
    run.family = attrs.fontFamily.data();
    run.family_len = attrs.fontFamily.size();
  }
  using facebook::react::TextTransform;
  switch (attrs.textTransform.value_or(TextTransform::None)) {
    case TextTransform::Uppercase:
      run.transform = 1;
      break;
    case TextTransform::Lowercase:
      run.transform = 2;
      break;
    case TextTransform::Capitalize:
      run.transform = 3;
      break;
    default:
      break;
  }
  run.font_variant = attrs.fontVariant.has_value()
      ? static_cast<int>(attrs.fontVariant.value())
      : 0;
  run.background_argb = argbOf(attrs.backgroundColor);
  run.shadow_argb = argbOf(attrs.textShadowColor);
  if (attrs.textShadowOffset.has_value()) {
    run.shadow_offset[0] = static_cast<float>(attrs.textShadowOffset->width);
    run.shadow_offset[1] = static_cast<float>(attrs.textShadowOffset->height);
  }
  run.shadow_radius = !std::isnan(attrs.textShadowRadius)
      ? static_cast<float>(attrs.textShadowRadius)
      : 0.0f;
  return run;
}

inline RnGpuParagraph paragraphFrom(
    const facebook::react::TextAttributes& attrs,
    const facebook::react::ParagraphAttributes& paragraph) {
  using facebook::react::EllipsizeMode;
  using facebook::react::TextAlignment;
  RnGpuParagraph out{};
  switch (attrs.alignment.value_or(TextAlignment::Natural)) {
    case TextAlignment::Natural:
      out.align = 0;
      break;
    case TextAlignment::Left:
      out.align = 1;
      break;
    case TextAlignment::Center:
      out.align = 2;
      break;
    case TextAlignment::Right:
      out.align = 3;
      break;
    case TextAlignment::Justified:
      out.align = 4;
      break;
  }
  out.max_lines = std::max(paragraph.maximumNumberOfLines, 0);
  switch (paragraph.ellipsizeMode) {
    case EllipsizeMode::Clip:
      out.ellipsize = 0;
      break;
    case EllipsizeMode::Head:
      out.ellipsize = 1;
      break;
    case EllipsizeMode::Tail:
      out.ellipsize = 2;
      break;
    case EllipsizeMode::Middle:
      out.ellipsize = 3;
      break;
  }
  out.fit = paragraph.adjustsFontSizeToFit ? 1 : 0;
  out.minimum_font_scale = std::isnan(paragraph.minimumFontScale)
      ? 0.0f
      : static_cast<float>(paragraph.minimumFontScale);
  // React Native's own floor on both platforms.
  out.minimum_font_size = std::isnan(paragraph.minimumFontSize)
      ? 4.0f
      : static_cast<float>(paragraph.minimumFontSize);
  return out;
}

// Concatenates the fragments into `text` and appends one run per
// fragment to `runs` (both are cleared first). Empty fragments produce
// no run, so the runs stay a partition of the string.
inline void flattenAttributedString(
    const facebook::react::AttributedString& attributedString,
    std::string& text,
    std::vector<RnGpuTextRun>& runs) {
  text.clear();
  runs.clear();
  for (const auto& fragment : attributedString.getFragments()) {
    if (fragment.string.empty()) {
      continue;
    }
    runs.push_back(runFromTextAttributes(
        fragment.textAttributes, text.size(), fragment.string.size()));
    if (fragment.isAttachment()) {
      const auto& size = fragment.parentShadowView.layoutMetrics.frame.size;
      auto& run = runs.back();
      run.attachment = 1;
      run.attachment_size[0] = static_cast<float>(size.width);
      run.attachment_size[1] = static_cast<float>(size.height);
      // Its own style is the surrounding text's, which does not reach into
      // the view.
      run.decoration = 0;
      run.transform = 0;
      run.shadow_argb = 0;
    }
    text += fragment.string;
  }
}

} // namespace rngpu
