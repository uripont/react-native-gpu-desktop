# Builds React Native's Fabric renderer core (ReactCommon/react/renderer)
# plus our host shim into static libraries the Rust shell links. Source
# list adapted from lucid-softworks/react-native-linux (RN >= 0.85
# conventions). It covers React Native 0.86 to 0.89: what only some of them
# have is looked for, here and in src. Folly, glog, fmt, double-conversion
# and Boost come from Homebrew on macOS, the build image on Linux, and
# vcpkg on Windows (configure with vcpkg's toolchain file, triplet x64-windows-static-release).
cmake_minimum_required(VERSION 3.24)
project(rngpu_fabric CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
# Linked into a PIE executable on Linux.
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
# For size: optimising for speed makes frames no faster.
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE MinSizeRel)
endif()

# The react-native package whose C++ is compiled: the packaged app's own,
# passed by package/tools/build-app.mjs.
set(REACT_NATIVE_ROOT "" CACHE PATH "react-native package root")
if(NOT EXISTS "${REACT_NATIVE_ROOT}/ReactCommon")
  message(FATAL_ERROR "Set -DREACT_NATIVE_ROOT to the app's react-native package "
    "(package/tools/build-app.mjs passes it).")
endif()
set(RC "${REACT_NATIVE_ROOT}/ReactCommon")
set(HERMES_SRC "${CMAKE_CURRENT_SOURCE_DIR}/../../references/hermes"
    CACHE PATH "hermes source root (for jsi headers)")

if(WIN32)
  # vcpkg's libraries and Hermes use the static CRT (/MT), so the shell
  # ships as one exe with no runtime to install; every object it links
  # has to match.
  set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreaded)
  # vcpkg's folly config works, and its target carries the MSVC options
  # folly's headers need (/permissive-, /Zc:*, WIN32_LEAN_AND_MEAN).
  find_package(folly CONFIG REQUIRED)
else()
  # Folly's exported CMake target is unreliable across packagers (the
  # Homebrew one bakes a CommandLineTools SDK path that does not exist on
  # Xcode-only machines); import it manually there.
  if(APPLE)
    # Homebrew lives in /opt/homebrew (Apple Silicon), /usr/local (Intel) or a
    # custom prefix: ask brew, honouring RNGPU_HOMEBREW_PREFIX / HOMEBREW_PREFIX.
    if(DEFINED ENV{RNGPU_HOMEBREW_PREFIX})
      set(RNGPU_BREW_PREFIX "$ENV{RNGPU_HOMEBREW_PREFIX}")
    elseif(DEFINED ENV{HOMEBREW_PREFIX})
      set(RNGPU_BREW_PREFIX "$ENV{HOMEBREW_PREFIX}")
    else()
      find_program(BREW_PROGRAM brew)
      if(BREW_PROGRAM)
        execute_process(COMMAND "${BREW_PROGRAM}" --prefix
          OUTPUT_VARIABLE RNGPU_BREW_PREFIX OUTPUT_STRIP_TRAILING_WHITESPACE
          ERROR_QUIET)
      endif()
    endif()
    if(RNGPU_BREW_PREFIX)
      # fmt, double-conversion and Boost are found through their prefixes.
      list(APPEND CMAKE_PREFIX_PATH "${RNGPU_BREW_PREFIX}")
    endif()
    find_library(FOLLY_LIB folly
      HINTS "${RNGPU_BREW_PREFIX}/opt/folly/lib" "${RNGPU_BREW_PREFIX}/lib" REQUIRED)
    find_path(FOLLY_INCLUDE folly/Portability.h
      HINTS "${RNGPU_BREW_PREFIX}/opt/folly/include" "${RNGPU_BREW_PREFIX}/include" REQUIRED)
  else()
    find_library(FOLLY_ARCHIVE libfolly.a REQUIRED)
    set(FOLLY_LIB "${FOLLY_ARCHIVE}")
    find_path(FOLLY_INCLUDE folly/Portability.h REQUIRED)
  endif()
  add_library(folly_manual INTERFACE)
  target_include_directories(folly_manual INTERFACE ${FOLLY_INCLUDE})
  target_link_libraries(folly_manual INTERFACE ${FOLLY_LIB})
  add_library(Folly::folly ALIAS folly_manual)
endif()
find_package(glog CONFIG QUIET)
if(NOT TARGET glog::glog)
  find_library(GLOG_LIB glog REQUIRED)
  add_library(glog_manual INTERFACE)
  target_link_libraries(glog_manual INTERFACE ${GLOG_LIB})
  add_library(glog::glog ALIAS glog_manual)
endif()
find_package(fmt CONFIG REQUIRED)
find_package(double-conversion CONFIG REQUIRED)
find_package(Boost REQUIRED)

if(WIN32)
  set(OSCOMPAT Windows)
else()
  set(OSCOMPAT Posix)
endif()

file(GLOB RENDERER_SOURCES CONFIGURE_DEPENDS
  ${RC}/react/renderer/core/*.cpp
  ${RC}/react/renderer/componentregistry/*.cpp
  ${RC}/react/renderer/attributedstring/*.cpp
  ${RC}/react/renderer/graphics/*.cpp
  ${RC}/react/renderer/graphics/platform/cxx/react/renderer/graphics/*.cpp
  ${RC}/react/renderer/components/view/*.cpp
  ${RC}/react/renderer/components/view/platform/cxx/react/renderer/components/view/*.cpp
  ${RC}/react/renderer/components/text/*.cpp
  ${RC}/react/renderer/components/textinput/*.cpp
  ${RC}/react/renderer/components/textinput/platform/ios/react/renderer/components/iostextinput/*.cpp
  ${RC}/react/renderer/components/scrollview/*.cpp
  ${RC}/react/renderer/components/image/*.cpp
  ${RC}/react/renderer/components/root/*.cpp
  ${RC}/react/renderer/components/unimplementedview/*.cpp
  ${RC}/react/renderer/components/legacyviewmanagerinterop/*.cpp
  ${RC}/react/renderer/viewtransition/*.cpp
  ${RC}/react/renderer/imagemanager/*.cpp
  ${RC}/react/renderer/imagemanager/platform/cxx/react/renderer/imagemanager/*.cpp
  ${RC}/react/renderer/textlayoutmanager/*.cpp
  ${RC}/react/renderer/mounting/*.cpp
  ${RC}/react/renderer/mounting/internal/*.cpp
  ${RC}/react/renderer/telemetry/*.cpp
  ${RC}/react/renderer/runtimescheduler/*.cpp
  ${RC}/react/renderer/scheduler/*.cpp
  ${RC}/react/renderer/uimanager/*.cpp
  ${RC}/react/renderer/uimanager/consistency/*.cpp
  ${RC}/react/renderer/leakchecker/*.cpp
  ${RC}/react/renderer/dom/*.cpp
  ${RC}/react/renderer/observers/events/*.cpp
  ${RC}/react/renderer/debug/*.cpp
  ${RC}/react/featureflags/*.cpp
  ${RC}/react/config/*.cpp
  ${RC}/react/utils/*.cpp
  ${RC}/react/debug/*.cpp
  ${RC}/react/performance/timeline/*.cpp
  ${RC}/reactperflogger/reactperflogger/*.cpp
  ${RC}/logger/*.cpp
  ${RC}/jsinspector-modern/tracing/PerformanceTracer.cpp
  ${RC}/jsinspector-modern/tracing/EventLoopReporter.cpp
  ${RC}/jsinspector-modern/tracing/TraceEventSerializer.cpp
  ${RC}/jsinspector-modern/ConsoleTaskOrchestrator.cpp
  ${RC}/jsinspector-modern/ConsoleTask.cpp
  ${RC}/jsinspector-modern/ConsoleTaskContext.cpp
  ${RC}/jsinspector-modern/network/HttpUtils.cpp
  ${RC}/jsinspector-modern/network/CdpNetwork.cpp
  ${RC}/react/performance/cdpmetrics/CdpMetricsReporter.cpp
  ${RC}/react/performance/cdpmetrics/CdpPerfIssuesReporter.cpp
  ${RC}/react/performance/cdpmetrics/CdpInteractionTypes.cpp
  ${REACT_NATIVE_ROOT}/React/FBReactNativeSpec/react/renderer/components/FBReactNativeSpec/*.cpp
  ${RC}/react/renderer/components/modal/*.cpp
  ${RC}/react/renderer/animated/*.cpp
  ${RC}/react/renderer/animated/nodes/*.cpp
  ${RC}/react/renderer/animated/drivers/*.cpp
  ${RC}/react/renderer/animated/event_drivers/*.cpp
  ${RC}/react/renderer/animated/internal/*.cpp
  ${RC}/react/bridging/LongLivedObject.cpp
  ${RC}/react/nativemodule/core/ReactCommon/TurboModule.cpp
  ${RC}/react/nativemodule/core/ReactCommon/TurboModuleWithJSIBindings.cpp
  ${RC}/react/nativemodule/dom/NativeDOM.cpp
  ${RC}/react/nativemodule/webperformance/NativePerformance.cpp
  ${RC}/cxxreact/ReactMarker.cpp
  ${RC}/react/renderer/animationbackend/AnimationBackend.cpp
  ${RC}/react/renderer/animationbackend/AnimationBackendCommitHook.cpp
  ${RC}/react/renderer/animationbackend/AnimatedPropsRegistry.cpp
  ${RC}/react/renderer/animationbackend/AnimatedPropSerializer.cpp
  ${RC}/runtimeexecutor/platform/cxx/ReactCommon/RuntimeExecutorSyncUIThreadUtils.cpp
  ${RC}/oscompat/OSCompat${OSCOMPAT}.cpp
  # Only a header before 0.87.
  ${RC}/jserrorhandler/ErrorUtils.cpp
  ${RC}/jsi/jsi/JSIDynamic.cpp
)
list(FILTER RENDERER_SOURCES EXCLUDE REGEX "/tests/")
list(FILTER RENDERER_SOURCES EXCLUDE REGEX "Test\\.cpp$")
# RN's stock cxx TextLayoutManager measures every text as {0,0}; our
# replacement (and its header, in src/include) calls back into the Rust
# host (cosmic-text).
list(FILTER RENDERER_SOURCES EXCLUDE REGEX
     "textlayoutmanager/platform/cxx/TextLayoutManager\\.cpp$")
# Same story for the stock cxx ImageManager: it reports no size, so an
# <Image> without explicit dimensions laid out 0x0. Ours reads the
# natural size from the Rust decoder's header pass.
list(FILTER RENDERER_SOURCES EXCLUDE REGEX
     "imagemanager/platform/cxx/react/renderer/imagemanager/ImageManager\\.cpp$")
list(APPEND RENDERER_SOURCES
  ${CMAKE_CURRENT_SOURCE_DIR}/src/TextLayoutManager.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/ImageManager.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/fabric_host.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/components.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/mount.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/turbo_modules.cpp
  ${CMAKE_CURRENT_SOURCE_DIR}/src/c_api.cpp
)

# MSVC tokenizes the text of a `#pragma mark`, and stops at a backtick
# (C2018), which NativeDOM's marks have (React Native 0.86). Compile copies
# without those lines, ahead of the originals on the include path. Line
# numbers are kept.
if(MSVC)
  set(PATCHED_RC ${CMAKE_CURRENT_BINARY_DIR}/msvc-patched)
  foreach(source react/nativemodule/dom/NativeDOM.h react/nativemodule/dom/NativeDOM.cpp)
    file(READ ${RC}/${source} content)
    string(REGEX REPLACE "#pragma mark[^\n]*" "" content "${content}")
    file(WRITE ${PATCHED_RC}/${source}.in "${content}")
    # Rewritten only when it changes, so nothing rebuilds for nothing.
    configure_file(${PATCHED_RC}/${source}.in ${PATCHED_RC}/${source} COPYONLY)
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${RC}/${source})
  endforeach()
  list(TRANSFORM RENDERER_SOURCES REPLACE
       "^.*/react/nativemodule/dom/NativeDOM\\.cpp$"
       "${PATCHED_RC}/react/nativemodule/dom/NativeDOM.cpp")
  # For the headers the copy includes by name from its own folder.
  set_source_files_properties(${PATCHED_RC}/react/nativemodule/dom/NativeDOM.cpp
    PROPERTIES INCLUDE_DIRECTORIES ${RC}/react/nativemodule/dom)
endif()

add_library(rngpu_fabric STATIC ${RENDERER_SOURCES})
if(MSVC)
  target_include_directories(rngpu_fabric BEFORE PUBLIC ${PATCHED_RC})
endif()

# PlatformConstants.reactNativeVersion reports the version of the
# react-native package being compiled, read from its package.json.
file(READ "${REACT_NATIVE_ROOT}/package.json" RNGPU_RN_PACKAGE_JSON)
string(JSON RNGPU_RN_VERSION GET "${RNGPU_RN_PACKAGE_JSON}" version)
target_compile_definitions(rngpu_fabric PRIVATE
  "RNGPU_RN_VERSION=\"${RNGPU_RN_VERSION}\"")

# Standard headers React Native's sources use without including; see
# src/std_prelude.h.
set(STD_PRELUDE ${CMAKE_CURRENT_SOURCE_DIR}/src/std_prelude.h)
if(MSVC)
  target_compile_options(rngpu_fabric PRIVATE "$<$<COMPILE_LANGUAGE:CXX>:/FI${STD_PRELUDE}>")
else()
  target_compile_options(rngpu_fabric PRIVATE "$<$<COMPILE_LANGUAGE:CXX>:SHELL:-include ${STD_PRELUDE}>")
endif()

# From 0.87 on, a module's public headers are also found as <React/Name.h>,
# each in a React folder of the module's own.
file(GLOB_RECURSE UMBRELLA_HEADERS ${RC}/*.h)
list(FILTER UMBRELLA_HEADERS INCLUDE REGEX "/React/[^/]+\\.h$")
set(UMBRELLA_DIRS "")
foreach(header ${UMBRELLA_HEADERS})
  get_filename_component(dir ${header} DIRECTORY)
  get_filename_component(module ${dir} DIRECTORY)
  list(APPEND UMBRELLA_DIRS ${module})
endforeach()
list(REMOVE_DUPLICATES UMBRELLA_DIRS)

target_include_directories(rngpu_fabric
  PUBLIC
    # Headers of ours that stand in for React Native's: they have to be first.
    ${CMAKE_CURRENT_SOURCE_DIR}/src/include
    ${RC}
    ${UMBRELLA_DIRS}
    ${HERMES_SRC}/API
    ${HERMES_SRC}/API/jsi
    ${HERMES_SRC}/public
    ${RC}/react/renderer/graphics/platform/cxx
    ${RC}/react/renderer/components/view/platform/cxx
    ${RC}/react/renderer/components/scrollview/platform/cxx
    ${RC}/react/renderer/components/text/platform/cxx
    ${RC}/react/renderer/components/textinput/platform/ios
    ${RC}/react/utils/platform/cxx
    ${RC}/react/renderer/imagemanager
    ${RC}/react/renderer/imagemanager/platform/cxx
    ${RC}/callinvoker
    ${RC}/react/nativemodule/core
    ${REACT_NATIVE_ROOT}/React
    ${REACT_NATIVE_ROOT}/React/FBReactNativeSpec
    ${RC}/runtimeexecutor
    ${RC}/runtimeexecutor/platform/cxx
    ${RC}/reactperflogger
    ${RC}/jsinspector-modern
    ${RC}/oscompat
    ${RC}/yoga
    ${CMAKE_CURRENT_SOURCE_DIR}/third_party
)

target_link_libraries(rngpu_fabric
  PUBLIC
    Folly::folly
    glog::glog
    fmt::fmt
    double-conversion::double-conversion
    Boost::headers
)

if(MSVC)
  # /w and /FI as -w and -include below. /bigobj: some sources outgrow
  # the default section count. /Zc:__cplusplus: MSVC otherwise reports
  # C++98 to headers that test the standard. RN_EXPORT defaults to a GCC
  # attribute. NOMINMAX keeps windows.h's min and max macros from
  # breaking std::min and std::max.
  target_compile_options(rngpu_fabric PRIVATE /w /bigobj /Zc:__cplusplus /FIcstdint)
  target_compile_definitions(rngpu_fabric PRIVATE
    RN_EXPORT= NOMINMAX WIN32_LEAN_AND_MEAN _USE_MATH_DEFINES)
  # BaseTextInputShadowNode.h takes &(YogaLayoutableShadowNode::yogaNode_)
  # in a class template with a dependent base: the member's address in
  # standard C++, but MSVC's two-phase lookup binds it early as a pointer to
  # member (C2664). Its older lookup, at instantiation, gets it right. Only
  # the sources that include the header get it (the host sources that name
  # the text-input types; the others do not, but are cheap to cover).
  set_source_files_properties(
    ${RC}/react/renderer/components/textinput/platform/ios/react/renderer/components/iostextinput/TextInputShadowNode.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/fabric_host.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/components.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/mount.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/turbo_modules.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/c_api.cpp
    PROPERTIES COMPILE_OPTIONS /Zc:twoPhase-)
else()
  # Hidden, as in Hermes: a dynamic_cast compares the names of types that
  # another library could define too, and only the addresses of hidden ones.
  target_compile_options(rngpu_fabric PRIVATE -w -fvisibility=hidden -fvisibility-inlines-hidden)
  if(APPLE AND CMAKE_CXX_COMPILER_ID MATCHES "Clang")
    # -Oz with outlining saves 0.35 MB more, but takes 20% more CPU per frame
    # when React updates many views.
    target_compile_options(rngpu_fabric PRIVATE "$<$<CONFIG:MinSizeRel>:-Os;-flto=full>")
  endif()
  if(NOT APPLE)
    # GCC links the LTO objects in the shell's final link.
    target_compile_options(rngpu_fabric PRIVATE -flto=4)
    # GCC/libstdc++ is stricter about transitive includes than
    # clang/libc++; several RN sources use uint*_t without <cstdint>.
    target_compile_options(rngpu_fabric PRIVATE -include cstdint)
  endif()
endif()

# Yoga: RN bundles it as a standalone CMake project exposing `yogacore`.
add_subdirectory(${RC}/yoga ${CMAKE_BINARY_DIR}/yoga-build EXCLUDE_FROM_ALL)

target_link_libraries(rngpu_fabric PUBLIC yogacore)
