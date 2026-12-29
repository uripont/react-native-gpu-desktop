// Host-backed implementation of facebook::react::ImageManager.
//
// Replaces RN's stock cxx variant, which returns an ImageRequest with
// no size at all, so every <Image> whose dimensions do not come from JS
// laid out 0x0. This one answers requestImage with the source's natural
// pixel size, read by the Rust host from the image header (no full
// decode), and the Image shadow node measures from that. Same pattern
// (and same reason) as the TextLayoutManager replacement next door: the
// header stays RN's own and CMake excludes the stock .cpp so this
// definition wins.
//
// Loading, decoding and painting still happen entirely on the render
// side; nothing here retains pixels. The size lookup is memoized
// because Yoga calls the measure hook repeatedly across a layout pass
// and each miss costs a file read.

#include <react/renderer/imagemanager/ImageManager.h>

#include "rngpu_image_size.h"

#include <string>
#include <unordered_map>

namespace {
RnGpuImageSizeFn gSizeFn = nullptr;
void* gSizeCtx = nullptr;

// uri -> natural size in pixels. Only sizes that were read: a file that
// is not there yet may be by the next layout.
std::unordered_map<std::string, facebook::react::Size>& sizeCache() {
  static std::unordered_map<std::string, facebook::react::Size> cache;
  return cache;
}
} // namespace

extern "C" void rngpu_set_image_size(RnGpuImageSizeFn fn, void* ctx) {
  gSizeFn = fn;
  gSizeCtx = ctx;
  sizeCache().clear();
}

namespace facebook::react {

ImageManager::ImageManager(
    const std::shared_ptr<const ContextContainer>& /*contextContainer*/) {
  // Silence unused-private-field warning (the member belongs to RN's
  // header, which platform implementations use for their own state; we
  // keep ours in this translation unit).
  (void)self_;
}

ImageManager::~ImageManager() = default;

ImageRequest ImageManager::requestImage(
    const ImageSource& imageSource,
    SurfaceId /*surfaceId*/,
    const ImageRequestParams& /*imageRequestParams*/,
    Tag /*tag*/) const {
  auto source = imageSource;

  // A source that already carries dimensions needs no lookup: that is
  // every require()d asset (the asset registry knows them) and any
  // {uri, width, height} the app wrote by hand. Callers that pass the
  // laid-out frame size in (ImageShadowNode::getImageSource does) also
  // land here and keep what they passed.
  if (source.size.width <= 0 || source.size.height <= 0) {
    if (gSizeFn != nullptr && !source.uri.empty()) {
      auto found = sizeCache().find(source.uri);
      int32_t width = 0;
      int32_t height = 0;
      if (found != sizeCache().end()) {
        source.size = found->second;
      } else if (
          gSizeFn(
              gSizeCtx,
              source.uri.c_str(),
              source.uri.size(),
              &width,
              &height) != 0) {
        source.size = Size{
            .width = static_cast<Float>(width),
            .height = static_cast<Float>(height)};
        sizeCache().emplace(source.uri, source.size);
      }
    }
  }

  return {source, nullptr, {}};
}

} // namespace facebook::react
