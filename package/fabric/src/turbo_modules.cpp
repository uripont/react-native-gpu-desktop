// global.__turboModuleProxy(name), which React Native's
// TurboModuleRegistry asks for every native module. Those that need the
// C++ core are answered here: native Animated, the microtask queue, the DOM
// methods of a ref, and the clock, marks and measures of `performance`. The
// rest come from prelude.js (__rngpuModule), which knows the modules
// written in JavaScript and in Rust.

#include <ReactCommon/TurboModuleWithJSIBindings.h>
#include <react/nativemodule/dom/NativeDOM.h>
#include <react/nativemodule/webperformance/NativePerformance.h>

#include "fabric_host_internal.h"

namespace rngpu::fabric_host {

namespace {

jsi::Object makeMicrotasksModule(jsi::Runtime& rt) {
  jsi::Object module(rt);
  module.setProperty(
      rt, "queueMicrotask",
      jsi::Function::createFromHostFunction(
          rt, jsi::PropNameID::forAscii(rt, "queueMicrotask"), 1,
          [](jsi::Runtime& rt, const jsi::Value&,
             const jsi::Value* a, size_t n) -> jsi::Value {
            if (n > 0 && a[0].isObject() &&
                a[0].asObject(rt).isFunction(rt)) {
              rt.queueMicrotask(a[0].asObject(rt).asFunction(rt));
            }
            return jsi::Value::undefined();
          }));
  return module;
}

} // namespace

void installTurboModuleProxy(FabricHost* host) {
  auto& runtime = *host->runtime;
  auto dom = std::make_shared<NativeDOM>(host->jsInvoker);
  auto performance = std::make_shared<NativePerformance>(host->jsInvoker);
  auto proxy = jsi::Function::createFromHostFunction(
      runtime,
      jsi::PropNameID::forAscii(runtime, "__turboModuleProxy"),
      1,
      [host, dom, performance](jsi::Runtime& rt,
             const jsi::Value&,
             const jsi::Value* args,
             size_t count) -> jsi::Value {
        if (count < 1 || !args[0].isString()) {
          return jsi::Value::null();
        }
        auto name = args[0].asString(rt).utf8(rt);
        if (name == "NativeAnimatedModule" && host->animatedModule) {
          return rt.global()
              .getPropertyAsFunction(rt, "__rngpuAnimated")
              .call(rt, jsi::Object::createFromHostObject(rt, host->animatedModule));
        }
        if (name == "NativeMicrotasksCxx") {
          return makeMicrotasksModule(rt);
        }
        if (name == NativeDOM::kModuleName) {
          return jsi::Object::createFromHostObject(rt, dom);
        }
        if (name == NativePerformance::kModuleName) {
          return jsi::Object::createFromHostObject(rt, performance);
        }
        return rt.global()
            .getPropertyAsFunction(rt, "__rngpuModule")
            .call(rt, args[0]);
      });
  runtime.global().setProperty(runtime, "__turboModuleProxy", proxy);
}

} // namespace rngpu::fabric_host
