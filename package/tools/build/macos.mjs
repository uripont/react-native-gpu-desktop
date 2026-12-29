// The macOS build: the Fabric core with CMake, the shell (or an embedder's
// binary) with cargo, and the .app, ad-hoc signed.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { appBuildDir, fabricBuildDir, fromEnv, hostDir, installed, packageDir, references } from '../paths.mjs';
import { appReactNative, bundle, cargoTarget, fail, mb, run, stageResources, step } from './common.mjs';

// Builds must not depend on where the checkout lives. rustc and clang record
// source paths in the binary (panic locations, __FILE__, include_str! and
// OUT_DIR strings), so every location a build reads from is rewritten to a
// fixed name: the host checkout, the app, the cargo home and the target dir.
// Both the spelling given and its realpath are mapped (/tmp is a symlink on
// macOS). Longer prefixes come last, since the last matching map wins.
function pathMaps(locations) {
  const maps = new Map();
  for (const [dir, token] of locations) {
    if (!dir) continue;
    for (const spelling of new Set([path.resolve(dir), fs.existsSync(dir) ? fs.realpathSync(dir) : null])) {
      if (spelling) maps.set(spelling, token);
    }
  }
  return [...maps].sort((a, b) => a[0].length - b[0].length);
}
function buildEnvWithPathMaps(locations, env = process.env) {
  const maps = pathMaps(locations);
  const rust = maps.map(([from, to]) => `--remap-path-prefix=${from}=${to}`);
  const clang = maps.map(([from, to]) => `-ffile-prefix-map=${from}=${to}`);
  const existing = env.CARGO_ENCODED_RUSTFLAGS !== undefined
    ? env.CARGO_ENCODED_RUSTFLAGS.split('\x1f').filter(Boolean)
    : (env.RUSTFLAGS ?? '').split(/\s+/).filter(Boolean);
  const join = (a, b) => [a, ...b].filter(Boolean).join(' ');
  return {
    clang,
    env: {
      ...env,
      CARGO_ENCODED_RUSTFLAGS: [...existing, ...rust].join('\x1f'),
      CFLAGS: join(env.CFLAGS, clang),
      CXXFLAGS: join(env.CXXFLAGS, clang),
    },
  };
}

// The app's icon (build-app.mjs picks the file): an .icns is copied, a .png
// is made into one. Returns whether there is one.
function stageIcon(source, resources) {
  if (!source) return false;
  const icns = path.join(resources, 'AppIcon.icns');
  if (source.endsWith('.icns')) {
    fs.copyFileSync(source, icns);
    return true;
  }

  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'rngpu-app-icon-'));
  const iconset = path.join(temp, 'AppIcon.iconset');
  fs.mkdirSync(iconset);
  try {
    for (const size of [16, 32, 128, 256, 512]) {
      for (const scale of [1, 2]) {
        const pixels = String(size * scale);
        const file = path.join(iconset, `icon_${size}x${size}${scale === 2 ? '@2x' : ''}.png`);
        execFileSync('sips', ['-z', pixels, pixels, source, '--out', file]);
      }
    }
    execFileSync('iconutil', ['-c', 'icns', iconset, '-o', icns]);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
  return true;
}

function reactNativeVersion(dir) {
  try {
    return JSON.parse(fs.readFileSync(path.join(dir, 'package.json'), 'utf8')).version;
  } catch {
    return undefined;
  }
}

// The react-native the Fabric build was last configured with, when it is the
// same version as `wanted`: apps on one version then share one build of the
// core instead of recompiling it whenever the packaged app changes.
function sameVersionAsCached(fabricBuild, wanted) {
  if (!wanted) return wanted;
  let cache;
  try {
    cache = fs.readFileSync(path.join(fabricBuild, 'CMakeCache.txt'), 'utf8');
  } catch {
    return wanted;
  }
  const cached = /^REACT_NATIVE_ROOT:PATH=(.*)$/m.exec(cache)?.[1];
  return cached && reactNativeVersion(cached) === reactNativeVersion(wanted) ? cached : wanted;
}

// Where cargo builds: CARGO_TARGET_DIR, else what the embedder's workspace
// says, else package/target (an installed package's is under the app, where
// a reinstall leaves it alone).
function cargoTargetDir(root, cargoManifest) {
  const cwd = cargoManifest ? path.dirname(cargoManifest) : packageDir;
  if (process.env.CARGO_TARGET_DIR) return path.resolve(cwd, process.env.CARGO_TARGET_DIR);
  if (!cargoManifest) return installed ? path.join(appBuildDir(root), 'target') : path.join(packageDir, 'target');
  const metadata = execFileSync(
    'cargo',
    ['metadata', '--format-version', '1', '--no-deps', '--manifest-path', cargoManifest],
    { cwd, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 },
  );
  return JSON.parse(metadata).target_directory;
}

// Hermes and glog, which every app on this machine shares. Their first build
// takes minutes. A copy the environment names is the caller's to build.
export function ensureReferences() {
  const built = [
    ['build-hermes.sh', 'RNGPU_HERMES_BUILD', ['hermes-build/bin/hermesc', 'hermes-build/lib/libhermesvmlean_a.a']],
    ['build-glog.sh', 'RNGPU_GLOG_STATIC', ['glog-build/libglog.a']],
  ];
  for (const [script, named, outputs] of built) {
    if (fromEnv(named) || outputs.every((output) => fs.existsSync(path.join(references, output)))) continue;
    step(`${script} (once per machine, into ${references})`);
    run('bash', [path.join(packageDir, 'tools', script)]);
  }
}

// The Fabric core (package/fabric), configured and brought up to date.
// Returns its build directory, cargo's target directory, and the environment
// cargo should build in.
export function buildFabric({ root, cargoManifest }) {
  if (process.platform !== 'darwin') fail('macOS apps are built on macOS.');
  ensureReferences();
  // The Fabric core (package/fabric) is a CMake build the shell links,
  // brought up to date on every build like cargo does the shell.
  const fabricBuild = fabricBuildDir(root);
  const reactNativeRoot = fromEnv('RNGPU_REACT_NATIVE_ROOT') ?? sameVersionAsCached(fabricBuild, appReactNative(root));
  if (!reactNativeRoot) fail(`${root} has no react-native installed; run npm install there first.`);
  // Locations passed on every configure, so a moved package or a changed
  // override reaches an existing cache.
  const cargoHome = process.env.CARGO_HOME ?? path.join(os.homedir(), '.cargo');
  const targetDir = cargoTargetDir(root, cargoManifest);
  // Only locations the compilers read are mapped, so the flags, and with
  // them cargo's and CMake's caches, stay the same when the packaged app
  // changes. The stock shell compiles nothing from the app; an embedder's
  // crate lives in it. React Native's sources reach only the Fabric core.
  const shared = [
    [hostDir, '/rngpu-host'],
    [references, '/rngpu-references'],
    [fabricBuild, '/rngpu-fabric-build'],
    [targetDir, '/rngpu-target'],
    [cargoHome, '/cargo'],
    [fromEnv('RNGPU_HERMES_SRC'), '/rngpu-hermes-src'],
    [fromEnv('RNGPU_HERMES_BUILD'), '/rngpu-hermes-build'],
    ...(cargoManifest ? [[root, '/rngpu-app']] : []),
  ];
  const { env: mappedEnv } = buildEnvWithPathMaps(shared);
  const clangMaps = pathMaps([...shared, [reactNativeRoot, '/rngpu-react-native']])
    .map(([from, to]) => `-ffile-prefix-map=${from}=${to}`);
  // The caller's CFLAGS/CXXFLAGS are kept: a -D flag replaces what CMake
  // would otherwise read from them.
  const withCaller = (flags) => [...clangMaps, ...(flags ? [flags] : [])].join(' ');
  const hermesSrc = fromEnv('RNGPU_HERMES_SRC') ?? path.join(references, 'hermes');
  const fabricConfig = [
    `-DCMAKE_CXX_FLAGS=${withCaller(process.env.CXXFLAGS)}`,
    `-DCMAKE_C_FLAGS=${withCaller(process.env.CFLAGS)}`,
    `-DHERMES_SRC=${hermesSrc}`,
    `-DREACT_NATIVE_ROOT=${reactNativeRoot}`,
  ];
  if (installed) {
    fs.mkdirSync(appBuildDir(root), { recursive: true });
    fs.writeFileSync(path.join(appBuildDir(root), '.gitignore'), '*\n');
  }
  step('Configuring the Fabric core (CMake)');
  run('cmake', ['-S', path.join(packageDir, 'fabric'), '-B', fabricBuild, '-G', 'Ninja', ...fabricConfig]);
  step('Fabric core');
  run('cmake', ['--build', fabricBuild]);
  return { fabricBuild, targetDir, mappedEnv };
}

// The icon formats --icon takes here: an .icns as it is, or a .png made into one.
export const ICON_FORMATS = ['.icns', '.png'];

export function check({ icon }) {
  if (icon && !ICON_FORMATS.includes(path.extname(icon))) fail('--icon on macOS takes a .icns or a .png.');
}

// The shell, or the app's own binary, over the app's React Native, with the
// `extra` cargo features. Returns the binary.
function buildShell(options, profile, extra = []) {
  const { fabricBuild, targetDir, mappedEnv } = buildFabric(options);
  const crate = cargoTarget(options, [], extra);
  step(`${crate.binary} (${[profile, ...extra].join(', ')})`);
  run('cargo', ['build', '--profile', profile, ...crate.args], {
    cwd: crate.cwd,
    env: {
      ...mappedEnv,
      CARGO_TARGET_DIR: targetDir,
      // Where build.rs finds the Fabric core.
      RNGPU_FABRIC_BUILD: fabricBuild,
      RNGPU_REFERENCES_DIR: references,
    },
  });
  return path.join(targetDir, profile === 'dev' ? 'debug' : profile, crate.binary);
}

/** The shell of the development loop (tools/start.mjs). */
export function devShell(options) {
  if (process.platform !== 'darwin') fail('macOS apps are built on macOS.');
  return { shell: buildShell(options, 'fast', ['dev']) };
}

export function build(options) {
  if (process.platform !== 'darwin') fail('macOS apps are built on macOS.');
  const { name, id, version, schemes, profile, out, icon } = options;
  ensureReferences(); // the bundle needs hermesc
  bundle(options);
  const built = buildShell(options, profile);

  const app = path.join(out, `${name}.app`);
  step(`Packaging ${path.basename(app)}`);
  fs.rmSync(app, { recursive: true, force: true });
  const binary = path.join(app, 'Contents', 'MacOS', name);
  fs.mkdirSync(path.dirname(binary), { recursive: true });
  fs.copyFileSync(built, binary, fs.constants.COPYFILE_FICLONE);
  const resources = path.join(app, 'Contents', 'Resources');
  stageResources(options, resources, { hbc: true });
  const hasIcon = stageIcon(icon, resources);
  const xml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const urlTypes = `  <key>CFBundleURLTypes</key>
  <array><dict>
    <key>CFBundleURLName</key><string>${xml(id)}</string>
    <key>CFBundleURLSchemes</key><array>${schemes.map((s) => `<string>${xml(s)}</string>`).join('')}</array>
  </dict></array>`;
  fs.writeFileSync(
    path.join(app, 'Contents', 'Info.plist'),
    `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>${xml(name)}</string>
  <key>CFBundleDisplayName</key><string>${xml(name)}</string>
  <key>CFBundleIdentifier</key><string>${xml(id)}</string>
  <key>CFBundleExecutable</key><string>${xml(name)}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
${hasIcon ? '  <key>CFBundleIconFile</key><string>AppIcon</string>' : ''}
  <key>CFBundleShortVersionString</key><string>${xml(version)}</string>
  <key>CFBundleVersion</key><string>${xml(version)}</string>
  <key>NSHighResolutionCapable</key><true/>
${schemes.length > 0 ? urlTypes : ''}
</dict>
</plist>
`,
  );

  // Everything (folly, glog, fmt, double-conversion, Hermes, Fabric) is
  // statically linked: the binary must have no non-system dylib deps.
  const homebrew = execFileSync('otool', ['-L', binary], { encoding: 'utf8' })
    .split('\n')
    .filter((line) => line.includes('/opt/homebrew') || line.includes('/usr/local/'));
  if (homebrew.length > 0) fail(`ERROR: the binary links Homebrew dylibs:\n${homebrew.join('\n')}`);
  run('codesign', ['--force', '--sign', '-', app]);

  step('Done');
  console.log(`Framework binary: ${mb(binary)}`);
  console.log(`App assets (bytecode, fonts, assets): ${mb(path.join(app, 'Contents', 'Resources'))}`);
  console.log(`Total bundle: ${mb(app)}`);
  console.log(`Run: open "${app}"`);
}
