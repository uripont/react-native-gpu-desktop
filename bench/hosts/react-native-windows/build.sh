#!/bin/sh
# Builds <app> with react-native-windows: New Architecture, Release x64, the
# bundle beside the executable, unpackaged. The Windows App SDK is shared, as in
# the project's own template: the app uses the 1.8 runtime installed on the
# computer, and does not start without it.
#   ./build.sh <app> <out>   ->  <out>/react-native-windows-<app>/
# Needs Visual Studio or its Build Tools (C++ desktop, Windows SDK 10.0.26100).
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
case "$(uname)" in
  MINGW* | MSYS*) ;;
  *) echo "react-native-windows builds on Windows only" >&2; exit 1 ;;
esac
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
name="react-native-windows-$1"

"$here/../../stage.sh" "$1" "$here"
cd "$here"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi
msbuild=$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' \
  -requires Microsoft.Component.MSBuild -find 'MSBuild\**\Bin\MSBuild.exe' | head -n 1 | tr -d '\r')
if [ -z "$msbuild" ]; then
  echo "no MSBuild found: install Visual Studio or its Build Tools" >&2
  exit 1
fi

# The previous app's bundle must not be taken for this one's.
rm -rf windows/Bench/Bundle windows/x64/Release "$out/$name"
# An unpackaged C++ app has to ask for the code that finds the shared runtime:
# the SDK adds it by itself only to C# apps, and React Native Windows turns
# AutoInitialize off.
"$msbuild" windows/Bench.sln -restore -m -p:RestorePackagesConfig=true \
  -p:Configuration=Release -p:Platform=x64 \
  -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=false \
  -p:WindowsAppSdkBootstrapInitialize=true -p:WindowsAppSdkAutoInitialize=true >&2

cp -R windows/x64/Release "$out/$name"
# MSBuild's folder holds the app and the bundle, and beside them debug files.
rm -rf "$out/$name"/*.pdb "$out/$name"/*.lib "$out/$name"/*.exp "$out/$name/sourcemaps"
