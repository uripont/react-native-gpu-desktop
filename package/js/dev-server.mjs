// The development side of the loop (tools/start.mjs). The app's own Metro
// serves its development bundle and the hot updates after it; this file
// fetches the bundle and turns it into the bytecode the shell runs. The bundle
// is what bundle-metro.mjs makes, with the development flags, no optimizer,
// and the call that starts Fast Refresh.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { appRequireOf, compileBytecode, copyFlatAssets, here, metroConfigFile, preludeSource, requireOf } from './bundle-common.mjs';

// localhost is the name React Native's own tools use for the dev server on a
// desktop; the shell and the bundle both reach the server under it.
const HOST = 'localhost';

export const serverUrl = (port) => `http://${HOST}:${port}`;

/** A bundle that did not build: its message is what to show. */
export class BuildError extends Error {}

/**
 * The app's own Metro, serving the app on `port`. Returns how to stop it, and
 * the query options its bundle is asked for with.
 */
export async function startMetro({ appRoot, port }) {
  // metro.config.js reads the app from the working directory.
  process.chdir(appRoot);
  const Metro = appRequireOf(appRoot)('metro');
  const config = await Metro.loadConfig({ config: metroConfigFile, cwd: appRoot });
  config.server.port = port;
  const { httpServer } = await Metro.runServer(config, { host: HOST, watch: true });
  // The app keeps a hot-update connection open, which close() would wait for.
  const stop = () => {
    httpServer.closeAllConnections();
    httpServer.close();
  };
  return { stop, bundleOptions: {} };
}

/**
 * An Expo app's own dev server (`expo start`), with the host's Metro config.
 * It serves the app's main module, so the entry is not chosen here.
 */
export async function startExpo({ appRoot, port, expoRequire }) {
  // Without a terminal on its input, Expo does not prompt. CI would turn off
  // Metro's watching, which the loop depends on, so it is not set.
  const env = { ...process.env, EXPO_OVERRIDE_METRO_CONFIG: metroConfigFile, EXPO_NO_TELEMETRY: '1' };
  delete env.CI;
  const child = spawn(process.execPath, [expoRequire.resolve('expo/bin/cli'), 'start', '--port', String(port)], {
    cwd: appRoot,
    stdio: ['ignore', 'inherit', 'inherit'],
    env,
  });
  const exited = new Promise((resolve) => child.once('exit', resolve));
  const stop = () => {
    if (child.exitCode === null) child.kill('SIGTERM');
    return exited;
  };
  // Expo takes a while to start; the bundle is asked for once it answers.
  const deadline = Date.now() + 120_000;
  while (!(await fetch(`${serverUrl(port)}/status`).then(() => true, () => false))) {
    if (child.exitCode !== null) throw new BuildError('expo start exited before it was ready');
    if (Date.now() > deadline) throw new BuildError(`expo start did not answer on port ${port} within 120 s`);
    await new Promise((done) => setTimeout(done, 500));
  }
  return { stop, bundleOptions: await expoBundleOptions(port) };
}

/** The URL of `entry`'s development bundle on the dev server. */
function bundleUrl(port, entry, options) {
  const name = entry.replace(/\.(js|jsx|ts|tsx)$/, '');
  const query = new URLSearchParams({ platform: 'ios', dev: 'true', minify: 'false', inlineSourceMap: 'false', ...options });
  return `${serverUrl(port)}/${name}.bundle?${query}`;
}

// What Expo's server has to be asked for besides: where Expo Router's routes
// are, whether the React Compiler runs. It says so in the manifest it gives a
// phone. Bytecode is left out: the shell's own compiler makes it.
async function expoBundleOptions(port) {
  const response = await fetch(serverUrl(port), {
    headers: { 'expo-platform': 'ios', accept: 'application/expo+json,application/json' },
  });
  if (!response.ok) throw new BuildError(`expo start has no manifest: ${await response.text()}`);
  const { launchAsset } = await response.json();
  const params = [...new URL(launchAsset.url).searchParams];
  return Object.fromEntries(params.filter(([key]) => key.startsWith('transform.') && key !== 'transform.bytecode'));
}

// This package reaches into React Native where nothing else will do. React
// Native's Babel preset has every such file warn when it loads, which the app's
// developer can do nothing about.
function withoutOwnWarnings(code) {
  const own = JSON.stringify(here).slice(1, -1);
  return code
    .split('\n')
    .map((line) => (line.includes('Deep imports from the') && line.includes(`Source: ${own}`) ? '' : line))
    .join('\n');
}

// Dev-only host answers, run before the bundle (production bundles do not have
// them). React Native asks the native side whether a component is registered.
// The shell has no list to answer from, so none is reported: the dev-only
// DebuggingOverlay then leaves itself out, instead of failing on load.
// React Native's development console also sends every line to the native
// logging hook, which would print each one twice: the prelude's console already
// prints it, so the hook does nothing.
const devHostSupport = `
globalThis.__nativeComponentRegistry__hasComponent = function () { return false; };
globalThis.nativeLoggingHook = function () {};
// An error reaches the terminal with its message and stack: JSON would show only its own fields.
(function () {
  ['error', 'warn'].forEach(function (name) {
    var print = console[name];
    console[name] = function () {
      var args = Array.prototype.map.call(arguments, function (arg) {
        return arg instanceof Error ? arg.stack || String(arg) : arg;
      });
      return print.apply(console, args);
    };
  });
})();`;

// React Native starts Fast Refresh once the bundle has run, with the address
// of the dev server (the same call as its own launch). It is the last line of
// the bundle, so the app's modules are defined by then.
function startFastRefresh(entry, port) {
  return `globalThis.__rngpuCallModule('HMRClient', 'setup', 'ios', ${JSON.stringify(entry)}, ${JSON.stringify(HOST)}, ${port}, true, 'http');`;
}

/**
 * Builds the development bundle of `entry` from the dev server: the host's
 * prelude, Metro's bundle and the Fast Refresh start, compiled without the
 * optimizer into <appRoot>/dist-desktop/dev.hbc. Returns that path and the
 * URL the bundle came from (the shell's SourceCode.scriptURL). Throws a
 * BuildError with Metro's or hermesc's message when it does not build.
 */
export async function buildDevBundle({ appRoot, port, entry, bundleOptions }) {
  const url = bundleUrl(port, entry, bundleOptions);
  let response;
  try {
    response = await fetch(url);
  } catch (error) {
    throw new BuildError(`cannot reach the dev server at ${serverUrl(port)}: ${error.cause?.message ?? error.message}`);
  }
  const text = await response.text();
  if (!response.ok) throw new BuildError(text);
  const code = withoutOwnWarnings(text);

  const outDir = path.join(appRoot, 'dist-desktop');
  fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(path.join(outDir, '.gitignore'), '*\n'); // build output, in the app's own folder
  const prelude = preludeSource(appRoot, requireOf(appRequireOf(appRoot), 'expo'));
  fs.writeFileSync(path.join(outDir, 'dev.js'), `${prelude}\n${devHostSupport}\n${code}\n${startFastRefresh(entry, port)}\n`);
  try {
    compileBytecode(outDir, 'dev.js', 'dev.hbc', { optimize: false });
  } catch {
    // hermesc has printed the error, with the file and line.
    throw new BuildError('the bundle does not compile (hermesc printed the error above)');
  }
  copyFlatAssets(appRoot, outDir);
  return { hbc: path.join(outDir, 'dev.hbc'), url };
}
