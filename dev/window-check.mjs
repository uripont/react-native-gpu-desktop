// Checks a packaged app in a real window, with the system's own mouse and
// keyboard: what it draws on the screen, clicks, text, the clipboard, the
// wheel, resizing, a link from a second copy, the file dialog (Windows) and
// closing. Exits non-zero unless every check passed.
//
//   node dev/window-check.mjs <the sample's packaged binary> [bundle]
//
// The bundle is dev/window-page.js, built here unless it is given. It takes
// over the mouse, so it is for a machine nobody is using. On macOS it leaves
// the clipboard and links alone; the screen must be unlocked, and the terminal
// needs the Accessibility and Screen Recording permissions. Linux needs
// xdotool and ImageMagick, and Xvfb and openbox where there is no display.
// Under sway (WAYLAND_DISPLAY and SWAYSOCK set) it needs wtype and grim
// instead, and RNGPU_CHECK_XWAYLAND=1 runs the app there through Xwayland,
// where the two checks that type fail: the keys wtype sends reach the app as
// Escape.
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const [shell, given] = process.argv.slice(2).map((file) => path.resolve(file));
if (!shell) {
  console.error('usage: node dev/window-check.mjs <packaged binary> [bundle]');
  process.exit(2);
}

/** Bundles the page in the sample app, which has what it imports. */
function bundlePage() {
  const app = path.join(root, 'examples/sample-app');
  const entry = path.join(app, 'window-page.js');
  fs.copyFileSync(path.join(root, 'dev/window-page.js'), entry);
  try {
    const bundler = path.join(root, 'package/js/bundle-metro.mjs');
    execFileSync(process.execPath, [bundler, '--entry', 'window-page.js', '--out', 'window'], {
      cwd: app,
      stdio: ['ignore', 'ignore', 'inherit'],
    });
  } finally {
    fs.rmSync(entry);
  }
  return path.join(app, 'dist-desktop/window.hbc');
}

const mac = process.platform === 'darwin';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'rngpu-window-'));
const env = { ...process.env, RNGPU_DATA_DIR: path.join(scratch, 'data') };
const helpers = [];
const sway = process.platform === 'linux' && env.SWAYSOCK && env.WAYLAND_DISPLAY;
// The app's own: without a Wayland display it is an X11 client.
const appEnv = sway && env.RNGPU_CHECK_XWAYLAND ? { ...env, WAYLAND_DISPLAY: '' } : env;

/** Runs steps in order, and answers what the last one did. */
const run = (steps) => (...list) =>
  list.map((step) => step.split(' ')).map(([verb, ...args]) => steps[verb](...args)).at(-1);

/**
 * A virtual pointer, for a sway with no input device: without one its seat has
 * no pointer, and what `swaymsg seat - cursor` does reaches no app. It also
 * turns the wheel, for which that command sends no axis event. It lasts until
 * it is destroyed.
 */
function holdPointer() {
  const socket = net.connect(path.resolve(env.XDG_RUNTIME_DIR, env.WAYLAND_DISPLAY));
  const uint = (value) => Buffer.from(new Uint32Array([value]).buffer);
  const send = (object, opcode, ...args) => {
    const size = 8 + args.reduce((sum, arg) => sum + arg.length, 0);
    socket.write(Buffer.concat([uint(object), uint((size << 16) | opcode), ...args]));
  };
  const manager = 'zwlr_virtual_pointer_manager_v1';
  let received = Buffer.alloc(0);
  socket.on('data', (chunk) => {
    received = Buffer.concat([received, chunk]);
    while (received.length >= 8 && received.length >= received.readUInt32LE(4) >>> 16) {
      const message = received.subarray(0, received.readUInt32LE(4) >>> 16);
      received = received.subarray(message.length);
      // wl_registry.global: a name, then the interface as a counted string.
      if (message.readUInt32LE(0) !== 2) continue;
      if (message.toString('utf8', 16, 15 + message.readUInt32LE(12)) !== manager) continue;
      // Bind it as object 3, and have it create a pointer on any seat.
      send(2, 0, message.subarray(8, -4), uint(1), uint(3));
      send(3, 0, uint(0), uint(4));
    }
  });
  send(1, 1, uint(2)); // wl_display.get_registry, as object 2
  return {
    /** One notch down. */
    wheel() {
      send(4, 5, uint(0)); // axis_source: a wheel
      send(4, 7, uint(0), uint(0), uint(15 * 256), uint(1)); // axis_discrete: vertical, 15.0, one notch
      send(4, 4); // frame
    },
    destroy: () => socket.destroy(),
  };
}

// Each driver takes the steps window-check.ps1 lists.
const drivers = {
  win32: async (pid) => (...steps) =>
    execFileSync(
      'powershell.exe',
      ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(root, 'dev/window-check.ps1'), String(pid), ...steps],
      { encoding: 'utf8' },
    ).trim(),
  darwin: async (pid) => {
    const driver = path.join(scratch, 'driver');
    execFileSync('xcrun', ['swiftc', '-o', driver, path.join(root, 'dev/window-check.swift')], { stdio: 'inherit' });
    return (...steps) => execFileSync(driver, [String(pid), ...steps], { encoding: 'utf8' }).trim();
  },
  linux: async (pid) => {
    const x = (...args) => execFileSync('xdotool', args, { encoding: 'utf8', env, timeout: 30_000 }).trim();
    const window = x('search', '--sync', '--onlyvisible', '--pid', String(pid)).split('\n').at(-1);
    const steps = {
      move: (left, top) => x('mousemove', '--window', window, left, top),
      click: () => x('click', '1'),
      wheel: () => x('click', '5'),
      type: (...words) => x('type', '--delay', '30', words.join(' ')),
      ctrl: (key) => x('key', `ctrl+${key}`),
      end: () => x('key', 'End'),
      resize: (width, height) => x('windowsize', window, width, height),
      color: (left, top) => {
        const pixel = execFileSync('import', ['-window', window, '-crop', `1x1+${left}+${top}`, '-depth', '8', 'rgb:-'], { env });
        return [...pixel].join(',');
      },
      close: () => x('windowquit', window),
    };
    return run(steps);
  },
  sway: async (pid) => {
    const msg = (...args) => execFileSync('swaymsg', args, { encoding: 'utf8', env, timeout: 30_000 });
    const wtype = (...args) => execFileSync('wtype', args, { env, timeout: 30_000 });
    const find = (node = JSON.parse(msg('-r', '-t', 'get_tree'))) =>
      node.pid === pid ? node : [...node.nodes, ...node.floating_nodes].map((child) => find(child)).find(Boolean);
    for (const end = Date.now() + 30_000; !find(); await sleep(100)) {
      if (Date.now() > end) throw new Error('sway has no window of the app');
    }
    const window = (command) => msg(`[pid=${pid}] ${command}`);
    const cursor = (...args) => msg('seat', '-', 'cursor', ...args.map(String));
    /** A point of the window's client area, on the screen. */
    const spot = (left, top) => {
      const { x, y } = find().rect;
      return [x + Number(left), y + Number(top)];
    };
    // Without a border, the window's place in the tree is its client area.
    window('floating enable, border none, move position 0 0');
    const steps = {
      move: (left, top) => cursor('set', ...spot(left, top)),
      click: () => {
        cursor('press', 'button1');
        cursor('release', 'button1');
      },
      wheel: () => pointer.wheel(),
      type: (...words) => wtype('-d', '30', words.join(' ')),
      ctrl: (key) => wtype('-M', 'ctrl', '-k', key, '-m', 'ctrl'),
      end: () => wtype('-k', 'End'),
      resize: (width, height) => window(`resize set ${width} ${height}, move position 0 0`),
      color: (left, top) => {
        const area = `${spot(left, top).join(',')} 1x1`;
        // A PPM file, whose last three bytes are the pixel.
        return [...execFileSync('grim', ['-g', area, '-t', 'ppm', '-'], { env }).subarray(-3)].join(',');
      },
      close: () => window('kill'),
    };
    const act = run(steps);
    // Keys go to the focused window, which another may have become.
    return (...list) => {
      window('focus');
      return act(...list);
    };
  },
};

let pointer;
if (sway) {
  env.WINIT_X11_SCALE_FACTOR = appEnv.WINIT_X11_SCALE_FACTOR = '1';
  pointer = holdPointer();
  // A keyboard that stays, so the app has bound it before anything is typed.
  helpers.push(spawn('wtype', ['-s', '3600000'], { stdio: 'ignore', env }));
  await sleep(500);
} else if (process.platform === 'linux') {
  env.WINIT_X11_SCALE_FACTOR = '1';
  delete env.WAYLAND_DISPLAY;
  if (!env.DISPLAY) {
    env.DISPLAY = ':97';
    helpers.push(spawn('Xvfb', [env.DISPLAY, '-screen', '0', '1280x900x24'], { stdio: 'ignore' }));
    await sleep(1500);
    helpers.push(spawn('openbox', [], { stdio: 'ignore', env }));
    await sleep(1000);
  }
}

// The page in a folder of its own, as in a package: the shell reads what the
// app is, and the scheme of its links, from beside the bundle.
const bundle = path.join(scratch, 'window.hbc');
fs.copyFileSync(given ?? bundlePage(), bundle);
const about = { name: 'Window check', id: 'dev.rngpu.window-check', version: '1.0.0', schemes: ['rngpu-window-check'] };
fs.writeFileSync(path.join(scratch, 'app.json'), JSON.stringify(about));

const app = spawn(shell, [bundle], { env: appEnv, stdio: ['ignore', 'pipe', 'pipe'] });
const exited = new Promise((resolve) => app.once('exit', (code, signal) => resolve(code ?? signal)));
let output = '';
for (const stream of [app.stdout, app.stderr]) stream.on('data', (chunk) => (output += chunk));
const reported = () => [...output.matchAll(/window: ([^"\n]*?)\r?$/gm)].map((match) => match[1]);

/** Waits for the page to report `what`, after the first `from` reports. */
async function report(what, from = 0, ms = 10_000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
    if (reported().slice(from).some((line) => (what instanceof RegExp ? what.test(line) : what === line))) return;
    if (app.exitCode !== null) break;
  }
  throw new Error(`no "${what}" in ${JSON.stringify(reported().slice(from))}`);
}
const equal = (got, wanted) => {
  if (got !== wanted) throw new Error(`got ${got}, not ${wanted}`);
};
/** The page's red at a point. macOS answers it from the display's colours. */
const red = (got) => {
  const near = got.split(',').every((channel, i) => Math.abs(channel - [255, 99, 71][i]) <= (mac ? 3 : 0));
  if (!near) throw new Error(`got ${got}, not 255,99,71`);
};

let act;
const checks = [
  [
    'a window opens and the app runs in it',
    async () => {
      await report(/^size /, 0, 60_000);
      act = await drivers[sway ? 'sway' : process.platform](app.pid);
      await sleep(1000);
    },
  ],
  ['what it draws is on the screen', async () => red(act('color 200 25'))],
  [
    'the mouse hovers and clicks',
    async () => {
      act('move 300 300', 'move 40 25', 'click');
      await report('hovered');
      await report('pressed');
    },
  ],
  [
    'the keyboard types into a field',
    async () => {
      act('move 40 75', 'click', 'type Hello');
      await report('text Hello');
    },
  ],
  mac && [
    'a double click selects a word, which typing replaces',
    async () => {
      await sleep(700);
      act('move 20 75', 'click', 'click', 'type Bye');
      await report('text Bye');
    },
  ],
  !mac && [
    'a double click selects a word, which goes through the clipboard',
    async () => {
      await sleep(700);
      act('move 20 75', 'click', 'click', 'ctrl c', 'end', 'ctrl v');
      await report('text HelloHello');
    },
  ],
  [
    'the wheel scrolls',
    async () => {
      act('move 200 300', 'wheel', 'wheel');
      await report('scrolled');
    },
  ],
  [
    'the app follows the size of its window',
    async () => {
      act('resize 700 480');
      await report('size 700x480');
      await sleep(500);
      red(act('color 690 25'));
    },
  ],
  !mac && [
    'a second copy hands its link over and ends',
    async () => {
      const second = spawnSync(shell, [bundle, '--url', 'rngpu-window-check://second'], { env: appEnv, timeout: 30_000 });
      equal(second.status, 0);
      await report('link rngpu-window-check://second');
    },
  ],
  [
    'closing the window ends the app',
    async () => {
      act('close');
      equal(await Promise.race([exited, sleep(10_000).then(() => 'nothing')]), 0);
    },
  ],
].filter(Boolean);
if (process.platform === 'win32') {
  checks.splice(-1, 0, [
    'the file dialog answers the file that is typed',
    async () => {
      const file = path.join(scratch, 'picked.txt');
      fs.writeFileSync(file, 'hello');
      act('move 40 125', 'click');
      await sleep(3000);
      act(`type ${file}`, 'enter');
      await report('picked picked.txt');
    },
  ]);
}

let failed = 0;
for (const [name, check] of checks) {
  try {
    await check();
    console.log(`ok   ${name}`);
  } catch (error) {
    failed += 1;
    console.log(`FAIL ${name}: ${error.message}`);
    if (!act) break;
  }
}
if (failed) console.log(`--- the app's output\n${output}`);
app.kill();
await Promise.race([exited, sleep(3000)]);
for (const helper of helpers.reverse()) helper.kill();
pointer?.destroy();
fs.rmSync(scratch, { recursive: true, force: true });
if (process.platform === 'win32') {
  // The app registers its scheme for this user at each start.
  spawnSync('reg', ['delete', 'HKCU\\Software\\Classes\\rngpu-window-check', '/f'], { stdio: 'ignore' });
}
console.log(`window check: ${failed ? `${failed} FAILED` : 'ALL PASS'} (${checks.length})`);
process.exit(failed ? 1 : 0);
