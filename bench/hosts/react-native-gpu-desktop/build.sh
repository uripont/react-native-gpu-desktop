#!/bin/sh
# Builds <app> on this repository's host for the system it runs on.
#   ./build.sh <app> <out>   ->  <out>/react-native-gpu-desktop-<app>.app, or a folder on Linux and Windows
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="react-native-gpu-desktop-$1"
case "$(uname)" in
  Darwin) platform=macos ;;
  Linux) platform=linux ;;
  *) platform=windows ;;
esac

"$here/../../stage.sh" "$1" "$here"
cd "$here"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi
rm -rf "$out/$name" "$out/$name.app"
node ../../../package/tools/build-app.mjs --root "$here" --platform "$platform" \
  --name "$name" --id "dev.rngpu.bench.$1" --out "$out" --profile release >&2
