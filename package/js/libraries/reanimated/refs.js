// The functions of react-native-reanimated that act on an animated ref.
// Without its native module it has them for the DOM only; worklets run on
// the JavaScript thread here, so the ref itself answers.
import { dispatchCommand as dispatch } from 'react-native/Libraries/ReactNative/RendererProxy';

/** The host view behind an animated ref; null until it is mounted. */
const viewOf = (animatedRef) => animatedRef.current ?? null;

/** The host component a list or an animated component wraps. */
export const hostOf = (animatedRef) => {
  const view = viewOf(animatedRef);
  return view?.getNativeScrollRef?.() ?? view;
};

export function measure(animatedRef) {
  const host = hostOf(animatedRef);
  if (!host?.getBoundingClientRect) return null;
  let measured = null;
  // Answers before it returns: the shadow tree is on this thread.
  host.measure((x, y, width, height, pageX, pageY) => {
    measured = { x, y, width, height, pageX, pageY };
  });
  return measured;
}

export function scrollTo(animatedRef, x, y, animated) {
  const view = viewOf(animatedRef);
  // A list answers for its ScrollView.
  const scroller = view?.getScrollResponder?.() ?? view;
  scroller?.scrollTo?.({ x, y, animated });
}

export function setNativeProps(animatedRef, props) {
  const { style, ...rest } = props;
  hostOf(animatedRef)?.setNativeProps({ ...rest, style });
}

export function dispatchCommand(animatedRef, name, args = []) {
  const host = hostOf(animatedRef);
  if (host) dispatch(host, name, args);
}
