const path = require('path');
const { makeMetroConfig } = require('@react-native-gpui/core/metro.config');

const projectRoot = path.resolve(__dirname, '..');
const base = makeMetroConfig({ projectRoot });
const shim = path.join(projectRoot, 'shims', 'NativeSafeAreaProvider.js');
const safeAreaDir = `${path.sep}react-native-safe-area-context${path.sep}`;

// A host alias, not an app change: react-native-safe-area-context's native
// provider is replaced by shims/NativeSafeAreaProvider.js (see that file for
// why). Every other module resolves as the gpui core config resolves it.
const resolveRequest = (context, moduleName, platform) => {
  if (
    /(^|\/)specs\/NativeSafeAreaProvider$/.test(moduleName) &&
    context.originModulePath.includes(safeAreaDir)
  ) {
    return { type: 'sourceFile', filePath: shim };
  }
  return base.resolver.resolveRequest(context, moduleName, platform);
};

module.exports = {
  ...base,
  resolver: { ...base.resolver, resolveRequest },
};
