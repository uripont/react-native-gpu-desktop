// Fabric desktop bundle via Metro: the exact pipeline mobile uses.
//   host prelude (timers etc.) + Metro bundle (real react-native JS,
//   InitializeCore, ReactFabric renderer) -> hermesc -O -> app-fabric.hbc
//
// Usage: node package/js/bundle-metro.mjs [--root <app dir>]
//          [--entry <file>] [--out app-fabric] [--no-hbc]
//
// --root is the React Native app to bundle (default: the current directory).
// Its own Metro and Metro config bundle it (an Expo app's, through Expo's CLI),
// so it builds with its own react-native and Babel setup; the host's module
// overrides apply on top (metro.config.js), the prelude and hermesc stay the
// host's, and the output goes to <root>/dist-desktop.
// --entry defaults to the app's index.desktop file, or else to the entry its
// phone builds use. --no-hbc stops at the JS bundle, for a build that compiles
// it elsewhere (Linux, in Docker).
// The development bundle (tools/start.mjs) is made by dev-server.mjs, from
// the same pieces in bundle-common.mjs.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { appRequireOf, compileBytecode, copyFlatAssets, defaultEntry, metroConfigFile, preludeSource, requireOf } from './bundle-common.mjs';

const { values: args } = parseArgs({
  options: {
    root: { type: 'string', default: '.' },
    entry: { type: 'string' },
    out: { type: 'string', default: 'app-fabric' },
    'no-hbc': { type: 'boolean', default: false },
  },
});
const { out: outName } = args;
const hbc = !args['no-hbc'];
// The real path: Metro's file map holds resolved paths, so a root reached
// through a symlink (/tmp on macOS) would miss its own files.
const appRoot = fs.realpathSync(path.resolve(args.root));
const outDir = path.join(appRoot, 'dist-desktop');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, '.gitignore'), '*\n'); // build output, in the app's own folder

const appRequire = appRequireOf(appRoot);
const entry = args.entry ?? defaultEntry(appRoot, appRequire);

const bundlePath = path.join(outDir, `${outName}.metro.js`);
// Both lay out the require()d assets exactly where React Native will look for
// them. RN resolves a packager asset to
// `<dir of SourceCode.scriptURL>/<httpServerLocation>/<name><@Nx>.<type>`
// (AssetSourceResolver.scaledAssetURLNearBundle), and the shell reports
// the bundle's own directory as that scriptURL.
const expoRequire = requireOf(appRequire, 'expo');
// What the bundle needs of the shell, for the packager (uses.js).
const usesFile = path.join(outDir, `${outName}.uses.json`);
fs.rmSync(usesFile, { force: true });
process.env.RNGPU_USES_FILE = usesFile;
await (expoRequire ? bundleWithExpo() : bundleWithMetro());

// What an Expo app's iOS build runs. Its CLI adds to Metro what Expo apps
// count on: .env files, the paths of tsconfig.json, Expo Router's routes.
async function bundleWithExpo() {
  const options = {
    platform: 'ios',
    'entry-file': entry,
    dev: 'false',
    minify: 'true',
    'bundle-output': bundlePath,
    'assets-dest': outDir,
  };
  const flags = Object.entries(options).flatMap(([name, value]) => [`--${name}`, value]);
  const { status } = spawnSync(process.execPath, [expoRequire.resolve('expo/bin/cli'), 'export:embed', '--skip-server', ...flags], {
    stdio: 'inherit',
    cwd: appRoot,
    env: { ...process.env, EXPO_OVERRIDE_METRO_CONFIG: metroConfigFile, EXPO_NO_TELEMETRY: '1' },
  });
  // The CLI has said what is wrong.
  if (status !== 0) process.exit(status ?? 1);
}

async function bundleWithMetro() {
  process.chdir(appRoot);
  const Metro = appRequire('metro');
  const { assets = [] } = await Metro.runBuild(await Metro.loadConfig({ config: metroConfigFile, cwd: appRoot }), {
    // Absolute, since Metro resolves a relative entry against its server root.
    entry: path.resolve(appRoot, entry),
    out: bundlePath,
    platform: 'ios',
    dev: false,
    minify: true,
    sourceMap: false,
    assets: true,
  });
  for (const asset of assets) {
    // Assets can live outside the project root; Metro encodes the `../`
    // hops as `_` so nothing escapes the assets directory.
    const dir = asset.httpServerLocation.replace(/^\//, '').replace(/\.\.\//g, '_');
    asset.scales.forEach((scale, i) => {
      const suffix = scale === 1 ? '' : `@${scale}x`;
      const dest = path.join(outDir, dir, `${asset.name}${suffix}.${asset.type}`);
      fs.mkdirSync(path.dirname(dest), { recursive: true });
      fs.copyFileSync(asset.files[i], dest);
    });
  }
}

const prelude = preludeSource(appRoot, expoRequire);
const bundle = fs.readFileSync(bundlePath, 'utf8');
const jsPath = path.join(outDir, `${outName}.js`);
fs.writeFileSync(jsPath, `${prelude}\n${bundle}`);
fs.rmSync(bundlePath);

const hbcPath = path.join(outDir, `${outName}.hbc`);
if (hbc) compileBytecode(outDir, path.basename(jsPath), path.basename(hbcPath), { optimize: true });

copyFlatAssets(appRoot, outDir);

const mb = (p) => (fs.statSync(p).size / 1024 / 1024).toFixed(2);
const hbcNote = !hbc ? '' : ` -> ${hbcPath} (${mb(hbcPath)} MB)`;
console.log(`bundled ${entry} -> ${jsPath} (${mb(jsPath)} MB)${hbcNote}`);
