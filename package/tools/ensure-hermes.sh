#!/usr/bin/env bash
# Fetch Hermes's source at the revision this host pins (HERMES_REVISION in
# build-hermes.sh, next to this script) into a per-user cache shared by every
# checkout, and print its path on stdout. Diagnostics go to stderr, so
#
#   export RNGPU_HERMES_SRC="$(package/tools/ensure-hermes.sh)"
#
# works. Downstream apps run node_modules/react-native-gpu-desktop/package/
# tools/ensure-hermes.sh the same way. Only the source is fetched: build-hermes.sh
# builds it.
#
# Idempotent: an existing checkout at the pinned revision is reused without
# network access. Parallel setups share one fetch through a mkdir lock.
#
#   RNGPU_HERMES_CACHE  cache directory (default ~/.cache/rngpu). XDG_CACHE_HOME
#                       is deliberately not used: on some machines it points
#                       into a shared toolchain tree.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
pin="$here/build-hermes.sh"
[ -f "$pin" ] || { echo "build-hermes.sh not found next to $0" >&2; exit 1; }
[ "$(grep -c '^HERMES_REVISION=' "$pin")" -eq 1 ] \
  || { echo "$pin must contain exactly one HERMES_REVISION= line" >&2; exit 1; }
rev="$(sed -n 's/^HERMES_REVISION=\([0-9a-f]\{40\}\)$/\1/p' "$pin")"
[ -n "$rev" ] || { echo "HERMES_REVISION in $pin is not a 40-hex commit" >&2; exit 1; }

cache="${RNGPU_HERMES_CACHE:-$HOME/.cache/rngpu}"
dest="$cache/hermes-$rev"
ready() {
  [ -f "$dest/API/hermes/hermes.h" ] \
    && [ "$(git -C "$dest" rev-parse HEAD 2>/dev/null)" = "$rev" ]
}

if ! ready; then
  mkdir -p "$cache"
  # Parallel setups: one fetches, the others wait for it.
  lock="$dest.lock"
  waited=0
  until mkdir "$lock" 2>/dev/null; do
    if [ "$waited" -ge 900 ]; then
      echo "Timed out waiting for $lock (remove it if no setup is running)" >&2
      exit 1
    fi
    sleep 2
    waited=$((waited + 2))
  done
  tmp=""
  cleanup() {
    [ -z "$tmp" ] || rm -rf "$tmp"
    rmdir "$lock" 2>/dev/null || true
  }
  trap cleanup EXIT
  # Another setup may have finished while this one waited for the lock.
  if ! ready; then
    echo "Fetching Hermes $rev into $dest" >&2
    tmp="$(mktemp -d "$cache/hermes-$rev.tmp.XXXXXX")"
    git -C "$tmp" init -q
    git -C "$tmp" remote add origin https://github.com/facebook/hermes
    git -C "$tmp" fetch -q --depth 1 origin "$rev"
    git -C "$tmp" checkout -q --detach FETCH_HEAD
    [ "$(git -C "$tmp" rev-parse HEAD)" = "$rev" ] \
      || { echo "Fetched Hermes is not $rev" >&2; exit 1; }
    # Only an incomplete earlier attempt can be in the way here.
    rm -rf "$dest"
    mv "$tmp" "$dest"
    tmp=""
  fi
fi

printf '%s\n' "$dest"
echo "Hermes $rev source: $dest" >&2
echo "Point the Rust build at it: export RNGPU_HERMES_SRC=\"$dest\"" >&2
