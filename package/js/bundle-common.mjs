// What the production bundle (bundle-metro.mjs) and the development loop
// (dev-server.mjs, tools/start.mjs) share: finding the app and its Metro
// config, the host's prelude, and hermesc. Kept in one place so the two
// bundles cannot drift apart.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { fromEnv, references } from '../tools/paths.mjs';

export const here = path.dirname(fileURLToPath(import.meta.url));

// The host's Metro config: the app's own, with the desktop overrides on top.
// It reads the app from the working directory, so chdir to the app first.
export const metroConfigFile = path.join(here, 'metro.config.js');

/** `require` as the app sees it, from its own node_modules. */
export const appRequireOf = (appRoot) => createRequire(path.join(appRoot, 'package.json'));

/** `require` as that package of the app sees it, or null without the package. */
export function requireOf(appRequire, name) {
  try {
    return createRequire(appRequire.resolve(`${name}/package.json`));
  } catch {
    return null;
  }
}

// package.json's main is how an Expo app names its entry, which may be a
// package's (expo-router/entry); React Native's own is index.js.
export function defaultEntry(appRoot, appRequire) {
  const file = (name) =>
    ['', '.js', '.jsx', '.ts', '.tsx'].map((ext) => name + ext).find((f) => fs.statSync(path.join(appRoot, f), { throwIfNoEntry: false })?.isFile());
  const { main } = appRequire('./package.json');
  const own = file('index.desktop') ?? (main && file(main));
  if (own) return own;
  try {
    if (main) return path.relative(appRoot, appRequire.resolve(main));
  } catch {
    // Not a package either.
  }
  return file('index') ?? 'index.js';
}

// The configuration of an Expo app (app.json or app.config.js), without its
// private parts, for expo-constants. An iOS build puts it in the app too.
function expoConfigSource(appRoot, expoRequire) {
  if (!expoRequire) return '';
  const { exp } = expoRequire('expo/config').getConfig(appRoot, { isPublicConfig: true, skipSDKVersionRequirement: true });
  return `\nglobalThis.__rngpuExpoConfig = ${JSON.stringify(exp)};`;
}

// Host prelude runs before InitializeCore: primitives the C++ host
// contracts to provide in bridgeless mode (timers, rAF) plus the small
// globals RN expects an embedder to install. It comes before every bundle.
export function preludeSource(appRoot, expoRequire) {
  return ['prelude.js', 'intl.js'].map((file) => fs.readFileSync(path.join(here, file), 'utf8')).join('\n') + expoConfigSource(appRoot, expoRequire);
}

// RNGPU_HERMESC names another hermesc, such as the Windows build's
// (package/tools/build-app.mjs sets it there); its bytecode version must match
// the Hermes the shell links.
export function hermescPath() {
  return fromEnv('RNGPU_HERMESC') ?? path.join(references, 'hermes-build/bin/hermesc');
}

// Compiles `jsName` into `hbcName`, both in `dir` and named relative to it:
// hermesc records the source file name in the bytecode, and an absolute path
// would make the bytecode differ between checkouts at different locations.
// -Wno-undefined-variable: the globals hermesc would warn about (timers,
// nativeFabricUIManager, DOMRect and the like) are installed by the host
// and the prelude at run time, and each warning prints its whole minified
// line, which buries the rest of the build log. The same goes for the eval()
// in Expo's development helpers.
// `optimize` is a release build's, as React Native's own: the positions of the
// code go to <hbcName>.map rather than into the app (a quarter of its bytecode).
// A stack in the log then has addresses, which the map turns into positions in
// `jsName`. Throws when hermesc fails (it has printed why).
export function compileBytecode(dir, jsName, hbcName, { optimize }) {
  execFileSync(
    hermescPath(),
    [...(optimize ? ['-O', '-output-source-map'] : []), '-emit-binary', '-Wno-undefined-variable', '-Wno-direct-eval', '-out', hbcName, jsName],
    { stdio: 'inherit', cwd: dir },
  );
}

// Flat copies for the hand-written relative URIs the demo apps use
// ({uri: 'assets/icon.png'} and friends), which the shell resolves
// against the bundle's directory without going through the asset
// registry at all. Copied only when the app has them.
export function copyFlatAssets(appRoot, outDir) {
  for (const name of ['icon.png']) {
    const src = path.join(appRoot, 'assets', name);
    const dest = path.join(outDir, 'assets', name);
    if (!fs.existsSync(src)) continue;
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.copyFileSync(src, dest);
  }
}
