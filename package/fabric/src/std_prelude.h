// Force-included into every C++ file of the Fabric core (CMakeLists.txt).
//
// React Native's ReactCommon sources rely on standard headers arriving
// transitively (CdpNetwork.h uses std::map, AnimatedNode.h
// std::unordered_set, without including them). Which headers libc++ pulls
// in transitively varies between SDK releases, so a build that works with
// one Xcode fails with another. Including the common ones up front keeps
// the npm sources unmodified and the build independent of the SDK.
#pragma once
#ifdef __cplusplus
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <deque>
#include <functional>
#include <list>
#include <map>
#include <memory>
#include <mutex>
#include <optional>
#include <set>
#include <shared_mutex>
#include <sstream>
#include <string>
#include <string_view>
#include <tuple>
#include <unordered_map>
#include <unordered_set>
#include <utility>
#include <variant>
#include <vector>
#endif
