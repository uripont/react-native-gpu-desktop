#!/bin/sh
# Builds one bench app as a macOS app with react-native-macos 0.83.2: New Architecture
# (Fabric), Hermes, Release, arm64, JS bundle embedded.
#   ./build.sh <app> <out>   ->  <out>/react-native-macos-<app>.app
# <app> is a folder in bench/apps: dashboard, react-native-template or expo-template.
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="react-native-macos-$1"

echo "staging $1" >&2
"$here/../../stage.sh" "$1" "$here"
cd "$here"
if [ ! -d node_modules ]; then
  echo "installing npm packages" >&2
  npm ci --no-audit --no-fund >&2
fi
echo "pod install" >&2
(cd macos && pod install) >&2

# derived/ persists between apps, so the React Native pods compile once for all of them.
echo "building $1 (Release, arm64)" >&2
xcodebuild -quiet -workspace macos/BenchRNMacOS.xcworkspace -scheme BenchRNMacOS-macOS \
  -configuration Release -destination 'platform=macOS,arch=arm64' \
  -derivedDataPath "$here/derived" ARCHS=arm64 ONLY_ACTIVE_ARCH=YES build >&2

rm -rf "$out/$name.app"
ditto "$here/derived/Build/Products/Release/BenchRNMacOS.app" "$out/$name.app"
