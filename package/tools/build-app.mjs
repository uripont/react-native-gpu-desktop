#!/usr/bin/env node
// The packaging tool: turns a React Native app into a desktop app. This file
// is its command line; build/ holds a module per platform. In a checkout of
// this repository, run it as `node package/tools/build-app.mjs`.
//
//   rngpu-build-app [--platform macos|linux|windows] [--root <app dir>]
//     [--name <display name>] [--id <bundle id>] [--out <dir>]
//     [--entry <file>] [--version <x.y.z>] [--profile release|fast] [--clean]
//     [--icon <.png|.icns>] [--resources <dir>]...
//     [--scheme <url scheme>]...
//     [--cargo-manifest <Cargo.toml> --cargo-bin <binary>]
//   rngpu-build-app --platform macos [--root <app dir>] --fabric-only
//
// --fabric-only builds just the Fabric core (package/fabric/build), which
// `cargo test` links; setup.sh and CI run it before the Rust tests.
// --cargo-manifest/--cargo-bin package the app's own binary, which links the
// shell library and registers native modules or a scene provider
// (docs/embedding.md), instead of the stock shell. RNGPU_CARGO_FEATURES then
// names that crate's features (none by default).
// --platform defaults to the system it runs on, --root to the current
// directory and --out to <root>/dist/desktop. --name and --id default to what app.json
// says (for Expo: name, ios.bundleIdentifier, android.package), so in an app
// the command needs no flags. The first build on a Mac also builds Hermes and
// glog, once per machine. --icon defaults to assets/icon.icns
// (macOS), else assets/icon.png, else the icon app.json's expo.icon names.
// --scheme names the URL schemes whose links open the app, as `myapp` for
// myapp://settings (Linking.getInitialURL and its url event). It defaults to
// app.json's (expo.)scheme. macOS knows them once the app is installed or was
// opened, Windows once the app was opened, and Linux from <id>.desktop.
// --version defaults to app.json's (expo.)version, else package.json's.
// Each --resources folder is copied, under its own name, into the package's
// Resources.
// Optional locations (defaults in paths.mjs):
//   RNGPU_FABRIC_BUILD       the Fabric core's CMake build directory
//   RNGPU_REFERENCES_DIR     Hermes and glog (build-hermes.sh, build-glog.sh)
//   RNGPU_REACT_NATIVE_ROOT  the react-native package the Fabric core
//                            compiles (default: the app's own, so its C++
//                            matches the app's JavaScript)
//
// The entry is index.desktop.js when the app has one, or else the one its
// phone builds use. The window shows the component registered as "rngpu", or
// else the first one registered. The app is bundled by
// package/js/bundle-metro.mjs (Metro, then hermesc) into <root>/dist-desktop, and
// packaged with the shell, the app's fonts (Inter on Linux when it ships none;
// macOS and Windows then use the system's own) and its assets. The shell does not
// depend on the app, so a second app, or a rebuild, reuses cargo's cache.
// --clean removes dist-desktop first (stale assets); cargo and CMake rebuild
// the shell and the Fabric core when their sources change, so they need no
// clean.
//
//   macos    <out>/<name>.app, ad-hoc signed
//   linux    <out>/<slug>/ and <out>/<slug>-linux-<arch>.tar.gz, built in
//            Docker (package/tools/linux/): bin/, Resources/, <id>.desktop
//            and lib/, the shared libraries the binary needs beyond glibc,
//            libstdc++, zlib and
//            the graphics stack (listed in lib/BUNDLED.txt), so it runs on
//            any distribution with glibc 2.39 or later. Plus
//            <out>/screenshot.png, the package rendered headless through
//            lavapipe as the build's check
//   windows  <out>/<name>/ and <out>/<name>-windows-x64.zip, built on
//            Windows for x64: <name>.exe with Resources/ beside it. The
//            exe links the C runtime, the C++ libraries (from vcpkg) and
//            Hermes statically and needs only DLLs Windows ships. Plus
//            <out>/screenshot.png, the package rendered headless (WARP
//            without a GPU) as the build's check
//
// Node rather than shell, so the same tool runs on Windows.
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { appConfig, defaultIcon, defaultIdentity, fail, hostPlatform } from './build/common.mjs';

const usage = `usage: rngpu-build-app [--platform macos|linux|windows] [--name <display name>] [--id <bundle id>]
         [--out <dir>] [--root <app dir>] [--entry <file>] [--version <x.y.z>]
         [--profile release|fast] [--clean] [--icon <.png|.icns>] [--resources <dir>]...
         [--scheme <url scheme>]... [--cargo-manifest <Cargo.toml> --cargo-bin <binary>]
       rngpu-build-app --platform macos [--root <app dir>] --fabric-only`;

const usageError = (message) => fail(`${message}\n${usage}`);

function parse() {
  try {
    return parseArgs({
      options: {
        platform: { type: 'string', default: hostPlatform },
        root: { type: 'string', default: '.' },
        entry: { type: 'string' },
        name: { type: 'string' },
        id: { type: 'string' },
        out: { type: 'string' },
        version: { type: 'string' },
        profile: { type: 'string', default: 'release' },
        clean: { type: 'boolean', default: false },
        icon: { type: 'string' },
        resources: { type: 'string', multiple: true, default: [] },
        scheme: { type: 'string', multiple: true },
        'cargo-manifest': { type: 'string' },
        'cargo-bin': { type: 'string' },
        'fabric-only': { type: 'boolean', default: false },
        help: { type: 'boolean', short: 'h', default: false },
      },
    }).values;
  } catch (error) {
    return usageError(error.message);
  }
}

const args = parse();
if (args.help) {
  console.log(usage);
  process.exit(0);
}

const resolved = (file) => file && path.resolve(file);
const { platform, entry, version, profile, clean } = args;
const options = {
  platform,
  root: path.resolve(args.root),
  entry,
  version,
  profile,
  clean,
  out: path.resolve(args.out ?? path.join(args.root, 'dist', 'desktop')),
  icon: resolved(args.icon),
  schemes: args.scheme,
  resourceDirs: args.resources.map(resolved),
  cargoManifest: resolved(args['cargo-manifest']),
  cargoBin: args['cargo-bin'],
};
if (!['macos', 'linux', 'windows'].includes(platform)) usageError('--platform is macos, linux or windows.');
if (!fs.existsSync(path.join(options.root, 'package.json'))) {
  usageError(`${options.root} has no package.json; --root is the React Native app's folder.`);
}
// Each platform is its own module, and only the chosen one is loaded.
const target = await import(`./build/${platform}.mjs`);
if (args['fabric-only']) {
  if (!target.buildFabric) fail('--fabric-only is implemented for macOS only.');
  target.buildFabric(options);
  process.exit(0);
}
const identity = defaultIdentity(options.root);
const name = options.name = args.name ?? identity.name;
const id = options.id = args.id ?? identity.id;
if (!name) usageError('The app has no name in app.json or package.json; pass --name.');
// It names the folder of the app's data.
if (!/^[A-Za-z0-9][A-Za-z0-9.-]*$/.test(id)) fail(`--id "${id}" needs the form com.example.app: letters, digits, dots and hyphens.`);
// The name becomes a folder inside --out that is replaced on every build.
if (!/[A-Za-z0-9]/.test(name) || /[\\/]/.test(name)) {
  fail(`--name "${name}" needs at least one ASCII letter or digit and no path separators.`);
}
if (!['release', 'fast', 'dev'].includes(profile)) usageError(`unknown profile "${profile}".`);
target.check(options);
if (Boolean(options.cargoManifest) !== Boolean(options.cargoBin)) usageError('--cargo-manifest and --cargo-bin go together.');
options.version ??= appConfig(options.root).version
  ?? JSON.parse(fs.readFileSync(path.join(options.root, 'package.json'), 'utf8')).version
  ?? '0.1.0';
options.schemes ??= [appConfig(options.root).scheme ?? []].flat();
for (const scheme of options.schemes) {
  // One letter would be a Windows drive.
  if (!/^[a-z][a-z0-9+.-]+$/.test(scheme)) fail(`--scheme "${scheme}" needs the form myapp: lower-case letters, digits, +, . and -.`);
}
options.icon ??= defaultIcon(options.root, target.ICON_FORMATS);
for (const file of [options.icon, options.cargoManifest, ...options.resourceDirs]) {
  if (file && !fs.existsSync(file)) fail(`${file} does not exist.`);
}
fs.mkdirSync(options.out, { recursive: true });

target.build(options);
