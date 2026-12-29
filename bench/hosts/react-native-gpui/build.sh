#!/bin/sh
# Builds one benchmark app on react-native-gpui: a release build, JavaScript
# bundled into the app.
#   ./build.sh <app> <out>
#     macOS arm64   ->  <out>/react-native-gpui-<app>.app
#     Linux x86_64  ->  <out>/react-native-gpui-<app>/ with the executable Bench
#     Windows x64   ->  <out>/react-native-gpui-<app>/ with Bench.exe
# <app> is a folder of bench/apps. Progress goes to stderr; the path of the app
# goes to stdout.
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <out>" >&2
  exit 2
fi
system=$(uname)
case $system in
  Darwin) target=app name="react-native-gpui-$1.app" ;;
  Linux) target=deb name="react-native-gpui-$1" ;;
  MINGW* | MSYS*) system=Windows target=nsis name="react-native-gpui-$1" ;;
  *) echo "this host is not implemented for $system" >&2; exit 1 ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)

# Stdout is reserved for the path of the app; everything else goes to stderr.
exec 3>&1
exec 1>&2

"$here/../../stage.sh" "$1" "$here"
cd "$here"

if [ ! -d node_modules ]; then
  npm install --no-audit --no-fund
fi

# react-native-gpui needs Rust 1.98 or newer; rust-toolchain.toml here picks it.
rust_minor=$(rustc --version 2>/dev/null | sed -n 's/^rustc 1\.\([0-9]*\)\..*/\1/p')
if [ -z "$rust_minor" ] || [ "$rust_minor" -lt 98 ]; then
  echo "rustc 1.98 or newer is required; found: $(rustc --version 2>/dev/null || echo none)" >&2
  exit 1
fi

# The CLI packages the .app with cargo-packager, which it would otherwise
# install into ~/.cargo/bin. Install this pinned version into the build folder
# instead, and put it first on PATH so the CLI finds it there.
packager_version=0.11.8
tools="$here/desktop/build/tools"
PATH="$tools/bin:$PATH"
export PATH
if ! cargo packager --version 2>/dev/null | grep -q "$packager_version"; then
  cargo install --locked --version "$packager_version" --root "$tools" cargo-packager
fi

# The native parts (desktop/) are the same for every app, so their build in
# desktop/build is reused: only the JavaScript bundle is made per app.
# The debug symbols of the previous app are removed first: on this machine cargo
# fails to remove them (EPERM, a macOS provenance attribute) when the next app is
# packaged. package-desktop writes them again.
rm -rf "$here/desktop/build/target/packaging/release/react-native-gpui-benchrngpui.dSYM"
rm -rf "$here/desktop/build/dist"
npx react-native package-desktop --target "$target" --project-root "$here"

if [ "$system" = Linux ]; then
  # Upstream has no plain-folder target. The Debian package holds the installed
  # app, so it is unpacked, and `Bench` starts the program in it.
  package=$(find "$here/desktop/build/dist" -maxdepth 1 -name '*.deb' | head -n 1)
  [ -n "$package" ] || { echo "packaging did not produce a .deb" >&2; exit 1; }
  rm -rf "$out/$name"
  mkdir -p "$out/$name"
  ar p "$package" data.tar.gz | tar -xzf - -C "$out/$name"
  program=$(cd "$out/$name" && find usr/bin -maxdepth 1 -type f | head -n 1)
  # On Linux the runtime draws its own menu bar inside the window. desktop.json
  # turns it off, but this alpha still starts the React surface 26 points short,
  # so the launcher also asks for the native menu bar, which Linux does not have.
  printf '#!/bin/sh\nRN_GPUI_MENU_BAR=native exec "$(dirname "$0")/%s" "$@"\n' "$program" >"$out/$name/Bench"
  chmod +x "$out/$name/Bench"
  echo "$out/$name" >&3
  exit 0
fi

if [ "$system" = Windows ]; then
  # Upstream's target is an installer. It installs for the current user, so it is
  # run into a folder of the build, copied from there, and uninstalled again.
  installed="$here/desktop/build/installed"
  rm -rf "$installed"
  set -- "$here"/desktop/build/dist/*-setup.exe
  # NSIS takes /D last and unquoted, as a Windows path; MSYS must not rewrite it.
  MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 "$1" /S "/D=$(mkdir -p "$installed" && cd "$installed" && pwd -W | tr / '\\')"
  [ -f "$installed/uninstall.exe" ] || { echo "the installer did not install" >&2; exit 1; }
  rm -rf "$out/$name"
  cp -R "$installed" "$out/$name"
  rm "$out/$name/uninstall.exe"
  # This alpha's installer leaves out jsi.dll, without which the program does
  # not start (0xC0000135), so it is taken from the build.
  cp "${CARGO_TARGET_DIR:-$here/desktop/build/target}/packaging/release/build/jsi.dll" "$out/$name/"
  # _?= makes the uninstaller wait instead of handing over to a copy of itself.
  MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 "$installed/uninstall.exe" /S "_?=$(cd "$installed" && pwd -W | tr / '\\')"
  rm -rf "$installed"
  mv "$out/$name/react-native-gpui-benchrngpui.exe" "$out/$name/Bench.exe"
  echo "$out/$name" >&3
  exit 0
fi

# The packager names the app after productName in desktop.json.
app="$here/desktop/build/dist/BenchRNGPUI.app"
if [ ! -d "$app" ]; then
  echo "packaging did not produce $app" >&2
  exit 1
fi
rm -rf "$out/$name"
ditto "$app" "$out/$name"

# This alpha packs images as Resources/assets/assets/..., but a release build
# looks for them in Resources/assets/..., so they are moved up. The bundle is
# then signed again, ad hoc, as every other host's is.
resources="$out/$name/Contents/Resources"
if [ -d "$resources/assets/assets" ]; then
  mv "$resources/assets/assets" "$resources/images"
  rm -rf "$resources/assets"
  mv "$resources/images" "$resources/assets"
fi
codesign --force --deep --sign - "$out/$name"
echo "$out/$name" >&3
