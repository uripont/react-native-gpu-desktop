// One styled run inside a paragraph: an AttributedString fragment's
// TextAttributes plus the byte range of the flattened UTF-8 text it
// covers.
//
// Shared by the two text seams so painting and measurement see exactly
// the same styling and therefore wrap identically: the mutation stream
// (rngpu_fabric.h) and the layout measurement callback
// (rngpu_text_measure.h).
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Bit set for RnGpuTextRun::decoration (RN textDecorationLine). */
enum RnGpuTextDecoration {
  RNGPU_TEXT_DECORATION_UNDERLINE = 1 << 0,
  RNGPU_TEXT_DECORATION_LINE_THROUGH = 1 << 1,
};

typedef struct RnGpuTextRun {
  /* Byte offset and length into the flattened UTF-8 text. Runs are in
     order and cover the whole string. */
  size_t offset;
  size_t length;
  float font_size;
  int font_weight;
  int italic;
  uint32_t argb;
  /* RN letterSpacing in logical px; 0 when unset. */
  float letter_spacing;
  /* Bit set of RnGpuTextDecoration. */
  int decoration;
  /* textDecorationColor; 0 draws the line in the text's color. */
  uint32_t decoration_argb;
  /* RN fontFamily as UTF-8, null when unset. Lives as long as the text
     attributes the run was made from. */
  const char* family;
  size_t family_len;
  /* RN textTransform: 0 none, 1 uppercase, 2 lowercase, 3 capitalize. The
     receiver applies it, so offsets are into the text as written. */
  int transform;
  /* RN fontVariant: React Native's own FontVariant bits. */
  int font_variant;
  /* The background of a nested <Text>; 0 for none. */
  uint32_t background_argb;
  /* textShadowColor (0 for no shadow), textShadowOffset and
     textShadowRadius, in logical px. */
  uint32_t shadow_argb;
  float shadow_offset[2];
  float shadow_radius;
  /* A view or image inside the text: the run is one U+FFFC character, and
     stands for a box of this size on the baseline. */
  int attachment;
  float attachment_size[2];
} RnGpuTextRun;

/* How a whole paragraph is laid out, next to its runs' own styling. */
typedef struct RnGpuParagraph {
  /* RN textAlign: 0 natural (by script), 1 left, 2 center, 3 right,
     4 justified. */
  int align;
  /* RN numberOfLines; 0 for no limit. */
  int max_lines;
  /* RN ellipsizeMode, for text past max_lines: 0 clip, 1 head, 2 tail,
     3 middle. */
  int ellipsize;
  /* RN adjustsFontSizeToFit: a text too big for its box or its line limit
     is drawn smaller, down to `minimum_font_scale` of its size and no font
     below `minimum_font_size`. */
  int fit;
  float minimum_font_scale;
  float minimum_font_size;
} RnGpuParagraph;

#ifdef __cplusplus
}
#endif
