import { AppRegistry, NativeModules } from 'react-native';
import Root from './app';

// Prints one flushed line to standard output (macos/BenchRNMacOS-macOS/BenchLog.m).
// The bench wrapper in app/ writes bench-ready through it, and the dashboard writes
// bench-paused through it.
const { BenchLog } = NativeModules;
globalThis.benchLog = (line) => BenchLog.write(String(line));

AppRegistry.registerComponent('BenchRNMacOS', () => Root);
