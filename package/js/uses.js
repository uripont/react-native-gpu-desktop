// Which optional parts of the shell an app's code uses. The packager leaves the
// others out of the binary (shellFeatures in tools/build/common.mjs); each
// is a cargo feature of the same name (shell/Cargo.toml).
//
// Every module Metro puts in the bundle is read once. What a rule finds may
// only be a name that means something else, and then the app carries a part
// it does not need. Missing one would break the app, so rules err on the wide
// side, and an app has the last word: "desktop.features" in its package.json.
const fs = require('fs');
const path = require('path');

// In every bundle, whatever the app does: React Native and Expo name fetch and
// WebSocket to offer them, and link to their websites in errors.
const everywhere = new Set([
  '@expo/metro-runtime',
  'expo',
  'expo-modules-core',
  'react',
  'react-native',
  'scheduler',
  'whatwg-fetch',
]);
// So does this package, with what it has for Expo's packages, all of it in
// every Expo app. Those that are used are in the bundle themselves.
const offers = ['overrides', 'libraries/expo'].map((name) => path.join(__dirname, name) + path.sep);

const network = /\b(fetch|prefetch|XMLHttpRequest|WebSocket|EventSource|sendBeacon|RNGPUNetwork)\b/;
// An address in the app's own code is likely an image's. A library's is mostly
// a link to its documentation, and w3.org's are XML namespaces.
const address = /\b(https?|wss?):\/\/(?!www\.w3\.org\/)/i;

const rules = {
  networking: ({ code, app, core, name }) =>
    !core && (name === 'expo-file-system' || name === 'expo-network' || network.test(code) || (app && address.test(code))),
  svg: ({ code, core }) => !core && /\.svg\b|svg\+xml|<svg\b|\bRNGPUSvgElement\b|"?\btype"?:\s*"svg"/i.test(code),
  // `a.localeCompare(b)` orders by the user's language; React Native and Expo
  // compare plain names with it.
  collation: ({ code, core }) => !core && /\blocaleCompare\b/.test(code),
  // With a locale or options it takes Intl, as do the other methods.
  intl: ({ code }) => /\b(Intl|toLocale(Date|Time)?String|localeCompare(?!\([\w$.]+\)))\b/.test(code),
  secrets: ({ code, core }) => !core && /\b(RNGPUSecrets|ExpoSecureStore)\b/.test(code),
  sqlite: ({ code, core }) => !core && /\b(RNGPUSQLite|ExpoSQLite)\b/.test(code),
  'webview-system': ({ code }) => /\bRNGPUWebView\b/.test(code),
};

/** Which rules the module at `file` with this code meets. */
function usesOf(file, code) {
  const [, name] = file.replace(/\\/g, '/').match(/.*\/node_modules\/((?:@[^/]+\/)?[^/]+)\//) ?? [];
  const own = !path.relative(__dirname, file).startsWith('..');
  const core = own
    ? offers.some((offer) => file.startsWith(offer))
    : name !== undefined && (everywhere.has(name) || name.startsWith('@react-native/'));
  const module = { code, core, name, app: !own && name === undefined };
  return Object.keys(rules).filter((feature) => rules[feature](module));
}

/**
 * A Metro config that also writes what the bundle uses to `file`, as
 * `{ networking: true, svg: false, ... }`. Metro offers no way to return it,
 * and an Expo app is bundled by another process. Without any module, there is
 * no file, and the packager includes everything.
 */
function withUses(config, file) {
  const uses = Object.fromEntries(Object.keys(rules).map((feature) => [feature, false]));
  const write = () => fs.writeFileSync(file, `${JSON.stringify(uses)}\n`);
  let any = false;
  const filter = config.serializer?.processModuleFilter ?? (() => true);
  const processModuleFilter = (module) => {
    const included = filter(module);
    const code = included ? module.output.map(({ data }) => data.code ?? '').join('\n') : '';
    const found = code ? usesOf(module.path, code).filter((feature) => !uses[feature]) : [];
    for (const feature of found) uses[feature] = true;
    if (found.length > 0 || (code && !any)) write();
    any ||= code !== '';
    return included;
  };
  return { ...config, serializer: { ...config.serializer, processModuleFilter } };
}

module.exports = { usesOf, withUses };
