// react-native-reanimated/src/hook/useScrollOffset: its native module or
// the browser hears a view's scroll events without a prop on the view.
// React Native tells its raw event emitter of every event.
import { useEffect, useRef } from 'react';
import RawEventEmitter from 'react-native/Libraries/Core/RawEventEmitter';
import { useSharedValue } from 'react-native-reanimated/src/hook/useSharedValue';

import { hostOf } from './refs';

export function useScrollOffset(animatedRef, providedOffset) {
  const ownOffset = useSharedValue(0);
  const offset = useRef(providedOffset ?? ownOffset).current;

  useEffect(
    () =>
      animatedRef?.observe(() => {
        const listener = RawEventEmitter.addListener('topScroll', ({ nativeEvent }) => {
          if (nativeEvent.target !== hostOf(animatedRef)?.__nativeTag) return;
          const { x, y } = nativeEvent.contentOffset;
          offset.value = x === 0 ? y : x;
        });
        return () => listener.remove();
      }),
    [animatedRef, offset],
  );

  return offset;
}
