// The name and id the packager gives an app when no flag says them. `npm test` runs it.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { defaultIdentity } from '../package/tools/build/common.mjs';

function identity(appJson) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'rngpu-identity-'));
  try {
    fs.writeFileSync(path.join(root, 'package.json'), '{ "name": "from-package" }');
    if (appJson) fs.writeFileSync(path.join(root, 'app.json'), JSON.stringify(appJson));
    return defaultIdentity(root);
  } finally {
    fs.rmSync(root, { recursive: true });
  }
}

test('an Expo app', () => {
  assert.deepEqual(identity({ expo: { name: 'my-app', slug: 'my-app' } }), { name: 'my-app', id: 'com.example.myapp' });
  const phone = { name: 'My App', ios: { bundleIdentifier: 'org.acme.ios' }, android: { package: 'org.acme.my_app' } };
  assert.deepEqual(identity({ expo: phone }), { name: 'My App', id: 'org.acme.ios' });
  assert.equal(identity({ expo: { ...phone, ios: {} } }).id, 'org.acme.my-app');
});

test('the React Native CLI template', () => {
  assert.deepEqual(identity({ name: 'BlankApp', displayName: 'Blank App' }), { name: 'Blank App', id: 'com.example.blankapp' });
});

test('no app.json, and a name that is no folder', () => {
  assert.deepEqual(identity(), { name: 'from-package', id: 'com.example.frompackage' });
  assert.equal(identity({ expo: { name: 'a/b' } }).name, 'a-b');
});
