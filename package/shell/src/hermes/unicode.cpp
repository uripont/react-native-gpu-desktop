// The text functions Hermes asks its platform for, answered by unicode.rs
// with ICU4X, so that JavaScript sorts, folds case and normalises alike on
// every OS. Hermes's own version of this file (CoreFoundation, or ICU as a
// system library) stays out of the binary: the linker takes a member of a
// static library only for a symbol nothing has defined yet, and shim.cpp
// brings this file in first.
#ifdef __GNUC__
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wunused-parameter"
#endif
#include <hermes/Platform/Unicode/PlatformUnicode.h>
#ifdef __GNUC__
#pragma GCC diagnostic pop
#endif

#include <cstddef>
#include <cstdint>

using Buffer = llvh::SmallVectorImpl<char16_t>;

extern "C" {
typedef void (*RnGpuText)(void* buffer, const char16_t* text, size_t len);

int32_t rngpu_unicode_compare(
    const char16_t* left, size_t left_len, const char16_t* right, size_t right_len);
void rngpu_unicode_case(
    const char16_t* text, size_t len, bool upper, bool use_locale, RnGpuText reply, void* buffer);
void rngpu_unicode_normalize(
    const char16_t* text, size_t len, uint32_t form, RnGpuText reply, void* buffer);
void rngpu_unicode_date(double unix_ms, bool date, bool time, RnGpuText reply, void* buffer);

// Called by shim.cpp, for the linker.
void rngpu_unicode_link() {}
}

static void assign(void* buffer, const char16_t* text, size_t len) {
  static_cast<Buffer*>(buffer)->assign(text, text + len);
}

namespace hermes {
namespace platform_unicode {

int localeCompare(llvh::ArrayRef<char16_t> left, llvh::ArrayRef<char16_t> right) {
  return rngpu_unicode_compare(left.data(), left.size(), right.data(), right.size());
}

void dateFormat(double unixtimeMs, bool formatDate, bool formatTime, Buffer& buf) {
  rngpu_unicode_date(unixtimeMs, formatDate, formatTime, assign, &buf);
}

void convertToCase(Buffer& buf, CaseConversion targetCase, bool useCurrentLocale) {
  rngpu_unicode_case(
      buf.data(), buf.size(), targetCase == CaseConversion::ToUpper, useCurrentLocale, assign, &buf);
}

void normalize(Buffer& buf, NormalizationForm form) {
  rngpu_unicode_normalize(buf.data(), buf.size(), static_cast<uint32_t>(form), assign, &buf);
}

} // namespace platform_unicode
} // namespace hermes
