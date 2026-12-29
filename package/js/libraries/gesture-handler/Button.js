// react-native-gesture-handler/src/components/GestureHandlerButton: the
// native button under RectButton, BaseButton and the touchables, whose
// presses a handler around it reports. From version 3 on a button may have a
// `handlerTag` instead: then it has its own handler, reports the presses
// itself, and shows them in its opacity, scale and underlay.
import { useEffect, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react';
import { Animated, Easing, StyleSheet, View } from 'react-native';
import { ActionType } from 'react-native-gesture-handler/src/ActionType';
import { PointerType } from 'react-native-gesture-handler/src/PointerType';

import GestureHandlerModule from './module';

/** What to call with a button's events, by the tag of its view, once it is mounted. */
const buttons = new Map();

export const isButton = (tag) => buttons.has(tag);
export const reportToButton = (tag, name, event) => buttons.get(tag)?.(name, event);

function useButton(ref, onEvent) {
  const view = useRef(null);
  const latest = useRef(onEvent);
  latest.current = onEvent;
  useImperativeHandle(ref, () => view.current, []);
  useLayoutEffect(() => {
    const tag = view.current.__nativeTag;
    buttons.set(tag, (name, event) => latest.current?.(name, event));
    return () => buttons.delete(tag);
  }, []);
  return view;
}

export function ButtonComponent(props) {
  return props.handlerTag === undefined ? <PlainButton {...props} /> : <ManagedButton {...props} />;
}

export default ButtonComponent;

function PlainButton({ ref, enabled, ...props }) {
  const view = useButton(ref);
  return <View ref={view} accessibilityRole="button" {...props} />;
}

function ManagedButton({
  ref,
  enabled = true,
  handlerTag,
  cancelOnLeave = true,
  gestureTestID,
  gestureHitSlop,
  hasLongPressHandler = false,
  longPressDuration = -1,
  tapAnimationInDuration = 50,
  tapAnimationOutDuration = 100,
  longPressAnimationOutDuration = tapAnimationOutDuration,
  hoverAnimationInDuration = 50,
  hoverAnimationOutDuration = 100,
  defaultOpacity = 1,
  activeOpacity = 1,
  hoverOpacity = defaultOpacity,
  defaultScale = 1,
  activeScale = 1,
  hoverScale = defaultScale,
  defaultUnderlayOpacity = 0,
  activeUnderlayOpacity = 0,
  hoverUnderlayOpacity = defaultUnderlayOpacity,
  underlayColor,
  onButtonPress,
  onButtonPressIn,
  onButtonPressOut,
  onButtonLongPress,
  onButtonHoverIn,
  onButtonHoverOut,
  onButtonInteractionFinished,
  style,
  children,
  ...rest
}) {
  const [pressed, setPressed] = useState(false);
  const [hovered, setHovered] = useState(false);
  const duration = useRef(0);
  const pressedAt = useRef(0);
  const release = useRef(null);

  const callbacks = { onButtonPress, onButtonPressIn, onButtonPressOut, onButtonLongPress, onButtonInteractionFinished };
  const view = useButton(ref, (name, event) => {
    if (name === 'onButtonPressIn') {
      clearTimeout(release.current);
      pressedAt.current = performance.now();
      duration.current = tapAnimationInDuration;
      setPressed(true);
    } else if (name === 'onButtonPressOut') {
      const held = performance.now() - pressedAt.current;
      // A quick tap is still seen to go in before it comes out.
      release.current = setTimeout(
        () => {
          const long = longPressDuration >= 0 && held >= longPressDuration;
          duration.current = long ? longPressAnimationOutDuration : tapAnimationOutDuration;
          setPressed(false);
        },
        Math.max(0, tapAnimationInDuration - held),
      );
    }
    callbacks[name]?.({ nativeEvent: event });
  });
  useEffect(() => () => clearTimeout(release.current), []);

  const { left = 0, top = 0, right = 0, bottom = 0 } = gestureHitSlop ?? {};
  const config = {
    enabled,
    shouldCancelWhenOutside: cancelOnLeave,
    shouldActivateOnStart: false,
    disallowInterruption: true,
    yieldsToContinuousGestures: true,
    testID: gestureTestID,
    hitSlop: gestureHitSlop ? [left, top, right, bottom, null, null] : null,
    hasLongPressHandler,
    longPressDuration,
  };
  const latestConfig = useRef(config);
  latestConfig.current = config;
  useLayoutEffect(() => {
    GestureHandlerModule.createGestureHandler('NativeViewGestureHandler', handlerTag, latestConfig.current);
    GestureHandlerModule.attachGestureHandler(handlerTag, view.current, ActionType.NONE, { current: {} });
    return () => GestureHandlerModule.dropGestureHandler(handlerTag);
  }, [handlerTag, view]);
  useLayoutEffect(() => {
    GestureHandlerModule.setGestureHandlerConfig(handlerTag, latestConfig.current);
  }, [
    handlerTag, enabled, cancelOnLeave, gestureTestID, left, top, right, bottom, hasLongPressHandler, longPressDuration,
  ]);

  const hover = (inside, callback) => (e) => {
    duration.current = inside ? hoverAnimationInDuration : hoverAnimationOutDuration;
    setHovered(inside);
    if (!enabled || !callback) return;
    const { clientX: absoluteX, clientY: absoluteY } = e.nativeEvent;
    const rect = view.current.getBoundingClientRect();
    callback({
      nativeEvent: {
        pointerInside: inside,
        x: absoluteX - rect.left,
        y: absoluteY - rect.top,
        absoluteX,
        absoluteY,
        numberOfPointers: 1,
        pointerType: PointerType.MOUSE,
      },
    });
  };

  const show = (active, over, normal) => (pressed ? active : hovered && enabled ? over : normal);
  const animate = enabled ? duration.current : 0;
  const opacity = useAnimated(show(activeOpacity, hoverOpacity, defaultOpacity), animate);
  const scale = useAnimated(show(activeScale, hoverScale, defaultScale), animate);
  const underlay = useAnimated(show(activeUnderlayOpacity, hoverUnderlayOpacity, defaultUnderlayOpacity), animate);
  const changes = (...values) => values.some((value) => value !== 1);
  const hasUnderlay = underlayColor != null && underlayColor !== 'transparent';
  return (
    <Animated.View
      accessibilityRole="button"
      {...rest}
      ref={view}
      onPointerEnter={hover(true, onButtonHoverIn)}
      onPointerLeave={hover(false, onButtonHoverOut)}
      style={[
        style,
        changes(activeOpacity, hoverOpacity, defaultOpacity) && { opacity },
        changes(activeScale, hoverScale, defaultScale) && { transform: [{ scale }] },
        hasUnderlay && styles.clipped,
      ]}>
      {hasUnderlay && (
        <Animated.View
          pointerEvents="none"
          style={[StyleSheet.absoluteFill, { backgroundColor: underlayColor, opacity: underlay }]}
        />
      )}
      {children}
    </Animated.View>
  );
}

function useAnimated(target, duration) {
  const [value] = useState(() => new Animated.Value(target));
  const shown = useRef(target);
  useEffect(() => {
    if (shown.current === target) return;
    shown.current = target;
    const easing = Easing.out(Easing.quad);
    Animated.timing(value, { toValue: target, duration, easing, useNativeDriver: true }).start();
  });
  return value;
}

const styles = StyleSheet.create({ clipped: { overflow: 'hidden' } });
