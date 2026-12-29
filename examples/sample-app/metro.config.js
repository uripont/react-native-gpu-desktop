const { cpSync } = require('node:fs');
const { join } = require('node:path');
const { getDefaultConfig } = require('expo/metro-config');

// Expo serves public/ in development and copies it into the web export.
cpSync(join(__dirname, '../../package/assets/fonts'), join(__dirname, 'public/fonts'), {
  recursive: true,
});

cpSync(join(__dirname, 'desktop/src/cube.wgsl'), join(__dirname, 'public/cube.wgsl'));

module.exports = getDefaultConfig(__dirname);
