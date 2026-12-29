#!/usr/bin/env bash
# Builds <app> with Tauri (release) for the system it runs on.
#   ./build.sh <app> <out>   ->  <out>/tauri-<app>.app, or a folder on Linux and Windows
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="tauri-$1"

# The web build is embedded in the binary. Touching the source makes Cargo
# embed it again when only the app changed.
web=$("$here/../../web/build.sh" "$1")
cd "$here"
rm -rf app
cp -R "$web" app
touch src/main.rs
cargo build --release >&2

rm -rf "$out/$name" "$out/$name.app"
if [ "$(uname)" != Darwin ]; then
  mkdir -p "$out/$name"
  if [ -f target/release/bench-tauri.exe ]; then
    cp target/release/bench-tauri.exe "$out/$name/Bench.exe"
  else
    cp target/release/bench-tauri "$out/$name/Bench"
  fi
  exit 0
fi

app="$out/$name.app"
mkdir -p "$app/Contents/MacOS"
cp "$here/target/release/bench-tauri" "$app/Contents/MacOS/Bench"
chmod +x "$app/Contents/MacOS/Bench"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>Bench</string>
  <key>CFBundleIdentifier</key>
  <string>dev.rngpu.bench.tauri</string>
  <key>CFBundleName</key>
  <string>Bench</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>14.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
PLIST

codesign --force --sign - "$app"
