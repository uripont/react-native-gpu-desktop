// Checks the development loop (tools/start.mjs, the shell's dev feature)
// headless, on examples/sample-app. The check writes its own entry and component
// into a folder of its own inside the sample (removed afterwards), starts the
// loop with the shell in headless mode, and then:
//   - the app renders, and an image from the dev server loads;
//   - an edit to the component reaches the running app without a relaunch,
//     and the component's state (a tick count) carries on;
//   - a syntax error is reported in the terminal, and the app keeps running;
//   - the fixed component is applied;
//   - a reload from the app starts the window again, with a new bundle;
//   - Ctrl+C (SIGINT) stops everything. On Windows, where a script cannot send
//     Ctrl+C, ending the loop ends the window with it.
// Exits non-zero unless every step passed.
//
//   node dev/dev-loop-check.mjs [--port 8091]
//
// The app asks this check, through a local control endpoint, whether to reload:
// the reload is asked once, so the relaunched app stays.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { parseArgs } from 'node:util';

const root = path.resolve(import.meta.dirname, '..');
const app = path.join(root, 'examples/sample-app');
const { values } = parseArgs({ options: { port: { type: 'string', default: '8091' } } });
const port = Number(values.port);
const controlPort = port + 10000;

const dir = fs.mkdtempSync(path.join(app, '.dev-loop-check-'));
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'dev-loop-check-'));
const appFile = path.join(dir, 'App.js');
const entryFile = path.join(dir, 'entry.desktop.js');

let reloadNow = false;
const control = http.createServer((request, response) => {
  if (request.url !== '/control') return response.writeHead(404).end();
  response.end(reloadNow ? 'reload' : 'stay');
  reloadNow = false;
});

// localhost, as the dev server is reached.
control.listen(controlPort, 'localhost');

// The component. The check edits LABEL (the text the window shows) and, once,
// breaks the file's syntax. The tick count is the state that must survive.
function appSource(label, { broken = false } = {}) {
  return `import React, { useEffect, useState } from 'react';
import { DevSettings, Image, Text, View } from 'react-native';
import icon from '../assets/icon.png';

const CONTROL = 'http://localhost:${controlPort}';
const LABEL = ${broken ? '' : `'${label}'`};

export default function App() {
  const [ticks, setTicks] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setTicks(n => n + 1), 100);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => {
    const poll = setInterval(() => {
      fetch(CONTROL + '/control')
        .then(response => response.text())
        .then(answer => { if (answer === 'reload') DevSettings.reload(); })
        .catch(() => {});
    }, 250);
    return () => clearInterval(poll);
  }, []);
  if (ticks % 10 === 0) console.log('label=' + LABEL + ' ticks=' + ticks);
  return (
    <View>
      <Text>{LABEL}</Text>
      <Text>ticks {ticks}</Text>
      <Image source={icon} style={{ width: 16, height: 16 }} onLoad={() => console.log('image loaded')} />
    </View>
  );
}
`;
}

fs.writeFileSync(entryFile, `import { AppRegistry } from 'react-native';
import App from './App';

AppRegistry.registerComponent('rngpu', () => App);
`);
fs.writeFileSync(appFile, appSource('first'));

// What the terminal has printed, line by line.
const lines = [];
let partial = '';
const collect = (chunk) => {
  partial += chunk.toString();
  const parts = partial.split('\n');
  partial = parts.pop();
  for (const line of parts) {
    lines.push(line);
    process.stdout.write(`| ${line}\n`);
  }
};

const shotPath = path.join(scratch, 'headless.png');
const start = spawn(
  process.execPath,
  [
    path.join(root, 'package/tools/start.mjs'),
    '--root', app,
    '--entry', path.relative(app, entryFile),
    '--port', String(port),
    '--', '--screenshot', shotPath, '--size', '400x300', '--wait', '3600000',
  ],
  { stdio: ['ignore', 'pipe', 'pipe'] },
);
start.stdout.on('data', collect);
start.stderr.on('data', collect);
const exited = new Promise((resolve) => start.once('exit', (code, signal) => resolve({ code, signal })));
// The window writes to the loop's output, which closes once both have gone.
const closed = new Promise((resolve) => start.once('close', () => resolve(true)));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

async function waitFor(description, predicate, timeoutMs = 20 * 60_000) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const found = predicate();
    if (found) return found;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${description}`);
    await sleep(100);
  }
}

// The last line that shows the label, and its tick count, after line `from`.
// Lines carry the console's tag first, such as "[log] ".
function tickLine(label, from = 0) {
  for (let i = lines.length - 1; i >= from; i--) {
    const match = lines[i].match(new RegExp(`label=${label} ticks=(\\d+)$`));
    if (match) return { index: i, ticks: Number(match[1]) };
  }
  return null;
}
const launches = () => lines.filter((line) => line.endsWith('==> starting the window')).length;
const lastTicks = () => {
  for (let i = lines.length - 1; i >= 0; i--) {
    const match = lines[i].match(/label=\S+ ticks=(\d+)$/);
    if (match) return Number(match[1]);
  }
  return -1;
};
// The message of the syntax error, as the terminal shows it.
const errorLineFrom = (from) => lines.slice(from).find((line) => /SyntaxError|Unexpected/.test(line));

const failures = [];
async function step(name, body) {
  try {
    await body();
    console.log(`ok   ${name}`);
  } catch (error) {
    failures.push(name);
    console.log(`FAIL ${name}\n     ${error.message}`);
    throw error;
  }
}

async function run() {
  await step('the window starts and renders the app', async () => {
    await waitFor('the first render', () => tickLine('first'));
    if (lines.some((line) => line.includes('no app fonts found'))) throw new Error("it has the system's fonts, not the app's");
  });

  await step('an image from the dev server loads', async () => {
    await waitFor('the image', () => lines.some((line) => line.endsWith('image loaded')));
  });

  await step('an edit reaches the window without a relaunch, and the state carries on', async () => {
    const before = lastTicks();
    fs.writeFileSync(appFile, appSource('second'));
    const shown = await waitFor('the edited text', () => tickLine('second'));
    if (shown.ticks <= before) throw new Error(`state reset: ticks ${before} before the edit, ${shown.ticks} after`);
    if (launches() !== 1) throw new Error(`the window was started ${launches()} times`);
  });

  await step('a syntax error is reported, and the window keeps running', async () => {
    const at = lines.length;
    const before = lastTicks();
    fs.writeFileSync(appFile, appSource('second', { broken: true }));
    await waitFor('the error in the terminal', () => errorLineFrom(at));
    await waitFor('the window to go on running', () => lastTicks() > before + 5);
  });

  await step('a fix is applied', async () => {
    fs.writeFileSync(appFile, appSource('third'));
    await waitFor('the fixed text', () => tickLine('third'));
    if (launches() !== 1) throw new Error(`the window was started ${launches()} times`);
  });

  await step('a reload from the app starts the window again with a new bundle', async () => {
    const before = lastTicks();
    const at = lines.length;
    reloadNow = true;
    await waitFor('the second start', () => launches() === 2);
    const shown = await waitFor('the app after the reload', () => tickLine('third', at));
    if (shown.ticks >= before) throw new Error(`no new process: ticks ${before} before, ${shown.ticks} after`);
  });

  const windows = process.platform === 'win32';
  await step(windows ? 'ending the loop ends the window' : 'Ctrl+C stops everything', async () => {
    // On Windows this ends the loop at once, whatever the signal's name.
    start.kill('SIGINT');
    if (windows) {
      if (!(await Promise.race([closed, sleep(15_000)]))) throw new Error('the window was still running after 15 s');
      return;
    }
    const result = await Promise.race([exited, sleep(15_000).then(() => null)]);
    if (!result) throw new Error('the loop did not stop within 15 s');
    if (result.code !== 0) throw new Error(`exit status ${result.code ?? result.signal}`);
  });
}

let status = 0;
try {
  await run();
  const noise = lines.filter((line) => /reconnect|cannot connect|retry/i.test(line)).length;
  if (noise > 0) {
    console.log(`note ${noise} reconnect message(s) in the terminal`);
  }
  console.log(`dev loop check: ALL PASS (${lines.length} lines of output)`);
} catch (error) {
  console.error(`dev loop check: FAILED at "${failures.at(-1) ?? 'start'}": ${error.message}`);
  status = 1;
} finally {
  if (start.exitCode === null && start.signalCode === null) start.kill('SIGKILL');
  control.close();
  fs.rmSync(dir, { recursive: true, force: true });
  fs.rmSync(scratch, { recursive: true, force: true });
}
process.exit(status);
