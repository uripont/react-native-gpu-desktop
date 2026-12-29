// Desktop version of react-native/Libraries/ActionSheetIOS/NativeActionSheetManager:
// on iOS it asks a native module for a system action sheet or share sheet.
// Here they are cards that the app's own root shows (Dialogs.js beside this
// file), so they are the same on every desktop. ActionSheetIOS.js and Share.js
// above it are unchanged.
import * as React from 'react';
import { cssColor } from '../cssColor';
import { DANGER, DialogButton, DialogModal, dismissDialog, openDialog, useDialogColors } from './Dialogs';

function ActionSheetDialog({ args, onAnswer }) {
  const { View } = require('react-native');
  const colors = useDialogColors(args.userInterfaceStyle);
  const destructive = args.destructiveButtonIndices ?? [];
  const disabled = args.disabledButtonIndices ?? [];
  const buttons = args.options.map((text, index) => ({
    index,
    text,
    isCancel: index === args.cancelButtonIndex,
    isDestructive: destructive.includes(index),
    isDisabled: disabled.includes(index),
  }));
  // The cancel button goes last, as on iOS.
  const ordered = [...buttons.filter((button) => !button.isCancel), ...buttons.filter((button) => button.isCancel)];
  const cancel = buttons.find((button) => button.isCancel);
  // Focus starts on the first enabled option that is neither destructive nor cancel.
  const focused =
    buttons.find((button) => !button.isDisabled && !button.isDestructive && !button.isCancel) ??
    buttons.find((button) => !button.isDisabled);

  const textColor = (button) => {
    if (button.isDestructive) return undefined;
    if (button.isDisabled) return cssColor(args.disabledButtonTintColor);
    if (button.isCancel) return cssColor(args.cancelButtonTintColor);
    return cssColor(args.tintColor);
  };
  // Escape and a click outside answer cancel. Without a cancel button the
  // sheet stays open, as on iOS.
  const dismiss = () => {
    if (cancel) onAnswer(cancel.index);
  };

  return (
    <DialogModal
      colors={colors}
      title={args.title}
      message={args.message}
      onRequestClose={dismiss}
      onBackdropPress={dismiss}>
      <View style={{ marginTop: 18, gap: 8 }}>
        {ordered.map((button) => (
          <DialogButton
            key={button.index}
            text={button.text}
            colors={colors}
            fill={button.isDestructive ? DANGER : null}
            textColor={textColor(button)}
            disabled={button.isDisabled}
            focus={button === focused}
            onPress={() => onAnswer(button.index)}
          />
        ))}
      </View>
    </DialogModal>
  );
}

function ShareDialog({ args, onAnswer }) {
  const { Linking, TurboModuleRegistry, View } = require('react-native');
  const colors = useDialogColors(args.userInterfaceStyle);
  const text = [args.message, args.url].filter(Boolean).join('\n');
  const tint = cssColor(args.tintColor);
  const cancel = () => onAnswer(false);

  return (
    <DialogModal colors={colors} message={text} onRequestClose={cancel} onBackdropPress={cancel}>
      <View style={{ marginTop: 18, gap: 8 }}>
        <DialogButton
          text="Copy"
          colors={colors}
          textColor={tint}
          focus
          onPress={() => {
            TurboModuleRegistry.get('Clipboard')?.setString(text);
            onAnswer(true, 'copy');
          }}
        />
        <DialogButton
          text="Email"
          colors={colors}
          textColor={tint}
          onPress={() => {
            Linking.openURL(`mailto:?subject=${encodeURIComponent(args.subject ?? '')}&body=${encodeURIComponent(text)}`);
            onAnswer(true, 'email');
          }}
        />
        <DialogButton text="Cancel" colors={colors} onPress={cancel} />
      </View>
    </DialogModal>
  );
}

export default {
  showActionSheetWithOptions(args, callback) {
    openDialog(ActionSheetDialog, args, callback);
  },
  // Nothing here fails, so the failure callback is never called.
  showShareActionSheetWithOptions(args, _failureCallback, successCallback) {
    openDialog(ShareDialog, args, successCallback);
  },
  dismissActionSheet() {
    dismissDialog(ActionSheetDialog);
  },
};
