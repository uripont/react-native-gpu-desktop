#!/usr/bin/env bash
# One command: Expo/RSD codebase -> small GPU-rendered macOS app,
# dist/macos/RNGpuDesktop.app. package/tools/build-app.mjs does the work (Metro
# and hermesc, the shell in release, the .app), the same way it packages
# any React Native app.
# PROFILE=fast builds without fat LTO for quicker local iterations
# (package/Cargo.toml); the bundle's size is only meaningful with release.
set -euo pipefail
cd "$(dirname "$0")/.."

# The sample draws its cube through its own scene provider
# (examples/sample-app/desktop), so the packaged binary is that crate's, not
# the stock shell. It shares the shell's target directory, so the two build
# their common dependencies once.
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/package/target}"
exec node package/tools/build-app.mjs --root examples/sample-app --platform macos \
  --name RNGpuDesktop --id dev.rngpu.desktop.poc --out dist/macos \
  --profile "${PROFILE:-release}" \
  --cargo-manifest examples/sample-app/desktop/Cargo.toml --cargo-bin rngpu-sample-desktop
