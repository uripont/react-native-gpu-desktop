#!/bin/sh
# Copies a benchmark app into a host's folder, where the host's bundler can
# find it. Each host's build.sh calls it, and its entry file then registers
# `import Root from './app'`.
#   stage.sh <app> <host folder>   ->  <host folder>/app/ (not committed)
set -eu

if [ $# -ne 2 ]; then
  echo "usage: $0 <app> <host folder>" >&2
  exit 2
fi
apps=$(cd "$(dirname "$0")" && pwd)/apps
if [ ! -d "$apps/$1" ]; then
  echo "no such app: $1 (there is $(cd "$apps" && ls -d */ | tr -d '/' | tr '\n' ' '))" >&2
  exit 2
fi
rm -rf "$2/app"
cp -R "$apps/$1" "$2/app"
cp "$apps/bench.js" "$2/app/bench.js"
printf "import App from './App';\nimport bench from './bench';\n\nexport default bench(App);\n" > "$2/app/index.js"
