// The C ABI the Rust shell calls (rngpu_fabric_*, declared in
// rngpu_fabric.h): start and stop the host, drive frames, report window
// metrics, and dispatch input as React Native touch, pointer, text,
// scroll and component events through the live mounted event emitters.

#include <react/renderer/components/scrollview/ScrollEvent.h>
#include <react/renderer/components/scrollview/ScrollViewEventEmitter.h>
#include <react/renderer/components/scrollview/ScrollViewState.h>
#include <react/renderer/components/textinput/TextInputEventEmitter.h>
#include <react/renderer/components/view/TouchEventEmitter.h>
#include <react/renderer/core/ConcreteState.h>

#include <folly/json.h>
#include <jsi/JSIDynamic.h>

#include <chrono>
#include <optional>
#include <string>

#include "fabric_host_internal.h"
#include "rngpu_image_size.h"

using namespace rngpu::fabric_host;

namespace {

// No C++ exception may reach the Rust caller (unwinding across the C ABI
// is undefined): report it here and return.
template <typename Body>
void guarded(const char* where, Body&& body) noexcept {
  try {
    body();
  } catch (...) {
    reportCurrentException(where);
  }
}

// The mounted node's event emitter as `Emitter`, or null.
template <typename Emitter>
std::shared_ptr<const Emitter> emitterFor(const FabricHost* host, int tag) {
  auto it = host->mounted.find(static_cast<Tag>(tag));
  return it == host->mounted.end()
      ? nullptr
      : std::dynamic_pointer_cast<const Emitter>(it->second.emitter);
}

// The payload of an event, an object: empty when there is none.
folly::dynamic parsePayload(const char* json, size_t len) {
  if (json != nullptr && len > 0) {
    try {
      return folly::parseJson(std::string_view(json, len));
    } catch (const std::exception& e) {
      fprintf(stderr, "[fabric] bad event payload: %s\n", e.what());
    }
  }
  return folly::dynamic::object();
}

// Tell the shadow tree where a ScrollView is scrolled to: `measure` and
// `getBoundingClientRect` of what is inside read it there.
void updateContentOffset(const FabricHost* host, int tag, Point offset) {
  using ScrollState = ConcreteState<ScrollViewState>;
  auto it = host->mounted.find(static_cast<Tag>(tag));
  if (it == host->mounted.end()) {
    return;
  }
  auto state = std::dynamic_pointer_cast<const ScrollState>(it->second.state);
  if (!state) {
    return;
  }
  state->updateState([offset](const ScrollViewState& old) -> ScrollState::SharedData {
    if (old.contentOffset == offset) {
      return nullptr;
    }
    auto updated = old;
    updated.contentOffset = offset;
    return std::make_shared<const ScrollViewState>(updated);
  });
}

// The component to show: the one registered as "rngpu", for a desktop entry
// of its own, or else the first one the app registered. LogBox is React
// Native's.
std::string surfaceName(jsi::Runtime& runtime) {
  const std::string own = "rngpu";
  auto registry = runtime.global().getProperty(runtime, "RN$AppRegistry");
  if (!registry.isObject()) {
    return own;
  }
  auto object = registry.asObject(runtime);
  auto keys = object.getPropertyAsFunction(runtime, "getAppKeys")
                  .callWithThis(runtime, object)
                  .asObject(runtime)
                  .asArray(runtime);
  std::string first;
  for (size_t i = 0; i < keys.size(runtime); i++) {
    auto key = keys.getValueAtIndex(runtime, i).asString(runtime).utf8(runtime);
    if (key == own) {
      return own;
    }
    if (first.empty() && key != "LogBox") {
      first = key;
    }
  }
  return first.empty() ? own : first;
}

} // namespace

extern "C" {

void* rngpu_fabric_start(void* jsi_runtime, const RnGpuFabricCallbacks* cbs) {
  FabricHost* started = nullptr;
  guarded("start", [&] {
    applyHostFeatureFlags();
    auto* host = createFabricHost(jsi_runtime, cbs);
    installComponentProviders(host);
    auto toolbox = makeSchedulerToolbox(host);
    createScheduler(host, toolbox);
    installFabricBindings(host);
    installNativeAnimated(host, toolbox);
    installTurboModuleProxy(host);
    started = host;
  });
  return started;
}

void rngpu_fabric_start_surface(void* handle, double width, double height, double scale) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("start_surface", [&] {
    setModalScreenSize(width, height);
    host->surface = std::make_unique<SurfaceHandler>(surfaceName(*host->runtime), 1);

    LayoutContext layoutContext;
    layoutContext.pointScaleFactor = static_cast<Float>(scale);
    host->surface->constraintLayout(makeConstraints(width, height), layoutContext);

    host->scheduler->registerSurface(*host->surface);
    host->surface->start();
  });
}

void rngpu_fabric_finish_turn(void* handle) {
  auto* host = static_cast<FabricHost*>(handle);
  // The scheduler does both at the end of any task.
  guarded("finish_turn", [&] { host->runtimeScheduler->scheduleWork([](jsi::Runtime&) {}); });
}

// Whether a native Animated driver is running (the host keeps frames coming).
int rngpu_fabric_animations_active(void* handle) {
  auto* host = static_cast<FabricHost*>(handle);
  return host->animatedDriver->tick ? 1 : 0;
}

void rngpu_fabric_on_frame(void* handle) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("on_frame", [&] {
    // The tick may clear itself (last driver finished) via the stop
    // callback; copy first.
    if (auto tick = host->animatedDriver->tick) {
      tick();
    }
  });
}

void rngpu_fabric_constrain(void* handle, double width, double height, double scale) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("constrain", [&] {
    setModalScreenSize(width, height);
    if (!host->surface) {
      return;
    }
    LayoutContext layoutContext;
    layoutContext.pointScaleFactor = static_cast<Float>(scale);
    host->surface->constraintLayout(makeConstraints(width, height), layoutContext);
  });
}

const char* rngpu_react_native_version(void) {
  return RNGPU_RN_VERSION;
}

// Dispatch a mouse press as an RN touch through the target node's
// event emitter: this feeds RN's responder system (Pressable & co.)
// exactly the way the mobile hosts do.
void rngpu_fabric_dispatch_touch(
    void* handle,
    int tag,
    RnGpuTouchPhase phase,
    double x,
    double y,
    double local_x,
    double local_y) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("dispatch_touch", [&] {
    auto emitter = emitterFor<TouchEventEmitter>(host, tag);
    if (!emitter) {
      return;
    }

    Touch touch;
    touch.pagePoint = {static_cast<Float>(x), static_cast<Float>(y)};
    touch.offsetPoint = {static_cast<Float>(local_x), static_cast<Float>(local_y)};
    touch.screenPoint = touch.pagePoint;
    touch.identifier = 0;
    touch.target = static_cast<Tag>(tag);
    touch.force = 1.0f;
    auto now = std::chrono::duration<double>(
                   std::chrono::steady_clock::now().time_since_epoch())
                   .count();
    touch.timestamp = static_cast<Float>(now);
    touch.timeStamp = HighResTimeStamp::now();

    TouchEvent event;
    event.changedTouches = {touch};
    if (phase == RNGPU_TOUCH_START || phase == RNGPU_TOUCH_MOVE) {
      event.touches = {touch};
      event.targetTouches = {touch};
    }
    switch (phase) {
      case RNGPU_TOUCH_START:
        emitter->onTouchStart(event);
        break;
      case RNGPU_TOUCH_MOVE:
        emitter->onTouchMove(event);
        break;
      case RNGPU_TOUCH_END:
        emitter->onTouchEnd(event);
        break;
      case RNGPU_TOUCH_CANCEL:
        emitter->onTouchCancel(event);
        break;
    }
  });
}

// Dispatch a text-input event through the target's
// TextInputEventEmitter with the field's full text. Change events
// increment the native event counter (RN's controlled-input flow).
void rngpu_fabric_dispatch_text(
    void* handle, int tag, int kind, const char* utf8, size_t len) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("dispatch_text", [&] {
    auto emitter = emitterFor<TextInputEventEmitter>(host, tag);
    if (!emitter) {
      return;
    }
    if (kind == RNGPU_TEXT_CHANGE) {
      host->eventCounts[static_cast<Tag>(tag)]++;
    }
    TextInputEventEmitter::Metrics metrics{};
    metrics.text = std::string(utf8 != nullptr ? utf8 : "", len);
    metrics.selectionRange = {static_cast<int>(len), static_cast<int>(len)};
    metrics.eventCount = host->eventCounts[static_cast<Tag>(tag)];
    metrics.target = static_cast<Tag>(tag);
    switch (kind) {
      case RNGPU_TEXT_FOCUS:
        emitter->onFocus(metrics);
        break;
      case RNGPU_TEXT_BLUR:
        emitter->onEndEditing(metrics);
        emitter->onBlur(metrics);
        break;
      case RNGPU_TEXT_CHANGE:
        emitter->onChange(metrics);
        break;
      case RNGPU_TEXT_SUBMIT:
        emitter->onSubmitEditing(metrics);
        break;
      default:
        break;
    }
  });
}

// Dispatch a named component event with a JSON payload through the
// target's event emitter. dispatchEvent normalizes "loadEnd" to
// "topLoadEnd", which the JS view config maps to onLoadEnd.
void rngpu_fabric_dispatch_component_event(
    void* handle,
    int tag,
    const char* type,
    size_t type_len,
    const char* payload_json,
    size_t payload_len) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("dispatch_component_event", [&] {
    auto emitter = emitterFor<EventEmitter>(host, tag);
    if (!emitter) {
      return;
    }
    emitter->dispatchEvent(std::string(type, type_len), parsePayload(payload_json, payload_len));
  });
}

int rngpu_fabric_dispatch_key(void* handle, int tag, int down, const char* event_json, size_t event_len) {
  auto* host = static_cast<FabricHost*>(handle);
  bool prevented = false;
  guarded("dispatch_key", [&] {
    auto emitter = emitterFor<EventEmitter>(host, tag);
    if (!emitter) {
      return;
    }
    // The object the handlers get: React's preventDefault() marks it.
    auto event = std::make_shared<std::optional<jsi::Object>>();
    emitter->dispatchEvent(
        down != 0 ? "keyDown" : "keyUp",
        [event, payload = parsePayload(event_json, event_len)](jsi::Runtime& runtime) {
          *event = jsi::valueFromDynamic(runtime, payload).asObject(runtime);
          return jsi::Value(runtime, **event);
        },
        RawEvent::Category::Discrete);
    host->runtimeScheduler->scheduleWork([&](jsi::Runtime& runtime) {
      if (*event) {
        auto returned = (*event)->getProperty(runtime, "returnValue");
        prevented = returned.isBool() && !returned.getBool();
        event->reset();
      }
    });
  });
  return prevented ? 1 : 0;
}

// Dispatch a W3C pointer event to the view's emitter. React Native's own
// PointerEventsProcessor derives enter, leave, over, out and capture.
void rngpu_fabric_dispatch_pointer(
    void* handle,
    int tag,
    RnGpuPointerKind kind,
    int pressed,
    double x,
    double y,
    double local_x,
    double local_y) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("dispatch_pointer", [&] {
    auto emitter = emitterFor<TouchEventEmitter>(host, tag);
    if (!emitter) {
      return;
    }
    PointerEvent event{};
    event.pointerId = 1;
    event.pointerType = "mouse";
    event.isPrimary = true;
    event.clientPoint = {static_cast<Float>(x), static_cast<Float>(y)};
    event.screenPoint = event.clientPoint;
    event.offsetPoint = {static_cast<Float>(local_x), static_cast<Float>(local_y)};
    event.width = 1;
    event.height = 1;
    event.buttons = pressed != 0 ? 1 : 0;
    event.pressure = pressed != 0 ? 0.5f : 0;
    // The button that changed: none on a move.
    bool changed = kind == RNGPU_POINTER_DOWN || kind == RNGPU_POINTER_UP || kind == RNGPU_POINTER_CLICK;
    event.button = changed ? 0 : -1;
    switch (kind) {
      case RNGPU_POINTER_MOVE:
        emitter->onPointerMove(event);
        break;
      case RNGPU_POINTER_LEAVE:
        emitter->onPointerLeave(event);
        break;
      case RNGPU_POINTER_DOWN:
        emitter->onPointerDown(event);
        break;
      case RNGPU_POINTER_UP:
        emitter->onPointerUp(event);
        break;
      case RNGPU_POINTER_CLICK:
        event.detail = 1;
        emitter->onClick(event);
        break;
      case RNGPU_POINTER_CANCEL:
        emitter->onPointerCancel(event);
        break;
    }
  });
}

// A ScrollView moved: onScroll, then onMomentumScrollEnd once settled.
void rngpu_fabric_dispatch_scroll(
    void* handle,
    int tag,
    int settled,
    double offset_x,
    double offset_y,
    double content_w,
    double content_h,
    double container_w,
    double container_h) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("dispatch_scroll", [&] {
    auto emitter = emitterFor<ScrollViewEventEmitter>(host, tag);
    if (!emitter) {
      return;
    }
    updateContentOffset(host, tag, {static_cast<Float>(offset_x), static_cast<Float>(offset_y)});
    ScrollEvent event;
    event.contentOffset = {
        static_cast<Float>(offset_x), static_cast<Float>(offset_y)};
    event.contentSize = {
        static_cast<Float>(content_w), static_cast<Float>(content_h)};
    event.containerSize = {
        static_cast<Float>(container_w), static_cast<Float>(container_h)};
    event.timestamp = static_cast<Float>(
        std::chrono::duration<double>(
            std::chrono::steady_clock::now().time_since_epoch())
            .count());
    emitter->onScroll(event);
    if (settled != 0) {
      emitter->onMomentumScrollEnd(event);
    }
  });
}

void rngpu_fabric_stop(void* handle) {
  auto* host = static_cast<FabricHost*>(handle);
  guarded("stop", [&] {
    if (host->surface && host->scheduler) {
      host->surface->stop();
      host->scheduler->unregisterSurface(*host->surface);
    }
    host->surface.reset();
    host->scheduler.reset();
  });
  // JS still holds closures over these until its runtime goes: nothing
  // they do may reach the host any more.
  host->executor->runtime = nullptr;
  host->animatedDriver->tick = nullptr;
  // The replaced ImageManager must not call into the host's callbacks
  // once it is gone.
  rngpu_set_image_size(nullptr, nullptr);
  delete host;
}

} // extern "C"
