// What a desktop bundle resolves differently from an iOS one: a few
// react-native and React internals whose behavior a desktop host must
// change (overrides/), libraries without their native half (libraries/),
// and `.desktop` files. The macOS and Windows forks of React Native patch
// it instead; resolving here keeps node_modules unmodified.
//
// bundle-metro.mjs applies this on top of every app's own Metro config.
// Requires nothing from node_modules: it wraps whichever Metro and
// react-native the app has.
const path = require('path');

const libraries = require('./libraries');

// In the form of libraries/index.js, with files named from overrides/.
const core = {
  'react-native': {
    files: {
      // Hover is web-only in core RN; desktops have a pointer.
      'Libraries/Pressability/HoverState': 'HoverState.js',
      // Alert is a native dialog on iOS; here it is drawn in the window.
      'Libraries/Alert/RCTAlertManager.ios': 'RCTAlertManager.js',
      // The action and share sheets too.
      'Libraries/ActionSheetIOS/NativeActionSheetManager': 'NativeActionSheetManager.js',
      'Libraries/ReactNative/AppContainer-prod': 'AppContainer.js',
      // Key events are Android's in core RN; desktops have a keyboard.
      'Libraries/NativeComponent/PlatformBaseViewConfig': 'PlatformBaseViewConfig.js',
    },
  },
  // React's scheduling assumes an asynchronous RuntimeExecutor, which
  // this host's inline one is not (see overrides/scheduler.js).
  scheduler: { files: { 'index.native': 'scheduler.js' } },
};

// This package's own exports, resolved here so they also work from a
// linked checkout ("file:" or npm link), whose package.json is outside the
// folders Metro reads.
const own = {
  'react-native-gpu-desktop/GPUViewport': { module: 'components/GPUViewport.tsx' },
  'react-native-gpu-desktop/fileDialog': { module: 'fileDialog.ts' },
  'react-native-gpu-desktop/keyboard': { module: 'keyboard.ts' },
};

/** The tables as one, with absolute paths. */
const packages = {};
for (const [folder, table] of [
  ['overrides', core],
  ['.', own],
  ['libraries', libraries],
]) {
  const absolute = (file) => path.join(__dirname, folder, file);
  for (const [name, { platform, module, files = {}, web = [] }] of Object.entries(table)) {
    packages[name] = {
      platform,
      module: module && absolute(module),
      files: Object.entries(files).map(([suffix, file]) => [suffix, absolute(file)]),
      web,
    };
  }
}

// The entry for the package a file is in, and the file's path inside it
// without extension. The last node_modules folder decides: packages nest.
function packageOf(file) {
  const inside = file.replace(/\\/g, '/').split('/node_modules/').at(-1);
  const [, name, rest] = inside.match(/^((?:@[^/]+\/)?[^/]+)\/(.*)\.\w+$/) ?? [];
  return Object.hasOwn(packages, name) ? { ...packages[name], rest } : null;
}

/** Whether a table's name for a file is this one's. */
const isNamed = ({ rest }, suffix) => `/${rest}`.endsWith(`/${suffix}`);

function isInside(dir, file) {
  const rel = path.relative(dir, file);
  return rel === '' || (!rel.startsWith('..') && !path.isAbsolute(rel));
}

function withDesktopOverrides(config) {
  const baseResolve = config.resolver.resolveRequest;
  // For a host's file in use: the file of a library it stands for.
  const origins = new Map();

  const resolve = (context, moduleName, platform) => {
    const importer = context.originModulePath;
    const relative = moduleName.startsWith('.') || path.isAbsolute(moduleName);
    if (relative) {
      const other = packageOf(importer)?.platform;
      if (other) {
        // Not the `.native` files either: they are the iOS and Android ones.
        return context.resolveRequest({ ...context, preferNativePlatform: false }, moduleName, other);
      }
    } else if (isInside(__dirname, importer)) {
      // Only relative imports stay beside the host's file. A package is looked
      // up from the library's file it stands for, or else from the app: both
      // find the app's own React and React Native.
      const from = origins.get(importer) ?? path.join(config.projectRoot, 'index.js');
      context = { ...context, originModulePath: from };
      const [, name] = moduleName.match(/^((?:@[^/]+\/)?[^/]+)\/./) ?? [];
      if (Object.hasOwn(packages, name)) {
        // A file inside a library, which need not be among its "exports":
        // the one the library itself would import.
        context = { ...context, unstable_enablePackageExports: false };
        const other = packages[name].platform;
        if (other) return context.resolveRequest({ ...context, preferNativePlatform: false }, moduleName, other);
      }
    }
    return (baseResolve ?? context.resolveRequest)(context, moduleName, platform);
  };

  const resolveRequest = (context, moduleName, platform) => {
    if (Object.hasOwn(packages, moduleName) && packages[moduleName].module) {
      return { type: 'sourceFile', filePath: packages[moduleName].module };
    }
    const resolved = resolve(context, moduleName, platform);
    if (resolved?.type !== 'sourceFile') return resolved;
    const target = packageOf(resolved.filePath);
    for (const [suffix, filePath] of target?.files ?? []) {
      // A host's file that imports the one it stands for gets the real one.
      if (isNamed(target, suffix) && filePath !== context.originModulePath) {
        origins.set(filePath, resolved.filePath);
        return { type: 'sourceFile', filePath };
      }
    }
    if (target?.web.some((suffix) => isNamed(target, suffix))) {
      return context.resolveRequest({ ...context, preferNativePlatform: false }, moduleName, 'web');
    }
    return resolved;
  };

  // `X.desktop.tsx` wins over `X.ios.tsx` and `X.tsx`: Metro tries the
  // source extensions in order, each with and without the platform's.
  const sourceExts = ['js', 'jsx', 'ts', 'tsx'].map((ext) => `desktop.${ext}`).concat(config.resolver.sourceExts);

  // Metro only reads files under the project root or a watch folder, and
  // the host's own are usually outside the app.
  const watchFolders = [...(config.watchFolders ?? [])];
  if (![config.projectRoot, ...watchFolders].some((dir) => dir && isInside(dir, __dirname))) {
    watchFolders.push(__dirname);
  }
  return { ...config, watchFolders, resolver: { ...config.resolver, resolveRequest, sourceExts } };
}

module.exports = { withDesktopOverrides };
