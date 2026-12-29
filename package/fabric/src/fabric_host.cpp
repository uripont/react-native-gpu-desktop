// The Fabric host: stands up React Native's real renderer core
// (Scheduler, ShadowTree, Yoga, UIManagerBinding) on the shell's JSI
// runtime and streams mounting transactions out through a C ABI the
// Rust painter consumes. Single-threaded model: JS, layout, and
// mounting all run on the shell's main thread, so the RuntimeExecutor
// invokes immediately and transactions are pulled synchronously.
//
// Init order follows lucid-softworks/react-native-linux's RNLinuxHost.
//
// This file is the scheduler setup. The rest of the host lives beside it:
// components.cpp (component registry), mount.cpp (mutation stream),
// turbo_modules.cpp (native modules JS can call), c_api.cpp (the
// rngpu_fabric_* C ABI), all sharing fabric_host_internal.h.

#include <react/renderer/core/EventBeat.h>
#include <react/renderer/runtimescheduler/RuntimeSchedulerBinding.h>
#include <react/renderer/textlayoutmanager/TextLayoutManager.h>
#include <react/renderer/uimanager/UIManagerBinding.h>
#include <react/featureflags/ReactNativeFeatureFlags.h>
#include <react/featureflags/ReactNativeFeatureFlagsDefaults.h>
#include <ReactCommon/TurboModuleWithJSIBindings.h>

#include <cstdio>
#include <exception>

#include "fabric_host_internal.h"
#include "rngpu_image_size.h"

namespace rngpu::fabric_host {

namespace {

// Single-threaded beat: induce on the spot through the runtime scheduler.
class SyncEventBeat final : public EventBeat {
 public:
  SyncEventBeat(std::shared_ptr<OwnerBox> ownerBox, RuntimeScheduler& runtimeScheduler)
      : EventBeat(std::move(ownerBox), runtimeScheduler) {}

  void request() const override {
    EventBeat::request();
    const_cast<SyncEventBeat*>(this)->induce();
  }
};

// CallInvoker over the serialized executor: single-threaded host, so
// async and sync both ride the same queue (re-entrant posts drain at
// the outermost invocation, preserving ordering).
class HostCallInvoker : public CallInvoker {
 public:
  explicit HostCallInvoker(RuntimeExecutor exec) : exec_(std::move(exec)) {}
  void invokeAsync(CallFunc&& fn) noexcept override {
    exec_([fn = std::move(fn)](jsi::Runtime& rt) { fn(rt); });
  }
  void invokeAsync(std::function<void()>&& fn) noexcept override {
    exec_([fn = std::move(fn)](jsi::Runtime&) { fn(); });
  }
  void invokeSync(CallFunc&& fn) override {
    exec_([fn = std::move(fn)](jsi::Runtime& rt) { fn(rt); });
  }

 private:
  RuntimeExecutor exec_;
};

// Feature flags this host needs on before the Scheduler exists.
class HostFeatureFlags : public ReactNativeFeatureFlagsDefaults {
 public:
  bool cxxNativeAnimatedEnabled() override { return true; }
  bool enableBridgelessArchitecture() override { return true; }
  // Gives React the nodes a commit laid out. Without it React keeps the ones
  // it made, so every later commit lays out and copies the same nodes again.
  // Safe here: rendering and committing share one thread.
  bool updateRuntimeShadowNodeReferencesOnCommit() override { return true; }
};

} // namespace

void reportCurrentException(const char* where) noexcept {
  try {
    throw;
  } catch (const std::exception& e) {
    // jsi::JSError puts the JS message and stack in what().
    fprintf(stderr, "[fabric] %s: %s\n", where, e.what());
  } catch (...) {
    fprintf(stderr, "[fabric] %s: unknown exception\n", where);
  }
}

// Single-threaded, but SERIALIZED, not naively inline: closures run
// immediately when nothing else is running, and are deferred to the end
// of the outermost invocation when posted re-entrantly. RN's schedulers
// assume the executor is an asynchronous queue; with a plain `fn(*rt)`
// executor, RuntimeScheduler_Legacy::scheduleWork (whose closure ends in
// startWorkLoop, with no isPerformingWork_ guard) re-enters the work loop
// from inside a running task whenever an event beat induces during a
// commit. That re-entry executes the current task twice and pops it, and
// the outer executeTask then reads taskQueue_.top() on emptied storage: a
// stale shared_ptr whose refcount lives in freed memory. Mounting a
// ScrollView (whose commit dispatches events through the beat) crashed
// exactly there.
//
// A closure that throws is reported and the rest still run, as they would
// from a real queue.
void SerialExecutor::post(std::function<void(jsi::Runtime&)>&& work) {
  if (runtime == nullptr) {
    return;
  }
  queue.push_back(std::move(work));
  if (draining) {
    return;
  }
  draining = true;
  while (!queue.empty()) {
    auto next = std::move(queue.front());
    queue.pop_front();
    try {
      next(*runtime);
    } catch (...) {
      reportCurrentException("uncaught error in a scheduled task");
    }
  }
  draining = false;
}

LayoutConstraints makeConstraints(double width, double height) {
  LayoutConstraints constraints;
  // Window semantics: the root fills the surface exactly.
  constraints.minimumSize = {static_cast<Float>(width), static_cast<Float>(height)};
  constraints.maximumSize = {static_cast<Float>(width), static_cast<Float>(height)};
  constraints.layoutDirection = LayoutDirection::LeftToRight;
  return constraints;
}

// Process-wide: the feature-flag override is installed once, before the
// first Scheduler is built.
void applyHostFeatureFlags() {
  static bool flagsSet = false;
  if (!flagsSet) {
    flagsSet = true;
    ReactNativeFeatureFlags::override(std::make_unique<HostFeatureFlags>());
  }
}

FabricHost* createFabricHost(void* jsi_runtime, const RnGpuFabricCallbacks* cbs) {
  auto* host = new FabricHost();
  host->runtime = static_cast<jsi::Runtime*>(jsi_runtime);
  host->executor = std::make_shared<SerialExecutor>();
  host->executor->runtime = host->runtime;
  host->animatedDriver = std::make_shared<AnimatedDriver>();
  host->cbs = *cbs;
  host->delegate = makeHostSchedulerDelegate(host->cbs, &host->mounted);
  // Image sizing rides the same seam text measurement does: the
  // replaced ImageManager lives in its own translation unit and reaches
  // the host only through this registration.
  rngpu_set_image_size(host->cbs.image_size, host->cbs.ctx);
  host->contextContainer = std::make_shared<ContextContainer>();
  host->contextContainer->insert(
      "TextLayoutManager",
      std::shared_ptr<TextLayoutManager>(
          std::make_shared<TextLayoutManager>(host->contextContainer)));
  return host;
}

SchedulerToolbox makeSchedulerToolbox(FabricHost* host) {
  SchedulerToolbox toolbox;
  toolbox.contextContainer = host->contextContainer;
  {
    auto providers = host->providers;
    toolbox.componentRegistryFactory =
        [providers](const EventDispatcher::Weak& eventDispatcher,
                    const std::shared_ptr<const ContextContainer>& cc) {
          return providers->createComponentDescriptorRegistry({eventDispatcher, cc});
        };
  }

  toolbox.runtimeExecutor =
      [executor = host->executor](std::function<void(jsi::Runtime&)>&& work) {
        executor->post(std::move(work));
      };
  return toolbox;
}

void createScheduler(FabricHost* host, SchedulerToolbox& toolbox) {
  host->runtimeScheduler = std::make_shared<RuntimeScheduler>(toolbox.runtimeExecutor);
  host->contextContainer->insert(
      RuntimeSchedulerKey, std::weak_ptr<RuntimeScheduler>(host->runtimeScheduler));

  auto& runtimeScheduler = *host->runtimeScheduler;
  toolbox.eventBeatFactory =
      [&runtimeScheduler](std::shared_ptr<EventBeat::OwnerBox> ownerBox)
      -> std::unique_ptr<EventBeat> {
    return std::make_unique<SyncEventBeat>(std::move(ownerBox), runtimeScheduler);
  };

  host->scheduler = std::make_unique<Scheduler>(
      toolbox, /*animationDelegate=*/nullptr, host->delegate.get());
}

void installFabricBindings(FabricHost* host) {
  // Install globalThis.nativeFabricUIManager + bridgeless flag, plus the
  // RuntimeScheduler binding completeRoot expects.
  auto uiManager = host->scheduler->getUIManager();
  auto& runtime = *host->runtime;
  runtime.global().setProperty(runtime, "RN$Bridgeless", true);
  RuntimeSchedulerBinding::createAndInstallIfNeeded(runtime, host->runtimeScheduler);
  UIManagerBinding::createAndInstallIfNeeded(runtime, uiManager);
}

void installNativeAnimated(FabricHost* host, SchedulerToolbox& toolbox) {
  auto& runtime = *host->runtime;
  // NativeAnimated: the provider wires the nodes manager to this
  // UIManager (direct manipulation reaches the delegate above; layout
  // props re-commit through the shadow tree). The render tick it
  // hands us runs from rngpu_fabric_on_frame while drivers are live.
  host->jsInvoker = std::make_shared<HostCallInvoker>(toolbox.runtimeExecutor);
  host->animatedProvider = std::make_shared<NativeAnimatedNodesManagerProvider>(
      [driver = host->animatedDriver](std::function<void()>&& tick, bool /*isAsync*/) {
        driver->tick = std::move(tick);
      },
      [driver = host->animatedDriver](bool /*isAsync*/) { driver->tick = nullptr; });
  host->animatedModule =
      std::make_shared<AnimatedModule>(host->jsInvoker, host->animatedProvider);
  TurboModuleWithJSIBindings::installJSIBindings(host->animatedModule, runtime);
}

} // namespace rngpu::fabric_host
