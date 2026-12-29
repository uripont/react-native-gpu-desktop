import * as React from 'react';
import { Platform, useWindowDimensions } from 'react-native';
import { css, html } from 'react-strict-dom';
import { Button } from './Controls';

const SAMPLE_EVENTS = [
  'Deployment reached all instances',
  'Autoscaler added two instances',
  'Latency returned to its normal range',
  'Build pipeline finished',
  'Canary health check passed',
  'Traffic shifted to the new revision',
] as const;

type Note = { id: number; tick: number; text: string };

export function ActivityDemo({ active }: { active: boolean }) {
  const { width } = useWindowDimensions();
  const [paused, setPaused] = React.useState(false);
  const [tick, setTick] = React.useState(0);
  const [notes, setNotes] = React.useState<Note[]>([]);
  const [draft, setDraft] = React.useState('');
  const nextId = React.useRef(0);

  React.useEffect(() => {
    if (!active || paused) return;
    const timer = setInterval(() => setTick(value => value + 1), 1000);
    return () => clearInterval(timer);
  }, [active, paused]);

  function submitNote() {
    const text = draft.trim();
    if (!text) return;
    const note = { id: nextId.current++, tick, text };
    setNotes(current => [note, ...current]);
    setDraft('');
  }

  return (
    <html.div style={s.layout}>
      <html.div style={s.headingRow}>
        <html.div>
          <html.h2 style={s.heading}>Sample activity</html.h2>
          <html.p style={s.description}>Simulated fleet updates and local notes.</html.p>
        </html.div>
        <Button label={paused ? 'Resume feed' : 'Pause feed'} primary onPress={() => setPaused(value => !value)} />
      </html.div>

      <html.div style={s.metrics}>
        <Metric label="Requests / s" value={String(12408 + tick * 7).replace(/\B(?=(\d{3})+(?!\d))/g, ',')} compact={width < 620} />
        <Metric label="Feed time" value={formatTime(tick)} compact={width < 620} />
        <Metric label="Feed state" value={paused ? 'Paused' : 'Running'} compact={width < 620} />
      </html.div>

      <html.div style={s.feed}>
        <html.div style={s.inputRow}>
          <html.input
            style={s.input}
            aria-label="Activity note"
            placeholder="Write a note"
            value={draft}
            onChange={(event: React.ChangeEvent<HTMLInputElement>) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') submitNote();
            }}
          />
          <Button label="Add note" disabled={!draft.trim()} onPress={submitNote} />
        </html.div>

        {notes.map(note => <Event key={note.id} label="Note" text={note.text} tick={note.tick} />)}
        {Array.from({ length: Math.min(tick + 1, SAMPLE_EVENTS.length) }, (_, index) => {
          const time = tick - index;
          return <Event key={time} label="Sample" text={SAMPLE_EVENTS[time % SAMPLE_EVENTS.length]} tick={time} />;
        })}
      </html.div>
    </html.div>
  );
}

function formatTime(seconds: number) {
  const pair = (value: number) => String(value).padStart(2, '0');
  return `${pair(Math.floor(seconds / 60))}:${pair(seconds % 60)}`;
}

function Metric({ label, value, compact }: { label: string; value: string; compact: boolean }) {
  return (
    <html.div style={[s.metric, compact && s.metricCompact]}>
      <html.span style={s.description}>{label}</html.span>
      <html.span style={[s.value, compact && Platform.OS === 'web' && s.smallValue]}>{value}</html.span>
    </html.div>
  );
}

function Event({ label, text, tick }: { label: string; text: string; tick: number }) {
  return (
    <html.div style={s.event}>
      <html.span style={s.time}>{formatTime(tick)}</html.span>
      <html.span style={s.eventType}>{label}</html.span>
      <html.span style={s.eventText}>{text}</html.span>
    </html.div>
  );
}

const s = css.create({
  layout: { display: 'flex', flexDirection: 'column', gap: 16 },
  headingRow: { display: 'flex', flexDirection: 'row', flexWrap: 'wrap', justifyContent: 'space-between', alignItems: 'center', gap: 12 },
  heading: { color: '#edf2ee', fontSize: 21, fontWeight: 700, margin: 0 },
  description: { color: '#aebebd', fontSize: 13, margin: 0, lineHeight: 1.5 },
  metrics: { display: 'flex', flexDirection: 'row', gap: 8, flexWrap: 'wrap' },
  metric: {
    display: 'flex', flexDirection: 'column', gap: 6, flexGrow: 1, flexBasis: 0, minWidth: 105,
    padding: 16, borderRadius: 10, borderWidth: 1, borderStyle: 'solid', borderColor: '#303c43', backgroundColor: '#172025',
  },
  metricCompact: { padding: 10, minWidth: 84 },
  smallValue: { fontSize: 17 },
  value: { color: '#edf2ee', fontSize: 23, fontWeight: 700, fontVariant: 'tabular-nums' },
  feed: { borderWidth: 1, borderStyle: 'solid', borderColor: '#303c43', backgroundColor: '#172025', borderRadius: 10, overflow: 'hidden' },
  inputRow: { display: 'flex', flexDirection: 'row', alignItems: 'center', padding: 12, gap: 8 },
  input: {
    flexGrow: 1, flexShrink: 1, minWidth: 0, minHeight: 36, paddingLeft: 10, paddingRight: 10,
    backgroundColor: '#10191d', color: '#edf2ee', borderWidth: 1, borderStyle: 'solid', borderColor: '#405058', borderRadius: 6,
  },
  event: { display: 'flex', flexDirection: 'row', gap: 12, padding: 12, borderTopWidth: 1, borderTopStyle: 'solid', borderTopColor: '#303c43' },
  time: { color: '#aebebd', fontSize: 13, fontVariant: 'tabular-nums' },
  eventType: { color: '#7FDDF7', fontSize: 13, width: 52 },
  eventText: { color: '#edf2ee', fontSize: 13, flexShrink: 1 },
});
