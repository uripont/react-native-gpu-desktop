// Puts one app's folder together: the release bundle of ./app, rnl_window with
// the libraries and fonts react-native-linux ships beside it, and `Bench`.
//   node package.js <output folder>
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const Metro = require('metro');

const source = path.join(__dirname, 'vendor', 'react-native-linux');
const { writeBundleAssets } = require(path.join(source, 'packages/cli/src/bundle-assets.ts'));
const { shippedLibraries } = require(path.join(source, 'packages/cli/src/dependency-floor.ts'));
const { planCoreBinary } = require(path.join(source, 'scripts/pack-local/core-binary-plan.ts'));

async function main() {
  const out = path.resolve(process.argv[2]);
  const bundle = path.join(out, 'bundle', 'index.linux.bundle.js');
  fs.mkdirSync(path.dirname(bundle), { recursive: true });

  // Minified JavaScript, as react-native-linux's own release bundles are: it
  // has no step that compiles them to Hermes bytecode yet.
  const config = await Metro.loadConfig({ config: path.join(__dirname, 'metro.config.js') });
  const { assets = [] } = await Metro.runBuild(config, {
    assets: true,
    dev: false,
    entry: 'index.js',
    minify: true,
    out: bundle,
    platform: 'linux',
  });
  writeBundleAssets(assets, path.dirname(bundle));

  // What its `pack:local` ships as the core package's bin/ folder.
  const binDirectory = path.join(out, 'bin');
  const binaryPath = path.join(source, 'build', 'release', 'bin', 'rnl_window');
  const plan = planCoreBinary({
    binDirectory,
    binaryPath,
    fontDirectory: path.join(source, 'packages', 'core', 'fonts'),
    lddOutput: execFileSync('ldd', [binaryPath], { encoding: 'utf8' }),
    shippedLibraries,
  });
  fs.mkdirSync(binDirectory, { recursive: true });
  for (const copy of plan) fs.cpSync(copy.from, copy.to, { dereference: true, recursive: true });
  // Makes rnl_window read its fonts from beside itself rather than the source tree.
  fs.writeFileSync(path.join(binDirectory, 'portable.marker'), '');

  fs.writeFileSync(
    path.join(out, 'Bench'),
    `#!/bin/sh
here=$(cd "$(dirname "$0")" && pwd)
exec "$here/bin/rnl_window" --fabric "$here/bundle/index.linux.bundle.js" --module bench \\
  --title Bench --app-id dev.rngpu.bench.react-native-linux
`,
    { mode: 0o755 },
  );
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
