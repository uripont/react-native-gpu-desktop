import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ScrollView, StyleSheet, Text, View } from 'react-native';

// The stress screen from bench/WORKLOAD.md: four scenes that each load one
// part of a UI toolkit every frame, and a last one where nothing moves. Only
// react-native primitives, so the same file runs on every host.

const SCENE_MS = 10000;
const SKIP_MS = 2000; // a scene's start and end are left out of its numbers
const COLORS = ['#3B6FE0', '#E0643B', '#2FA36B', '#B04AD0', '#D9A21B', '#1C9FB8'];

const times = (n, make) => Array.from({ length: n }, (_, i) => make(i));

// 600 small views, each moved every frame.
function Views({ t }) {
  return times(600, (i) => (
    <View
      key={i}
      style={[
        styles.dot,
        {
          backgroundColor: COLORS[i % COLORS.length],
          transform: [
            { translateX: 386 + 370 * Math.sin(t / 900 + i * 0.37) },
            { translateY: 256 + 240 * Math.cos(t / 1100 + i * 0.53) },
          ],
        },
      ]}
    />
  ));
}

// 300 numbers, each different every frame.
function Numbers({ t }) {
  return times(25, (row) => (
    <View key={row} style={styles.numbers}>
      {times(12, (column) => {
        const value = 500 + 499 * Math.sin(t / 700 + row * 1.3 + column * 0.7);
        return (
          <Text key={column} style={[styles.number, value > 500 ? styles.up : styles.down]}>
            {value.toFixed(2)}
          </Text>
        );
      })}
    </View>
  ));
}

// 1,000 rows that are all mounted, scrolled every frame. React renders them once.
function Scroll({ t }) {
  const list = useRef(null);
  const rows = useMemo(
    () => times(1000, (i) => (
      <View key={i} style={styles.item}>
        <View style={[styles.avatar, { backgroundColor: COLORS[i % COLORS.length] }]} />
        <View style={styles.itemText}>
          <Text style={styles.itemTitle}>{`Conversation ${i + 1}`}</Text>
          <Text style={styles.itemBody}>The quick brown fox jumps over the lazy dog, again and again.</Text>
        </View>
        <Text style={styles.badge}>{(i * 7) % 90}</Text>
      </View>
    )),
    [],
  );
  useEffect(() => {
    // 3,000 points a second, down and back up.
    const at = (t * 3) % 60000;
    list.current?.scrollTo({ y: at < 30000 ? at : 60000 - at, animated: false });
  }, [t]);
  return <ScrollView ref={list} style={styles.scroll}>{rows}</ScrollView>;
}

// 60 large see-through cards with rounded corners, borders and shadows, that
// turn and grow over each other.
function Layers({ t }) {
  return times(60, (i) => (
    <View
      key={i}
      style={[
        styles.layer,
        {
          backgroundColor: COLORS[i % COLORS.length],
          transform: [
            { translateX: 270 + 260 * Math.sin(t / 1500 + i * 0.9) },
            { translateY: 170 + 160 * Math.cos(t / 1300 + i * 0.6) },
            { rotate: `${(t / 40 + i * 6) % 360}deg` },
            { scale: 0.8 + 0.3 * Math.sin(t / 800 + i) },
          ],
        },
      ]}
    >
      <Text style={styles.layerText}>{`Layer ${i + 1}`}</Text>
    </View>
  ));
}

const SCENES = [
  ['views', '600 moving views', Views],
  ['text', '300 changing numbers', Numbers],
  ['scroll', 'Scrolling 1,000 rows', Scroll],
  ['layers', '60 translucent layers', Layers],
];

const log = (line) => (globalThis.benchLog ?? console.log)(line);

// Frame times of the scene that runs, without its first and last 2 seconds.
function report(name, stamps) {
  const gaps = stamps.slice(1).map((stamp, i) => stamp - stamps[i]).sort((a, b) => a - b);
  const span = stamps[stamps.length - 1] - stamps[0];
  const p99 = gaps[Math.floor(gaps.length * 0.99)];
  log(`bench-scene ${name} frames=${gaps.length} ms=${Math.round(span)} p99=${p99.toFixed(1)}`);
}

export default function Stress() {
  const [now, setNow] = useState({ scene: 0, t: 0 });

  useEffect(() => {
    let start = null;
    let running = 0;
    let stamps = [];
    let id;
    const frame = (time) => {
      if (start === null) start = time;
      const elapsed = time - start;
      const scene = Math.min(Math.floor(elapsed / SCENE_MS), SCENES.length);
      const t = elapsed - scene * SCENE_MS;
      if (scene !== running) {
        if (stamps.length > 2) report(SCENES[running][0], stamps);
        stamps = [];
        running = scene;
      }
      setNow({ scene, t });
      if (scene === SCENES.length) return; // the last scene: nothing moves
      if (t >= SKIP_MS && t <= SCENE_MS - SKIP_MS) stamps.push(time);
      id = requestAnimationFrame(frame);
    };
    id = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(id);
  }, []);

  const [, title, Scene] = SCENES[now.scene] ?? ['idle', 'Nothing moves', null];
  return (
    <View style={styles.root}>
      <Text style={styles.title}>{title}</Text>
      <View style={styles.stage}>{Scene ? <Scene t={now.t} /> : null}</View>
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: '#F4F5F7' },
  title: { fontSize: 20, lineHeight: 28, fontWeight: 'bold', color: '#1B1F24', paddingHorizontal: 24, paddingVertical: 12 },
  stage: { flex: 1, overflow: 'hidden' },
  dot: { position: 'absolute', left: 0, top: 0, width: 16, height: 16, borderRadius: 5 },
  numbers: { flexDirection: 'row', height: 21, paddingHorizontal: 24 },
  number: { flex: 1, fontSize: 13, textAlign: 'right' },
  up: { color: '#1F7A4D' },
  down: { color: '#B3402A' },
  scroll: { flex: 1 },
  item: {
    flexDirection: 'row', alignItems: 'center', height: 56, marginHorizontal: 24, marginBottom: 8,
    paddingHorizontal: 12, backgroundColor: '#FFFFFF', borderRadius: 8, borderWidth: 1, borderColor: '#DDE1E7',
  },
  avatar: { width: 32, height: 32, borderRadius: 16 },
  itemText: { flex: 1, marginLeft: 12 },
  itemTitle: { fontSize: 14, fontWeight: 'bold', color: '#1B1F24' },
  itemBody: { fontSize: 12, color: '#5B6470' },
  badge: { fontSize: 12, color: '#3B6FE0' },
  layer: {
    position: 'absolute', left: 0, top: 0, width: 260, height: 180, borderRadius: 24, opacity: 0.5,
    borderWidth: 2, borderColor: '#FFFFFF', padding: 16,
    shadowColor: '#000000', shadowOpacity: 0.3, shadowRadius: 12, shadowOffset: { width: 0, height: 6 },
  },
  layerText: { fontSize: 16, fontWeight: 'bold', color: '#FFFFFF' },
});
