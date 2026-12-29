// Checks examples/libraries, an app of the libraries most apps use: opens
// each of its screens by link, uses it headless and compares what the
// screens reported. Exits non-zero unless every check passed.
//
//   node dev/libraries-check.mjs <binary> [bundle]
//
// The binary is the packaged app's (`npm run package -- --platform macos` in
// that folder), which has its bundle; a bare host needs the bundle too.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const [shell, ...bundle] = process.argv.slice(2).map((given) => path.resolve(given));
if (!shell) {
  console.error('usage: node dev/libraries-check.mjs <binary> [bundle]');
  process.exit(2);
}

const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'rngpu-libraries-'));
process.on('exit', () => fs.rmSync(scratch, { recursive: true, force: true }));

/** What the screen at `link` reports while the mouse does `steps`. */
function play(link, steps) {
  const run = spawnSync(
    shell,
    [
      ...bundle,
      ...['--screenshot', path.join(scratch, 'screen.png'), '--size', '900x700', '--scale', '1'],
      ...['--wait', '900', ...steps, '--wait', '700'],
      ...['--url', `rngpu-libraries://${link}`],
    ],
    { encoding: 'utf8', timeout: 60_000, env: { ...process.env, RNGPU_DATA_DIR: path.join(scratch, 'data') } },
  );
  const reported = [...`${run.stdout}${run.stderr}`.matchAll(/library: ([^"\n]*)/g)].map((match) => match[1]);
  return run.status === 0 ? reported : [...reported, `exit status ${run.status}`];
}

const checks = [
  ['a page opens from the contents', '', ['--click', '100,150'], ['contents', 'page 2']],
  ['a link opens a page over the contents', 'page/2', ['--click', '60,16'], ['page 2', 'contents']],
  ['a tab is opened by its button', 'graphics', ['--click', '680,685'], ['image 1x1', 'loaded 1000']],
  ['a slider snaps to its steps', 'controls', ['--click', '402,40'], ['slid to 0.5']],
  ['a picker opens and picks', 'controls', ['--click', '280,120', '--wait', '400', '--click', '250,249'], ['picked large']],
  ['a pager turns its page', 'controls', ['--drag', '550,280,250,280'], ['paged to 1']],
  ['a pan moves its view on the UI thread', 'motion', ['--drag', '210,120,400,120'], ['animated true', 'dragged']],
  ['a view leaves with its animation', 'motion', ['--click', '330,200'], ['animated true', 'left true']],
  ['a row of a long list is starred', 'lists', ['--click', '100,75'], ['loaded 1000', 'starred 1']],
  [
    'what is stored is read back',
    'storage',
    [],
    [
      'async-storage hello',
      'mmkv 42',
      'secure-store secret',
      'sqlite 3',
      'file-system written false',
      'clipboard boolean',
      'netinfo boolean',
    ],
  ],
];

let failed = 0;
for (const [name, link, steps, expected] of checks) {
  const seen = play(link, steps);
  const ok = seen.join('\n') === expected.join('\n');
  if (!ok) failed += 1;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${ok ? '' : `: got ${JSON.stringify(seen)}, not ${JSON.stringify(expected)}`}`);
}
console.log(`libraries check: ${failed ? `${failed} FAILED` : 'ALL PASS'} (${checks.length})`);
process.exit(failed ? 1 : 0);
