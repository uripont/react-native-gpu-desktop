// C seam for image sizing: the Rust host registers a function that
// reports an image source's natural pixel size (read from the file
// header, no full decode), which Fabric's ImageManager answers
// requestImage with and the Image shadow node measures from during Yoga
// layout. Same shape as rngpu_text_measure.h, for the same reason: the
// class being replaced is a separate translation unit with no access to
// the host handle.
#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef int (*RnGpuImageSizeFn)(
    void* ctx,
    const char* uri,
    size_t uri_len,
    int32_t* out_width,
    int32_t* out_height);

void rngpu_set_image_size(RnGpuImageSizeFn fn, void* ctx);

#ifdef __cplusplus
}
#endif
