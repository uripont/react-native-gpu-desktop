// react-native-pager-view's native component, RNCViewPager, drawn in JavaScript
// over Views and the responder props. The library's own PagerView.tsx and
// usePagerView.ts drive it through the same commands and events as on iOS.
//
// The pages sit side by side in a strip moved by a percentage of the pager's
// size, not by pixels, so the first frame already shows initialPage, before
// any layout has been measured.
import { Children, useImperativeHandle, useRef, useState } from 'react';
import { StyleSheet, View } from 'react-native';

// Pixels a touch must move before it is a drag, and the time a snap takes.
const SWIPE_SLOP = 6;
const SETTLE_MS = 250;

const clamp = (n, low, high) => Math.min(high, Math.max(low, n));

// PagerView.tsx calls these with its ref to the component below. Declared
// without `export` because the bundler reserves that name for codegen's output.
const commands = {
  setPage: (pager, page) => pager.setPage(page),
  setPageWithoutAnimation: (pager, page) => pager.setPageWithoutAnimation(page),
  setScrollEnabledImperatively: (pager, enabled) => pager.setScrollEnabledImperatively(enabled),
};

export default function RNCViewPager({
  ref,
  children,
  style,
  testID,
  initialPage = 0,
  scrollEnabled = true,
  orientation = 'horizontal',
  layoutDirection = 'ltr',
  onPageScroll,
  onPageSelected,
  onPageScrollStateChanged,
  onMoveShouldSetResponderCapture,
}) {
  const pages = Children.toArray(children);
  const last = Math.max(0, pages.length - 1);
  const vertical = orientation === 'vertical';
  // In a right-to-left layout the next page is to the left.
  const dir = !vertical && layoutDirection === 'rtl' ? -1 : 1;
  const along = vertical ? 'top' : 'left';

  const [size, setSize] = useState({ width: 0, height: 0 });
  const length = vertical ? size.height : size.width;
  const [position, setPosition] = useState(() => clamp(initialPage, 0, last));
  // The position, read by gestures and the snap; and the page last reported selected.
  const at = useRef(position);
  const selected = useRef(position);
  const frame = useRef(0);
  const touch = useRef(null);

  // The prop sets it, and setScrollEnabled can change it until the prop does.
  const [enabled, setEnabled] = useState(scrollEnabled);
  const [seenEnabled, setSeenEnabled] = useState(scrollEnabled);
  if (scrollEnabled !== seenEnabled) {
    setSeenEnabled(scrollEnabled);
    setEnabled(scrollEnabled);
  }

  // Moves to a position, a page index that is fractional between two pages.
  const show = (p) => {
    at.current = p;
    setPosition(p);
    const page = Math.floor(p);
    onPageScroll?.({ nativeEvent: { position: page, offset: p - page } });
  };
  const reportState = (pageScrollState) => onPageScrollStateChanged?.({ nativeEvent: { pageScrollState } });
  const select = (page) => {
    if (page === selected.current) return;
    selected.current = page;
    onPageSelected?.({ nativeEvent: { position: page } });
  };
  const finish = (page) => {
    select(page);
    reportState('idle');
  };
  // Eases from where the pager is to a page, reporting each step.
  const settle = (to, done) => {
    cancelAnimationFrame(frame.current);
    const from = at.current;
    const start = Date.now();
    const step = () => {
      const t = Math.min(1, (Date.now() - start) / SETTLE_MS);
      show(from + (to - from) * (1 - (1 - t) ** 3));
      if (t < 1) frame.current = requestAnimationFrame(step);
      else done();
    };
    step();
  };
  const goTo = (page, animated) => {
    const to = clamp(page, 0, last);
    if (!animated) {
      cancelAnimationFrame(frame.current);
      show(to);
      select(to);
      return;
    }
    reportState('settling');
    settle(to, () => finish(to));
  };

  useImperativeHandle(ref, () => ({
    setPage: (page) => goTo(page, true),
    setPageWithoutAnimation: (page) => goTo(page, false),
    setScrollEnabledImperatively: setEnabled,
  }));

  // A touch's start is seen whichever child it reaches, so the pager can tell a drag
  // from a tap, and claims the touch only once it has moved far enough along its axis.
  const onTouchStart = ({ nativeEvent: { pageX, pageY } }) => {
    touch.current = { x: pageX, y: pageY };
    return false;
  };
  const onMoveShouldSetResponder = ({ nativeEvent: { pageX, pageY } }) => {
    const t = touch.current;
    if (!enabled || !t || !length) return false;
    const main = vertical ? pageY - t.y : pageX - t.x;
    const cross = vertical ? pageX - t.x : pageY - t.y;
    return Math.abs(main) > SWIPE_SLOP && Math.abs(main) > Math.abs(cross);
  };
  // The drag starts from the point where the pager takes the touch.
  const onGrant = ({ nativeEvent: { pageX, pageY } }) => {
    cancelAnimationFrame(frame.current);
    touch.current = { x: pageX, y: pageY, page: at.current, d: 0 };
    reportState('dragging');
  };
  const onMove = ({ nativeEvent: { pageX, pageY } }) => {
    const t = touch.current;
    t.d = vertical ? pageY - t.y : pageX - t.x;
    // Dragging towards the next page moves the content back.
    show(clamp(t.page - (dir * t.d) / length, 0, last));
  };
  const onRelease = () => {
    const t = touch.current;
    touch.current = null;
    if (!t) return;
    // A swipe past a sixth of the pager turns one page; a shorter one goes back.
    const turn = Math.abs(t.d) > length / 6 ? -dir * Math.sign(t.d) : 0;
    // A drag can start between two pages, while the last one still settles.
    const to = turn ? clamp(Math.round(t.page) + turn, 0, last) : clamp(Math.round(at.current), 0, last);
    reportState('settling');
    settle(to, () => finish(to));
  };

  // Pages are laid out as percentages of the pager, and the strip is shifted by
  // the position, so the first frame is right before any size is known.
  const fill = { position: 'absolute', top: 0, left: 0, width: '100%', height: '100%' };
  const shown = clamp(position, 0, last);

  return (
    <View
      testID={testID}
      style={[styles.pager, style]}
      onLayout={({ nativeEvent: { layout } }) => setSize(layout)}
      onStartShouldSetResponderCapture={onTouchStart}
      onMoveShouldSetResponder={onMoveShouldSetResponder}
      onMoveShouldSetResponderCapture={onMoveShouldSetResponderCapture}
      onResponderGrant={onGrant}
      onResponderMove={onMove}
      onResponderRelease={onRelease}
      onResponderTerminate={onRelease}
      onResponderTerminationRequest={() => false}>
      <View style={{ ...fill, [along]: `${-shown * dir * 100}%` }}>
        {pages.map((page, i) => (
          <View key={page.key} style={{ ...fill, [along]: `${i * dir * 100}%` }}>
            {page}
          </View>
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  pager: { overflow: 'hidden' },
});

export { commands as Commands };
