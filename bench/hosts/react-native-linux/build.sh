#!/usr/bin/env bash
# Builds <app> on react-native-linux (React Native drawn with Skia on Vulkan), Linux only.
#   ./build.sh <app> <out>   ->  <out>/react-native-linux-<app>/
#
# react-native-linux is pre-alpha and not on npm, so it is cloned here at a
# pinned commit (vendor/, not committed) and built from source with the steps of
# its README. The first build takes long: it compiles Hermes, folly and React
# Native's C++ core. It needs no root, only the system libraries its
# `scripts/doctor` names.
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
if [ "$(uname)" != Linux ]; then
  echo "react-native-linux host: Linux only" >&2
  exit 1
fi
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="react-native-linux-$1"

repository=https://github.com/react-native-linux/react-native-linux
commit=c1692f5713350ab8f4015407a756dc9f643b00b6
source=$here/vendor/react-native-linux

"$here/../../stage.sh" "$1" "$here"

if [ "$(git -C "$source" rev-parse HEAD 2>/dev/null || true)" != "$commit" ]; then
  rm -rf "$source"
  git init -q "$source"
  git -C "$source" fetch -q --depth 1 "$repository" "$commit"
  git -C "$source" checkout -q --detach FETCH_HEAD
fi

# The one npm package its native build compiles (the worklets runtime), at the
# version and with the patch its lockfile names. `bun install` would also bring
# every tool of its monorepo.
worklets=$source/node_modules/react-native-worklets
if [ ! -f "$worklets/.patched" ]; then
  rm -rf "$worklets"
  mkdir -p "$worklets"
  version=0.13.1
  archive=$(cd "$source/node_modules" && npm pack --silent "react-native-worklets@$version")
  expected=$(sed -n "s/.*\"react-native-worklets@$version\", \"\",.*\"\(sha512-[^\"]*\)\".*/\1/p" "$source/bun.lock")
  actual=sha512-$(openssl dgst -sha512 -binary "$source/node_modules/$archive" | base64 -w0)
  if [ "$expected" != "$actual" ]; then
    echo "react-native-linux host: $archive does not match bun.lock" >&2
    exit 1
  fi
  tar -xzf "$source/node_modules/$archive" -C "$worklets" --strip-components 1
  rm "$source/node_modules/$archive"
  patch -s -p1 -d "$worklets" <"$source/patches/react-native-worklets@$version.patch"
  touch "$worklets/.patched"
fi

# Its command-line tool, which package.js uses, looks its core package up by name.
mkdir -p "$source/node_modules/@react-native-linux"
ln -sfn ../../packages/core "$source/node_modules/@react-native-linux/core"

# Before the native build, whose code generator finds its packages here.
cd "$here"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi

(
  cd "$source"
  # React Native's sources, Skia and the fonts, each pinned in scripts/*.lock.json.
  node scripts/vendor-react-native.ts
  node scripts/vendor-skia.ts
  node scripts/vendor-fonts.ts
  # clang is what the project's CI and Hermes' build with; gcc is untested there.
  # Skia brings the Vulkan headers, which not every system has beside its loader.
  CC=clang CXX=clang++ cmake --preset release \
    -DVulkan_INCLUDE_DIR="$source/third_party/skia/include/third_party/vulkan"
  cmake --build build/release --target rnl_window
) >&2

rm -rf "$out/$name"
node package.js "$out/$name" >&2
