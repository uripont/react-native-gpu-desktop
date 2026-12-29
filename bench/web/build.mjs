// Bundles a benchmark app for the web (react-native-web) into dist/<app>/.
//   node build.mjs <app>
// The browser-based hosts (Electron, Tauri, Electrobun) package that folder.
import { transformAsync } from '@babel/core';
import { build } from 'esbuild';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const app = process.argv[2];
if (!app) {
  console.error('usage: node build.mjs <app>');
  process.exit(2);
}
const outDir = path.join(here, 'dist', app);

execFileSync('sh', [path.join(here, '..', 'stage.sh'), app, here], { stdio: 'inherit' });
fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });

const reactNative = {
  name: 'react-native',
  setup(build) {
    build.onResolve({ filter: /^react-native$/ }, () => ({ path: path.join(here, 'react-native.js') }));
    // Opens a link through the Metro dev server. There is none here.
    build.onResolve({ filter: /openURLInBrowser$/ }, () => ({ path: 'none', namespace: 'none' }));
    build.onLoad({ filter: /.*/, namespace: 'none' }, () => ({ contents: 'export default () => {};' }));
    // React Native's own packages are published with Flow types.
    build.onLoad({ filter: /node_modules[\\/]@react-native[\\/].*\.js$/ }, async ({ path: file }) => {
      const { code } = await transformAsync(fs.readFileSync(file, 'utf8'), {
        filename: file, babelrc: false, configFile: false,
        presets: [['@babel/preset-react', { runtime: 'automatic' }]],
        plugins: ['babel-plugin-syntax-hermes-parser', '@babel/plugin-transform-flow-strip-types'],
      });
      return { contents: code, loader: 'js' };
    });
  },
};

await build({
  entryPoints: [path.join(here, 'index.js')],
  bundle: true,
  minify: true,
  platform: 'browser',
  format: 'iife',
  target: 'es2020',
  outfile: path.join(outDir, 'bundle.js'),
  jsx: 'automatic',
  loader: { '.js': 'jsx', '.png': 'file' },
  resolveExtensions: ['.web.tsx', '.web.ts', '.web.js', '.tsx', '.ts', '.js'],
  plugins: [reactNative],
  define: { 'process.env.NODE_ENV': '"production"', __DEV__: 'false', global: 'globalThis' },
  logLevel: 'warning',
});

fs.copyFileSync(path.join(here, 'index.html'), path.join(outDir, 'index.html'));
console.log(`built ${path.relative(process.cwd(), outDir) || outDir}`);
