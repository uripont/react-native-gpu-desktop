#!/usr/bin/env bash
# Creates a brand-new app from an official React Native starting template,
# installs this package in it (packed as npm would pack it from git) and builds
# it. It shows that an unmodified template runs on the desktop, and CI uses it
# to keep it that way.
#
#   dev/try-template.sh expo|expo-router|react-native <dir> [--bundle-only]
#
#   expo          npx create-expo-app, template blank-typescript
#   expo-router   npx create-expo-app, its default template: tabs, routes from
#                 files, Reanimated, expo-image
#   react-native  npx @react-native-community/cli init
#
# EXPO_SDK (58) and REACT_NATIVE_VERSION (0.89.1) choose the versions; SDK 57
# and 0.86.2 are the oldest that work.
#
# The default packages a macOS app, <dir>/dist/<Name>.app, and writes a
# screenshot to <dir>/dist/screenshot.png; with expo-router it also runs
# dev/gestures-check.mjs on it. --bundle-only stops after Metro
# (no Hermes or native build), so it runs on any OS.
set -euo pipefail

expo_sdk=${EXPO_SDK:-58}
react_native_version=${REACT_NATIVE_VERSION:-0.89.1}
template=${1:-}
dir=${2:-}
mode=${3:-}
case "$template" in
  expo) name=BlankExpo expo_template=blank-typescript ;;
  expo-router) name=DefaultExpo expo_template=default ;;
  react-native) name=BlankReactNative ;;
  *) echo "usage: $0 expo|expo-router|react-native <dir> [--bundle-only]" >&2; exit 2 ;;
esac
[ -n "$dir" ] || { echo "usage: $0 expo|expo-router|react-native <dir> [--bundle-only]" >&2; exit 2; }
[ -e "$dir" ] && { echo "$dir already exists" >&2; exit 1; }
case "$(basename "$dir")" in
  expo|expo-router|react|react-native) echo "name the folder something other than $(basename "$dir"): the template's npm package would clash with that dependency" >&2; exit 1 ;;
esac

host=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$(dirname "$dir")"
dir=$(cd "$(dirname "$dir")" && pwd)/$(basename "$dir")

echo "== Creating the $template template in $dir"
if [ -n "${expo_template:-}" ]; then
  npx --yes create-expo-app@latest "$dir" --yes --template "$expo_template@sdk-$expo_sdk" --no-install
else
  npx --yes @react-native-community/cli@latest init "$name" --version "$react_native_version" \
    --directory "$dir" --skip-install --skip-git-init --install-pods false
fi
echo "== Installing it with react-native-gpu-desktop"
pack=$(mktemp -d)
trap 'rm -rf "$pack"' EXIT
(cd "$host" && npm pack --silent --pack-destination "$pack" >/dev/null)
(cd "$dir" && npm install --no-audit --no-fund --loglevel error "$pack"/*.tgz)

if [ "$mode" = --bundle-only ]; then
  echo "== Bundling for the desktop (Metro only)"
  (cd "$dir" && node node_modules/react-native-gpu-desktop/package/js/bundle-metro.mjs --no-hbc)
  exit 0
fi

echo "== Packaging the macOS app"
# Hermes and glog as dev/setup.sh built them, rather than a second copy.
export RNGPU_REFERENCES_DIR="${RNGPU_REFERENCES_DIR:-$host/references}"
(cd "$dir" && npx --no-install rngpu-build-app --platform macos --name "$name" \
  --id "dev.example.$(echo "$name" | tr '[:upper:]' '[:lower:]')" --out dist --profile fast)
"$dir/dist/$name.app/Contents/MacOS/$name" --screenshot "$dir/dist/screenshot.png"
if [ "$template" = expo-router ]; then
  node "$host/dev/gestures-check.mjs" "$dir" "$dir/dist/$name.app/Contents/MacOS/$name"
fi
echo "Open it: open $dir/dist/$name.app"
