// Component descriptors and the registry: RN's stock set plus this host's
// own (webview, GPU viewport, SVG element, Switch, Image with intrinsic sizing, modal),
// and the View fallback for native components the host does not implement.

#include <react/renderer/components/image/ImageEventEmitter.h>
#include <react/renderer/components/image/ImageProps.h>
#include <react/renderer/components/image/ImageShadowNode.h>
#include <react/renderer/components/image/ImageState.h>
#include <react/renderer/components/iostextinput/TextInputComponentDescriptor.h>
#include <react/renderer/components/modal/ModalHostViewComponentDescriptor.h>
#include <react/renderer/components/modal/ModalHostViewUtils.h>
#include <react/renderer/components/root/RootComponentDescriptor.h>
#include <react/renderer/components/scrollview/ScrollViewComponentDescriptor.h>
#include <react/renderer/components/text/ParagraphComponentDescriptor.h>
#include <react/renderer/components/text/RawTextComponentDescriptor.h>
#include <react/renderer/components/text/TextComponentDescriptor.h>
#include <react/renderer/components/unimplementedview/UnimplementedViewComponentDescriptor.h>
#include <react/renderer/components/view/ConcreteViewShadowNode.h>
#include <react/renderer/components/view/ViewComponentDescriptor.h>
#include <react/renderer/components/FBReactNativeSpec/ComponentDescriptors.h>
#include <react/renderer/components/FBReactNativeSpec/EventEmitters.h>
#include <react/renderer/components/FBReactNativeSpec/Props.h>
#include <react/renderer/core/ConcreteComponentDescriptor.h>
#include <react/renderer/imagemanager/ImageManager.h>

// The content container has its own component from React Native 0.89.
#if __has_include(<react/renderer/components/scrollview/ScrollContentViewComponentDescriptor.h>)
#include <react/renderer/components/scrollview/ScrollContentViewComponentDescriptor.h>
#define RNGPU_HAS_SCROLL_CONTENT_VIEW
#endif

#include <algorithm>
#include <cmath>

#include "fabric_host_internal.h"

namespace {

// ModalHostView sizes itself to the screen (an absolutely positioned
// full-surface layer); the modal component asks for it here.
Size g_modalScreenSize{1024, 720};

} // namespace

namespace rngpu::fabric_host {

const char RNGPUMaskedViewComponentName[] = "RNGPUMaskedView";

namespace {

using RNGPUMaskedViewShadowNode = ConcreteViewShadowNode<RNGPUMaskedViewComponentName, ViewProps>;
using RNGPUMaskedViewComponentDescriptor = ConcreteComponentDescriptor<RNGPUMaskedViewShadowNode>;

extern const char RNGPUWebViewComponentName[] = "RNGPUWebView";

using RNGPUWebViewShadowNode =
    ConcreteViewShadowNode<RNGPUWebViewComponentName, RNGPUWebViewProps>;
using RNGPUWebViewComponentDescriptor =
    ConcreteComponentDescriptor<RNGPUWebViewShadowNode>;

extern const char RNGPUGPUViewportComponentName[] = "RNGPUGPUViewport";
using RNGPUGPUViewportShadowNode = ConcreteViewShadowNode<RNGPUGPUViewportComponentName, RNGPUGPUViewportProps>;
using RNGPUGPUViewportComponentDescriptor = ConcreteComponentDescriptor<RNGPUGPUViewportShadowNode>;

extern const char RNGPUSvgElementComponentName[] = "RNGPUSvgElement";
using RNGPUSvgElementShadowNode = ConcreteViewShadowNode<RNGPUSvgElementComponentName, RNGPUSvgElementProps>;
using RNGPUSvgElementComponentDescriptor = ConcreteComponentDescriptor<RNGPUSvgElementShadowNode>;

// Switch: RN's iOS/macOS shadow node measures via UIKit/AppKit (.mm);
// this host measures the control itself (the iOS UISwitch footprint,
// which RN's JS side assumes) and draws it in the flatten.
extern const char HostSwitchComponentName[] = "Switch";
class HostSwitchShadowNode final
    : public ConcreteViewShadowNode<HostSwitchComponentName, SwitchProps, SwitchEventEmitter> {
 public:
  using ConcreteViewShadowNode::ConcreteViewShadowNode;
  static ShadowNodeTraits BaseTraits() {
    auto traits = ConcreteViewShadowNode::BaseTraits();
    traits.set(ShadowNodeTraits::Trait::LeafYogaNode);
    traits.set(ShadowNodeTraits::Trait::MeasurableYogaNode);
    return traits;
  }
  Size measureContent(const LayoutContext&, const LayoutConstraints&) const override {
    return Size{51, 31};
  }
};
using HostSwitchComponentDescriptor = ConcreteComponentDescriptor<HostSwitchShadowNode>;

// <Image> with intrinsic sizing.
//
// RN's own ImageShadowNode is a plain leaf Yoga node with no measure
// hook: it never contributes a size, so an <Image> whose dimensions do
// not arrive from JS lays out 0x0. The mobile hosts get away with that
// because Image.ios.js copies a require()d asset's registry dimensions
// into the style, which leaves every plain {uri: ...} source sized 0x0
// there too. Here the host can do better: the ImageManager reads the
// natural size out of the file header (through the Rust decoder), so
// this node measures like a CSS replaced element. Upstream's class is
// `final`, so this is a sibling over the same props/state rather than a
// subclass; everything else about it (props, event emitter, state,
// component name) is RN's.
class HostImageShadowNode final : public ConcreteViewShadowNode<
                                      ImageComponentName,
                                      ImageProps,
                                      ImageEventEmitter,
                                      ImageState> {
 public:
  using ConcreteViewShadowNode::ConcreteViewShadowNode;

  static ShadowNodeTraits BaseTraits() {
    auto traits = ConcreteViewShadowNode::BaseTraits();
    traits.set(ShadowNodeTraits::Trait::LeafYogaNode);
    // The one difference from upstream: ask Yoga for the measure hook.
    traits.set(ShadowNodeTraits::Trait::MeasurableYogaNode);
    return traits;
  }

  static ImageState initialStateData(
      const Props::Shared& /*props*/,
      const ShadowNodeFamily::Shared& /*family*/,
      const ComponentDescriptor& /*componentDescriptor*/) {
    auto imageSource = ImageSource{ImageSource::Type::Invalid};
    return {imageSource, {imageSource, nullptr}, {}};
  }

  void setImageManager(const std::shared_ptr<ImageManager>& imageManager) {
    ensureUnsealed();
    imageManager_ = imageManager;
  }

  Size measureContent(
      const LayoutContext& /*layoutContext*/,
      const LayoutConstraints& layoutConstraints) const override {
    auto natural = naturalSize();
    if (natural.width <= 0 || natural.height <= 0) {
      return {.width = 0, .height = 0};
    }

    // Yoga only calls the measure hook for axes it cannot resolve
    // itself, and encodes an exactly-sized axis as min == max. A single
    // fixed axis therefore means "derive the other one from the aspect
    // ratio", which is what width-only <Image> styles expect.
    const auto& min = layoutConstraints.minimumSize;
    const auto& max = layoutConstraints.maximumSize;
    auto size = natural;
    if (min.width == max.width) {
      size.width = max.width;
      size.height = natural.height * (size.width / natural.width);
    } else if (min.height == max.height) {
      size.height = max.height;
      size.width = natural.width * (size.height / natural.height);
    }

    // Neither axis fixed: the natural size, scaled down uniformly if it
    // does not fit the space on offer. Clamping per axis instead would
    // distort the image, which no host does.
    Float fit = 1.0f;
    if (std::isfinite(max.width) && size.width > max.width) {
      fit = std::min(fit, max.width / size.width);
    }
    if (std::isfinite(max.height) && size.height > max.height) {
      fit = std::min(fit, max.height / size.height);
    }
    size.width *= fit;
    size.height *= fit;
    return layoutConstraints.clamp(size);
  }

 private:
  // Natural size in points: the first usable source's own dimensions
  // when JS supplied them (require()d assets do), otherwise whatever
  // the ImageManager can read from the file header. `scale` is the
  // asset's density suffix (1 for a plain file), so dividing by it
  // turns pixels into points exactly as @2x assets expect.
  Size naturalSize() const {
    for (const auto& source : getConcreteProps().sources) {
      if (source.type == ImageSource::Type::Invalid || source.uri.empty()) {
        continue;
      }
      auto size = source.size;
      if ((size.width <= 0 || size.height <= 0) && imageManager_ != nullptr) {
        size = imageManager_
                   ->requestImage(source, getSurfaceId(), {}, getTag())
                   .getImageSource()
                   .size;
      }
      auto scale = source.scale > 0 ? source.scale : 1.0f;
      return {.width = size.width / scale, .height = size.height / scale};
    }
    return {.width = 0, .height = 0};
  }

  std::shared_ptr<ImageManager> imageManager_;
};

class HostImageComponentDescriptor final
    : public ConcreteComponentDescriptor<HostImageShadowNode> {
 public:
  explicit HostImageComponentDescriptor(
      const ComponentDescriptorParameters& parameters)
      : ConcreteComponentDescriptor(parameters),
        // Our ImageManager holds no per-surface state (the size cache
        // lives in its translation unit and the pixels live on the
        // render side), so it is built here rather than looked up out
        // of the ContextContainer the way RN's descriptor does.
        imageManager_(std::make_shared<ImageManager>(contextContainer_)) {}

  void adopt(ShadowNode& shadowNode) const override {
    ConcreteComponentDescriptor::adopt(shadowNode);
    static_cast<HostImageShadowNode&>(shadowNode).setImageManager(
        imageManager_);
  }

 private:
  std::shared_ptr<ImageManager> imageManager_;
};

} // namespace

void setModalScreenSize(double width, double height) {
  g_modalScreenSize = Size{static_cast<Float>(width), static_cast<Float>(height)};
}

void installComponentProviders(FabricHost* host) {
  host->providers = std::make_shared<ComponentDescriptorProviderRegistry>();
  host->providers->add(concreteComponentDescriptorProvider<RootComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<ViewComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<ParagraphComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<RawTextComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<TextComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<ScrollViewComponentDescriptor>());
#ifdef RNGPU_HAS_SCROLL_CONTENT_VIEW
  host->providers->add(concreteComponentDescriptorProvider<ScrollContentViewComponentDescriptor>());
#endif
  host->providers->add(concreteComponentDescriptorProvider<HostImageComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<TextInputComponentDescriptor>());
  host->providers->add(
      concreteComponentDescriptorProvider<RNGPUWebViewComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<RNGPUGPUViewportComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<RNGPUSvgElementComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<RNGPUMaskedViewComponentDescriptor>());
  // Host-drawn widgets and the modal layer (see fillFromShadowView).
  host->providers->add(concreteComponentDescriptorProvider<HostSwitchComponentDescriptor>());
  host->providers->add(
      concreteComponentDescriptorProvider<ActivityIndicatorViewComponentDescriptor>());
  host->providers->add(concreteComponentDescriptorProvider<ModalHostViewComponentDescriptor>());

  // A native component this host does not implement (a third-party
  // library's view, such as a safe-area provider) lays out and draws its
  // children like a View, as React Native's own hosts do for unimplemented
  // views, instead of failing the whole mount. Fabric asks here on the
  // first miss for each name; the warning prints once per name.
  std::weak_ptr<const ComponentDescriptorProviderRegistry> weak = host->providers;
  host->providers->setComponentDescriptorProviderRequest([weak](ComponentName name) {
    auto providers = weak.lock();
    if (!providers) {
      return;
    }
    // A desktop window has no unsafe area, so a View is all this one is.
    if (std::string_view(name) != "SafeAreaView") {
      fprintf(stderr, "[rngpu] no desktop implementation of native component %s; drawn as a View\n", name);
    }
    auto flavor = std::make_shared<const std::string>(name);
    auto stableName = static_cast<const std::string*>(flavor.get())->c_str();
    providers->add(ComponentDescriptorProvider{
        reinterpret_cast<ComponentHandle>(stableName),
        stableName,
        flavor,
        &concreteComponentDescriptorConstructor<UnimplementedViewComponentDescriptor>});
  });
}

} // namespace rngpu::fabric_host

namespace facebook::react {
Size ModalHostViewScreenSize(void) {
  return g_modalScreenSize;
}
} // namespace facebook::react
