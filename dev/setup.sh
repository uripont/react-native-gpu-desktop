#!/usr/bin/env bash
# From a fresh clone to a macOS state where `cargo test` and the app build
# work: prerequisites, app dependencies, Hermes, glog and the Fabric core.
# Steps that are already done are skipped, so re-running is safe.
#
#   dev/setup.sh
#
# RNGPU_REFERENCES_DIR moves references/ out of the checkout, to share one
# copy between checkouts (see docs/getting-started.md).
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"
refs="${RNGPU_REFERENCES_DIR:-$root/references}"
mkdir -p "$refs"
refs="$(cd "$refs" && pwd)"
export RNGPU_REFERENCES_DIR="$refs"

die() { echo "setup: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

step "Checking prerequisites"
missing=0
need() { # need <command> <how to install>
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "  missing: $1 -- $2" >&2
    missing=1
  fi
}
[ "$(uname -s)" = Darwin ] || die "this setup covers macOS; see docs/getting-started.md"
xcrun --find clang >/dev/null 2>&1 \
  || { echo "  missing: Xcode command line tools -- run: xcode-select --install" >&2; missing=1; }
need brew "install Homebrew from https://brew.sh"
need cmake "brew install cmake"
need ninja "brew install ninja"
need npm "install Node 24 (see .nvmrc)"
need cargo "install Rust via rustup: https://rustup.rs"
need rustup "install Rust via rustup: https://rustup.rs"
if command -v brew >/dev/null 2>&1; then
  for formula in folly boost double-conversion fmt; do
    brew list --versions "$formula" >/dev/null 2>&1 \
      || { echo "  missing: $formula -- brew install $formula" >&2; missing=1; }
  done
fi
if command -v node >/dev/null 2>&1; then
  want="$(tr -dc '0-9' < .nvmrc)"
  have="$(node -p 'process.versions.node.split(".")[0]')"
  if [ "$have" -lt "$want" ]; then
    echo "  missing: Node $want or later (found $have) -- see .nvmrc" >&2
    missing=1
  elif [ "$have" -ne "$want" ]; then
    echo "  note: .nvmrc asks for Node $want; found $have"
  fi
else
  echo "  missing: Node $(tr -dc '0-9' < .nvmrc) -- see .nvmrc" >&2
  missing=1
fi
[ "$missing" -eq 0 ] || die "install the tools above, then rerun dev/setup.sh"
echo "  ok"

# The pinned toolchain (rust-toolchain.toml) installs on first cargo use.
step "Rust toolchain"
cargo --version
rustup component add rustfmt clippy >/dev/null

step "App dependencies"
npm --prefix examples/sample-app ci

# A checkout is "built" when it sits at the pinned revision and the
# artifacts from the last build exist. The build scripts keep no stamp file.
hermes_rev="$(sed -n 's/^HERMES_REVISION=\([0-9a-f]\{40\}\)$/\1/p' package/tools/build-hermes.sh)"
glog_rev="$(sed -n 's/^GLOG_REVISION=\([0-9a-f]\{40\}\)$/\1/p' package/tools/build-glog.sh)"
[ -n "$hermes_rev" ] && [ -n "$glog_rev" ] || die "cannot read the pinned revisions from package/tools/"

# checkout_at <dir> <rev>: 0 when dir is a git checkout at rev.
checkout_at() {
  [ -d "$1/.git" ] && [ "$(git -C "$1" rev-parse HEAD 2>/dev/null)" = "$2" ]
}

step "Hermes $hermes_rev"
hermes_artifacts=(
  "$refs/hermes-build/bin/hermesc"
  "$refs/hermes-build/lib/libhermesvmlean_a.a"
  "$refs/hermes-build/jsi/libjsi.a"
)
if checkout_at "$refs/hermes" "$hermes_rev" && [ -e "${hermes_artifacts[0]}" ] \
  && [ -e "${hermes_artifacts[1]}" ] && [ -e "${hermes_artifacts[2]}" ]; then
  echo "already built at the pinned revision: $refs/hermes-build"
else
  package/tools/build-hermes.sh
fi

step "glog $glog_rev"
if [ -d "$refs/glog" ] && ! checkout_at "$refs/glog" "$glog_rev"; then
  die "$refs/glog is not at the pinned $glog_rev; remove it and rerun to fetch the pin"
fi
if checkout_at "$refs/glog" "$glog_rev" && [ -e "$refs/glog-build/libglog.a" ]; then
  echo "already built at the pinned revision: $refs/glog-build/libglog.a"
else
  package/tools/build-glog.sh
fi

step "Fabric core"
node package/tools/build-app.mjs --root examples/sample-app --platform macos --fabric-only

step "Setup complete"
cat <<EOF
Next commands (from $root):
  npm test                    # Rust tests and app typecheck
  npm run lint                # cargo fmt --check, clippy -D warnings, typecheck
  npm run build:macos         # fast build: dist/macos/RNGpuDesktop.app
  npm run test:acceptance     # build plus the GPU viewport test; must print ALL PASS
EOF
