// react-native-reanimated and react-native-gesture-handler.
import { useEffect, useState } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';
import { Gesture, GestureDetector } from 'react-native-gesture-handler';
import Animated, {
  FadeIn,
  FadeOut,
  interpolateColor,
  LinearTransition,
  useAnimatedStyle,
  useSharedValue,
  withSpring,
  withTiming,
} from 'react-native-reanimated';
import { scheduleOnRN } from 'react-native-worklets';

import { report, Row } from '../Row';

function Timed() {
  const progress = useSharedValue(0);
  useEffect(() => {
    progress.value = withTiming(1, { duration: 200 }, (finished) => scheduleOnRN(report, `animated ${finished}`));
  }, [progress]);
  const style = useAnimatedStyle(() => ({
    width: 60 + progress.value * 200,
    backgroundColor: interpolateColor(progress.value, [0, 1], ['tomato', 'royalblue']),
  }));
  return <Animated.View style={[styles.box, style]} />;
}

function Dragged() {
  const x = useSharedValue(0);
  const pan = Gesture.Pan()
    .onChange((event) => {
      x.value += event.changeX;
    })
    .onEnd(() => {
      scheduleOnRN(report, x.value > 100 ? 'dragged' : `dragged only ${x.value}`);
      x.value = withSpring(0);
    });
  const style = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }] }));
  return (
    <GestureDetector gesture={pan}>
      <Animated.View style={[styles.box, styles.dragged, style]} />
    </GestureDetector>
  );
}

function Rearranged() {
  const [items, setItems] = useState(['one', 'two', 'three']);
  return items.map((item) => (
    <Animated.View
      key={item}
      entering={FadeIn}
      exiting={FadeOut.withCallback((finished) => scheduleOnRN(report, `left ${finished}`))}
      layout={LinearTransition}
    >
      <Pressable style={[styles.box, styles.item]} onPress={() => setItems(items.filter((other) => other !== item))}>
        <Text>{item}</Text>
      </Pressable>
    </Animated.View>
  ));
}

export default function Motion() {
  return (
    <View>
      <Row name="timing">
        <Timed />
      </Row>
      <Row name="pan gesture">
        <Dragged />
      </Row>
      <Row name="layout animations">
        <Rearranged />
      </Row>
    </View>
  );
}

const styles = StyleSheet.create({
  box: { height: 50, width: 60, borderRadius: 10 },
  dragged: { backgroundColor: 'seagreen' },
  item: { width: 90, alignItems: 'center', justifyContent: 'center', backgroundColor: '#dde4ff' },
});
