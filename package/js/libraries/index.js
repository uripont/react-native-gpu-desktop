// The libraries whose native half this host does not have, and what a
// desktop bundle uses in its place. A library without an entry here is
// bundled as for iOS, which is right for one written in JavaScript alone
// and for one whose native modules the host or the app provides.
//
//   module    the host's file that stands for the whole library
//   platform  bundle the library's own files for this platform instead of
//             its iOS ones: `windows` or `web`, for which many ship an
//             implementation in JavaScript. It decides only what the
//             library's files import from one another; react-native stays
//             react-native.
//   files     the host's file for single files of the library, which are
//             named by the end of their path, without extension. A folder
//             like src/ is left out where versions differ in it.
//   web       single files, named the same way, whose version for the web is
//             right here.
//
// Files are named from this folder.
module.exports = {
  // In React Native's app template. Zero insets and plain Views.
  'react-native-safe-area-context': { platform: 'windows' },

  // Worklets run on the JavaScript thread, which here also paints, so an
  // animation written as one never waits for another thread.
  'react-native-worklets': { platform: 'windows' },
  'react-native-reanimated': {
    platform: 'windows',
    files: {
      ReducedMotion: 'reanimated/reducedMotion.js',
      'ReanimatedModule/js-reanimated/webUtils': 'reanimated/webUtils.js',
      'common/constants/platform': 'reanimated/platform.js',
      'createAnimatedComponent/AnimatedComponent': 'reanimated/AnimatedComponent.js',
      'css/platform': 'reanimated/css.js',
      'featureFlags/staticFeatureFlags': 'reanimated/flags.js',
      'hook/useScrollOffset': 'reanimated/scrollOffset.js',
      'layoutReanimation/web/domUtils': 'reanimated/webLayout.js',
      'layoutReanimation/web/index': 'reanimated/webLayout.js',
      'platformFunctions/dispatchCommand': 'reanimated/refs.js',
      'platformFunctions/measure': 'reanimated/refs.js',
      'platformFunctions/scrollTo': 'reanimated/refs.js',
      'platformFunctions/setNativeProps': 'reanimated/refs.js',
    },
  },

  // Recognition is the library's own JavaScript; the pointer events and
  // what the handlers are attached to are the host's. The v3 folder and what
  // serves it are from version 3 on.
  'react-native-gesture-handler': {
    files: {
      'components/GestureHandlerButton': 'gesture-handler/Button.js',
      'components/GestureHandlerRootView': 'gesture-handler/RootView.js',
      'components/Pressable/Pressable': 'gesture-handler/Pressable.js',
      'src/RNGestureHandlerModule': 'gesture-handler/module.js',
      'src/RNGestureHandlerModule.web': 'gesture-handler/module.js',
      'v3/components/StatefulPressable': 'gesture-handler/Pressable.js',
      'v3/detectors/HostGestureDetector': 'gesture-handler/HostDetector.js',
      'v3/detectors/common': 'gesture-handler/detectors.js',
      'web/tools/ButtonEvents': 'gesture-handler/buttonEvents.js',
      'web/tools/GestureLifecycleEvents': 'gesture-handler/buttonEvents.js',
    },
    web: [
      'gestures/gestureStateManager',
      'gestures/installUIRuntimeBindings',
      'v3/NativeProxy',
      'v3/detectors/ReanimatedNativeDetector',
      'v3/gestureStateManager',
      'v3/hooks/callbacks/lastUpdateEventMap',
    ],
  },

  // A navigator's screens are plain Views, those out of sight hidden. The
  // native stack draws its header with React Navigation's own components.
  'react-native-screens': { platform: 'web', files: { 'components/tabs/index': 'screens/Tabs.js' } },
  '@react-navigation/native-stack': { platform: 'web' },

  // The host draws the elements the web version makes.
  'react-native-svg': { platform: 'web', files: { 'lib/resolveAssetUri': 'svg/asset.js', 'web/WebShape': 'svg/WebShape.js' } },
  'react-native-linear-gradient': { files: { common: 'linearGradient.js' } },

  // Expo: its packages find their native modules in `globalThis.expo`.
  expo: { files: { 'winter/fetch/fetch': 'expo/fetch.js' } },
  'expo-modules-core': { files: { 'polyfill/index': 'expo/polyfill.js' } },
  'expo-image': { files: { ExpoImage: 'expo/Image.js' } },
  'expo-linear-gradient': { files: { 'NativeLinearGradient.ios': 'linearGradient.js' } },
  // These have a version without a native module, for the web. A blur is a
  // translucent color there, a glass view a plain one, and a symbol a
  // Material Symbol.
  'expo-blur': { platform: 'web' },
  'expo-crypto': { platform: 'web' },
  'expo-glass-effect': { platform: 'web' },
  'expo-notifications': { platform: 'web' },
  'expo-symbols': { platform: 'web' },

  // There is no keyboard on the screen to follow.
  'react-native-keyboard-controller': { platform: 'web' },

  '@react-native-community/netinfo': { files: { 'internal/nativeModule': 'netinfo.js' } },
  'react-native-device-info': { files: { 'src/index': 'deviceInfo.js' } },
  'react-native-localize': { files: { 'specs/NativeRNLocalize': 'localize.js' } },
  'react-native-mmkv': {
    platform: 'web',
    files: {
      'web/createTextDecoder': 'mmkv.js',
      'web/createTextEncoder': 'mmkv.js',
      'web/getLocalStorage': 'mmkv.js',
    },
  },
  'react-native-webview': { module: 'webview.js' },
  '@react-native-masked-view/masked-view': { module: 'maskedView.js' },

  // Their native components are drawn in JavaScript over Views and the
  // responder props. The library's own files keep the props, the events and
  // the commands, so only the component file is replaced.
  '@react-native-community/slider': { files: { RNCSliderNativeComponent: 'slider.js' } },
  'react-native-pager-view': { files: { PagerViewNativeComponent: 'pagerView.js' } },

  // Pictures and videos are chosen with the system's file dialog; a desktop
  // has no camera for launchCamera.
  'react-native-image-picker': { module: 'imagePicker.js' },

  // Stored in the operating system's credential store (native/secrets.rs).
  'react-native-keychain': { module: 'keychain.js' },

  // A select, drawn over the window beside its field (picker/). The library's
  // Picker.js is replaced, because its iOS path cannot pass a ref on to it.
  '@react-native-picker/picker': {
    files: {
      'js/Picker': 'picker/Picker.js',
      'js/PickerIOS.ios': 'picker/PickerIOS.js',
    },
  },

  // The date picker's native view and the Android dialog are drawn here
  // (dateTimePicker/). The library's files above them keep their events.
  '@react-native-community/datetimepicker': {
    files: {
      'src/picker.ios': 'dateTimePicker/picker.js',
      'src/DateTimePickerAndroid': 'dateTimePicker/android.js',
    },
  },
};
