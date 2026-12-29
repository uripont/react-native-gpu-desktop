// Run from the checkout after npm ci and native dependency setup.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { toolchainImage } from '../package/tools/build/linux.mjs';
import { ensureReferences } from '../package/tools/build/macos.mjs';
import { VCPKG_TRIPLET, windowsPaths } from '../package/tools/build/windows.mjs';

const out = 'dist/licenses';
fs.mkdirSync(out, { recursive: true });
const read = (file) => fs.readFileSync(file, 'utf8');
const write = (file, text) => fs.writeFileSync(path.join(out, file), text);
for (const file of ['LICENSE', 'THIRD_PARTY_NOTICES.md']) fs.copyFileSync(file, path.join(out, file));
write('fast_float.txt', read('package/fabric/third_party/fast_float/fast_float.h').split('// Apache License (Version 2.0) Notice')[0]);

const hermes = ['LICENSE', 'external/boost/boost_1_86_0/LICENSE_1_0.txt', 'external/llvh/LICENSE.txt',
  'external/llvh/include/llvh/Support/LICENSE.TXT', 'include/hermes/Regex/LICENSE.TXT'];
if (process.platform === 'linux') {
  // The other native libraries already have notices under lib/licenses.
  const image = toolchainImage();
  write('hermes.txt', execFileSync('docker', ['run', '--rm', '-w', '/opt/hermes', image, 'cat', ...hermes]));
} else {
  const win = process.platform === 'win32';
  if (!win) ensureReferences();
  const root = win ? windowsPaths().hermesSrc : 'references/hermes';
  write('hermes.txt', hermes.map((file) => read(path.join(root, file))).join('\n'));
  if (win) {
    const share = path.join(windowsPaths().vcpkg, 'installed', VCPKG_TRIPLET, 'share');
    for (const name of ['folly', 'glog', 'gflags', 'fmt', 'double-conversion', 'boost-context']) {
      write(name + '.txt', read(path.join(share, name, 'copyright')));
    }
  } else {
    write('glog.txt', read('references/glog/COPYING'));
    for (const name of ['folly', 'fmt', 'double-conversion']) {
      const prefix = execFileSync('brew', ['--prefix', name], { encoding: 'utf8' }).trim();
      write(name + '.txt', read(path.join(prefix, 'LICENSE')));
    }
  }
}

function notices(dir) {
  return fs.readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[cs]e|copying|notice|copyright)/i.test(f.name))
    .map((f) => read(path.join(dir, f.name))).join('\n');
}

// Include the installed production dependencies, a superset of Metro's bundle.
const app = 'examples/sample-app';
const npm = [];
for (const [dir, pkg] of Object.entries(JSON.parse(read(app + '/package-lock.json')).packages)) {
  if (!dir.startsWith('node_modules/') || pkg.dev || pkg.link || !fs.existsSync(path.join(app, dir))) continue;
  const name = dir.split('node_modules/').pop();
  const text = notices(path.join(app, dir)) || (name.startsWith('@react-native/') && pkg.license === 'MIT'
    ? read(app + '/node_modules/react-native/LICENSE') : '');
  if (text) npm.push(name + ' ' + pkg.version + '\n' + text);
}
write('npm.txt', npm.join('\n\n'));

// Read the exact locked crates for this target, including path dependencies' dependencies.
const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (.+)$/m)[1].trim();
const { packages } = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--format-version', '1',
  '--filter-platform', host, '--manifest-path', app + '/desktop/Cargo.toml'], { maxBuffer: 128 << 20 }));
const rust = [];
for (const pkg of packages.filter((p) => p.source)) {
  const text = notices(path.dirname(pkg.manifest_path));
  rust.push(pkg.name + ' ' + pkg.version + ' (' + pkg.license + ')\n' + text);
  if (!text && !pkg.license.includes('Apache-2.0') && !['MIT', 'BSL-1.0'].includes(pkg.license)) {
    throw new Error('Missing licence for ' + pkg.name);
  }
}
// Some crates omit workspace texts. Apache 2.0 is in folly.txt (lib/licenses/folly on Linux),
// Boost 1.0 in hermes.txt. Supply the missing MIT notices here.
rust.push('harfrust\n' + read('LICENSE').replace('2026 uripont', 'HarfBuzz developers\nCopyright (c) 2020 Yevhenii Reizner'));
rust.push('objc2, block2, dispatch and related bindings\n' + read('LICENSE').replace('2026 uripont', 'Steven Sheldon'));
write('crates.txt', rust.join('\n\n'));
