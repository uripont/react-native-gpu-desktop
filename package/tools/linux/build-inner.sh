#!/usr/bin/env bash
# Runs INSIDE the Linux build container (see Dockerfile), started by
# package/tools/build-app.mjs with the checkout mounted at /rngpu, the app's
# dist-desktop at /bundle, the app's react-native at /rngpu-react-native
# (its C++ is what the Fabric core compiles), the output folder at /out, where build-app.mjs
# has staged /out/<name>/Resources (fonts, assets), and cargo's target
# directory at /target. The working directory is the workspace to build:
# the shell's, or the one of the app's own crate.
# Builds the Fabric core and the shell, compiles the bundle to bytecode,
# completes the package and its tarball, and renders the package headless
# through lavapipe (software Vulkan) as the build's check.
#
# With DEV_SHELL set, it stops at the binary and its libraries, and puts
# hermesc beside it: the development loop (tools/start.mjs) has its own bundle.
#
# Usage: build-inner.sh <name> <cargo arguments>...
#        (env: PROFILE=release|fast, ARCH, BINARY the crate's binary, DEV_SHELL)
set -euo pipefail
NAME="$1"
shift
PROFILE="${PROFILE:-release}"
PKG="/out/$NAME"
# On a Linux host, what root writes in here stays root's out there, and the
# next build could not replace it: it goes to whoever owns the app's bundle.
trap 'chown -R --reference=/bundle /rngpu/package/fabric/build-linux "$PKG" /out/*.tar.gz /out/screenshot.png 2>/dev/null || true' EXIT

echo "==> Fabric core (CMake)"
cmake -S /rngpu/package/fabric -B /rngpu/package/fabric/build-linux -G Ninja \
  -DHERMES_SRC=/opt/hermes -DREACT_NATIVE_ROOT=/rngpu-react-native >/dev/null
ninja -C /rngpu/package/fabric/build-linux

echo "==> $BINARY ($PROFILE)"
export RNGPU_FABRIC_BUILD=/rngpu/package/fabric/build-linux
# A Docker volume (see build-app.mjs): incremental builds need exact
# file times, which the macOS bind mount does not keep.
export CARGO_TARGET_DIR=/target
# --locked: the container's cargo must not rewrite the Cargo.lock the
# host's cargo maintains.
cargo build --locked --profile "$PROFILE" "$@"

echo "==> Package"
mkdir -p "$PKG/bin"
cp "/target/$PROFILE/$BINARY" "$PKG/bin/$NAME"
if [ -n "${DEV_SHELL:-}" ]; then
  cp /opt/hermes-build/bin/hermesc "$PKG/bin/hermesc"
else
  # The container's hermesc, so the bytecode version matches the linked VM.
  # The globals it would warn about (timers, nativeFabricUIManager and
  # the like) are installed by the host and the prelude at run time.
  /opt/hermes-build/bin/hermesc -O -g0 -emit-binary -Wno-undefined-variable \
    -out "$PKG/Resources/app-fabric.hbc" /bundle/app-fabric.js
fi
binaries=("$PKG"/bin/*)
# What those need, as "<name> <path>" lines.
needed() { ldd "${binaries[@]}" | awk '$2 == "=>" {print $1, $3}' | sort -u; }

echo "==> Bundled libraries"
# Copy any remaining non-system libraries into lib/. Each is
# found through RUNPATH: $ORIGIN/../lib on the binary, and $ORIGIN on
# each library, since a RUNPATH serves only its own object's needs.
# Left to the system, as for any desktop app: glibc, the C++ runtime
# (libstdc++, libgcc_s), zlib, and the graphics stack (the Vulkan loader
# and drivers, Wayland, X11, xkbcommon), which the shell opens at run
# time rather than links.
SYSTEM='^(linux-vdso|ld-linux.*|libc|libm|libmvec|libdl|libpthread|librt|libresolv|libutil|libstdc\+\+|libgcc_s|libz|libvulkan|libGL.*|libEGL|libOpenGL|libgbm|libdrm.*|libwayland-.*|libX.*|libxcb.*|libxkbcommon.*)\.so'
LIB="$PKG/lib"
rm -rf "$LIB"
mkdir -p "$LIB"
if ldd "${binaries[@]}" | grep 'not found'; then
  echo "ERROR: the image lacks a library the shell links" >&2
  exit 1
fi
bundled=() sources=()
while read -r soname path; do
  [[ "$soname" =~ $SYSTEM ]] && continue
  cp -L "$path" "$LIB/$soname"
  bundled+=("$LIB/$soname")
  sources+=("$(realpath "$path")")
done < <(needed)
if [ ${#bundled[@]} -gt 0 ]; then
  patchelf --set-rpath '$ORIGIN' "${bundled[@]}"
  patchelf --set-rpath '$ORIGIN/../lib' "${binaries[@]}"
fi

# Every library outside the system set must now load from lib/, not from
# the image's /usr/lib64.
stray=$(needed | while read -r soname path; do
  [[ "$soname" =~ $SYSTEM || "$(realpath "$path")" == "$LIB/"* ]] || echo "  $soname => $path"
done)
if [ -n "$stray" ]; then
  printf 'ERROR: loaded from outside lib/:\n%s\n' "$stray" >&2
  exit 1
fi

[ -z "${DEV_SHELL:-}" ] || exit 0

# The newest glibc and libstdc++ symbol versions the binary and lib/
# require, which set the oldest distribution the package runs on. Weak
# references (flag 0x02) are left out: the loader skips them when absent.
newest() {
  objdump -p "$PKG/bin/$NAME" "${bundled[@]}" |
    awk -v prefix="^$1_[0-9]" '$2 == "0x00" && $4 ~ prefix {print $4}' | sort -uV | tail -1
}
GLIBC=$(newest GLIBC)
GLIBCXX=$(newest GLIBCXX)

# Static archives carry the upstream texts collected in the image.
cp -R /opt/static/licenses "$LIB/"

# Shared libraries use the RPM's texts or those of a package built
# from the same source (libatomic takes libgcc's, both GCC).
license_texts() {
  { rpm -qL "$1"; rpm -qd "$1" | grep -E '/(COPYING|LICEN[CS]E|NOTICE)[^/]*$' || true; } |
    while read -r f; do if [ -f "$f" ]; then echo "$f"; fi; done
}
missing=()
packages=()
if [ ${#sources[@]} -gt 0 ]; then
  mapfile -t packages < <(rpm -qf --qf '%{NAME}\n' "${sources[@]}" | sort -u)
fi
for package in "${packages[@]}"; do
  texts=$(license_texts "$package")
  if [ -z "$texts" ]; then
    source_rpm=$(rpm -q --qf '%{SOURCERPM}' "$package")
    for sibling in $(rpm -qa --qf '%{SOURCERPM} %{NAME}\n' | awk -v s="$source_rpm" '$1 == s {print $2}'); do
      texts=$(license_texts "$sibling")
      if [ -n "$texts" ]; then break; fi
    done
  fi
  if [ -z "$texts" ]; then
    missing+=("$package")
    continue
  fi
  mkdir -p "$LIB/licenses/$package"
  echo "$texts" | while read -r f; do cp "$f" "$LIB/licenses/$package/"; done
done
if [ ${#missing[@]} -gt 0 ]; then
  echo "WARNING: no license text in the image for: ${missing[*]}" >&2
fi

# Record the runtime requirements and both sets of licenses.
{
  echo "# Library, package and license. License texts in licenses/<package>/."
  echo "# Needed from the system: glibc ${GLIBC#GLIBC_} or later, a libstdc++ with $GLIBCXX,"
  echo "# zlib, a Vulkan loader and driver, and on an X11 desktop libxkbcommon-x11."
  echo "# Statically linked from upstream releases"
  cat /opt/static/BUNDLED.txt
  echo "# Shared libraries from $(rpm -E 'Fedora %fedora')"
  for i in "${!bundled[@]}"; do
    printf '%s\t%s\t%s\n' "$(basename "${bundled[$i]}")" \
      "$(rpm -qf --qf '%{NAME}-%{VERSION}-%{RELEASE}' "${sources[$i]}")" \
      "$(rpm -qf --qf '%{LICENSE}' "${sources[$i]}")"
  done
} >"$LIB/BUNDLED.txt"
tar -czf "/out/$NAME-linux-${ARCH:-$(uname -m)}.tar.gz" -C /out "$NAME"

echo "==> Headless screenshot of the package (lavapipe)"
# The shell finds ../Resources itself, as when installed. The wait is for apps
# whose first screen comes after the first frame.
"$PKG/bin/$NAME" --wait 1000 --screenshot /out/screenshot.png

echo "Bundled shared libraries: ${#bundled[@]} ($(du -sh "$LIB" | cut -f1)); needs glibc ${GLIBC#GLIBC_}+ and $GLIBCXX"
