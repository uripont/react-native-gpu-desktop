#!/bin/sh
# One command for the whole benchmark: builds four apps on every host this
# system can run, and measures each one with bench/measure.py.
# Options: --hosts a,b, --apps a,b, --runs N, --build-only, --skip-build.
# macOS stops drawing windows when the display sleeps, so it is kept awake.
if [ "$(uname)" = Darwin ]; then exec caffeinate -dims python3 "$(dirname "$0")/run.py" "$@"; fi
exec python3 "$(dirname "$0")/run.py" "$@"
