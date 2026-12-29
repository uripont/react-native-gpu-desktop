#!/usr/bin/env node
// The development loop: runs an app in the desktop shell with the app's own
// Metro dev server behind it. Edit a component and the open window updates
// (Fast Refresh) with its state kept. A reload (Cmd+R, Ctrl+R elsewhere, or
// DevSettings.reload) builds the bundle again and opens the window again.
//
//   rngpu-start [--root <app dir>] [--entry <file>] [--port 8081]
//               [--cargo-manifest <Cargo.toml> --cargo-bin <binary>]
//               [-- <shell arguments, such as --screenshot out.png>]
//
// The shell is built with the `dev` feature in the fast profile; a release
// build has none of it. The bundle is compiled by hermesc without the
// optimizer, into <root>/dist-desktop/dev.hbc. Closing the window, or Ctrl+C,
// stops everything. An app that does not build is reported, and the start waits
// for a change to the app (or Enter) before it tries again.
// An Expo app without --entry runs under `expo start`; otherwise the app's
// own Metro serves the entry.
//
// Node rather than shell, so the same tool runs on Windows.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { appRequireOf, defaultEntry, hermescPath, requireOf } from '../js/bundle-common.mjs';
import { BuildError, buildDevBundle, startExpo, startMetro } from '../js/dev-server.mjs';
import { fontsDir } from './build/common.mjs';

// What the shell exits with when the app asks to reload
// (package/shell/src/dev.rs): start again, with a new bundle.
const RELOAD_STATUS = 75;

const usage = `usage: rngpu-start [--root <app dir>] [--entry <file>] [--port 8081]
         [--cargo-manifest <Cargo.toml> --cargo-bin <binary>]
         [-- <shell arguments>]`;

const fail = (message) => {
  console.error(`${message}\n${usage}`);
  process.exit(2);
};

// Everything after `--` is for the shell; the rest is this tool's own.
const argv = process.argv.slice(2);
const dash = argv.indexOf('--');
const own = dash < 0 ? argv : argv.slice(0, dash);
const shellArgs = dash < 0 ? [] : argv.slice(dash + 1);

let values;
try {
  ({ values } = parseArgs({
    args: own,
    allowPositionals: false,
    options: {
      root: { type: 'string', default: '.' },
      entry: { type: 'string' },
      port: { type: 'string', default: '8081' },
      'cargo-manifest': { type: 'string' },
      'cargo-bin': { type: 'string' },
      help: { type: 'boolean', short: 'h', default: false },
    },
  }));
} catch (error) {
  fail(error.message);
}
if (values.help) {
  console.log(usage);
  process.exit(0);
}
const port = Number(values.port);
if (!Number.isInteger(port) || port < 1 || port > 65535) fail(`--port "${values.port}" is not a port number.`);
if (Boolean(values['cargo-manifest']) !== Boolean(values['cargo-bin'])) fail('--cargo-manifest and --cargo-bin go together.');

// The real path, as bundle-metro.mjs has it: Metro's file map holds resolved paths.
const appRoot = fs.realpathSync(path.resolve(values.root));
if (!fs.existsSync(path.join(appRoot, 'package.json'))) fail(`${appRoot} has no package.json; --root is the React Native app's folder.`);
const cargoManifest = values['cargo-manifest'] && path.resolve(values['cargo-manifest']);
const appRequire = appRequireOf(appRoot);
// An Expo app runs under its own CLI, unless an entry is named: `expo start`
// serves the app's main module and cannot take another entry.
const expoRequire = values.entry ? null : requireOf(appRequire, 'expo');
// The same entry bundle-metro.mjs builds (for an Expo app, its main module's file).
const entry = values.entry ?? defaultEntry(appRoot, appRequire);

const platform = { darwin: 'macos', linux: 'linux', win32: 'windows' }[process.platform];
const target = await import(`./build/${platform}.mjs`);

const log = (message) => console.log(`==> ${message}`);

let child = null;
let stopping = false;
let server = null;

async function stop(status = 0) {
  if (stopping) return;
  stopping = true;
  child?.kill('SIGTERM');
  server?.stop();
  process.exit(status);
}
process.on('SIGINT', () => stop());
process.on('SIGTERM', () => stop());

// The shell, built first: it can take a while, and the dev server is quick
// to start after it.
const { shell, hermesc } = target.devShell({ root: appRoot, cargoManifest, cargoBin: values['cargo-bin'] });
// The compiler that matches the shell's Hermes, for the bundle and the updates.
process.env.RNGPU_HERMESC = hermesc ?? hermescPath();

server = expoRequire
  ? await startExpo({ appRoot, port, expoRequire })
  : await startMetro({ appRoot, port });
log(`dev server for ${entry} on http://localhost:${port}`);

// A bundle that does not build is reported, and the start waits for a change to
// the app, or Enter, before it tries again.
async function developmentBundle() {
  for (;;) {
    try {
      return await buildDevBundle({ appRoot, port, entry, bundleOptions: server.bundleOptions });
    } catch (error) {
      console.error(error instanceof BuildError ? error.message : error.stack);
      log('the app does not build: change it, or press Enter, to try again');
      await nextChangeOrEnter(appRoot);
    }
  }
}

// Changes under these folders are not the app's own sources.
const ignored = /(^|[\\/])(node_modules|dist-desktop|\.rngpu|\.git)([\\/]|$)/;

function nextChangeOrEnter(root) {
  return new Promise((resolve) => {
    const finish = () => {
      watcher.close();
      process.stdin.off('data', finish);
      process.stdin.pause();
      resolve();
    };
    const watcher = fs.watch(root, { recursive: true }, (_event, file) => {
      if (!ignored.test(String(file ?? ''))) finish();
    });
    process.stdin.on('data', finish);
    process.stdin.resume();
  });
}

// The window runs until it closes (status 0) or asks to reload.
function runShell(binary, args, env) {
  return new Promise((resolve) => {
    child = spawn(binary, args, { stdio: 'inherit', env });
    child.once('error', (error) => {
      console.error(`${binary}: ${error.message}`);
      resolve(1);
    });
    child.once('exit', (code, signal) => {
      child = null;
      if (signal) console.error(`${binary} ended by ${signal}`);
      resolve(code ?? 1);
    });
  });
}

let status;
for (;;) {
  const { hbc, url } = await developmentBundle();
  log('starting the window');
  const env = {
    ...process.env,
    // The bundle's own URL: the shell reports it as SourceCode.scriptURL, so the
    // app's assets and its hot updates come from the dev server.
    RNGPU_DEV_SERVER: url,
  };
  // The fonts a package of the app would carry: this shell has no Resources.
  const fonts = process.env.RNGPU_FONTS ?? fontsDir(appRoot);
  if (fonts) env.RNGPU_FONTS = fonts;
  status = await runShell(shell, [hbc, ...shellArgs], env);
  if (stopping || status !== RELOAD_STATUS) break;
  log('reloading');
}
log(status === 0 ? 'the window closed' : `the window ended with status ${status}`);
await stop(status);
