import React, { useEffect, useRef, useState } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';

// The benchmark screen from bench/WORKLOAD.md. Only react-native primitives,
// so the same file runs under react-native-web for the browser-based hosts.

const BG = '#F4F5F7';
const TEXT = '#1B1F24';
const ACCENT = '#3B6FE0';
const TRACK = '#DDE1E7';
const RUN_MS = 30000;
const FEED_MAX = 12;

function pad2(n) {
  return String(n).padStart(2, '0');
}

function clock(date) {
  return `${pad2(date.getHours())}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`;
}

function StatCard({ label, value }) {
  return (
    <View style={styles.card}>
      <Text style={styles.cardLabel}>{label}</Text>
      <Text style={styles.cardValue}>{value}</Text>
    </View>
  );
}

export default function Dashboard() {
  const [paused, setPaused] = useState(false);
  const [fill, setFill] = useState(0.5); // meter fill, 0..1
  const [percent, setPercent] = useState(50); // meter value, whole percent
  const [peak, setPeak] = useState(0);
  const [uptime, setUptime] = useState(0); // whole seconds since first frame
  const [events, setEvents] = useState(0);
  const [feed, setFeed] = useState([]);

  const startRef = useRef(null); // timestamp of the first frame
  const peakRef = useRef(0);
  const countRef = useRef(0);
  const framesRef = useRef(0); // meter callbacks run so far, across pauses

  // Self-pause 30 s after mount, exactly as the Pause button does.
  useEffect(() => {
    const id = setTimeout(() => {
      const n = framesRef.current;
      const line = 'bench-paused frames=' + n; if (typeof globalThis.benchLog === 'function') globalThis.benchLog(line); else console.log(line);
      setPaused(true);
    }, RUN_MS);
    return () => clearTimeout(id);
  }, []);

  // Meter, once per frame, while running.
  useEffect(() => {
    if (paused) return undefined;
    let frameId;
    const frame = (t) => {
      framesRef.current += 1;
      if (startRef.current === null) startRef.current = t;
      const elapsed = t - startRef.current;
      const f = 0.5 + 0.5 * Math.sin((elapsed / 1000) * ((2 * Math.PI) / 2));
      const pct = Math.round(f * 100);
      setFill(f);
      setPercent(pct);
      if (pct > peakRef.current) {
        peakRef.current = pct;
        setPeak(pct);
      }
      setUptime(Math.floor(elapsed / 1000));
      frameId = requestAnimationFrame(frame);
    };
    frameId = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(frameId);
  }, [paused]);

  // Feed, one row per second, while running.
  useEffect(() => {
    if (paused) return undefined;
    const id = setInterval(() => {
      countRef.current += 1;
      const n = countRef.current;
      const text = `Event ${n} · ${clock(new Date())}`;
      setEvents(n);
      setFeed((rows) => [{ id: n, text }, ...rows].slice(0, FEED_MAX));
    }, 1000);
    return () => clearInterval(id);
  }, [paused]);

  const rate = uptime > 0 ? (events / uptime).toFixed(1) : '0.0';

  return (
    <View style={styles.root}>
      <View style={styles.header}>
        <Text style={styles.title}>Dashboard</Text>
        <Pressable onPress={() => setPaused((p) => !p)} style={styles.button}>
          <Text style={styles.buttonLabel}>{paused ? 'Resume' : 'Pause'}</Text>
        </Pressable>
      </View>

      <View style={styles.cards}>
        <StatCard label="Events" value={String(events)} />
        <StatCard label="Rate" value={rate} />
        <StatCard label="Peak" value={`${peak}%`} />
        <StatCard label="Uptime" value={`${uptime}s`} />
      </View>

      <View style={styles.meterBlock}>
        <View style={styles.track}>
          <View style={[styles.fill, { width: `${fill * 100}%` }]} />
        </View>
        <Text style={styles.meterValue}>{`${percent}%`}</Text>
      </View>

      <View style={styles.feed}>
        {feed.map((row) => (
          <View key={row.id} style={styles.row}>
            <Text style={styles.rowText}>{row.text}</Text>
          </View>
        ))}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  root: {
    flex: 1,
    backgroundColor: BG,
    padding: 24,
    gap: 16,
    overflow: 'hidden',
  },
  header: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
  },
  title: {
    fontSize: 24,
    fontWeight: 'bold',
    color: TEXT,
  },
  button: {
    paddingHorizontal: 12,
    paddingVertical: 6,
  },
  buttonLabel: {
    fontSize: 14,
    color: ACCENT,
  },
  cards: {
    flexDirection: 'row',
    gap: 16,
  },
  card: {
    flex: 1,
    backgroundColor: '#FFFFFF',
    borderRadius: 8,
    padding: 12,
  },
  cardLabel: {
    fontSize: 12,
    color: TEXT,
  },
  cardValue: {
    fontSize: 20,
    fontWeight: 'bold',
    color: TEXT,
  },
  meterBlock: {
    gap: 8,
  },
  track: {
    height: 12,
    borderRadius: 6,
    backgroundColor: TRACK,
    overflow: 'hidden',
  },
  fill: {
    height: 12,
    borderRadius: 6,
    backgroundColor: ACCENT,
  },
  meterValue: {
    fontSize: 14,
    color: TEXT,
  },
  feed: {
    gap: 4,
    overflow: 'hidden',
  },
  row: {
    backgroundColor: '#FFFFFF',
    borderRadius: 6,
    padding: 8,
  },
  rowText: {
    fontSize: 14,
    color: TEXT,
  },
});
