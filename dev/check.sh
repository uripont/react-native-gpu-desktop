#!/usr/bin/env bash
# The checks behind `npm run lint` and `npm test`; CI runs the same ones.
#
#   dev/check.sh lint   typecheck, cargo fmt --check and clippy -D warnings
#   dev/check.sh test   typecheck, the packager's tests and the Rust tests (needs the Fabric core:
#                       dev/setup.sh, or rngpu-build-app --fabric-only)
#
# Covers the host's crate and the sample app's own (its own workspace, as in
# any app), which share a target directory.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/package/target}"
shell=package/Cargo.toml
sample=examples/sample-app/desktop/Cargo.toml
# What build-app.mjs passes to cargo: the static C runtime on Windows, where
# the target is x64 on an ARM64 PC too. It changes nothing elsewhere.
cargo_args=(--locked --config package/.cargo/config.toml)
if [ "${OS:-}" = Windows_NT ]; then cargo_args+=(--target x86_64-pc-windows-msvc); fi

case "${1:-}" in
  lint)
    npm --prefix examples/sample-app run typecheck
    for manifest in "$shell" "$sample"; do
      cargo fmt --manifest-path "$manifest" -- --check
      cargo clippy "${cargo_args[@]}" --manifest-path "$manifest" --all-targets -- -D warnings
    done
    # With every feature, and with none of the ones an app can leave out.
    cargo clippy "${cargo_args[@]}" --manifest-path "$shell" --all-targets --features webview-system,sqlite,dev -- -D warnings
    cargo clippy "${cargo_args[@]}" --manifest-path "$shell" --all-targets --no-default-features -- -D warnings
    ;;
  test)
    npm --prefix examples/sample-app run typecheck
    node --test dev/uses.test.mjs dev/identity.test.mjs
    cargo test "${cargo_args[@]}" --manifest-path "$shell" --features sqlite
    # The stand-ins for what an app can leave out.
    cargo test "${cargo_args[@]}" --manifest-path "$shell" --no-default-features
    cargo test "${cargo_args[@]}" --manifest-path "$sample"
    ;;
  *)
    echo "usage: $0 lint|test" >&2
    exit 2
    ;;
esac
