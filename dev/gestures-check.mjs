// Checks react-native-gesture-handler and Reanimated in an app that has them
// installed, at whatever version it has: bundles dev/gestures-page.js there,
// uses the mouse on it headless and compares what the gestures reported.
// Exits non-zero unless every check passed.
//
//   node dev/gestures-check.mjs <app folder> <its packaged binary>
//
// `dev/try-template.sh expo-router <dir>` makes such an app and runs this.
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const [app, shell] = process.argv.slice(2).map((given) => path.resolve(given));
if (!app || !shell) {
  console.error('usage: node dev/gestures-check.mjs <app folder> <its packaged binary>');
  process.exit(2);
}

const entry = path.join(app, 'gestures-page.js');
fs.copyFileSync(path.join(import.meta.dirname, 'gestures-page.js'), entry);
try {
  execFileSync(
    process.execPath,
    ['node_modules/react-native-gpu-desktop/package/js/bundle-metro.mjs', '--entry', 'gestures-page.js', '--out', 'gestures'],
    { cwd: app, stdio: ['ignore', 'ignore', 'inherit'] },
  );
} finally {
  fs.rmSync(entry);
}

/** What the page logs while the mouse does `steps`. */
function play(...steps) {
  const screenshot = path.join(app, 'dist-desktop/gestures.png');
  const run = spawnSync(
    shell,
    ['--screenshot', screenshot, path.join(app, 'dist-desktop/gestures.hbc'), '--wait', '500', ...steps, '--wait', '700'],
    { encoding: 'utf8', timeout: 60_000 },
  );
  return [...`${run.stdout}${run.stderr}`.matchAll(/gesture: ([^"'\n]*)/g)].map((match) => match[1]);
}

const at = (row, x = 40) => `${x},${row * 50 + 25}`;
const checks = [
  ['a pan moves its view through a worklet', ['--drag', `${at(0)},${at(0, 200)}`], ['pan at 144']],
  ['a tap wins the race when nothing moves', ['--click', at(0)], ['tap']],
  ['a hover begins and ends', ['--hover', at(1), '--hover', '600,600'], ['hover in', 'hover out']],
  ['a long press is recognised', ['--hold', `${at(1)},300`], ['long press']],
  [
    'a component drives a native Animated.event',
    // The second drag starts where only the first can have brought the view.
    ['--drag', `${at(2)},${at(2, 200)}`, '--drag', `${at(2, 230)},${at(2)}`],
    ['component dragged', 'component dragged'],
  ],
  ['a PanResponder works beside handlers', ['--drag', `${at(3)},${at(3, 200)}`], ['responder moved 160']],
  ['a RectButton is pressed', ['--click', at(4)], ['button']],
  ['a TouchableOpacity is pressed', ['--click', at(5)], ['touchable']],
  ['a Pressable is pressed', ['--click', at(6)], ['pressable']],
  ['a row in a swipeable is pressed', ['--click', at(7)], ['row pressed']],
  [
    'a swipeable opens, and closes when clicked',
    ['--drag', `${at(7, 700)},${at(7, 300)}`, '--wait', '800', '--click', at(7)],
    ['swiped open', 'swiped closed'],
  ],
];

const [size] = play();
if (size === '11 rows') {
  checks.push(
    ['a hook pans through a worklet', ['--drag', `${at(8)},${at(8, 200)}`], ['hook at 144']],
    ['a virtual detector is tapped', ['--click', at(9)], ['virtual tap']],
    ['a Touchable is hovered and pressed', ['--hover', at(10), '--click', at(10)], ['new touchable hover', 'new touchable']],
  );
}

let failed = 0;
for (const [name, steps, expected] of checks) {
  const seen = play(...steps).slice(1);
  const ok = size !== undefined && seen.join('\n') === expected.join('\n');
  if (!ok) failed += 1;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${ok ? '' : `: got ${JSON.stringify(seen)}, not ${JSON.stringify(expected)}`}`);
}
console.log(`gestures check: ${failed ? `${failed} FAILED` : 'ALL PASS'} (${checks.length})`);
process.exit(failed ? 1 : 0);
