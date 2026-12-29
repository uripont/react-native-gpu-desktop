// react-native-gesture-handler/src/v3/detectors/HostGestureDetector: the
// native component that attaches handlers to views. The one for the web
// attaches them here too, given the views that virtual detectors name.
import { useMemo } from 'react';
import HostGestureDetector from 'react-native-gesture-handler/src/v3/detectors/HostGestureDetector.web';

export default function HostDetector({ virtualChildren, ...props }) {
  const children = useMemo(
    () => virtualChildren?.map((child) => ({ ...child, viewRef: { current: child.viewTag } })),
    [virtualChildren],
  );
  return <HostGestureDetector {...props} virtualChildren={children} />;
}
