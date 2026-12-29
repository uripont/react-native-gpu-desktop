// C ABI shim over Hermes + JSI for the Rust shell. The shim provides the
// host functions (print, timers, frames) to Hermes through the
// RnGpuHostCallbacks C callbacks. The shell calls back into the bundle's
// __rngpu entry points. This is the React Native engine; the same JSI
// runtime is what the Fabric C++ core binds to (rngpu_hermes_get_jsi).
// Every exception is caught here and reported through the report_error
// callback, so none unwinds into Rust.
#include <hermes/hermes.h>
#include <jsi/jsi.h>

#include <cstddef>
#include <cstdint>
#include <cstring>
#include <exception>
#include <functional>
#include <memory>
#include <string>
#include <vector>

using facebook::hermes::HermesRuntime;
using facebook::hermes::makeHermesRuntime;
namespace jsi = facebook::jsi;

extern "C" {

// Brings unicode.cpp into the binary (see there).
void rngpu_unicode_link();

// How a callback returns text: it calls this at most once, before it
// returns. The bytes are only read during the call.
typedef void (*RnGpuReply)(void* reply_ctx, const char* utf8, size_t len);

typedef struct RnGpuHostCallbacks {
  void* ctx;
  void (*print)(void* ctx, const char* msg, size_t len);
  void (*schedule_timer)(void* ctx, uint32_t id, double ms);
  void (*cancel_timer)(void* ctx, uint32_t id);
  void (*request_frame)(void* ctx);
  // A JS exception or engine error the shim caught: `label` names the
  // entry point ("eval", "fireTimer", ...), `msg` carries the JS message
  // and stack. Mirrored by RnGpuHostCallbacks in backend.rs.
  void (*report_error)(
      void* ctx,
      const char* label,
      size_t label_len,
      const char* msg,
      size_t msg_len);
  // Describes a Rust native module as JSON; no reply when there is none.
  void (*native_module)(
      void* ctx,
      const char* name,
      size_t name_len,
      RnGpuReply reply,
      void* reply_ctx);
  // Calls a module's method with a JSON array of arguments. Returns true
  // with the JSON result (no reply for undefined), or false with the
  // message of the error to throw. `promise` is what the reply to a
  // promise method will be addressed to (rngpu_hermes_settle).
  bool (*native_call)(
      void* ctx,
      const char* module,
      size_t module_len,
      const char* method,
      size_t method_len,
      const char* args_json,
      size_t args_len,
      uint32_t promise,
      RnGpuReply reply,
      void* reply_ctx);
  // JavaScript dropped its last reference to a blob. Called from any
  // thread, since it runs in a garbage collector finalizer.
  void (*blob_collected)(const char* blob_id, size_t len);
#ifdef RNGPU_DEV
  // Compiles a development update's source to Hermes bytecode (dev.rs). Returns
  // true with the bytecode, or false with the message of the failure.
  bool (*compile_source)(
      void* ctx,
      const char* code,
      size_t code_len,
      const char* url,
      size_t url_len,
      RnGpuReply reply,
      void* reply_ctx);
#endif
} RnGpuHostCallbacks;

} // extern "C"

namespace {

struct Shim {
  std::unique_ptr<HermesRuntime> rt;
  RnGpuHostCallbacks cbs;
};

void reportError(Shim* shim, const char* label, const std::string& what) {
  shim->cbs.report_error(
      shim->cbs.ctx, label, std::strlen(label), what.c_str(), what.size());
}

// Reports whatever was thrown, including non-std exceptions: nothing may
// unwind out of the extern "C" entry points into Rust.
void reportCurrentException(Shim* shim, const char* label) {
  try {
    throw;
  } catch (const jsi::JSError& e) {
    reportError(shim, label, e.getMessage() + "\n" + e.getStack());
  } catch (const std::exception& e) {
    reportError(shim, label, e.what());
  } catch (...) {
    reportError(shim, label, "unknown C++ exception");
  }
}

jsi::Function hostFn(
    Shim* shim,
    jsi::Runtime& rt,
    const char* name,
    unsigned int argc,
    jsi::Value (*fn)(Shim*, jsi::Runtime&, const jsi::Value*, size_t)) {
  return jsi::Function::createFromHostFunction(
      rt,
      jsi::PropNameID::forAscii(rt, name),
      argc,
      [shim, fn](
          jsi::Runtime& rt,
          const jsi::Value&,
          const jsi::Value* args,
          size_t count) -> jsi::Value { return fn(shim, rt, args, count); });
}

// Text a callback returned, if it did.
struct Reply {
  std::string text;
  bool given = false;

  static void take(void* self, const char* utf8, size_t len) {
    auto* reply = static_cast<Reply*>(self);
    reply->text.assign(utf8, len);
    reply->given = true;
  }

  jsi::Value value(jsi::Runtime& rt) const {
    return given ? jsi::Value(jsi::String::createFromUtf8(rt, text))
                 : jsi::Value::undefined();
  }
};

// Held by every JavaScript Blob that shares one blob id; when the last
// one is collected, so is this, and the bytes can go.
class BlobCollector : public jsi::HostObject {
 public:
  BlobCollector(decltype(RnGpuHostCallbacks::blob_collected) collected, std::string id)
      : collected_(collected), id_(std::move(id)) {}
  ~BlobCollector() override { collected_(id_.c_str(), id_.size()); }

 private:
  decltype(RnGpuHostCallbacks::blob_collected) collected_;
  std::string id_;
};

void installHost(Shim* shim) {
  jsi::Runtime& rt = *shim->rt;
  jsi::Object host(rt);

  host.setProperty(
      rt, "print",
      hostFn(shim, rt, "print", 1,
             [](Shim* s, jsi::Runtime& rt, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count > 0) {
                 std::string msg = args[0].toString(rt).utf8(rt);
                 s->cbs.print(s->cbs.ctx, msg.c_str(), msg.size());
               }
               return jsi::Value::undefined();
             }));

  host.setProperty(
      rt, "scheduleTimer",
      hostFn(shim, rt, "scheduleTimer", 2,
             [](Shim* s, jsi::Runtime&, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count >= 2) {
                 s->cbs.schedule_timer(
                     s->cbs.ctx,
                     static_cast<uint32_t>(args[0].asNumber()),
                     args[1].asNumber());
               }
               return jsi::Value::undefined();
             }));

  host.setProperty(
      rt, "cancelTimer",
      hostFn(shim, rt, "cancelTimer", 1,
             [](Shim* s, jsi::Runtime&, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count >= 1) {
                 s->cbs.cancel_timer(
                     s->cbs.ctx, static_cast<uint32_t>(args[0].asNumber()));
               }
               return jsi::Value::undefined();
             }));

  host.setProperty(
      rt, "requestFrame",
      hostFn(shim, rt, "requestFrame", 0,
             [](Shim* s, jsi::Runtime&, const jsi::Value*, size_t)
                 -> jsi::Value {
               s->cbs.request_frame(s->cbs.ctx);
               return jsi::Value::undefined();
             }));

  host.setProperty(
      rt, "nativeModule",
      hostFn(shim, rt, "nativeModule", 1,
             [](Shim* s, jsi::Runtime& rt, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count < 1) {
                 return jsi::Value::undefined();
               }
               std::string name = args[0].asString(rt).utf8(rt);
               Reply reply;
               s->cbs.native_module(
                   s->cbs.ctx, name.c_str(), name.size(), Reply::take, &reply);
               return reply.value(rt);
             }));

  host.setProperty(
      rt, "nativeCall",
      hostFn(shim, rt, "nativeCall", 4,
             [](Shim* s, jsi::Runtime& rt, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count < 4) {
                 return jsi::Value::undefined();
               }
               std::string module = args[0].asString(rt).utf8(rt);
               std::string method = args[1].asString(rt).utf8(rt);
               std::string json = args[2].asString(rt).utf8(rt);
               Reply reply;
               bool ok = s->cbs.native_call(
                   s->cbs.ctx,
                   module.c_str(), module.size(),
                   method.c_str(), method.size(),
                   json.c_str(), json.size(),
                   static_cast<uint32_t>(args[3].asNumber()),
                   Reply::take, &reply);
               if (!ok) {
                 throw jsi::JSError(rt, reply.text);
               }
               return reply.value(rt);
             }));

  host.setProperty(
      rt, "blobCollector",
      hostFn(shim, rt, "blobCollector", 1,
             [](Shim* s, jsi::Runtime& rt, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count < 1) {
                 return jsi::Value::null();
               }
               return jsi::Object::createFromHostObject(
                   rt,
                   std::make_shared<BlobCollector>(
                       s->cbs.blob_collected, args[0].asString(rt).utf8(rt)));
             }));

  rt.global().setProperty(rt, "__host", host);
}

/// Bytecode the shell keeps for the life of the process. Hermes reads it in
/// place, so what of a mapped bundle never runs is never loaded.
class StaticBuffer : public jsi::Buffer {
 public:
  StaticBuffer(const uint8_t* data, size_t len) : data_(data), len_(len) {}
  size_t size() const override { return len_; }
  const uint8_t* data() const override { return data_; }

 private:
  const uint8_t* data_;
  size_t len_;
};

#ifdef RNGPU_DEV
/// Bytecode with an owner of its own: a development update's.
class OwnedBuffer : public jsi::Buffer {
 public:
  OwnedBuffer(const uint8_t* data, size_t len) : data_(data, data + len) {}
  size_t size() const override { return data_.size(); }
  const uint8_t* data() const override { return data_.data(); }

 private:
  std::vector<uint8_t> data_;
};

// `__host.evalSource(code, url)`, which the prelude installs as
// globalEvalWithSourceUrl for Fast Refresh. The shell compiles the update
// (hermesc) and evaluates the bytecode; a compile error is thrown in JavaScript.
void installEvalSource(Shim* shim) {
  jsi::Runtime& rt = *shim->rt;
  jsi::Object host = rt.global().getPropertyAsObject(rt, "__host");
  host.setProperty(
      rt, "evalSource",
      hostFn(shim, rt, "evalSource", 2,
             [](Shim* s, jsi::Runtime& rt, const jsi::Value* args,
                size_t count) -> jsi::Value {
               if (count < 2) {
                 return jsi::Value::undefined();
               }
               std::string code = args[0].asString(rt).utf8(rt);
               std::string url = args[1].asString(rt).utf8(rt);
               Reply reply;
               bool ok = s->cbs.compile_source(
                   s->cbs.ctx, code.data(), code.size(), url.data(), url.size(),
                   Reply::take, &reply);
               if (!ok) {
                 throw jsi::JSError(rt, reply.text);
               }
               return rt.evaluateJavaScript(
                   std::make_shared<OwnedBuffer>(
                       reinterpret_cast<const uint8_t*>(reply.text.data()),
                       reply.text.size()),
                   url);
             }));
}
#endif

bool callRngpu(
    Shim* shim,
    const char* fn_name,
    const std::function<jsi::Value(jsi::Runtime&, jsi::Function&)>& invoke) {
  jsi::Runtime& rt = *shim->rt;
  try {
    jsi::Value entry = rt.global().getProperty(rt, "__rngpu");
    if (!entry.isObject()) {
      reportError(shim, fn_name, "__rngpu missing");
      return false;
    }
    jsi::Value fnVal = entry.asObject(rt).getProperty(rt, fn_name);
    if (!fnVal.isObject() || !fnVal.asObject(rt).isFunction(rt)) {
      reportError(shim, fn_name, "not a function");
      return false;
    }
    jsi::Function fn = fnVal.asObject(rt).asFunction(rt);
    invoke(rt, fn);
    return true;
  } catch (...) {
    reportCurrentException(shim, fn_name);
  }
  return false;
}

} // namespace

extern "C" {

void* rngpu_hermes_new(const RnGpuHostCallbacks* cbs) {
  auto* shim = new Shim();
  shim->cbs = *cbs;
  try {
    // Desktop dashboards do not need Hermes's 32 MB default initial
    // heap; start small and let the GC grow on demand.
    auto config = ::hermes::vm::RuntimeConfig::Builder()
                      .withGCConfig(::hermes::vm::GCConfig::Builder()
                                        .withInitHeapSize(2 << 20)
                                        .withMaxHeapSize(512u << 20)
                                        .build())
                      .build();
    rngpu_unicode_link();
    shim->rt = makeHermesRuntime(config);
    installHost(shim);
#ifdef RNGPU_DEV
    installEvalSource(shim);
#endif
  } catch (...) {
    reportCurrentException(shim, "init");
    delete shim;
    return nullptr;
  }
  return shim;
}

void rngpu_hermes_free(void* handle) {
  delete static_cast<Shim*>(handle);
}

/// The raw jsi::Runtime pointer, for embedding the Fabric core.
void* rngpu_hermes_get_jsi(void* handle) {
  return static_cast<jsi::Runtime*>(static_cast<Shim*>(handle)->rt.get());
}

/// `data` must stay valid until the runtime is freed.
bool rngpu_hermes_eval(
    void* handle,
    const uint8_t* data,
    size_t len,
    const char* source_url) {
  auto* shim = static_cast<Shim*>(handle);
  try {
    shim->rt->evaluateJavaScript(
        std::make_shared<StaticBuffer>(data, len), source_url);
    return true;
  } catch (...) {
    reportCurrentException(shim, "eval");
  }
  return false;
}

void rngpu_hermes_fire_timer(void* handle, uint32_t id) {
  auto* shim = static_cast<Shim*>(handle);
  callRngpu(shim, "fireTimer", [id](jsi::Runtime& rt, jsi::Function& fn) {
    return fn.call(rt, static_cast<double>(id));
  });
}

/// Settle the promise of an earlier native_call with a JSON value, or
/// reject it with a message.
void rngpu_hermes_settle(
    void* handle, uint32_t promise, bool ok, const char* utf8, size_t len) {
  auto* shim = static_cast<Shim*>(handle);
  callRngpu(shim, "settle", [&](jsi::Runtime& rt, jsi::Function& fn) {
    return fn.call(
        rt,
        static_cast<double>(promise),
        ok,
        jsi::String::createFromUtf8(rt, std::string(utf8, len)));
  });
}

/// Emit a device event with a JSON payload.
void rngpu_hermes_emit(
    void* handle, const char* event, size_t event_len, const char* json, size_t json_len) {
  auto* shim = static_cast<Shim*>(handle);
  callRngpu(shim, "emit", [&](jsi::Runtime& rt, jsi::Function& fn) {
    return fn.call(
        rt,
        jsi::String::createFromUtf8(rt, std::string(event, event_len)),
        jsi::String::createFromUtf8(rt, std::string(json, json_len)));
  });
}

void rngpu_hermes_frame(void* handle) {
  auto* shim = static_cast<Shim*>(handle);
  callRngpu(shim, "frame", [](jsi::Runtime& rt, jsi::Function& fn) {
    return fn.call(rt);
  });
}

} // extern "C"
