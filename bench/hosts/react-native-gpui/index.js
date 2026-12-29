/**
 * Benchmark host entry. build.sh copies the chosen app into ./app (stage.sh),
 * where app/index.js wraps its root in the benchmark's marker code (bench.js).
 * This file only gives that code its line writer, through the NativeBench
 * Rust module, and registers the root.
 */
import { AppRegistry } from 'react-native';
// './app' would resolve to app.json (Metro tries .json before the folder), so the
// folder's index is named.
import Root from './app/index';
import NativeBench from './src/NativeBench';
import { name as appName } from './app.json';

// bench.js and the dashboard write their marker lines through this.
globalThis.benchLog = line => NativeBench.log(line);

AppRegistry.registerComponent(appName, () => Root);
