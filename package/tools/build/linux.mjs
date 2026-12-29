// The Linux build, in Docker (package/tools/linux/): the toolchain image, a
// container run that builds and packages, and its tarball.
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fromEnv, hostDir, packageDir } from '../paths.mjs';
import { appReactNative, bundle, cargoTarget, fail, mb, run, stagePngIcon, stageResources, step } from './common.mjs';

const IMAGE = 'rngpu-linux-build';
// Built for this machine's architecture, natively: linux/arm64 on Apple
// silicon. x86_64 needs an x86 machine or Docker's --platform
// linux/amd64 emulation (many times slower).
const ARCH = process.arch === 'arm64' ? 'arm64' : 'amd64';

// The folders an app's own crate builds from: its workspace and every crate it
// takes by path, this package's among them.
function sourceDirs(cargoManifest) {
  const metadata = JSON.parse(
    execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--manifest-path', cargoManifest], {
      cwd: path.dirname(cargoManifest),
      encoding: 'utf8',
      maxBuffer: 256 * 1024 * 1024,
    }),
  );
  const local = metadata.packages.filter((crate) => crate.source === null);
  const dirs = [metadata.workspace_root, ...local.map((crate) => path.dirname(crate.manifest_path)), hostDir];
  // A folder inside another one comes with it.
  return [...new Set(dirs)].filter((dir) => !dirs.some((other) => dir.startsWith(other + path.sep)));
}

// The icon formats --icon takes here, and the options Linux does not build.
export const ICON_FORMATS = ['.png'];

export function check({ profile, icon }) {
  if (profile === 'dev') fail('--profile dev is implemented for macOS only.');
  if (icon && !ICON_FORMATS.includes(path.extname(icon))) fail('--icon on Linux takes a .png.');
}

// The desktop entry for whoever installs the package: with bin/ on the PATH and
// Resources/icon.png in the icon theme under the app's id. The window carries
// that id too (identify_window in the shell's platform/linux.rs). %u is the
// link the app is opened with, and nothing otherwise.
function desktopEntry({ name, id, schemes }, slug) {
  return [
    '[Desktop Entry]',
    'Type=Application',
    `Name=${name}`,
    `Exec=${slug}${schemes.length > 0 ? ' --url %u' : ''}`,
    ...(schemes.length > 0 ? [`MimeType=${schemes.map((s) => `x-scheme-handler/${s};`).join('')}`] : []),
    `Icon=${id}`,
    'Terminal=false',
    `StartupWMClass=${id}`,
    '',
  ].join('\n');
}

// The name of the toolchain image (Fedora, folly, Rust, Hermes), which is built
// if this machine does not have it yet.
export function toolchainImage() {
  if (spawnSync('docker', ['info'], { stdio: 'ignore' }).status !== 0) {
    fail('The Linux build runs in Docker, and Docker is not running.');
  }
  // Its tag hashes the Dockerfile, the Hermes pin and the Rust pin, so changing
  // any of them builds a new image instead of reusing a stale one.
  const hermesRevision = fs
    .readFileSync(path.join(packageDir, 'tools', 'build-hermes.sh'), 'utf8')
    .match(/^HERMES_REVISION=([0-9a-f]{40})$/m)?.[1];
  if (!hermesRevision) fail('package/tools/build-hermes.sh has no HERMES_REVISION line');
  const rustToolchain = fs
    .readFileSync(path.join(hostDir, 'rust-toolchain.toml'), 'utf8')
    .match(/^channel = "([^"]+)"$/m)?.[1];
  if (!rustToolchain) fail('rust-toolchain.toml has no channel line');
  const dockerfile = fs.readFileSync(path.join(packageDir, 'tools', 'linux', 'Dockerfile'), 'utf8');
  const tag = createHash('sha256')
    .update(`${dockerfile}\0${hermesRevision}\0${rustToolchain}`)
    .digest('hex')
    .slice(0, 12);
  const image = `${IMAGE}:${tag}`;
  // Listed by name: `docker image inspect` misses images in Docker
  // Desktop's containerd store.
  const images = spawnSync('docker', ['image', 'ls', '--quiet', image], { encoding: 'utf8' });
  if (!images.stdout?.trim()) {
    step(`Building the ${image} image (once)`);
    run('docker', [
      'build',
      '--build-arg',
      `HERMES_REVISION=${hermesRevision}`,
      '--build-arg',
      `RUST_TOOLCHAIN=${rustToolchain}`,
      '-t',
      image,
      path.join(packageDir, 'tools', 'linux'),
    ]);
  }
  return image;
}

// Runs build-inner.sh in the toolchain image, with <out>/<slug> to build into.
// Returns that folder.
function buildInDocker(options, { out, slug, profile, extra = [] }) {
  const { root } = options;
  const reactNativeRoot = fromEnv('RNGPU_REACT_NATIVE_ROOT') ?? appReactNative(root);
  if (!reactNativeRoot) fail(`${root} has no react-native installed; run npm install there first.`);
  const image = toolchainImage();

  // The checkout, the app's bundle and the output folder are mounted on their
  // own, so the app and --out can live anywhere. The Fabric core builds
  // into package/fabric/build-linux (ignored by git). Cargo's target and
  // registry stay in Docker volumes: on a macOS bind mount, file times
  // cargo sets lose their nanoseconds, and every build looked stale.
  // An app's own crate names its path dependencies relative to itself, so
  // its sources are mounted where they are on this machine.
  const crate = cargoTarget(options, ['webview-system'], extra);
  const sources = options.cargoManifest ? sourceDirs(options.cargoManifest) : [];
  step(`Linux ${ARCH} build in Docker (${image})`);
  run('docker', [
    'run',
    '--rm',
    '--platform',
    `linux/${ARCH}`,
    '-v',
    `${hostDir}:/rngpu`,
    '-v',
    `${path.join(root, 'dist-desktop')}:/bundle:ro`,
    '-v',
    `${out}:/out`,
    '-v',
    `${reactNativeRoot}:/rngpu-react-native:ro`,
    ...sources.flatMap((dir) => ['-v', `${dir}:${dir}:ro`]),
    '-w',
    options.cargoManifest ? crate.cwd : '/rngpu/package',
    '-v',
    'rngpu-linux-cargo:/root/.cargo/registry',
    '-v',
    'rngpu-linux-target:/target',
    '-e',
    `PROFILE=${profile}`,
    '-e',
    `ARCH=${ARCH}`,
    '-e',
    `BINARY=${crate.binary}`,
    '-e',
    `DEV_SHELL=${extra.includes('dev') ? '1' : ''}`,
    image,
    'bash',
    '/rngpu/package/tools/linux/build-inner.sh',
    slug,
    ...crate.args,
  ]);
  return path.join(out, slug);
}

/**
 * The shell of the development loop (tools/start.mjs), and its hermesc: built
 * like a package, so that they run on what a package runs on.
 */
export function devShell(options) {
  const out = path.join(options.root, 'dist-desktop', 'linux-dev');
  fs.mkdirSync(out, { recursive: true });
  const bin = path.join(buildInDocker(options, { out, slug: 'shell', profile: 'fast', extra: ['dev'] }), 'bin');
  return { shell: path.join(bin, 'shell'), hermesc: path.join(bin, 'hermesc') };
}

export function build(options) {
  // The container compiles the bytecode with its own hermesc (build-inner.sh).
  const { name, id, profile, out } = options;
  bundle(options, { hbc: false });

  // A folder per app, named like a Linux package: bin/<slug> and the
  // Resources/ the shell looks for next to its executable.
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
  const pkg = path.join(out, slug);
  for (const product of [pkg, path.join(out, `${slug}-linux-${ARCH}.tar.gz`), path.join(out, 'screenshot.png')]) {
    fs.rmSync(product, { recursive: true, force: true });
  }
  stageResources(options, path.join(pkg, 'Resources'), { hbc: false });
  stagePngIcon(options, path.join(pkg, 'Resources'));
  fs.writeFileSync(path.join(pkg, `${id}.desktop`), desktopEntry(options, slug));

  buildInDocker(options, { out, slug, profile });

  step('Done');
  console.log(`Binary: ${mb(path.join(pkg, 'bin', slug))}`);
  console.log(`Bundled libraries (lib/BUNDLED.txt): ${mb(path.join(pkg, 'lib'))}`);
  console.log(`App assets (bytecode, fonts, assets): ${mb(path.join(pkg, 'Resources'))}`);
  console.log(`Package: ${mb(pkg)}; tarball ${mb(path.join(out, `${slug}-linux-${ARCH}.tar.gz`))}`);
  console.log(`Check render: ${path.join(out, 'screenshot.png')}`);
}
