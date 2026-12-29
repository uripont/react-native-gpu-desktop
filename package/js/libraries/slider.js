// @react-native-community/slider's native component, RNCSlider, drawn in
// JavaScript: a track with its filled part, and a round thumb. The library's
// own Slider.js wraps it as it does on iOS, sizing it and passing the value,
// the sliding events and the responder props, which are used here.
import { useRef, useState } from 'react';
import { StyleSheet, View } from 'react-native';

const TRACK_HEIGHT = 4;
// The library's own THUMB_SIZE.
const THUMB_SIZE = 20;

const clamp = (n, low, high) => Math.min(high, Math.max(low, n));

export default function RNCSlider({
  ref,
  value,
  minimumValue = 0,
  maximumValue = 1,
  step = 0,
  lowerLimit = -Infinity,
  upperLimit = Infinity,
  inverted = false,
  disabled = false,
  thumbSize = THUMB_SIZE,
  minimumTrackTintColor = '#007aff',
  maximumTrackTintColor = '#d8d8d8',
  thumbTintColor = '#ffffff',
  style,
  testID,
  accessibilityLabel,
  accessibilityState,
  onRNCSliderValueChange,
  onRNCSliderSlidingStart,
  onRNCSliderSlidingComplete,
  onRNCSliderAccessibilityAction,
}) {
  const span = maximumValue - minimumValue;
  // Snapped to the step when there is one, and kept within the limits.
  const fit = (v) => {
    const low = Math.max(minimumValue, lowerLimit);
    const high = Math.min(maximumValue, upperLimit);
    const snapped = step > 0 ? minimumValue + Math.round((v - minimumValue) / step) * step : v;
    return Number(clamp(snapped, low, high).toFixed(10));
  };

  const [size, setSize] = useState({ width: 0, height: 0 });
  const [current, setCurrent] = useState(() => fit(value ?? 0));
  // A new `value` moves the thumb, and the same one again does not undo a drag.
  // The library passes undefined for 0.
  const [seen, setSeen] = useState(value);
  if (value !== seen) {
    setSeen(value);
    setCurrent(fit(value ?? 0));
  }

  const drag = useRef(0);
  // The thumb's centre travels this far; the track is as long as the view, less a thumb.
  const length = Math.max(0, size.width - thumbSize);
  const fraction = span > 0 ? clamp((current - minimumValue) / span, 0, 1) : 0;
  // Where the thumb is, as a fraction from the left: `inverted` mirrors the view.
  const pos = inverted ? 1 - fraction : fraction;

  const valueAt = (x) => {
    const f = length > 0 ? clamp((x - thumbSize / 2) / length, 0, 1) : 0;
    return fit(minimumValue + (inverted ? 1 - f : f) * span);
  };
  const setValue = (v) => {
    if (v === current) return;
    setCurrent(v);
    onRNCSliderValueChange?.({ nativeEvent: { value: v, fromUser: true } });
  };

  // The children ignore pointer events, so `x` is measured from this view.
  const onGrant = ({ nativeEvent: { locationX: x } }) => {
    const centre = thumbSize / 2 + pos * length;
    // A press on the thumb keeps its grip; elsewhere on the track, the thumb jumps there.
    const onThumb = Math.abs(x - centre) <= thumbSize / 2;
    drag.current = onThumb ? x - centre : 0;
    onRNCSliderSlidingStart?.({ nativeEvent: { value: current } });
    if (!onThumb) setValue(valueAt(x));
  };
  const onMove = ({ nativeEvent: { locationX: x } }) => setValue(valueAt(x - drag.current));
  const onRelease = () => onRNCSliderSlidingComplete?.({ nativeEvent: { value: current } });

  // Screen readers and the arrow keys move the value by the step, or else a
  // tenth of the range.
  const by = step || span / 10;
  const adjust = (event) => {
    setValue(fit(event.nativeEvent.actionName === 'increment' ? current + by : current - by));
    onRNCSliderAccessibilityAction?.(event);
  };
  const forward = inverted ? -by : by;
  const onKeyDown = (event) => {
    const next = {
      ArrowLeft: current - forward,
      ArrowRight: current + forward,
      ArrowDown: current - by,
      ArrowUp: current + by,
      Home: minimumValue,
      End: maximumValue,
    }[event.nativeEvent.key];
    if (next === undefined || disabled) return;
    event.preventDefault();
    onRNCSliderSlidingStart?.({ nativeEvent: { value: current } });
    setValue(fit(next));
    onRNCSliderSlidingComplete?.({ nativeEvent: { value: fit(next) } });
  };

  return (
    <View
      ref={ref}
      testID={testID}
      accessible
      onKeyDown={onKeyDown}
      accessibilityLabel={accessibilityLabel}
      accessibilityRole="adjustable"
      accessibilityState={{ ...accessibilityState, disabled }}
      accessibilityValue={{ min: minimumValue, max: maximumValue, now: current }}
      accessibilityActions={[{ name: 'increment' }, { name: 'decrement' }]}
      onAccessibilityAction={adjust}
      onLayout={({ nativeEvent: { layout } }) => setSize(layout)}
      onStartShouldSetResponder={() => !disabled}
      onResponderTerminationRequest={() => false}
      onResponderGrant={onGrant}
      onResponderMove={onMove}
      onResponderRelease={onRelease}
      onResponderTerminate={onRelease}
      style={[styles.root, disabled && styles.disabled, style]}>
      <View
        pointerEvents="none"
        style={[
          styles.track,
          {
            top: (size.height - TRACK_HEIGHT) / 2,
            left: thumbSize / 2,
            width: length,
            backgroundColor: maximumTrackTintColor,
          },
        ]}>
        <View
          style={[
            styles.fill,
            {
              left: inverted ? pos * length : 0,
              width: (inverted ? 1 - pos : pos) * length,
              backgroundColor: minimumTrackTintColor,
            },
          ]}
        />
      </View>
      <View
        pointerEvents="none"
        style={[
          styles.thumb,
          {
            left: pos * length,
            top: (size.height - thumbSize) / 2,
            width: thumbSize,
            height: thumbSize,
            borderRadius: thumbSize / 2,
            backgroundColor: thumbTintColor,
          },
        ]}
      />
    </View>
  );
}

const styles = StyleSheet.create({
  // The library's default height on iOS.
  root: { height: 40 },
  disabled: { opacity: 0.4 },
  track: { position: 'absolute', height: TRACK_HEIGHT, borderRadius: TRACK_HEIGHT / 2, overflow: 'hidden' },
  fill: { position: 'absolute', top: 0, bottom: 0 },
  thumb: { position: 'absolute', borderWidth: 1, borderColor: '#c7c7cc' },
});
