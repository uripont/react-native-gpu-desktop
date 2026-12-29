// Internal header shared by the Fabric host's translation units
// (fabric_host.cpp, components.cpp, mount.cpp, turbo_modules.cpp,
// c_api.cpp). Not part of the C ABI: that is rngpu_fabric.h.
//
// Holds the FabricHost state every piece touches, the two prop classes
// the mount pass reads back, and the entry points the pieces call across
// files. Everything else stays private to the .cpp that owns it.
#pragma once

#include <react/renderer/componentregistry/ComponentDescriptorProviderRegistry.h>
#include <react/renderer/components/view/ViewProps.h>
#include <react/renderer/core/EventEmitter.h>
#include <react/renderer/core/State.h>
#include <react/renderer/core/propsConversions.h>
#include <react/renderer/runtimescheduler/RuntimeScheduler.h>
#include <react/renderer/scheduler/Scheduler.h>
#include <react/renderer/scheduler/SchedulerDelegate.h>
#include <react/renderer/scheduler/SchedulerToolbox.h>
#include <react/renderer/scheduler/SurfaceHandler.h>
#include <react/renderer/animated/AnimatedModule.h>
#include <react/renderer/animated/NativeAnimatedNodesManagerProvider.h>
#include <react/utils/ContextContainer.h>
#include <ReactCommon/CallInvoker.h>

#include <jsi/jsi.h>

#include <deque>
#include <functional>
#include <memory>
#include <string>
#include <unordered_map>

#include "rngpu_fabric.h"

namespace jsi = facebook::jsi;
using namespace facebook::react;

namespace rngpu::fabric_host {

// RNGPUMaskedView: a View whose first child masks the others.
extern const char RNGPUMaskedViewComponentName[];

// RNGPUWebView: the desktop webview host component. The JS side
// registers a matching static view config (package/js/libraries/webview.js);
// the shell side owns the actual web engine behind a provider trait.
// Only the source URI crosses the mount stream; navigation state and
// page events flow back through the generic component-event dispatch.

class RNGPUWebViewProps final : public ViewProps {
 public:
  RNGPUWebViewProps() = default;
  RNGPUWebViewProps(
      const PropsParserContext& context,
      const RNGPUWebViewProps& sourceProps,
      const RawProps& rawProps)
      : ViewProps(context, sourceProps, rawProps),
        sourceUri(convertRawProp(
            context,
            rawProps,
            "sourceUri",
            sourceProps.sourceUri,
            {})) {}

  std::string sourceUri{};
};

class RNGPUGPUViewportProps final : public ViewProps {
 public:
  RNGPUGPUViewportProps() = default;
  RNGPUGPUViewportProps(const PropsParserContext& context,
      const RNGPUGPUViewportProps& source, const RawProps& raw)
      : ViewProps(context, source, raw),
        scene(convertRawProp(context, raw, "scene", source.scene, std::string{})),
        command(convertRawProp(context, raw, "command", source.command, std::string{})) {}
  std::string scene{};
  std::string command{};
};

// One element of a react-native-svg drawing (package/js/libraries/svg). The
// outermost one is laid out like a View and draws them all.
class RNGPUSvgElementProps final : public ViewProps {
 public:
  RNGPUSvgElementProps() = default;
  RNGPUSvgElementProps(const PropsParserContext& context,
      const RNGPUSvgElementProps& source, const RawProps& raw)
      : ViewProps(context, source, raw),
        name(convertRawProp(context, raw, "name", source.name, std::string{})),
        attributes(convertRawProp(context, raw, "attributes", source.attributes, std::string{"{}"})) {}
  std::string name{};
  std::string attributes{"{}"};
};

// What the host needs of a mounted view to talk back to React Native.
struct Mounted {
  std::shared_ptr<const EventEmitter> emitter;
  std::shared_ptr<const State> state;
};
using MountedMap = std::unordered_map<Tag, Mounted>;

// The runtime executor's queue. Shared with the closures handed to React
// Native, which can outlive the host: once `runtime` is cleared, work
// posted here is dropped.
struct SerialExecutor {
  jsi::Runtime* runtime = nullptr;
  std::deque<std::function<void(jsi::Runtime&)>> queue;
  bool draining = false;

  void post(std::function<void(jsi::Runtime&)>&& work);
};

// The per-frame tick NativeAnimated hands over while drivers run. Shared
// for the same reason: JS keeps the module, and through it the callbacks
// that write here, until the runtime is destroyed.
struct AnimatedDriver {
  std::function<void()> tick;
};

struct FabricHost {
  jsi::Runtime* runtime = nullptr;
  RnGpuFabricCallbacks cbs{};
  std::unique_ptr<SchedulerDelegate> delegate;
  std::shared_ptr<ContextContainer> contextContainer;
  std::shared_ptr<ComponentDescriptorProviderRegistry> providers;
  std::shared_ptr<RuntimeScheduler> runtimeScheduler;
  std::unique_ptr<Scheduler> scheduler;
  std::unique_ptr<SurfaceHandler> surface;
  // The mounted views by tag (from the mounting stream): events dispatch
  // through their emitters.
  MountedMap mounted;
  // Per-TextInput native event counter (RN's controlled-input
  // bookkeeping: JS echoes it back as mostRecentEventCount).
  std::unordered_map<Tag, int> eventCounts;
  std::shared_ptr<SerialExecutor> executor;
  // NativeAnimated (RN's C++ animated node graph, driven from the
  // host's frame loop).
  std::shared_ptr<CallInvoker> jsInvoker;
  std::shared_ptr<NativeAnimatedNodesManagerProvider> animatedProvider;
  std::shared_ptr<AnimatedModule> animatedModule;
  std::shared_ptr<AnimatedDriver> animatedDriver;
};

// Print the exception being handled. Call from a catch block only.
void reportCurrentException(const char* where) noexcept;

// fabric_host.cpp: process and scheduler setup.
void applyHostFeatureFlags();
FabricHost* createFabricHost(void* jsi_runtime, const RnGpuFabricCallbacks* cbs);
SchedulerToolbox makeSchedulerToolbox(FabricHost* host);
void createScheduler(FabricHost* host, SchedulerToolbox& toolbox);
void installFabricBindings(FabricHost* host);
void installNativeAnimated(FabricHost* host, SchedulerToolbox& toolbox);
LayoutConstraints makeConstraints(double width, double height);

// components.cpp: the component registry and the modal layer's screen size.
void installComponentProviders(FabricHost* host);
void setModalScreenSize(double width, double height);

// mount.cpp: the scheduler delegate that turns mounting transactions
// into RnGpuMutation records on the host's callbacks.
std::unique_ptr<SchedulerDelegate> makeHostSchedulerDelegate(
    RnGpuFabricCallbacks cbs, MountedMap* mounted);

// turbo_modules.cpp: the JS-visible native module surface.
void installTurboModuleProxy(FabricHost* host);

} // namespace rngpu::fabric_host
