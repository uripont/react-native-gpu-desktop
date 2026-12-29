// Component-gallery entry: the broad "typical React Native" surface
// (typography, layout, shadows, inputs, lists, Animated, images,
// Modal/ActivityIndicator, interaction) on one screen switcher, used as
// the regression target for renderer work.
// Bundle with:
//   node ../../package/js/bundle-metro.mjs --entry index.desktop-gallery.js --out app-fabric-gallery
import { AppRegistry } from 'react-native';
import AppGallery from './src/AppGallery';

AppRegistry.registerComponent('rngpu', () => AppGallery);
