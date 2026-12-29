// What the three platform builds share: running commands, bundling the
// app and laying out its Resources folder.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { packageDir } from '../paths.mjs';

export const step = (message) => console.log(`==> ${message}`);

export function fail(message) {
  console.error(message);
  process.exit(1);
}

export function run(command, commandArgs, options = {}) {
  const result = spawnSync(command, commandArgs, { stdio: 'inherit', ...options });
  if (result.error) fail(`${command}: ${result.error.message}`);
  if (result.status !== 0) fail(`${command} ${commandArgs.join(' ')} failed (exit ${result.status})`);
}

// Files are cloned where the file system can (APFS), so packaging costs no
// disk until something changes.
export function copyDir(from, to) {
  fs.cpSync(from, to, { recursive: true, mode: fs.constants.COPYFILE_FICLONE });
}

function dirSize(p) {
  const stat = fs.statSync(p);
  if (!stat.isDirectory()) return stat.size;
  return fs.readdirSync(p).reduce((sum, child) => sum + dirSize(path.join(p, child)), 0);
}
export const mb = (p) => `${(dirSize(p) / 1024 / 1024).toFixed(1)} MB`;

// Linux can be packaged on a Mac. Choose fonts for the target.
export function fontsDir(root, platform = hostPlatform) {
  for (const dir of [path.join(root, 'assets', 'fonts'), path.join(root, 'public', 'fonts')]) {
    if (fs.existsSync(dir) && fs.readdirSync(dir).some((f) => /\.(ttf|otf|ttc)$/i.test(f))) {
      return dir;
    }
  }
  return platform === 'linux' ? path.join(packageDir, 'assets', 'fonts') : null;
}

// What the shell reads next to its executable, in ../Resources on every
// OS: the bytecode (the Linux build writes its own, see build-inner.sh),
// app.json with what the shell knows the app by (AppInfo in assets.rs), the
// fonts, the assets bundle-metro.mjs laid out and any --resources folders.
export function stageResources({ root, platform, name, id, version, schemes, resourceDirs }, resources, { hbc }) {
  fs.mkdirSync(resources, { recursive: true });
  fs.writeFileSync(path.join(resources, 'app.json'), `${JSON.stringify({ name, id, version, schemes, window: desktopConfig(root).window })}\n`);
  if (hbc) {
    fs.copyFileSync(
      path.join(root, 'dist-desktop', 'app-fabric.hbc'),
      path.join(resources, 'app-fabric.hbc'),
      fs.constants.COPYFILE_FICLONE,
    );
  }
  const fonts = fontsDir(root, platform);
  if (fonts) copyDir(fonts, path.join(resources, 'fonts'));
  const assets = path.join(root, 'dist-desktop', 'assets');
  if (fs.existsSync(assets) && fs.readdirSync(assets).length > 0) {
    copyDir(assets, path.join(resources, 'assets'));
  }
  for (const dir of resourceDirs) copyDir(dir, path.join(resources, path.basename(dir)));
}

// The app's icon when --icon names none, in the formats the platform takes:
// assets/icon.icns, assets/icon.png, else the icon app.json's expo.icon names.
export function defaultIcon(root, formats) {
  const candidates = [
    path.join(root, 'assets', 'icon.icns'),
    path.join(root, 'assets', 'icon.png'),
    expoIcon(root),
  ];
  return candidates.find((file) => file && formats.includes(path.extname(file)) && fs.existsSync(file));
}

function expoIcon(root) {
  const { icon } = appConfig(root);
  return typeof icon === 'string' ? path.resolve(root, icon) : undefined;
}

// What the app's app.json says about it: Expo's under `expo`.
export function appConfig(root) {
  try {
    const config = JSON.parse(fs.readFileSync(path.join(root, 'app.json'), 'utf8'));
    return config.expo ?? config;
  } catch {
    return {};
  }
}

// The system this runs on, as --platform names it.
export const hostPlatform = { darwin: 'macos', linux: 'linux', win32: 'windows' }[process.platform];

// The name and identifier the app already has: Expo's name and the ids of its
// phone builds, or the CLI template's displayName. Without an id, one is made
// from the name. No path separators and a letter or digit: the name is a folder.
export function defaultIdentity(root) {
  const config = appConfig(root);
  const packageName = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).name;
  const name = (config.displayName ?? config.name ?? packageName ?? '').replace(/[\\/]/g, '-');
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '');
  const id = [config.ios?.bundleIdentifier, config.android?.package?.replaceAll('_', '-')].find(Boolean) ?? `com.example.${slug || 'app'}`;
  return { name, id };
}

// Linux and Windows show the window's icon from Resources/icon.png (see
// window_icon in the shell's assets.rs).
export function stagePngIcon({ icon }, resources) {
  if (icon) fs.copyFileSync(icon, path.join(resources, 'icon.png'));
}

// Metro and hermesc (package/js/bundle-metro.mjs), into <root>/dist-desktop.
export function bundle({ root, entry, clean }, { env = {}, hbc = true } = {}) {
  if (clean) fs.rmSync(path.join(root, 'dist-desktop'), { recursive: true, force: true });
  step(`Bundling ${path.relative(process.cwd(), path.join(root, entry ?? '')) || 'the app'} (Metro${hbc ? ', hermesc' : ''})`);
  const script = path.join(packageDir, 'js', 'bundle-metro.mjs');
  run(process.execPath, [script, '--root', root, ...(entry ? ['--entry', entry] : []), ...(hbc ? [] : ['--no-hbc'])], {
    env: { ...process.env, ...env },
  });
}

// The folder of a package as the app resolves it, undefined when the app has
// none installed.
function appPackage(root, name) {
  try {
    return path.dirname(createRequire(path.join(root, 'package.json')).resolve(`${name}/package.json`));
  } catch {
    return undefined;
  }
}

// The react-native package whose C++ the Fabric core compiles.
export const appReactNative = (root) => appPackage(root, 'react-native');

// The parts of the stock shell an app may do without, and what each is for.
// Most are found in the app's code (js/uses.js).
const optional = {
  networking: 'fetch, WebSocket and remote images',
  svg: 'SVG images',
  intl: 'Intl and its locale data',
  collation: "each language's sorting order",
  secrets: "the system's credential store",
  sqlite: 'SQLite',
  'webview-system': 'web views',
};

// "desktop" in the app's package.json: its window's size, and the parts of the
// shell to have or not whatever its code looks like.
export function desktopConfig(root) {
  const { desktop: { window, features = {}, ...rest } = {} } = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const bad = (message) => fail(`"desktop" in ${path.join(root, 'package.json')}: ${message}`);
  if (Object.keys(rest).length > 0) bad(`unknown ${Object.keys(rest).join(', ')}; it has "window" and "features".`);
  if (window && ![window.width, window.height].every((side) => side > 0)) bad('"window" needs a "width" and a "height".');
  for (const [name, on] of Object.entries(features)) {
    if (!Object.hasOwn(optional, name)) bad(`no feature "${name}"; there are ${Object.keys(optional).join(', ')}.`);
    if (typeof on !== 'boolean') bad(`"${name}" is true or false.`);
  }
  return { window, features };
}

// What bundle-metro.mjs found. All of it when it could not tell.
function usedFeatures(root) {
  try {
    return JSON.parse(fs.readFileSync(path.join(root, 'dist-desktop', 'app-fabric.uses.json'), 'utf8'));
  } catch {
    return Object.fromEntries(Object.keys(optional).map((name) => [name, true]));
  }
}

// The cargo features of the stock shell for this app, of those the platform
// has (`absent` are the others). The development shell runs whatever the app
// becomes, so it has all but SQLite, which takes long to compile.
function shellFeatures(root, absent, development) {
  const uses = development
    ? { ...Object.fromEntries(Object.keys(optional).map((name) => [name, true])), sqlite: Boolean(appPackage(root, 'expo-sqlite')) }
    : { ...usedFeatures(root), ...desktopConfig(root).features };
  const names = Object.keys(optional).filter((name) => !absent.includes(name));
  const left = names.filter((name) => !uses[name] && !(name === 'collation' && uses.intl));
  if (left.length > 0 && !development) {
    console.log(`Left out of the app, whose code does not use it: ${left.map((name) => `${optional[name]} (${name})`).join('; ')}.`);
    console.log('If it does, set "desktop": { "features": { "<name>": true } } in package.json.');
  }
  return names.filter((name) => uses[name]).join(',');
}

// The binary to package: the app's own (--cargo-manifest, --cargo-bin), built
// from its workspace, with its profiles, lockfile, features and
// .cargo/config.toml, or the stock shell, with what the app needs of what the
// platform has (not the `absent` features). `extra` features come on top of either (`dev`).
export function cargoTarget({ root, cargoManifest, cargoBin }, absent = [], extra = []) {
  const base = process.env.RNGPU_CARGO_FEATURES ?? (cargoManifest ? '' : shellFeatures(root, absent, extra.includes('dev')));
  const features = [base, ...extra].filter(Boolean).join(',');
  return {
    cwd: cargoManifest ? path.dirname(cargoManifest) : packageDir,
    binary: cargoBin ?? 'shell',
    args: [
      ...(cargoManifest ? ['--manifest-path', cargoManifest, '--bin', cargoBin] : ['-p', 'rngpu-shell', '--no-default-features']),
      ...(features ? ['--features', features] : []),
    ],
  };
}
