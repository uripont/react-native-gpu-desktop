#!/usr/bin/env bash
# Build glog as a static library (Homebrew only ships the dylib).
# The Fabric core links it statically so the packaged app is
# self-contained. Output: glog-build/libglog.a in the folder references.sh
# picks (RNGPU_GLOG_STATIC points the cargo build at another copy).
set -euo pipefail
. "$(dirname "$0")/references.sh"
cd "$REFS"

# glog v0.7.1, pinned by commit (a tag can move).
GLOG_REVISION=7b134a5c82c0c0b5698bb6bf7a835b230c5638e4
if [ ! -d glog/.git ]; then
  git init glog
  git -C glog remote add origin https://github.com/google/glog.git
  git -C glog fetch --depth 1 origin "$GLOG_REVISION"
  git -C glog checkout --detach FETCH_HEAD
fi
if [ "$(git -C glog rev-parse HEAD)" != "$GLOG_REVISION" ]; then
  echo "glog checkout does not match $GLOG_REVISION" >&2
  exit 1
fi

# Keep the checkout's location out of the library (__FILE__ in glog's own
# sources), so clones at different paths link byte-identical apps.
cmake -S glog -B glog-build -G Ninja \
  -DCMAKE_CXX_FLAGS="-ffile-prefix-map=$(pwd -P)/glog=/rngpu-references/glog -ffile-prefix-map=$PWD/glog=/rngpu-references/glog" \
  -DCMAKE_BUILD_TYPE=MinSizeRel \
  -DBUILD_SHARED_LIBS=OFF \
  -DWITH_GFLAGS=OFF \
  -DWITH_GTEST=OFF \
  -DWITH_UNWIND=OFF \
  -DBUILD_TESTING=OFF
ninja -C glog-build glog
ls -la glog-build/libglog.a
