// DateTimePickerAndroid on a desktop, where the library's Android picker is
// not. open() queues a dialog in the window (overrides/Dialogs.js) with the
// same calendar and time as the date picker, and OK and Cancel. Its answer
// goes to the callbacks the library's Android open() calls. dismiss() closes
// the dialog without answering, as the native one does.
import * as React from 'react';
import { View } from 'react-native';
import { ACCENT, DialogButton, DialogModal, dismissDialog, openDialog, useDialogColors } from '../../overrides/Dialogs';
import { DatePanel, clamp, fromWall, is12Hour, toWall, utcMinutes } from './panel';

function PickerDialog({ args, onAnswer }) {
  const colors = useDialogColors();
  const [draft, setDraft] = React.useState(() => toWall(args.value.getTime(), args));
  const min = args.minimumDate ? toWall(args.minimumDate.getTime(), args) : null;
  const max = args.maximumDate ? toWall(args.maximumDate.getTime(), args) : null;
  const cancel = () => onAnswer('dismissed');

  return (
    <DialogModal colors={colors} title={args.title} onRequestClose={cancel} onBackdropPress={cancel}>
      <View style={{ marginTop: 16, alignItems: 'center' }}>
        <DatePanel
          mode={args.mode ?? 'date'}
          value={draft}
          min={min}
          max={max}
          is12={is12Hour(undefined, args.is24Hour)}
          minuteInterval={args.minuteInterval}
          colors={colors}
          accent={ACCENT}
          onChange={(wall) => setDraft(clamp(wall, min, max))}
        />
      </View>
      <View style={{ flexDirection: 'row', justifyContent: 'flex-end', gap: 8, marginTop: 18 }}>
        <DialogButton text={args.negativeButton?.label ?? 'Cancel'} colors={colors} onPress={cancel} />
        <DialogButton
          text={args.positiveButton?.label ?? 'OK'}
          colors={colors}
          fill={ACCENT}
          focus
          onPress={() => onAnswer('set', fromWall(draft, args))}
        />
      </View>
    </DialogModal>
  );
}

function open(props) {
  openDialog(PickerDialog, props, (action, timestamp) => {
    if (action === 'set') {
      const event = { nativeEvent: { timestamp, utcOffset: utcMinutes(timestamp, props) } };
      if (props.onValueChange) props.onValueChange(event, new Date(timestamp));
      else props.onChange?.({ type: 'set', ...event }, new Date(timestamp));
    } else if (props.onDismiss) {
      props.onDismiss();
    } else {
      const shown = props.value.getTime();
      const event = { nativeEvent: { timestamp: shown, utcOffset: utcMinutes(shown, props) } };
      props.onChange?.({ type: 'dismissed', ...event }, props.value);
    }
  });
}

export const DateTimePickerAndroid = {
  open,
  dismiss() {
    dismissDialog(PickerDialog);
    return Promise.resolve(true);
  },
};
