// C seam for text measurement: the Rust host registers the cosmic-text
// backed functions that Fabric's TextLayoutManager calls during Yoga
// layout.
#pragma once

#include <stddef.h>

#include "rngpu_text_run.h"

#ifdef __cplusplus
extern "C" {
#endif

/* A text to lay out. font_size, font_weight and line_height are the first
   run's values (the paragraph's own attributes); `runs` carries every
   fragment's attributes so the host shapes the same rich text it will
   later paint, and wrapping matches. */
typedef struct RnGpuText {
  const char* utf8;
  size_t len;
  float font_size;
  int font_weight;
  /* 0 for the font's own. */
  float line_height;
  const RnGpuTextRun* runs;
  size_t run_count;
  RnGpuParagraph paragraph;
} RnGpuText;

/* Where a view inside the text goes, from the text's top left corner. */
typedef struct RnGpuAttachmentPlace {
  float x;
  float y;
  /* 0 when the view is on a line, or in a part of one, that is cut off. */
  int visible;
} RnGpuAttachmentPlace;

/* A line of laid-out text. */
typedef struct RnGpuTextLine {
  /* Lives for the call. */
  const char* utf8;
  size_t len;
  float x;
  float y;
  float width;
  float height;
  /* From the line's top down to its baseline. */
  float baseline;
  /* Heights of a capital letter and of an x in the line's first font. */
  float cap_height;
  float x_height;
} RnGpuTextLine;

/* Writes the text's size, and one place per run that is an attachment, in
   order. Either limit may be infinite; only a text that shrinks to fit looks
   at the height. */
typedef void (*RnGpuMeasureTextFn)(
    void* ctx,
    const RnGpuText* text,
    float max_width,
    float max_height,
    float* out_width,
    float* out_height,
    RnGpuAttachmentPlace* out_attachments);

/* Calls `line` with `line_ctx` for each line of the text in a box
   of this size. */
typedef void (*RnGpuMeasureLinesFn)(
    void* ctx,
    const RnGpuText* text,
    float width,
    float height,
    void (*line)(void* line_ctx, const RnGpuTextLine* line),
    void* line_ctx);

/* Null functions clear the registration. */
void rngpu_set_text_measure(
    RnGpuMeasureTextFn text, RnGpuMeasureLinesFn lines, void* ctx);

#ifdef __cplusplus
}
#endif
