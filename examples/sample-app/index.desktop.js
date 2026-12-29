import React from 'react';
import { AppRegistry, TurboModuleRegistry } from 'react-native';
import App from './src/App';
import { ViewportDemo } from './src/showcase/ViewportDemo';

const device = TurboModuleRegistry.get('DeviceInfo')?.getConstants();
const runtime = device?.systemName ? [device.systemName, device.osVersion].filter(Boolean).join(' ') : undefined;

AppRegistry.registerComponent('rngpu', () => function DesktopShowcase() {
  return <App viewport={ViewportDemo} runtime={runtime} />;
});
