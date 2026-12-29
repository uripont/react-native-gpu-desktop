import { AppRegistry } from 'react-native';
import Root from './app';

// rnl_window has no globalThis.benchLog; its console.log writes to standard output.
AppRegistry.registerComponent('bench', () => Root);
