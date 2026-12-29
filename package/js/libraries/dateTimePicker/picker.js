// The native view of the iOS date picker, replaced by one drawn here. It gets
// the props datetimepicker.ios.js passes it: `date` and the limits in
// milliseconds, `displayIOS`, and onChange with a timestamp. The library's own
// file above it still turns those into its events.
//
// 'inline' and 'spinner' show the calendar in place. 'default' and 'compact'
// show a field, which opens the calendar in a pop-up (../popover.js). A change
// is reported at once, as on iOS; closing the pop-up reports onPickerDismiss.
import * as React from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';
import { ACCENT, useDialogColors } from '../../overrides/Dialogs';
import { Chevron, Popover } from '../popover';
import { DatePanel, PANEL_WIDTH, panelHeight, clamp, formatWall, fromWall, is12Hour, toWall, utcMinutes } from './panel';

export default function DatePicker(props) {
  const {
    date,
    mode = 'date',
    displayIOS = 'default',
    minimumDate,
    maximumDate,
    minuteInterval,
    locale,
    is24Hour,
    textColor,
    accentColor,
    themeVariant,
    enabled = true,
    style,
    testID,
    onChange,
    onPickerDismiss,
  } = props;
  const colors = useDialogColors(themeVariant);
  const palette = { ...colors, text: textColor ?? colors.text };
  const accent = accentColor ?? ACCENT;
  const [open, setOpen] = React.useState(false);
  const anchor = React.useRef(null);

  // Times are instants; what is shown and chosen is their wall clock in the zone.
  const value = toWall(date ?? Date.now(), props);
  const min = minimumDate != null ? toWall(minimumDate, props) : null;
  const max = maximumDate != null ? toWall(maximumDate, props) : null;
  const is12 = is12Hour(locale || undefined, is24Hour);

  const change = (wall) => {
    const next = clamp(wall, min, max);
    const timestamp = fromWall(next, props);
    onChange?.({ nativeEvent: { timestamp, utcOffset: utcMinutes(timestamp, props) } });
  };
  const panel = (
    <DatePanel
      mode={mode}
      value={value}
      min={min}
      max={max}
      is12={is12}
      minuteInterval={minuteInterval}
      locale={locale || undefined}
      colors={palette}
      accent={accent}
      onChange={change}
    />
  );

  if (displayIOS === 'inline' || displayIOS === 'spinner') {
    return (
      <View testID={testID} style={[style, !enabled && { opacity: 0.4 }]}>
        {panel}
      </View>
    );
  }

  const text = formatWall(value, { mode, locale: locale || undefined, is12 });
  return (
    <>
      <Pressable
        ref={anchor}
        testID={testID}
        disabled={!enabled}
        onPress={() => setOpen(true)}
        accessibilityRole="button"
        accessibilityLabel={text}
        style={[styles.field, { backgroundColor: colors.input, borderColor: colors.line, opacity: enabled ? 1 : 0.4 }, style]}>
        <Text numberOfLines={1} style={[styles.text, { color: palette.text }]}>
          {text}
        </Text>
        <Chevron color={colors.detail} />
      </Pressable>
      {open && (
        <Popover
          anchor={anchor}
          width={PANEL_WIDTH}
          height={panelHeight(mode)}
          colors={colors}
          onClose={() => {
            setOpen(false);
            onPickerDismiss?.();
          }}>
          {() => <View style={styles.popup}>{panel}</View>}
        </Popover>
      )}
    </>
  );
}

const styles = StyleSheet.create({
  field: {
    minHeight: 32,
    paddingHorizontal: 10,
    borderWidth: StyleSheet.hairlineWidth,
    borderRadius: 6,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
  },
  text: { flexShrink: 1, fontSize: 14 },
  popup: { padding: 12 },
});
