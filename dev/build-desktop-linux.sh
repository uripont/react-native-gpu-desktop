#!/usr/bin/env bash
# Linux build via Docker (works from macOS) of the sample app in examples/sample-app/:
# package/tools/build-app.mjs bundles it, builds the toolchain image if it is
# missing (Fedora + Hermes, package/tools/linux/Dockerfile), compiles the Fabric
# core and the Rust shell inside it and renders a headless screenshot of
# the package with software Vulkan. As on macOS, the binary is the sample's own
# (examples/sample-app/desktop). Output: dist/linux/rngpudesktop/
# (bin/, Resources/ and lib/, its bundled libraries), its tarball and
# screenshot.png.
set -euo pipefail
cd "$(dirname "$0")/.."

exec node package/tools/build-app.mjs --root examples/sample-app --platform linux \
  --name RNGpuDesktop --id dev.rngpu.desktop.poc --out dist/linux \
  --profile "${PROFILE:-release}" \
  --cargo-manifest examples/sample-app/desktop/Cargo.toml --cargo-bin rngpu-sample-desktop
