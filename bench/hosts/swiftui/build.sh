#!/bin/bash
# Build the SwiftUI bench reference app into <out>/swiftui-dashboard.app (release, ad-hoc signed).
set -euo pipefail

if [ "$#" -ne 2 ] || [ "$1" != dashboard ]; then
  echo "usage: $0 dashboard <out>" >&2
  exit 2
fi

here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
app="$out/swiftui-dashboard.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS"

# xcrun picks the Xcode toolchain and macOS SDK (a bare swiftc on PATH may not match).
xcrun --sdk macosx swiftc -O -parse-as-library -target arm64-apple-macos14 \
  "$here/main.swift" -o "$app/Contents/MacOS/BenchSwiftUI"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>BenchSwiftUI</string>
    <key>CFBundleIdentifier</key>
    <string>dev.rngpu.bench.swiftui</string>
    <key>CFBundleName</key>
    <string>BenchSwiftUI</string>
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
