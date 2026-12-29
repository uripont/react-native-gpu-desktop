#!/usr/bin/env bash
# Build the fast macOS app, run the GPU viewport acceptance test on the
# packaged app, and exit non-zero unless its log reports ALL PASS. The test
# lives in the sample's own binary (examples/sample-app/desktop/src/
# acceptance.rs), which RNGPU_VIEWPORT_TEST=1 switches on.
# Screenshot, log and per-gate diagnostic PNGs go to dist/acceptance/
# (RNGPU_ACCEPTANCE_DIR overrides).
set -euo pipefail
cd "$(dirname "$0")/.."
out="${RNGPU_ACCEPTANCE_DIR:-$PWD/dist/acceptance}"
mkdir -p "$out"
log="$out/viewport.log"

PROFILE=fast dev/build-desktop-macos.sh

app=dist/macos/RNGpuDesktop.app/Contents/MacOS/RNGpuDesktop
status=0
RNGPU_VIEWPORT_TEST=1 "$app" \
  --screenshot "$out/viewport.png" --size 1024x720 --scale 2 >"$log" 2>&1 || status=$?
cat "$log"

if [ "$status" -ne 0 ]; then
  echo "acceptance: FAILED, the app exited with status $status" >&2
  exit 1
fi
if ! grep -q 'ALL PASS' "$log"; then
  echo "acceptance: FAILED, the log has no ALL PASS line" >&2
  exit 1
fi
echo "acceptance: ALL PASS ($out)"
