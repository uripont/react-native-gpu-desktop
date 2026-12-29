// Desktop version of react-native/Libraries/Alert/RCTAlertManager: on iOS
// it asks a native module for a system dialog. Here the dialog is a card that
// the app's own root shows (Dialogs.js beside this file), so it is the same
// on every desktop. React Native's Alert.js above it is unchanged.
import * as React from 'react';
import { ACCENT, DANGER, DialogButton, DialogModal, openDialog, useDialogColors } from './Dialogs';

export function alertWithArgs(args, callback) {
  openDialog(AlertDialog, args, (id, value) => callback(Number(id), value));
}

// The buttons in the order Alert.js gives them, each with the id its
// callback expects. `prompt` with a function instead of buttons has none,
// and iOS then offers these.
function readButtons({ buttons, type, cancelButtonKey, destructiveButtonKey, preferredButtonKey }) {
  let entries = (buttons ?? []).flatMap((button) => Object.entries(button));
  let cancelKey = cancelButtonKey;
  if (entries.length === 0) {
    entries = [['0', 'OK']];
    if (type !== 'default') {
      entries.unshift(['1', 'Cancel']);
      cancelKey = '1';
    }
  }
  const list = entries.map(([id, text]) => ({
    id,
    text,
    isCancel: id === cancelKey,
    isDestructive: id === destructiveButtonKey,
  }));
  const cancel = list.find((button) => button.isCancel);
  const preferred =
    list.find((button) => button.id === preferredButtonKey) ??
    list.findLast((button) => !button.isCancel && !button.isDestructive) ??
    cancel ??
    list.at(-1);
  return { list, preferred, cancel };
}

function AlertDialog({ args, onAnswer }) {
  // Not at the top of the file: this module loads with every app, the
  // components only once an alert shows.
  const { TextInput, View } = require('react-native');
  const colors = useDialogColors(args.userInterfaceStyle);
  const { list, preferred, cancel } = readButtons(args);

  const login = React.useRef('');
  const value = React.useRef(args.defaultValue ?? '');
  const answer = (button) => {
    if (args.type === 'login-password') {
      onAnswer(button.id, { login: login.current, password: value.current });
    } else {
      onAnswer(button.id, args.type === 'default' ? undefined : value.current);
    }
  };

  const hasInput = args.type != null && args.type !== 'default';

  // Return in a field answers with the preferred button, as in a system dialog.
  const input = (store, props) => (
    <TextInput
      defaultValue={store.current}
      onChangeText={(text) => (store.current = text)}
      onSubmitEditing={() => answer(preferred)}
      keyboardType={args.keyboardType}
      style={{
        marginTop: 12,
        paddingHorizontal: 8,
        paddingVertical: 6,
        borderWidth: 1,
        borderRadius: 6,
        borderColor: colors.line,
        backgroundColor: colors.input,
        color: colors.text,
      }}
      {...props}
    />
  );
  const stacked = list.length > 3;

  return (
    <DialogModal
      colors={colors}
      title={args.title}
      message={args.message}
      onRequestClose={() => cancel ? answer(cancel) : list.length === 1 && answer(list[0])}>
      {args.type === 'login-password' ? input(login, { placeholder: 'Login', autoFocus: true }) : null}
      {hasInput
        ? input(value, {
            placeholder: args.type === 'login-password' ? 'Password' : undefined,
            secureTextEntry: args.type !== 'plain-text',
            autoFocus: args.type !== 'login-password',
          })
        : null}
      <View
        style={{
          marginTop: 18,
          gap: 8,
          flexDirection: stacked ? 'column' : 'row',
          justifyContent: 'flex-end',
        }}>
        {list.map((button) => (
          <DialogButton
            key={button.id}
            text={button.text}
            colors={colors}
            fill={button.isDestructive ? DANGER : button === preferred && !button.isCancel ? ACCENT : null}
            focus={button === preferred && !hasInput}
            onPress={() => answer(button)}
          />
        ))}
      </View>
    </DialogModal>
  );
}
