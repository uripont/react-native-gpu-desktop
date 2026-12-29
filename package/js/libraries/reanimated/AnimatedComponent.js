// react-native-reanimated/src/createAnimatedComponent/AnimatedComponent,
// with the `entering` and `layout` animations that its native module or the
// browser runs. Both start before the frame that shows the change, so a view
// is never seen where the animation ends.
//
// The size of a view changes at once, and a view that is removed is gone
// before an `exiting` animation could show, so only its callback runs.
import { Dimensions, StyleSheet } from 'react-native';
import { withStyleAnimation } from 'react-native-reanimated/src/animation';
import { maybeBuild } from 'react-native-reanimated/src/animationBuilder';
import AnimatedComponent from 'react-native-reanimated/src/createAnimatedComponent/AnimatedComponent';
import { makeMutable } from 'react-native-reanimated/src/mutables';

import { hostOf } from './refs';

const LISTENER = 1;

function frameOf(component) {
  let frame = null;
  hostOf({ current: component._componentRef })?.measure?.((x, y, width, height, pageX, pageY) => {
    frame = { x, y, width, height, pageX, pageY };
  });
  return frame;
}

/** What an animation is given to compute its start and end from. */
function valuesFor(target, current) {
  const { width: windowWidth, height: windowHeight } = Dimensions.get('window');
  const values = { windowWidth, windowHeight };
  for (const [name, frame] of Object.entries({ target, current })) {
    values[`${name}OriginX`] = frame.x;
    values[`${name}OriginY`] = frame.y;
    values[`${name}Width`] = frame.width;
    values[`${name}Height`] = frame.height;
    values[`${name}GlobalOriginX`] = frame.pageX;
    values[`${name}GlobalOriginY`] = frame.pageY;
    values[`${name}BorderRadius`] = 0;
  }
  return values;
}

// React Native's development build does not take null for a transform.
const cleared = (key) => (key === 'transform' ? [] : null);

export default class DesktopAnimatedComponent extends AnimatedComponent {
  /** The running animation: its value, and how far the view is from its place. */
  _running = null;
  _frame = null;

  componentDidMount() {
    super.componentDidMount();
    const { entering, layout } = this.props;
    if (!entering && !layout) return;
    this._frame = frameOf(this);
    if (entering && this._frame && !this.context?.current) {
      this._animate(entering, valuesFor(this._frame, this._frame));
    }
  }

  componentDidUpdate(...args) {
    super.componentDidUpdate(...args);
    const { layout } = this.props;
    if (!layout) return;
    const from = this._frame;
    const to = frameOf(this);
    this._frame = to;
    if (!from || !to || (from.x === to.x && from.y === to.y)) return;
    const { dx = 0, dy = 0 } = this._running ?? {};
    const start = { ...from, x: from.x + dx, y: from.y + dy, pageX: from.pageX + dx, pageY: from.pageY + dy };
    this._animate(layout, valuesFor(to, start));
  }

  componentWillUnmount() {
    super.componentWillUnmount();
    this._stop();
    this.props.exiting?.callbackV?.(true);
  }

  _animate(animationOrBuilder, values) {
    this._stop();
    const { initialValues, animations, callback } = maybeBuild(animationOrBuilder)(values);
    const value = makeMutable(initialValues);
    const running = { value };
    this._running = running;

    const show = ({ originX, originY, width, height, ...style }) => {
      running.dx = originX === undefined ? 0 : originX - values.targetOriginX;
      running.dy = originY === undefined ? 0 : originY - values.targetOriginY;
      if (running.dx || running.dy) {
        style.transform = [{ translateX: running.dx }, { translateY: running.dy }, ...(style.transform ?? [])];
      }
      running.keys = Object.keys(style);
      this._show(style);
    };
    show(initialValues);
    value.addListener(LISTENER, () => show(value.value));

    const animation = withStyleAnimation(animations);
    animation.callback = (finished) => {
      if (finished && this._running === running) this._stop();
      callback?.(finished ?? false);
    };
    value.value = animation;
  }

  /** The view has its own style again. */
  _stop() {
    const running = this._running;
    if (!running) return;
    this._running = null;
    running.value.removeListener(LISTENER);
    const own = StyleSheet.flatten(this.props.style) ?? {};
    this._show(Object.fromEntries(running.keys.map((key) => [key, own[key] ?? cleared(key)])));
  }

  _show(style) {
    hostOf({ current: this._componentRef })?.setNativeProps?.({ style });
  }
}
