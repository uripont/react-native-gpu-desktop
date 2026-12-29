// Desktop version of react-native/Libraries/NativeComponent/PlatformBaseViewConfig,
// what every host component's view config starts from: iOS's, plus the key
// events, which React Native declares only for Android.
import BaseViewConfig from 'react-native/Libraries/NativeComponent/BaseViewConfig';

const phased = (name) => ({ phasedRegistrationNames: { bubbled: name, captured: `${name}Capture` } });

export default {
  ...BaseViewConfig,
  bubblingEventTypes: {
    ...BaseViewConfig.bubblingEventTypes,
    topKeyDown: phased('onKeyDown'),
    topKeyUp: phased('onKeyUp'),
  },
};
