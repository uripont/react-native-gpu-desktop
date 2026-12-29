// The native view of expo-linear-gradient and react-native-linear-gradient,
// drawn with a CSS gradient. Both pass the points as fractions of the box
// (as [x, y] or {x, y}) and colors that processColor has read.
import * as React from 'react';
import { View } from 'react-native';
import { cssColor } from '../cssColor';

const point = (value, fallback) =>
  Array.isArray(value) ? value : value ? [value.x, value.y] : fallback;

/**
 * A CSS gradient runs along a line through the middle of the box, as long as
 * the box is in that direction; this places the stops of a gradient between
 * two points on it.
 */
function gradient({ colors, locations, from, to, width, height }) {
  const [dx, dy] = [(to[0] - from[0]) * width, (to[1] - from[1]) * height];
  const length = Math.hypot(dx, dy);
  if (!length) return undefined;
  const line = (Math.abs(dx) * width + Math.abs(dy) * height) / length;
  const along = ([x, y]) => (((x - 0.5) * width * dx + (y - 0.5) * height * dy) / length) / line + 0.5;
  const [start, end] = [along(from), along(to)];
  return [
    {
      type: 'linear-gradient',
      direction: `${90 + (Math.atan2(dy, dx) * 180) / Math.PI}deg`,
      colorStops: colors.map((color, i) => {
        const at = locations?.[i] ?? i / Math.max(1, colors.length - 1);
        return { color: cssColor(color), positions: [`${(start + at * (end - start)) * 100}%`] };
      }),
    },
  ];
}

export default function LinearGradientView({
  colors,
  locations,
  startPoint,
  endPoint,
  // react-native-linear-gradient's other way to say it, in CSS's own terms.
  useAngle,
  angle,
  angleCenter,
  onLayout,
  style,
  ...props
}) {
  const [size, setSize] = React.useState({ width: 1, height: 1 });
  let from = point(startPoint, [0.5, 0]);
  let to = point(endPoint, [0.5, 1]);
  if (useAngle) {
    const radians = ((angle - 90) * Math.PI) / 180;
    const [x, y] = [Math.cos(radians), Math.sin(radians)];
    const half = (Math.abs(x) * size.width + Math.abs(y) * size.height) / 2;
    const center = point(angleCenter, [0.5, 0.5]);
    const offset = [(x * half) / size.width, (y * half) / size.height];
    from = [center[0] - offset[0], center[1] - offset[1]];
    to = [center[0] + offset[0], center[1] + offset[1]];
  }
  // Straight down or across, the stops are the same in a box of any size.
  const straight = from[0] === to[0] || from[1] === to[1];
  const { width, height } = size;
  const image = React.useMemo(
    () => gradient({ colors, locations, from, to, width, height }),
    [colors, locations, ...from, ...to, width, height],
  );
  return (
    <View
      {...props}
      style={[style, { experimental_backgroundImage: image }]}
      onLayout={
        straight && !useAngle
          ? onLayout
          : (event) => {
              const { width: w, height: h } = event.nativeEvent.layout;
              if (w && h) setSize((old) => (old.width === w && old.height === h ? old : { width: w, height: h }));
              onLayout?.(event);
            }
      }
    />
  );
}
