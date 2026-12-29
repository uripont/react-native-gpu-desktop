#!/bin/sh
# Builds <app> with Electron (release, asar) for the system it runs on.
#   ./build.sh <app> <out>   ->  <out>/electron-<app>.app, or a folder on Linux and Windows
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="electron-$1"

web=$("$here/../../web/build.sh" "$1")
cd "$here"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi

# Stage only the runtime files, so the packager never sees devDependencies.
stage=$here/dist/stage
packaged=$here/dist/packaged
rm -rf "$stage" "$packaged"
mkdir -p "$stage"
cp main.js preload.js "$stage/"
cp -R "$web" "$stage/web"
printf '{ "name": "bench-electron", "productName": "Bench", "version": "0.1.0", "main": "main.js" }\n' > "$stage/package.json"

node node_modules/@electron/packager/bin/electron-packager.mjs "$stage" Bench --asar --overwrite \
  --electron-version="$(node -p "require('./node_modules/electron/package.json').version")" \
  --app-bundle-id="dev.rngpu.bench.electron" --out="$packaged" >&2

rm -rf "$out/$name" "$out/$name.app"
if [ "$(uname)" = Darwin ]; then
  mv "$packaged"/Bench-darwin-*/Bench.app "$out/$name.app"
  codesign --force --deep --sign - "$out/$name.app" >&2
else
  mv "$packaged"/Bench-* "$out/$name"
fi
rm -rf "$stage" "$packaged"
