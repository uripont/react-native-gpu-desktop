// The calendar and the time columns of the date picker, drawn in JavaScript
// for both its iOS view (picker.js) and its Android dialog (android.js). A
// picker shows a wall clock: a Date whose local fields are the day and time
// in the picker's zone, which `toWall` and `fromWall` convert to and from.
import * as React from 'react';
import { Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';
import { firstWeekdayOf, locale as system } from '../locale';
import { Chevron } from '../popover';

const CELL = 36;
const ROW = 28;
const COLUMN_HEIGHT = 5 * ROW;
const HEADER = 28;
const GAP = 12;
export const PANEL_WIDTH = 7 * CELL + 24;

/** At most how high the pop-up of a mode is: a month can take six weeks. */
export const panelHeight = (mode) =>
  (mode === 'time' ? 0 : HEADER + 20 + 6 * CELL) + (mode === 'date' ? 0 : COLUMN_HEIGHT + GAP) + 24;

const MINUTE = 60000;

// The offset of the system's zone from UTC at `ms`, in milliseconds.
const localOffset = (ms) => -new Date(ms).getTimezoneOffset() * MINUTE;

/** The offset from UTC, in milliseconds, of the picker's zone at `ms`. */
export function zoneOffset(ms, { timeZoneName, timeZoneOffsetInMinutes }) {
  if (timeZoneOffsetInMinutes != null) return timeZoneOffsetInMinutes * MINUTE;
  if (!timeZoneName) return localOffset(ms);
  const fields = {};
  const parts = new Intl.DateTimeFormat('en-US', {
    timeZone: timeZoneName,
    hourCycle: 'h23',
    year: 'numeric',
    month: 'numeric',
    day: 'numeric',
    hour: 'numeric',
    minute: 'numeric',
    second: 'numeric',
  }).formatToParts(ms);
  for (const { type, value } of parts) fields[type] = Number(value);
  const whole = Math.floor(ms / 1000) * 1000;
  return Date.UTC(fields.year, fields.month - 1, fields.day, fields.hour, fields.minute, fields.second) - whole;
}

/** The offset in whole minutes, as the events report it. */
export function utcMinutes(ms, zone) {
  return Math.round(zoneOffset(ms, zone) / MINUTE);
}

/** The wall clock of the instant `ms` in the zone, as a Date with its local fields. */
export function toWall(ms, zone) {
  return new Date(ms + zoneOffset(ms, zone) - localOffset(ms));
}

/** The instant of a wall clock (a Date from toWall, or changed from one). */
export function fromWall(wall, zone) {
  const shown = wall.getTime();
  return shown - zoneOffset(shown, zone) + localOffset(shown);
}

/** Whether the locale shows hours on a 12-hour clock, unless `is24Hour` says otherwise. */
export function is12Hour(locale, is24Hour) {
  if (is24Hour != null) return !is24Hour;
  return !!new Intl.DateTimeFormat(locale, { hour: 'numeric' }).resolvedOptions().hour12;
}

/** The day the week starts on, counted from Sunday as 0, in the locale's region. */
export function weekStartOf(locale) {
  const region = locale ? new Intl.Locale(locale).region : system.region;
  return firstWeekdayOf(region ?? null) - 1;
}

/** The date and time shown, in the words of the locale: the field of a compact picker. */
export function formatWall(wall, { mode, locale, is12 }) {
  const options = {};
  if (mode !== 'time') Object.assign(options, { year: 'numeric', month: 'short', day: 'numeric' });
  if (mode !== 'date') Object.assign(options, { hour: 'numeric', minute: '2-digit', hour12: is12 });
  return new Intl.DateTimeFormat(locale, options).format(wall);
}

/** `wall` held within [min, max] (either may be null). */
export function clamp(wall, min, max) {
  if (min && wall < min) return min;
  if (max && wall > max) return max;
  return wall;
}

const dayKey = (date) => date.getFullYear() * 10000 + date.getMonth() * 100 + date.getDate();

/** The date and time of a mode: 'date', 'time', or 'datetime' (and 'countdown', shown as time). */
export function DatePanel({ mode, value, min, max, is12, minuteInterval, locale, colors, accent, onChange }) {
  const shared = { value, min, max, locale, colors, accent, onChange };
  return (
    <View style={styles.panel}>
      {mode !== 'time' && <Calendar {...shared} />}
      {mode !== 'date' && <TimeColumns {...shared} is12={is12} minuteInterval={minuteInterval ?? 1} />}
    </View>
  );
}

function Calendar({ value, min, max, locale, colors, accent, onChange }) {
  const start = weekStartOf(locale);
  const [view, setView] = React.useState(() => new Date(value.getFullYear(), value.getMonth(), 1));
  // The month of a value that changes from outside is shown, not the browsing.
  const month = value.getFullYear() * 12 + value.getMonth();
  React.useEffect(() => {
    setView(new Date(value.getFullYear(), value.getMonth(), 1));
  }, [month]);

  const names = new Intl.DateTimeFormat(locale, { weekday: 'short' });
  const weekdays = Array.from({ length: 7 }, (_, i) => names.format(new Date(2024, 0, 7 + ((start + i) % 7))));
  const title = new Intl.DateTimeFormat(locale, { month: 'long', year: 'numeric' }).format(view);
  const digits = new Intl.NumberFormat(locale, { useGrouping: false });
  const long = new Intl.DateTimeFormat(locale, { dateStyle: 'full' });

  const lead = (view.getDay() - start + 7) % 7;
  const count = new Date(view.getFullYear(), view.getMonth() + 1, 0).getDate();
  const cells = [...Array(lead).fill(null), ...Array.from({ length: count }, (_, i) => i + 1)];
  while (cells.length % 7) cells.push(null);
  const shift = (months) => setView(new Date(view.getFullYear(), view.getMonth() + months, 1));
  const today = dayKey(new Date());

  return (
    <View>
      <View style={styles.header}>
        <Pressable accessibilityRole="button" accessibilityLabel="Previous month" onPress={() => shift(-1)} style={styles.nav}>
          <Chevron direction="left" color={colors.detail} />
        </Pressable>
        <Text style={[styles.title, { color: colors.text }]}>{title}</Text>
        <Pressable accessibilityRole="button" accessibilityLabel="Next month" onPress={() => shift(1)} style={styles.nav}>
          <Chevron direction="right" color={colors.detail} />
        </Pressable>
      </View>
      <View style={styles.week}>
        {weekdays.map((name, i) => (
          <Text key={i} style={[styles.weekday, { color: colors.detail }]}>
            {name}
          </Text>
        ))}
      </View>
      <View style={styles.grid}>
        {cells.map((day, i) => {
          if (day === null) return <View key={i} style={styles.cell} />;
          const date = new Date(view.getFullYear(), view.getMonth(), day);
          const disabled = (min && dayKey(date) < dayKey(min)) || (max && dayKey(date) > dayKey(max));
          const selected = dayKey(date) === dayKey(value);
          const isToday = dayKey(date) === today;
          return (
            <Pressable
              key={i}
              disabled={!!disabled}
              onPress={() =>
                onChange(
                  clamp(
                    new Date(view.getFullYear(), view.getMonth(), day, value.getHours(), value.getMinutes(), value.getSeconds()),
                    min,
                    max,
                  ),
                )
              }
              accessibilityRole="button"
              accessibilityLabel={long.format(date)}
              accessibilityState={{ selected, disabled: !!disabled }}
              style={[styles.day, selected && { backgroundColor: accent }, disabled && { opacity: 0.3 }]}>
              <Text style={{ color: selected ? '#ffffff' : isToday ? accent : colors.text, fontWeight: selected || isToday ? '600' : '400', fontSize: 13 }}>
                {digits.format(day)}
              </Text>
            </Pressable>
          );
        })}
      </View>
    </View>
  );
}

function TimeColumns({ value, min, max, is12, minuteInterval, locale, colors, accent, onChange }) {
  const year = value.getFullYear();
  const month = value.getMonth();
  const day = value.getDate();
  const hour24 = value.getHours();
  const pm = hour24 >= 12;
  const digits = new Intl.NumberFormat(locale, { minimumIntegerDigits: 2, useGrouping: false });
  const periodOf = (hour) =>
    new Intl.DateTimeFormat(locale, { hour: 'numeric', hour12: true })
      .formatToParts(new Date(2000, 0, 1, hour))
      .find((part) => part.type === 'dayPeriod')?.value ?? (hour < 12 ? 'AM' : 'PM');
  // Out of range: the whole hour, or the minute, lies outside [min, max].
  const hourOutside = (h) =>
    !!((min && new Date(year, month, day, h, 59, 59, 999) < min) || (max && new Date(year, month, day, h) > max));
  const at = (h, m) => new Date(year, month, day, h, m, value.getSeconds());
  const minuteOutside = (m) => !!((min && at(hour24, m) < min) || (max && at(hour24, m) > max));

  // On a 12-hour clock the hour is 1 to 12 with a period beside it.
  const hourOf = (k) => (is12 ? (k % 12) + (pm ? 12 : 0) : k);
  const hourItems = (is12 ? Array.from({ length: 12 }, (_, i) => i + 1) : Array.from({ length: 24 }, (_, i) => i)).map(
    (k) => {
      const h = hourOf(k);
      return {
        label: digits.format(k),
        selected: k === (is12 ? hour24 % 12 || 12 : hour24),
        disabled: hourOutside(h),
        onPress: () => onChange(clamp(at(h, value.getMinutes()), min, max)),
      };
    },
  );
  const minuteItems = Array.from({ length: Math.ceil(60 / minuteInterval) }, (_, i) => i * minuteInterval).map((m) => ({
    label: digits.format(m),
    selected: m === value.getMinutes(),
    disabled: minuteOutside(m),
    onPress: () => onChange(clamp(at(hour24, m), min, max)),
  }));
  const periodItems = [0, 12].map((first) => ({
    label: periodOf(first),
    selected: pm === (first === 12),
    disabled: false,
    onPress: () => onChange(clamp(at((hour24 % 12) + first, value.getMinutes()), min, max)),
  }));

  return (
    <View style={styles.time}>
      <Column items={hourItems} width={60} colors={colors} accent={accent} />
      <Text style={[styles.colon, { color: colors.text }]}>:</Text>
      <Column items={minuteItems} width={60} colors={colors} accent={accent} />
      {is12 && <Column items={periodItems} width={60} colors={colors} accent={accent} />}
    </View>
  );
}

// A scrolling list of values, with the chosen one scrolled to.
function Column({ items, width, colors, accent }) {
  const scroll = React.useRef(null);
  const chosen = items.findIndex((item) => item.selected);
  React.useEffect(() => {
    if (chosen >= 0) scroll.current?.scrollTo({ y: Math.max(0, chosen * ROW - (COLUMN_HEIGHT - ROW) / 2), animated: false });
  }, []);
  return (
    <ScrollView ref={scroll} style={{ width, height: COLUMN_HEIGHT }}>
      {items.map((item, i) => (
        <Pressable
          key={i}
          disabled={item.disabled}
          onPress={item.onPress}
          accessibilityRole="button"
          accessibilityState={{ selected: item.selected, disabled: item.disabled }}
          style={[styles.row, item.selected && { backgroundColor: accent }, item.disabled && { opacity: 0.3 }]}>
          <Text style={{ fontSize: 14, color: item.selected ? '#ffffff' : colors.text }}>{item.label}</Text>
        </Pressable>
      ))}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  panel: { width: PANEL_WIDTH - 24, gap: GAP },
  header: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between' },
  nav: { width: HEADER, height: HEADER, alignItems: 'center', justifyContent: 'center', borderRadius: 6 },
  title: { fontSize: 14, fontWeight: '600' },
  week: { flexDirection: 'row' },
  weekday: { width: CELL, textAlign: 'center', fontSize: 11 },
  grid: { flexDirection: 'row', flexWrap: 'wrap', width: 7 * CELL },
  cell: { width: CELL, height: CELL },
  day: { width: CELL, height: CELL, alignItems: 'center', justifyContent: 'center', borderRadius: CELL / 2 },
  time: { flexDirection: 'row', alignItems: 'center', justifyContent: 'center' },
  colon: { fontSize: 14, fontWeight: '600', paddingHorizontal: 2 },
  row: { height: ROW, alignItems: 'center', justifyContent: 'center', borderRadius: 6 },
});
