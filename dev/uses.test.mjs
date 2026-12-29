// What package/js/uses.js makes of the code in a bundle. `npm test` runs it.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import uses from '../package/js/uses.js';

const app = (code) => uses.usesOf('/app/src/Screen.js', code);
const library = (name, code) => uses.usesOf(`/app/node_modules/${name}/index.js`, code);

test('a plain screen needs nothing', () => {
  assert.deepEqual(app('View({style:{flex:1}});names.sort();date.toISOString()'), []);
});

test('networking', () => {
  for (const code of ['fetch(url)', 'new WebSocket(u)', 'Image.prefetch(u)', 'source={uri:"https://example.com/a.png"}']) {
    assert.deepEqual(app(code), ['networking'], code);
  }
  assert.deepEqual(library('axios', 'new XMLHttpRequest'), ['networking']);
  // Neither a namespace nor a library's link to its documentation.
  assert.deepEqual(app('xmlns="http://www.w3.org/1999/xlink"'), []);
  assert.deepEqual(library('zustand', 'warn("see https://example.com/docs")'), []);
});

test('what React Native and Expo offer is not used by offering it', () => {
  const code = 'global.fetch=fetch;"https://react.dev/errors/";a.localeCompare(b);".svg"';
  for (const name of ['react-native', '@react-native/virtualized-lists', 'react', 'expo', 'whatwg-fetch']) {
    assert.deepEqual(library(name, code), [], name);
  }
  assert.deepEqual(library('react-native/node_modules/other', code), ['networking', 'svg', 'collation']);
});

test('svg', () => {
  for (const code of ['require("./a.svg")', '"data:image/svg+xml;base64,"', "'<svg viewBox=\"0 0 1 1\">'", '{"name":"logo","type":"svg"}']) {
    assert.deepEqual(app(code), ['svg'], code);
  }
});

test('sorting and Intl', () => {
  assert.deepEqual(app('a.localeCompare(b)'), ['collation']);
  assert.deepEqual(app('a.localeCompare(b,"de")'), ['collation', 'intl']);
  assert.deepEqual(app('n.toLocaleString()'), ['intl']);
});

test("the host's own modules", () => {
  assert.deepEqual(app('get("RNGPUSecrets")'), ['secrets']);
  assert.deepEqual(app('get("RNGPUSQLite")'), ['sqlite']);
  assert.deepEqual(app('codegen("RNGPUWebView")'), ['webview-system']);
});

test("Expo's packages, and what this one has for them", () => {
  assert.deepEqual(library('expo-secure-store', 'requireNativeModule("ExpoSecureStore")'), ['secrets']);
  assert.deepEqual(library('expo-sqlite', 'requireNativeModule("ExpoSQLite")'), ['sqlite']);
  assert.deepEqual(library('expo-file-system', 'requireNativeModule("FileSystem")'), ['networking']);
  const here = path.resolve(import.meta.dirname, '../package/js');
  for (const file of ['libraries/expo/sqlite.js', 'overrides/fetch.js']) {
    assert.deepEqual(uses.usesOf(path.join(here, file), 'fetch("RNGPUSQLite","RNGPUSecrets")'), [], file);
  }
  assert.deepEqual(uses.usesOf(path.join(here, 'libraries/keychain.js'), '"RNGPUSecrets"'), ['secrets']);
});

test('the file for the packager, which an empty bundle does not write', () => {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'rngpu-uses-')), 'uses.json');
  const config = { serializer: { processModuleFilter: ({ path }) => !path.includes('skipped') } };
  const { processModuleFilter } = uses.withUses(config, file).serializer;
  const module = (name, code) => ({ path: `/app/${name}.js`, output: [{ data: { code } }] });
  assert.equal(processModuleFilter(module('skipped', 'fetch()')), false);
  assert.equal(fs.existsSync(file), false);
  assert.equal(processModuleFilter(module('a', 'plain()')), true);
  processModuleFilter(module('b', 'fetch()'));
  const found = JSON.parse(fs.readFileSync(file, 'utf8'));
  assert.deepEqual([found.networking, found.svg], [true, false]);
  fs.rmSync(path.dirname(file), { recursive: true });
});
