// The page of dev/gestures-check.mjs: one row of 50 points per kind of
// gesture, each of which logs what it recognised. Version 3 of
// gesture-handler has more rows; what both have comes first.
import { useRef } from 'react';
import { Animated as RNAnimated, AppRegistry, PanResponder, Pressable, View } from 'react-native';
import * as Handler from 'react-native-gesture-handler';
import ReanimatedSwipeable from 'react-native-gesture-handler/ReanimatedSwipeable';
import Animated, { useAnimatedStyle, useSharedValue } from 'react-native-reanimated';

const { Gesture, GestureDetector } = Handler;
const log = (what) => console.log(`gesture: ${what}`);
const box = { width: 100, height: 50, backgroundColor: 'tomato' };

/** Reports where a view ended up, which its props do not say. */
const reportPlace = (ref, name) => ref.current.measure((x, y, width, height, pageX) => log(`${name} at ${Math.round(pageX)}`));

function Builder() {
  const ref = useRef(null);
  const x = useSharedValue(0);
  const style = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }] }));
  const done = () => setTimeout(() => reportPlace(ref, 'pan'), 100);
  const pan = Gesture.Pan()
    .minDistance(10)
    .onUpdate((e) => {
      x.value = e.translationX;
    })
    .onEnd(done);
  const tap = Gesture.Tap().onEnd(() => log('tap'));
  return (
    <GestureDetector gesture={Gesture.Race(pan, tap)}>
      <Animated.View ref={ref} style={[box, style]} />
    </GestureDetector>
  );
}

function Hover() {
  const hover = Gesture.Hover()
    .onBegin(() => log('hover in'))
    .onFinalize(() => log('hover out'));
  const hold = Gesture.LongPress()
    .minDuration(100)
    .onStart(() => log('long press'));
  return (
    <GestureDetector gesture={Gesture.Simultaneous(hover, hold)}>
      <View style={box} />
    </GestureDetector>
  );
}

function NativeAnimated() {
  const x = useRef(new RNAnimated.Value(0)).current;
  const done = (e) => {
    if (e.nativeEvent.state === Handler.State.END) log('component dragged');
  };
  return (
    <Handler.PanGestureHandler
      minDist={10}
      onGestureEvent={RNAnimated.event([{ nativeEvent: { translationX: x } }], { useNativeDriver: true })}
      onHandlerStateChange={done}
    >
      <RNAnimated.View style={[box, { transform: [{ translateX: x }] }]} />
    </Handler.PanGestureHandler>
  );
}

function Responder() {
  const { panHandlers } = useRef(
    PanResponder.create({
      onStartShouldSetPanResponder: () => true,
      onPanResponderRelease: (_, { dx }) => log(`responder moved ${Math.round(dx)}`),
    }),
  ).current;
  return <View {...panHandlers} style={box} />;
}

const Swipeable = () => (
  <ReanimatedSwipeable
    renderRightActions={() => <View style={{ width: 80 }} />}
    onSwipeableOpen={() => log('swiped open')}
    onSwipeableClose={() => log('swiped closed')}
  >
    <Pressable onPress={() => log('row pressed')} style={{ height: 50, backgroundColor: 'azure' }} />
  </ReanimatedSwipeable>
);

const rows = [
  Builder,
  Hover,
  NativeAnimated,
  Responder,
  () => <Handler.RectButton onPress={() => log('button')} style={box} />,
  () => <Handler.TouchableOpacity onPress={() => log('touchable')} style={box} />,
  () => <Handler.Pressable onPress={() => log('pressable')} style={box} />,
  Swipeable,
];

if (Handler.usePanGesture) {
  rows.push(
    function HookPan() {
      const ref = useRef(null);
      const x = useSharedValue(0);
      const style = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }] }));
      const pan = Handler.usePanGesture({
        minDistance: 10,
        onUpdate: (e) => {
          'worklet';
          x.value = e.translationX;
        },
        onDeactivate: () => setTimeout(() => reportPlace(ref, 'hook'), 100),
      });
      return (
        <GestureDetector gesture={pan}>
          <Animated.View ref={ref} style={[box, style]} />
        </GestureDetector>
      );
    },
    function Virtual() {
      const tap = Handler.useTapGesture({ onDeactivate: () => log('virtual tap') });
      return (
        <Handler.InterceptingGestureDetector>
          <View style={{ height: 50 }}>
            <Handler.VirtualGestureDetector gesture={tap}>
              <View style={box} />
            </Handler.VirtualGestureDetector>
          </View>
        </Handler.InterceptingGestureDetector>
      );
    },
    () => (
      <Handler.Touchable onHoverIn={() => log('new touchable hover')} onPress={() => log('new touchable')} style={box} />
    ),
  );
}

const Page = () => (
  <Handler.GestureHandlerRootView style={{ flex: 1, backgroundColor: 'white' }}>
    {rows.map((Row, index) => (
      <View key={index} style={{ height: 50 }}>
        <Row />
      </View>
    ))}
  </Handler.GestureHandlerRootView>
);

console.log(`gesture: ${rows.length} rows`);
AppRegistry.registerComponent('rngpu', () => Page);
