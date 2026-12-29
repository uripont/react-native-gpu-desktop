const path = require('node:path');
const { getDefaultConfig, mergeConfig } = require('@react-native/metro-config');
// react-native-linux's own resolver for `--platform linux`, as its app template uses it.
const { linuxResolverConfig } = require('./vendor/react-native-linux/packages/cli/src/linux-resolver-config.ts');

// The clone also holds its own copy of React Native and its native build tree,
// which Metro must not take for modules of the app.
const ignored = ['third_party', 'build', 'node_modules'].map((folder) =>
  path.join(__dirname, 'vendor', 'react-native-linux', folder).replace(/[/\\]/g, '[/\\\\]'),
);

module.exports = mergeConfig(getDefaultConfig(__dirname), {
  resolver: { ...linuxResolverConfig(__dirname), blockList: new RegExp(`^(${ignored.join('|')})[/\\\\].*`) },
});
