// What the desktop dialogs share: the queue of open ones, the colors, the
// card and the button. Alert (RCTAlertManager.js) and the action and share
// sheets (NativeActionSheetManager.js) open theirs here, and DialogHost,
// which AppContainer.js renders, shows them one at a time.
import * as React from 'react';

let open = [];
let nextKey = 1;
let notify = null;

function change(next) {
  open = next;
  notify?.(open);
}

/** Queues a dialog, drawn with `args`; it reports its answer to `onAnswer`. */
export function openDialog(Dialog, args, onAnswer) {
  change([...open, { key: nextKey++, Dialog, args, onAnswer }]);
}

/** Closes the latest open dialog of this kind, without an answer. */
export function dismissDialog(Dialog) {
  const latest = open.findLast((dialog) => dialog.Dialog === Dialog);
  if (latest) change(open.filter((dialog) => dialog !== latest));
}

/** Shows the open dialogs, one at a time in the order they were asked for. */
export function DialogHost() {
  const [[current], setOpen] = React.useState(open);
  React.useEffect(() => {
    notify = setOpen;
    setOpen(open);
    return () => {
      notify = null;
    };
  }, []);
  if (!current) return null;
  const { Dialog } = current;
  return (
    <Dialog
      key={current.key}
      args={current.args}
      onAnswer={(...values) => {
        change(open.filter((dialog) => dialog !== current));
        current.onAnswer(...values);
      }}
    />
  );
}

const LIGHT = { card: '#ffffff', text: '#1d1d1f', detail: '#55555a', line: '#d2d2d7', button: '#ececf0', input: '#ffffff' };
const DARK = { card: '#2c2c2e', text: '#f5f5f7', detail: '#b0b0b5', line: '#48484a', button: '#444448', input: '#1c1c1e' };
export const ACCENT = '#0a6cff';
export const DANGER = '#d92d20';

/** The palette for a dialog's userInterfaceStyle; 'unspecified' follows the system. */
export function useDialogColors(userInterfaceStyle) {
  // Not at the top of the file: this module loads with every app, the
  // components only once a dialog shows.
  const { useColorScheme } = require('react-native');
  const scheme = useColorScheme();
  const style = userInterfaceStyle ?? 'unspecified';
  return (style === 'unspecified' ? scheme : style) === 'dark' ? DARK : LIGHT;
}

/**
 * The card every dialog shows: a Modal over the dimmed page, with the title
 * and message, then the dialog's own content. Escape calls `onRequestClose`;
 * `onBackdropPress` answers a click outside the card, where a dialog has one.
 */
export function DialogModal({ colors, title, message, onRequestClose, onBackdropPress, children }) {
  const { Modal, Pressable, StyleSheet, Text, View } = require('react-native');
  return (
    <Modal visible transparent animationType="none" onRequestClose={onRequestClose}>
      <Pressable
        accessible={false}
        onPress={onBackdropPress}
        style={[StyleSheet.absoluteFill, { alignItems: 'center', justifyContent: 'center', backgroundColor: '#00000055' }]}>
        <View
          accessibilityRole="alert"
          accessibilityLabel={title}
          // A click on the card is not a click outside it.
          onStartShouldSetResponder={() => true}
          style={{
            width: 360,
            maxWidth: '90%',
            padding: 20,
            borderRadius: 12,
            backgroundColor: colors.card,
            boxShadow: '0 12px 32px #00000040',
          }}>
          {title ? <Text style={{ fontSize: 15, fontWeight: '600', color: colors.text }}>{title}</Text> : null}
          {message ? (
            <Text style={{ marginTop: 6, fontSize: 13, lineHeight: 18, color: colors.detail }}>{message}</Text>
          ) : null}
          {children}
        </View>
      </Pressable>
    </Modal>
  );
}

/**
 * A button of a dialog. `fill` paints it, which makes its text white unless
 * `textColor` says otherwise; `focus` gives it keyboard focus when it opens.
 */
export function DialogButton({ text, fill, textColor, colors, disabled, focus, onPress }) {
  const { Pressable, Text } = require('react-native');
  const ref = React.useRef(null);
  React.useEffect(() => {
    if (focus) ref.current.focus();
  }, [focus]);
  return (
    <Pressable
      ref={ref}
      accessibilityRole="button"
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => ({
        paddingHorizontal: 14,
        paddingVertical: 7,
        borderRadius: 7,
        alignItems: 'center',
        opacity: disabled ? 0.4 : pressed ? 0.7 : 1,
        backgroundColor: fill ?? colors.button,
      })}>
      <Text style={{ fontSize: 13, fontWeight: '500', color: textColor ?? (fill ? '#ffffff' : colors.text) }}>{text}</Text>
    </Pressable>
  );
}
