// react-native-reanimated/src/ReducedMotion: asks its native module or the
// browser whether the system wants less motion, which this host does not
// know. An app can still turn it on with ReducedMotionConfig.
import { makeMutable } from 'react-native-reanimated/src/mutables';

export const isReducedMotionEnabledInSystem = () => false;

export const ReducedMotionManager = {
  jsValue: false,
  uiValue: makeMutable(false),
  setEnabled(value) {
    ReducedMotionManager.jsValue = value;
    ReducedMotionManager.uiValue.value = value;
  },
};
