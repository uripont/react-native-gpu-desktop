# Linux build environment. Hermes and the static C++ dependencies live
# in the image so app builds only compile Fabric and the Rust shell.
# The parity screenshot renders through Mesa's software Vulkan driver
# (lavapipe), so no display server or GPU passthrough is needed.
FROM fedora:42

RUN dnf install -y \
    gcc gcc-c++ libatomic cmake ninja-build git python3 curl \
    boost-devel libevent-devel openssl-devel fast_float-devel patchelf \
    libicu-devel zlib-ng-compat-devel readline-devel \
    mesa-vulkan-drivers vulkan-loader \
  && dnf clean all

# Rust at the version rust-toolchain.toml pins (package/tools/build-app.mjs
# passes it in), so containers need no download at build time.
ARG RUST_TOOLCHAIN
RUN test -n "$RUST_TOOLCHAIN" \
 && curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal \
      --default-toolchain "$RUST_TOOLCHAIN" -c rustfmt -c clippy
ENV PATH=/root/.cargo/bin:$PATH

# Hermes at the revision package/tools/build-hermes.sh pins (package/tools/build-app.mjs
# passes it in). The lean VM (bytecode-only) plus hermesc; jsi and
# boost_context come along as dependencies. Bytecode is compiled inside
# the container with this hermesc so its version matches the linked VM.
ARG HERMES_REVISION
RUN test -n "$HERMES_REVISION" \
 && git init /opt/hermes \
 && git -C /opt/hermes fetch --depth 1 https://github.com/facebook/hermes "$HERMES_REVISION" \
 && git -C /opt/hermes checkout --detach FETCH_HEAD \
 && cmake -S /opt/hermes -B /opt/hermes-build -G Ninja \
      -DHERMESVM_LOG_HEAP_SEGMENT_SIZE=20 \
      -DCMAKE_BUILD_TYPE=MinSizeRel -DCMAKE_CXX_FLAGS_MINSIZEREL="-O2 -DNDEBUG" \
 && cmake --build /opt/hermes-build --target hermesvmlean_a jsi hermesc \
 && rm -rf /opt/hermes-build/tools /opt/hermes-build/unittests

ENV RNGPU_HERMES_SRC=/opt/hermes \
    RNGPU_HERMES_BUILD=/opt/hermes-build

# Fedora 42 ships only shared builds of these libraries. Install the
# archives and their headers together under /usr/local.
RUN <<'BUILD'
set -eu
build() {
  repo=$1 revision=$2 version=$3 license=$4 text=$5
  shift 5
  name=${repo#*/}
  git init /tmp/src
  git -C /tmp/src fetch --depth 1 "https://github.com/$repo" "$revision"
  git -C /tmp/src checkout --detach FETCH_HEAD
  cmake -S /tmp/src -B /tmp/build -G Ninja \
    -DCMAKE_BUILD_TYPE=MinSizeRel -DBUILD_SHARED_LIBS=OFF \
    -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
    -DCMAKE_CXX_FLAGS="-ffunction-sections -fdata-sections" "$@"
  cmake --build /tmp/build --target install
  install -Dm644 "/tmp/src/$text" "/opt/static/licenses/$name/$text"
  printf 'lib%s.a\t%s-%s\t%s\n' "$name" "$name" "$version" "$license" >> /opt/static/BUNDLED.txt
  rm -rf /tmp/src /tmp/build
}
build gflags/gflags e171aa2d15ed9eb17054558e0b3a6a413bb01067 2.2.2 BSD-3-Clause COPYING.txt \
  -DGFLAGS_LIBRARY_INSTALL_DIR=lib
build google/glog 7b134a5c82c0c0b5698bb6bf7a835b230c5638e4 0.7.1 BSD-3-Clause COPYING \
  -DBUILD_TESTING=OFF -DWITH_GTEST=OFF -DWITH_UNWIND=OFF
build fmtlib/fmt 123913715afeb8a437e6388b4473fcc4753e1c9a 11.1.4 MIT LICENSE \
  -DFMT_TEST=OFF -DFMT_DOC=OFF
build google/double-conversion 9dd6227ee3e29807183e56877f0282aeb40b8b1e 3.4.0 BSD-3-Clause LICENSE
build facebook/folly 78286282478e1ae05b2e8cbcf0e2139eab283bea 2025.02.03.00 Apache-2.0 LICENSE \
  -DFOLLY_CXX_FLAGS=-g0 -DCMAKE_CXX_FLAGS_MINSIZEREL="-Os -DNDEBUG -DGLOG_USE_GLOG_EXPORT -DGLOG_USE_GFLAGS"
BUILD

WORKDIR /work
