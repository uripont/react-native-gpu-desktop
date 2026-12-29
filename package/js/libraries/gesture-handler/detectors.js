// react-native-gesture-handler/src/v3/detectors/common: its detector for a
// gesture with an `Animated.event`, which expects a native component.
import { useCallback } from 'react';
import HostGestureDetector from 'react-native-gesture-handler/src/v3/detectors/HostGestureDetector';

import { driveAnimated } from './animated';

export * from 'react-native-gesture-handler/src/v3/detectors/common';

export function AnimatedNativeDetector({ onGestureHandlerAnimatedEvent: animatedEvent, ...props }) {
  const receive = useCallback(
    (event) => {
      if (animatedEvent?.__isNative) driveAnimated(animatedEvent, event);
      else (animatedEvent?.__getHandler?.() ?? animatedEvent)?.(event);
    },
    [animatedEvent],
  );
  return <HostGestureDetector {...props} onGestureHandlerAnimatedEvent={receive} />;
}
