// The Metro configuration of a desktop bundle: the app's own, found from its
// folder (the current one), with the desktop overrides on top. An Expo app
// without a metro.config.js has Expo's defaults, as with Expo's own CLI.
const fs = require('fs');
const { createRequire } = require('module');
const path = require('path');

const { withDesktopOverrides } = require('./metro-overrides');
const { withUses } = require('./uses');

module.exports = async () => {
  const appRoot = process.cwd();
  const appRequire = createRequire(path.join(appRoot, 'package.json'));
  const hasConfig = fs.readdirSync(appRoot).some((file) => /^metro\.config\.(js|cjs|mjs|ts|json)$/.test(file));
  let config;
  if (hasConfig) {
    config = await appRequire('metro').loadConfig({ cwd: appRoot });
  } else {
    config = appRequire('expo/metro-config').getDefaultConfig(appRoot);
  }
  // A packaging run is a one-shot scan. Use the filesystem crawler so changing
  // between an installed host and a linked checkout cannot reuse Watchman's view
  // of the previous shim paths.
  config.resolver.useWatchman = false;
  config = withDesktopOverrides(config);
  // Where bundle-metro.mjs wants to know what the shell needs. Not asked for by
  // the development loop, whose shell has everything.
  const uses = process.env.RNGPU_USES_FILE;
  return uses ? withUses(config, uses) : config;
};
