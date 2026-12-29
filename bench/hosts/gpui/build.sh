#!/usr/bin/env bash
# Builds the GPUI benchmark reference app and packages it as <out>/gpui-dashboard.app
# on macOS, and as the folder <out>/gpui-dashboard/ with Bench (Bench.exe) on
# Linux (Windows).
# Usage: build.sh dashboard <out>. It is written in Rust, so it has no other app.
set -euo pipefail

if [ "$#" -ne 2 ] || [ "$1" != dashboard ]; then
  echo "usage: $0 dashboard <out>" >&2
  exit 2
fi

mkdir -p "$2"
out="$(cd "$2" && pwd)"
here="$(cd "$(dirname "$0")" && pwd)"
app="$out/gpui-dashboard.app"

cd "$here"
cargo build --release

case $(uname) in
  Darwin) ;;
  Linux | MINGW* | MSYS*)
    suffix=
    [ "$(uname)" = Linux ] || suffix=.exe
    folder="$out/gpui-dashboard"
    rm -rf "$folder"
    mkdir -p "$folder"
    cp "${CARGO_TARGET_DIR:-$here/target}/release/bench-gpui$suffix" "$folder/Bench$suffix"
    echo "$folder"
    exit 0
    ;;
  *) echo "gpui host: not implemented for $(uname)" >&2; exit 1 ;;
esac

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$here/target/release/bench-gpui" "$app/Contents/MacOS/BenchGPUI"
chmod +x "$app/Contents/MacOS/BenchGPUI"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>BenchGPUI</string>
  <key>CFBundleIdentifier</key>
  <string>dev.rngpu.bench.gpui</string>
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
echo "$app"
