// The checks of dev/check.sh, dev/platform-check.mjs and
// dev/libraries-check.mjs on Linux, in the container that builds the Linux
// packages: clippy, the Rust tests, and the checks of two packaged apps,
// which have to be there. Works from macOS too.
//
//   dev/build-desktop-linux.sh
//   npm --prefix examples/libraries run package -- --platform linux
//   node dev/check-linux.mjs
import { spawnSync } from 'node:child_process';
import path from 'node:path';
import { toolchainImage } from '../package/tools/build/linux.mjs';

const root = path.resolve(import.meta.dirname, '..');
// The image has no Node, which only these checks need in there.
const script = `
set -euo pipefail
# What root writes in here goes back to the owner of the checkout.
trap 'chown -R --reference=package examples/*/dist-desktop' EXIT
cargo clippy --locked --manifest-path package/Cargo.toml --all-targets --features sqlite,dev -- -D warnings
cargo clippy --locked --manifest-path package/Cargo.toml --all-targets --no-default-features -- -D warnings
cargo test --locked --manifest-path package/Cargo.toml --features sqlite
cargo test --locked --manifest-path package/Cargo.toml --no-default-features
cargo test --locked --manifest-path examples/sample-app/desktop/Cargo.toml
dnf install -y -q nodejs
node dev/platform-check.mjs dist/linux/rngpudesktop/bin/rngpudesktop
node dev/libraries-check.mjs examples/libraries/dist/libraries/bin/libraries
`;
const env = {
  CARGO_TARGET_DIR: '/target',
  RNGPU_FABRIC_BUILD: '/rngpu/package/fabric/build-linux',
  RNGPU_HERMESC: '/opt/hermes-build/bin/hermesc',
};
const { status } = spawnSync(
  'docker',
  [
    ...['run', '--rm', '-w', '/rngpu', '-v', `${root}:/rngpu`],
    // The volumes the build keeps cargo's downloads and output in.
    ...['-v', 'rngpu-linux-cargo:/root/.cargo/registry', '-v', 'rngpu-linux-target:/target'],
    ...Object.entries(env).flatMap(([name, value]) => ['-e', `${name}=${value}`]),
    ...[toolchainImage(), 'bash', '-c', script],
  ],
  { stdio: 'inherit' },
);
process.exit(status ?? 1);
