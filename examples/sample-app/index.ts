// Required for CSS to work on Expo Web.
import './src/strict.css';
// Required for Fast Refresh to work on Expo Web.
import '@expo/metro-runtime';

import { registerRootComponent } from 'expo';

import { createElement } from 'react';
import { Platform } from 'react-native';
import App from './src/App';

if (Platform.OS === 'web') {
  const { ViewportDemo } = require('./src/showcase/ViewportDemo');
  registerRootComponent(() => createElement(App, { viewport: ViewportDemo }));
} else {
  registerRootComponent(App);
}
