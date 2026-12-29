const path = require('node:path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');

// react-native-safe-area-context has no macOS native module: its react-native.config.js
// sets `macos: null`, so autolinking skips it. The templates import it, so on this host
// the import resolves to a pass-through shim (zero insets). The apps are not edited.
// extraNodeModules only applies when the package is not installed, and it does not
// replace the resolver, so react-native-macos's own JS is still chosen on macOS.
module.exports = mergeConfig(getDefaultConfig(__dirname), {
  resolver: {
    extraNodeModules: {
      'react-native-safe-area-context': path.join(__dirname, 'shims', 'react-native-safe-area-context'),
    },
  },
});
