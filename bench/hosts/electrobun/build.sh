#!/bin/sh
# Builds <app> with Electrobun 2.0.8 (stable release, default system webview)
# for macOS, Linux and Windows.
#   ./build.sh <app> <out>   ->  <out>/electrobun-<app>.app, or a folder on Linux and Windows
#
# Why bundleMode "expanded": the default release .app is a self-extracting
# launcher. On first start it unpacks its compressed payload into the .app
# itself, replacing its own contents. A benchmark that starts that launcher
# would measure the first launch, not the app as a user runs it afterwards.
# "expanded" ships the complete app with no payload, so it starts directly,
# and the .app in <out> is the installed app. Its size on disk is the size
# of the whole bundle (du -sk), not the DMG or the update archive.
#
# Linux and Windows have no such mode: its release is a setup program that unpacks the app.
# The update archive beside it (artifacts/*.tar.zst) holds that installed app as
# a folder, so this unpacks the archive. On Linux `Bench` runs its launcher; on
# Windows the runner starts bin/launcher.exe itself.
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
system=$(uname)
case $system in
  Darwin | Linux) ;;
  MINGW* | MSYS*) system=Windows ;;
  *) echo "electrobun host: not implemented for $system" >&2; exit 1 ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="electrobun-$1"

web=$("$here/../../web/build.sh" "$1")
cd "$here"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi

# The page files, copied into the project for build.copy. Electrobun's own
# build folders are removed first so no stale output is picked up.
rm -rf dist build artifacts
mkdir -p dist
cp -R "$web" dist/web

./node_modules/.bin/electrobun build --env=stable >&2

if [ "$system" = Linux ]; then
  rm -rf "$out/$name"
  mkdir -p "$out/$name"
  tar --zstd -xf artifacts/stable-linux-*-Bench.tar.zst -C "$out/$name" --strip-components 1
  printf '#!/bin/sh\nexec "$(dirname "$0")/bin/launcher" "$@"\n' >"$out/$name/Bench"
  chmod +x "$out/$name/Bench"
  rm -rf dist build artifacts .cottontail-tmp
  exit 0
fi

if [ "$system" = Windows ]; then
  # The update archive holds the installed app. Windows' own tar reads zstd.
  rm -rf "$out/$name"
  mkdir -p "$out/$name"
  # A glob, not `find`: Windows' own find.exe can come first on the path.
  /c/Windows/System32/tar.exe -xf artifacts/*-Bench.tar.zst -C "$out/$name" --strip-components 1
  rm -rf dist build artifacts .cottontail-tmp
  exit 0
fi

# The expanded bundle is the .app in the build folder.
app=$(find build -mindepth 2 -maxdepth 3 -name '*.app' -type d | head -n 1)
if [ -z "$app" ]; then
  echo "electrobun host: no .app found under build/" >&2
  exit 1
fi

rm -rf "$out/$name.app"
mv "$app" "$out/$name.app"
rm -rf dist build artifacts .cottontail-tmp
