#!/bin/sh
# Bundles <app> for the browser-based hosts and prints the folder it is in.
#   web/build.sh <app>   ->  web/dist/<app>/
set -eu
cd "$(dirname "$0")"
if [ ! -d node_modules ]; then
  npm ci --no-audit --no-fund >&2
fi
node build.mjs "$1" >&2
echo "$PWD/dist/$1"
