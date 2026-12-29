# Sourced by build-hermes.sh and build-glog.sh. Sets REFS, the absolute
# folder Hermes and glog are fetched and built in: RNGPU_REFERENCES_DIR, else
# references/ in a checkout, else (installed in an app's node_modules) the
# per-user cache every app shares. paths.mjs and build.rs follow the same rule.
host="$(cd "$(dirname "$0")/../.." && pwd -P)"
case "$host/" in
  */node_modules/*) REFS="$HOME/.cache/rngpu" ;;
  *) REFS="$host/references" ;;
esac
REFS="${RNGPU_REFERENCES_DIR:-$REFS}"
mkdir -p "$REFS"
REFS="$(cd "$REFS" && pwd)"
