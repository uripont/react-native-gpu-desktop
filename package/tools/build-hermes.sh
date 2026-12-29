#!/usr/bin/env bash
# Build Hermes (React Native's JS engine) from source at a pinned revision:
# the lean, bytecode-only VM the shell links and hermesc, which compiles
# the app's bundle. Output goes to hermes-build/ in the folder references.sh picks. Needs cmake and
# ninja. The Linux Docker image (package/tools/linux/Dockerfile) and other
# projects read the HERMES_REVISION line, so keep its format.
set -euo pipefail
. "$(dirname "$0")/references.sh"

# Recorded runtime revision; keep hermesc and the linked VM together.
HERMES_REVISION=dac0be313827a843db751b7978f13f021b1a8c86
if [ ! -d "$REFS"/hermes/.git ]; then
  git init "$REFS"/hermes
  git -C "$REFS"/hermes remote add origin https://github.com/facebook/hermes
fi
# A checkout left at an older pin is moved to this one (the build dir is
# incremental, so only what changed recompiles).
if [ "$(git -C "$REFS"/hermes rev-parse -q --verify HEAD || true)" != "$HERMES_REVISION" ]; then
  echo "Fetching Hermes $HERMES_REVISION"
  git -C "$REFS"/hermes fetch --depth 1 origin "$HERMES_REVISION"
  git -C "$REFS"/hermes checkout --detach FETCH_HEAD
fi
# The checkout's location stays out of the VM and compiler binaries
# (__FILE__ in Hermes's sources), so clones at different paths produce
# identical apps and bytecode tools.
# (both the logical and the physical spelling: /tmp is a symlink on macOS).
REFS_PHYS="$(cd "$REFS" && pwd -P)"
# -O2 runs JavaScript about 5% faster than -Os, for 0.2 MB. -O3 adds size
# and nothing else.
PREFIX_MAP="-ffile-prefix-map=$REFS_PHYS=/rngpu-references -ffile-prefix-map=$REFS=/rngpu-references"
# Hades uses one segment for new objects. Keep it to 1 MiB. This revision
# allocates large arrays and property maps across multiple segments.
cmake -S "$REFS"/hermes -B "$REFS"/hermes-build \
  -DCMAKE_BUILD_TYPE=MinSizeRel -G Ninja \
  -DHERMESVM_LOG_HEAP_SEGMENT_SIZE=20 \
  -DCMAKE_CXX_FLAGS_MINSIZEREL="-O2 -DNDEBUG" \
  -DCMAKE_C_FLAGS="$PREFIX_MAP" -DCMAKE_CXX_FLAGS="$PREFIX_MAP"
cmake --build "$REFS"/hermes-build --target hermesvmlean_a jsi boost_context hermesc
echo "Hermes ready: $REFS/hermes-build/lib + bin/hermesc"
