// ----------------------------------------------------------- 6 animated

import React from 'react';
import {Animated, Easing, Text, View} from 'react-native';
import {Button, Section} from './shared';
import {styles} from './styles';

function useDriver(useNative: boolean, restart: number): Animated.Value {
  const value = React.useRef(new Animated.Value(0)).current;
  React.useEffect(() => {
    value.setValue(0);
    const anim = Animated.loop(
      Animated.sequence([
        Animated.timing(value, {
          toValue: 1,
          duration: 1400,
          easing: Easing.inOut(Easing.quad),
          useNativeDriver: useNative,
        }),
        Animated.spring(value, {
          toValue: 0,
          friction: 4,
          tension: 40,
          useNativeDriver: useNative,
        }),
      ]),
    );
    anim.start();
    return () => anim.stop();
  }, [value, useNative, restart]);
  return value;
}

function AnimatedColumn({
  title,
  useNative,
  restart,
}: {
  title: string;
  useNative: boolean;
  restart: number;
}): React.JSX.Element {
  const v = useDriver(useNative, restart);
  const opacity = v.interpolate({inputRange: [0, 1], outputRange: [0.2, 1]});
  const translateX = v.interpolate({inputRange: [0, 1], outputRange: [0, 80]});
  const scale = v.interpolate({inputRange: [0, 1], outputRange: [0.6, 1.3]});
  const rotate = v.interpolate({
    inputRange: [0, 1],
    outputRange: ['0deg', '180deg'],
  });
  return (
    <View style={styles.animColumn}>
      <Text style={styles.sectionTitle}>{title}</Text>
      <Text style={styles.label}>opacity</Text>
      <Animated.View style={[styles.animBox, {opacity}]} />
      <Text style={styles.label}>translateX</Text>
      <View style={styles.animTrack}>
        <Animated.View
          style={[styles.animBox, {transform: [{translateX}]}]}
        />
      </View>
      <Text style={styles.label}>scale</Text>
      <View style={styles.animTrack}>
        <Animated.View style={[styles.animBox, {transform: [{scale}]}]} />
      </View>
      <Text style={styles.label}>rotate</Text>
      <View style={styles.animTrack}>
        <Animated.View style={[styles.animBox, {transform: [{rotate}]}]} />
      </View>
    </View>
  );
}

export function AnimatedScreen(): React.JSX.Element {
  const [restart, setRestart] = React.useState(0);
  const [useNative, setUseNative] = React.useState(false);
  // Opt-in, so the screen's screenshot does not depend on a frame's timing.
  const [mounted, setMounted] = React.useState(false);
  const [frames, setFrames] = React.useState(0);
  React.useEffect(() => {
    let alive = true;
    const loop = () => {
      if (!alive) {
        return;
      }
      setFrames(n => n + 1);
      requestAnimationFrame(loop);
    };
    const id = requestAnimationFrame(loop);
    return () => {
      alive = false;
      cancelAnimationFrame(id);
    };
  }, []);

  return (
    <View style={styles.screen}>
      <Section
        title="requestAnimationFrame"
        hint="the raw frame pump, independent of Animated">
        <Text style={styles.counterValue}>{frames}</Text>
        <Text style={styles.label}>frames since this screen mounted</Text>
      </Section>

      <Section
        title="Animated.timing / spring / loop"
        hint="both drivers: the JS driver updates props from JavaScript; useNativeDriver runs on React Native's C++ animated module in the host">
        <View style={styles.rowTop}>
          <Button
            label={mounted ? 'Unmount Animated' : 'Mount Animated columns'}
            tone={mounted ? 'bad' : 'accent'}
            onPress={() => setMounted(v => !v)}
          />
          <Button
            label={useNative ? 'useNativeDriver: true' : 'useNativeDriver: false'}
            tone="plain"
            onPress={() => setUseNative(v => !v)}
          />
          <Button label="Restart animations" tone="plain" onPress={() => setRestart(n => n + 1)} />
          <View style={styles.counterBox}>
            <Text style={styles.value}>mounted: {String(mounted)}</Text>
            <Text style={styles.value}>useNativeDriver: {String(useNative)}</Text>
            <Text style={styles.value}>restarts: {restart}</Text>
          </View>
        </View>
        {mounted ? (
          <View style={styles.animRow}>
            <AnimatedColumn
              title={`useNativeDriver: ${String(useNative)}`}
              useNative={useNative}
              restart={restart}
            />
            <AnimatedColumn
              title="useNativeDriver: false (reference)"
              useNative={false}
              restart={restart}
            />
          </View>
        ) : (
          <View style={styles.animPlaceholder}>
            <Text style={styles.label}>not mounted</Text>
          </View>
        )}
      </Section>
    </View>
  );
}
