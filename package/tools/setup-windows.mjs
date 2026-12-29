#!/usr/bin/env node
// What the Windows build needs beyond Visual Studio, Rust and Node: vcpkg with
// the static libraries, and Hermes built for x64. Both are pinned and go where
// tools/build/windows.mjs looks (windowsPaths). A step already done is skipped,
// so running it again is safe; the first run takes a while.
//
//   node package/tools/setup-windows.mjs
//
// In an app, the same file under node_modules/react-native-gpu-desktop.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fail, run, step } from './build/common.mjs';
import { msvcEnvironment, VCPKG_TRIPLET, windowsPaths } from './build/windows.mjs';

// The ports the libraries below are built from. A vcpkg that is already there
// is used as it is.
const VCPKG_REVISION = '0cd8f102740ded67d1f23db399054666f3b95c90';
const LIBRARIES = ['folly', 'glog', 'gflags', 'fmt', 'double-conversion', 'boost-headers', 'boost-context'];

if (process.platform !== 'win32') fail('This sets up a Windows machine; dev/setup.sh is for macOS.');

const win = windowsPaths();
const msvc = msvcEnvironment();

const capture = (command, args) => {
  const result = spawnSync(command, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  return result.status === 0 ? result.stdout.trim() : '';
};

// A checkout of one commit, without the history.
function checkout(dir, url, revision) {
  if (!fs.existsSync(path.join(dir, '.git'))) {
    run('git', ['init', '-q', dir]);
    run('git', ['-C', dir, 'remote', 'add', 'origin', url]);
    run('git', ['-C', dir, 'config', 'core.autocrlf', 'false']);
    run('git', ['-C', dir, 'config', 'core.longpaths', 'true']);
  }
  if (capture('git', ['-C', dir, 'rev-parse', '-q', '--verify', 'HEAD']) === revision) return;
  run('git', ['-C', dir, 'fetch', '--depth', '1', 'origin', revision]);
  run('git', ['-C', dir, 'checkout', '-q', '--detach', 'FETCH_HEAD']);
}

step(`vcpkg and its ${VCPKG_TRIPLET} libraries (${win.vcpkg})`);
const vcpkg = path.join(win.vcpkg, 'vcpkg.exe');
if (!fs.existsSync(vcpkg)) {
  checkout(win.vcpkg, 'https://github.com/microsoft/vcpkg', VCPKG_REVISION);
  const bootstrap = path.join(win.vcpkg, 'bootstrap-vcpkg.bat');
  run(process.env.ComSpec ?? 'cmd.exe', ['/d', '/c', bootstrap, '-disableMetrics']);
}
// Prints that they are installed when they are.
run(vcpkg, ['install', '--triplet', VCPKG_TRIPLET, '--clean-after-build', ...LIBRARIES]);

// The same pin as on macOS and Linux.
const pin = fs.readFileSync(path.join(import.meta.dirname, 'build-hermes.sh'), 'utf8');
const revision = pin.match(/^HERMES_REVISION=([0-9a-f]{40})\r?$/m)?.[1];
if (!revision) fail('build-hermes.sh has no HERMES_REVISION line.');

step(`Hermes ${revision} (${win.hermesBuild})`);
checkout(win.hermesSrc, 'https://github.com/facebook/hermes', revision);
// Hermes's CMake needs Python, which vcpkg can bring: the last line is its path.
const python = capture(vcpkg, ['fetch', 'python3']).split(/\r?\n/).at(-1);
if (!python || !fs.existsSync(python)) fail(`vcpkg fetch python3 gave no Python: "${python}"`);
run(
  'cmake',
  [
    '-S', win.hermesSrc,
    '-B', win.hermesBuild,
    '-G', 'Ninja',
    '-DCMAKE_BUILD_TYPE=MinSizeRel',
    // For speed, and heap segments of 1 MiB, as in build-hermes.sh.
    '-DCMAKE_CXX_FLAGS_MINSIZEREL=/O2 /DNDEBUG',
    '-DHERMESVM_LOG_HEAP_SEGMENT_SIZE=20',
    // The static C runtime, as the shell and vcpkg's libraries.
    '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
    '-DHERMES_ENABLE_INTL=OFF',
    '-DHERMES_ENABLE_TEST_SUITE=OFF',
    '-DHERMES_MSVC_MP=OFF',
    // Only Hermes's shared libraries use NAPI.
    '-DHERMES_ENABLE_NAPI=OFF',
    `-DPython_EXECUTABLE=${python}`,
    // Boost.Context otherwise takes the build machine's, wrong on an ARM64 PC.
    '-DBOOST_CONTEXT_ARCHITECTURE=x86_64',
    '-DBOOST_CONTEXT_ABI=ms',
    '-DBOOST_CONTEXT_ASSEMBLER=masm',
  ],
  { env: msvc },
);
run('cmake', ['--build', win.hermesBuild, '--target', 'hermesvmlean_a', 'jsi', 'boost_context', 'hermesc'], { env: msvc });

step('Ready: rngpu-build-app --platform windows');
