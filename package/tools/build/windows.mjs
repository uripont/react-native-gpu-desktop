// The Windows build, on Windows with MSVC: the Fabric core with CMake, the
// shell with cargo, and <name>.exe with its Resources, zipped.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fromEnv, packageDir } from '../paths.mjs';
import { appReactNative, bundle, cargoTarget, fail, mb, run, stagePngIcon, stageResources, step } from './common.mjs';

// Windows builds are for x64, most Windows PCs; Windows on Arm runs them
// under emulation. An arm64 build waits on folly, two of whose files
// include an x86-only header under MSVC (docs/development.md).
const WINDOWS_TARGET = 'x86_64-pc-windows-msvc';
export const VCPKG_TRIPLET = 'x64-windows-static-release';

const system32 = () => path.join(process.env.SystemRoot ?? 'C:\\Windows', 'System32');
const cmakePath = (p) => p.split(path.sep).join('/');

// What the Windows build takes from the machine, outside the source tree
// (docs/development.md, "Windows"): Hermes's source and its x64 build,
// vcpkg, and the folders the Fabric core and the shell build into. Each
// has its own variable; RNGPU_WINDOWS_BUILD moves the default folder.
export function windowsPaths() {
  const build = process.env.RNGPU_WINDOWS_BUILD ?? 'C:\\build\\rngpu';
  return {
    build,
    hermesSrc: process.env.RNGPU_HERMES_SRC ?? path.join(build, 'hermes'),
    hermesBuild: process.env.RNGPU_HERMES_BUILD ?? path.join(build, 'hermes-x64'),
    fabricBuild: process.env.RNGPU_FABRIC_BUILD ?? path.join(build, 'fabric-x64'),
    target: process.env.CARGO_TARGET_DIR
      ? path.resolve(packageDir, process.env.CARGO_TARGET_DIR)
      : path.join(build, 'target'),
    vcpkg: process.env.RNGPU_VCPKG_ROOT ?? 'C:\\vcpkg',
  };
}

// The environment vcvarsall sets up for x64 targets (cl, link, dumpbin,
// and VS's CMake and Ninja on PATH), from the newest Visual Studio or
// Build Tools with the C++ tools: the ARM64-hosted x64 cross tools on an
// ARM64 PC, the x64 tools on an x64 one.
export function msvcEnvironment() {
  const vswhere = path.join(
    process.env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)',
    'Microsoft Visual Studio',
    'Installer',
    'vswhere.exe',
  );
  const found = spawnSync(
    vswhere,
    ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath'],
    { encoding: 'utf8' },
  );
  const vs = found.stdout?.split(/\r?\n/)[0].trim();
  if (!vs) fail('Visual Studio or its Build Tools, with the C++ x64 tools, was not found (vswhere).');
  const vcvars = path.join(vs, 'VC', 'Auxiliary', 'Build', 'vcvarsall.bat');
  const arm64 = (process.env.PROCESSOR_ARCHITEW6432 ?? process.env.PROCESSOR_ARCHITECTURE) === 'ARM64';
  const result = spawnSync(
    process.env.ComSpec ?? 'cmd.exe',
    ['/d', '/s', '/c', `""${vcvars}" ${arm64 ? 'arm64_amd64' : 'amd64'} >nul && set"`],
    { encoding: 'utf8', windowsVerbatimArguments: true, maxBuffer: 16 * 1024 * 1024 },
  );
  if (result.status !== 0) fail(`vcvarsall failed:\n${result.stdout}${result.stderr}`);
  const env = {};
  for (const line of result.stdout.split(/\r?\n/)) {
    const i = line.indexOf('=');
    if (i > 0) env[line.slice(0, i)] = line.slice(i + 1);
  }
  return env;
}

// React Native's C++ for the Fabric core: the app's installed react-native
// (as on macOS), else the same version's npm package, fetched once into
// the build folder. Only its sources are used, so none of its
// dependencies are installed.
function reactNativeSource(root, win) {
  const installed = fromEnv('RNGPU_REACT_NATIVE_ROOT') ?? appReactNative(root);
  if (installed) return installed;
  const appPackage = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const version = appPackage.dependencies?.['react-native'] ?? '';
  if (!/^\d+\.\d+\.\d+$/.test(version)) fail(`${root} pins react-native as "${version}", not an exact version`);
  const dir = path.join(win.build, `react-native-${version}`);
  if (fs.existsSync(path.join(dir, 'package.json'))) return dir;
  step(`Fetching react-native ${version} (npm pack) for its C++ sources`);
  fs.mkdirSync(win.build, { recursive: true });
  const temp = fs.mkdtempSync(path.join(win.build, 'react-native-download-'));
  try {
    // npm is a batch file on Windows, which only a shell runs.
    run('npm', ['pack', `react-native@${version}`, '--pack-destination', `"${temp}"`, '--loglevel', 'warn'], {
      shell: true,
    });
    const tarball = fs.readdirSync(temp).find((file) => file.endsWith('.tgz'));
    if (!tarball) fail(`npm pack wrote no tarball in ${temp}`);
    run(path.join(system32(), 'tar.exe'), ['-xzf', path.join(temp, tarball), '-C', temp]);
    fs.renameSync(path.join(temp, 'package'), dir);
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
  return dir;
}

// The icon formats --icon takes here, and the options Windows does not build.
export const ICON_FORMATS = ['.png'];

export function check({ profile, icon }) {
  if (profile === 'dev') fail('--profile dev is implemented for macOS only.');
  if (icon && !ICON_FORMATS.includes(path.extname(icon))) fail('--icon on Windows takes a .png.');
}

// What windowsPaths names, once it is known to be there.
function windowsTools() {
  if (process.platform !== 'win32') {
    fail('Windows apps are built on Windows (docs/development.md).');
  }
  const win = windowsPaths();
  const tools = {
    ...win,
    hermesc: path.join(win.hermesBuild, 'bin', 'hermesc.exe'),
    vcpkgInstalled: path.join(win.vcpkg, 'installed', VCPKG_TRIPLET),
  };
  for (const [what, file] of [
    ['Hermes source', path.join(win.hermesSrc, 'API', 'hermes', 'hermes.h')],
    ['Hermes for x64 (hermesc)', tools.hermesc],
    ['Hermes for x64 (the lean VM)', path.join(win.hermesBuild, 'lib', 'hermesvmlean_a.lib')],
    [`vcpkg's ${VCPKG_TRIPLET} libraries`, path.join(tools.vcpkgInstalled, 'lib', 'folly.lib')],
  ]) {
    if (!fs.existsSync(file)) fail(`${what} not found: ${file}\nRun: node ${path.join(packageDir, 'tools', 'setup-windows.mjs')}`);
  }
  return tools;
}

// The Fabric core and the shell, or the app's own binary, with the `extra`
// cargo features. Returns the binary.
function buildShell(options, win, msvc, profile, extra = []) {
  // The Fabric core, with MSVC against vcpkg's static libraries. It is
  // configured on every build (a few seconds), so a change of React
  // Native or Hermes source reaches the cache.
  const reactNative = reactNativeSource(options.root, win);
  step('Configuring the Fabric core (CMake)');
  run(
    'cmake',
    [
      '-S', path.join(packageDir, 'fabric'),
      '-B', win.fabricBuild,
      '-G', 'Ninja',
      '-Wno-dev',
      '-DCMAKE_BUILD_TYPE=MinSizeRel',
      `-DCMAKE_TOOLCHAIN_FILE=${cmakePath(path.join(win.vcpkg, 'scripts', 'buildsystems', 'vcpkg.cmake'))}`,
      `-DVCPKG_TARGET_TRIPLET=${VCPKG_TRIPLET}`,
      `-DREACT_NATIVE_ROOT=${cmakePath(reactNative)}`,
      `-DHERMES_SRC=${cmakePath(win.hermesSrc)}`,
    ],
    { env: msvc, stdio: ['ignore', 'ignore', 'inherit'] },
  );
  step('Fabric core');
  run('cmake', ['--build', win.fabricBuild], { env: msvc });

  // Outside the MSVC environment: rustc finds Visual Studio itself, and
  // under an x64 environment the build scripts, which run on the build
  // machine (ARM64 in the VM), would be linked against x64 libraries.
  // build.rs links the Fabric core, Hermes and vcpkg's libraries, and
  // package/.cargo/config.toml, named so that it also reaches an app's own
  // crate, the static C runtime. Windows has no webview provider yet.
  const crate = cargoTarget(options, ['webview-system'], extra);
  step(`${crate.binary} (${[profile, ...extra].join(', ')}, ${WINDOWS_TARGET})`);
  run(
    'cargo',
    [
      'build', '--locked', '--profile', profile, '--target', WINDOWS_TARGET,
      '--config', path.join(packageDir, '.cargo', 'config.toml'),
      ...crate.args,
    ],
    {
      cwd: crate.cwd,
      env: {
        ...process.env,
        RNGPU_HERMES_SRC: win.hermesSrc,
        RNGPU_HERMES_BUILD: win.hermesBuild,
        RNGPU_FABRIC_BUILD: win.fabricBuild,
        RNGPU_VCPKG_INSTALLED: win.vcpkgInstalled,
        CARGO_TARGET_DIR: win.target,
      },
    },
  );
  return path.join(win.target, WINDOWS_TARGET, profile, `${crate.binary}.exe`);
}

/** The shell of the development loop (tools/start.mjs), and its hermesc. */
export function devShell(options) {
  const win = windowsTools();
  return { shell: buildShell(options, win, msvcEnvironment(), 'fast', ['dev']), hermesc: win.hermesc };
}

export function build(options) {
  const win = windowsTools();
  const { name, profile, out } = options;

  // The Windows hermesc, so the bytecode matches the Hermes the shell links.
  bundle(options, { env: { RNGPU_HERMESC: win.hermesc } });
  const msvc = msvcEnvironment();
  const built = buildShell(options, win, msvc, profile);

  // A folder named after the app, <name>.exe with Resources/ beside it
  // (where the shell looks on Windows), and its zip.
  const pkg = path.join(out, name);
  const exe = path.join(pkg, `${name}.exe`);
  const zip = path.join(out, `${name}-windows-x64.zip`);
  const screenshot = path.join(out, 'screenshot.png');
  for (const product of [pkg, zip, screenshot]) fs.rmSync(product, { recursive: true, force: true });
  step(`Packaging ${name}`);
  fs.mkdirSync(pkg, { recursive: true });
  fs.copyFileSync(built, exe);
  stageResources(options, path.join(pkg, 'Resources'), { hbc: true });
  stagePngIcon(options, path.join(pkg, 'Resources'));

  // As the macOS build checks for Homebrew dylibs: everything but Windows
  // itself is linked in, so the exe may load only DLLs Windows ships, and
  // no Visual C++ runtime has to be installed.
  const dependents = spawnSync('dumpbin', ['/nologo', '/dependents', exe], { env: msvc, encoding: 'utf8' });
  if (dependents.status !== 0) fail(`dumpbin /dependents failed:\n${dependents.stdout}${dependents.stderr}`);
  const dlls = [
    ...new Set([...dependents.stdout.matchAll(/^\s+(\S+\.dll)\s*$/gim)].map((match) => match[1].toLowerCase())),
  ];
  const foreign = dlls.filter(
    (dll) =>
      /^(vcruntime|msvcp|concrt|vccorlib|ucrtbased)/i.test(dll) ||
      (!/^(api|ext)-ms-/i.test(dll) && !fs.existsSync(path.join(system32(), dll))),
  );
  if (dlls.length === 0 || foreign.length > 0) {
    fail(`ERROR: the exe needs DLLs Windows does not ship: ${foreign.join(', ') || '(none read)'}`);
  }
  // Windows' own tar (bsdtar); -a writes a zip for a .zip name.
  run(path.join(system32(), 'tar.exe'), ['-a', '-c', '-f', zip, '-C', out, name]);

  step('Headless screenshot of the package');
  // The exe finds its Resources itself, as when installed. The wait is for
  // apps whose first screen comes after the first frame.
  run(exe, ['--wait', '1000', '--screenshot', screenshot]);

  step('Done');
  console.log(`Executable: ${mb(exe)}; it loads ${dlls.length} DLLs, all Windows': ${dlls.join(', ')}`);
  console.log(`App assets (bytecode, fonts, assets): ${mb(path.join(pkg, 'Resources'))}`);
  console.log(`Package: ${mb(pkg)}; zip ${mb(zip)}`);
  console.log(`Check render: ${screenshot}`);
}
