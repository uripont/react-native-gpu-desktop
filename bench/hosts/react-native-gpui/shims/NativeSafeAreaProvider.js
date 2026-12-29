// Replaces react-native-safe-area-context's specs/NativeSafeAreaProvider on this
// host (the resolver in desktop/metro.config.js does it). The package's own file
// makes React Native look the component up in UIManager, which has no entry for
// it here. This registers the same static view config that the package's codegen
// writes, with every View attribute (such as style) merged in by createViewConfig.
import { createViewConfig } from 'react-native/Libraries/NativeComponent/ViewConfig';
import { ConditionallyIgnoredEventHandlers } from 'react-native/Libraries/NativeComponent/ViewConfigIgnore';
import createReactNativeComponentClass from 'react-native/Libraries/Renderer/shims/createReactNativeComponentClass';

export default createReactNativeComponentClass('RNCSafeAreaProvider', () =>
  createViewConfig({
    uiViewClassName: 'RNCSafeAreaProvider',
    directEventTypes: {
      topInsetsChange: { registrationName: 'onInsetsChange' },
    },
    validAttributes: {
      ...ConditionallyIgnoredEventHandlers({ onInsetsChange: true }),
    },
  }),
);
