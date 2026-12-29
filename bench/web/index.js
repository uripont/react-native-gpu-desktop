import { AppRegistry } from 'react-native';
import Root from './app';

AppRegistry.registerComponent('bench', () => Root);
AppRegistry.runApplication('bench', { rootTag: document.getElementById('root') });
