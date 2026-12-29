// @react-native-picker/picker on a desktop, whose native pickers are not here.
// A field shows the chosen label and a chevron; a click opens the list beside
// it (../popover.js). Choosing an item, Escape or a click outside closes the
// list. The arrow keys open the list and move in it, a letter goes to the next
// item that begins with it, and Enter chooses.
import * as React from 'react';
import { Pressable, ScrollView, StyleSheet, Text } from 'react-native';
import { useDialogColors } from '../../overrides/Dialogs';
import { Chevron, Popover } from '../popover';

const ROW = 32;
const PADDING = 4;

// The items are read from the children, which are never drawn themselves.
function PickerItem() {
  return null;
}

const Picker = React.forwardRef(function Picker(props, ref) {
  const {
    children,
    selectedValue,
    onValueChange,
    onFocus,
    onBlur,
    enabled = true,
    style,
    itemStyle,
    dropdownIconColor,
    numberOfLines = 1,
    testID,
    accessibilityLabel,
  } = props;
  const colors = useDialogColors();
  const [open, setOpen] = React.useState(false);
  const fieldRef = React.useRef(null);

  const items = React.Children.toArray(children)
    .filter(React.isValidElement)
    .map((child) => child.props);
  const index = items.findIndex((item) => item.value === selectedValue);
  const selected = items[index];

  // Opening is focus and closing is blur, as with the native pickers.
  const show = () => {
    if (enabled && !open) {
      setOpen(true);
      onFocus?.();
    }
  };
  const hide = () => {
    if (open) {
      setOpen(false);
      onBlur?.();
    }
  };
  React.useImperativeHandle(ref, () => ({ focus: show, blur: hide }));

  // The text and background of the field follow `style`; the rest is a box.
  const flat = StyleSheet.flatten(style) ?? {};
  const { color, fontFamily, fontSize, fontWeight, ...box } = flat;

  return (
    <>
      <Pressable
        ref={fieldRef}
        testID={testID}
        disabled={!enabled}
        onPress={show}
        onKeyDown={(event) => {
          if (['ArrowDown', 'ArrowUp'].includes(event.nativeEvent.key)) {
            event.preventDefault();
            show();
          }
        }}
        accessibilityRole="combobox"
        accessibilityLabel={accessibilityLabel}
        accessibilityValue={{ text: selected?.label ?? '' }}
        accessibilityState={{ expanded: open, disabled: !enabled }}
        style={[
          styles.field,
          { backgroundColor: colors.input, borderColor: colors.line, opacity: enabled ? 1 : 0.4 },
          box,
        ]}>
        <Text
          numberOfLines={numberOfLines}
          style={[styles.label, { color: color ?? colors.text, fontFamily, fontSize, fontWeight }]}>
          {selected?.label ?? ''}
        </Text>
        <Chevron color={dropdownIconColor ?? colors.detail} />
      </Pressable>
      {open && (
        <Popover anchor={fieldRef} height={listHeight(items)} colors={colors} onClose={hide}>
          {(maxHeight) => (
            <List
              items={items}
              index={index}
              maxHeight={maxHeight}
              itemStyle={itemStyle}
              colors={colors}
              onChoose={(i) => {
                hide();
                onValueChange?.(items[i].value, i);
              }}
            />
          )}
        </Popover>
      )}
    </>
  );
});

const listHeight = (items) => items.length * ROW + 2 * PADDING;

function List({ items, index, maxHeight, itemStyle, colors, onChoose }) {
  const scroll = React.useRef(null);
  const rows = React.useRef([]);
  const height = Math.min(listHeight(items), maxHeight);

  // The item with the focus, which Enter chooses, in the middle of the list.
  const current = React.useRef(index);
  const goTo = (i) => {
    if (i < 0) return;
    current.current = i;
    scroll.current?.scrollTo({ y: Math.max(0, i * ROW + ROW / 2 - height / 2 + PADDING), animated: false });
    rows.current[i]?.focus();
  };
  React.useEffect(() => goTo(index), []);

  const onKeyDown = (event) => {
    const { key, metaKey, ctrlKey, altKey } = event.nativeEvent;
    // Where to look from, and in which direction, until an item answers.
    const last = items.length - 1;
    const [from, by] =
      { ArrowDown: [current.current + 1, 1], ArrowUp: [current.current - 1, -1], Home: [0, 1], End: [last, -1] }[key] ?? [];
    const enabled = (i) => items[i].enabled !== false;
    if (by) {
      event.preventDefault();
      let i = from;
      while (i >= 0 && i <= last && !enabled(i)) i += by;
      if (i >= 0 && i <= last) goTo(i);
    } else if (key.length === 1 && key !== ' ' && !metaKey && !ctrlKey && !altKey) {
      const begins = (i) => enabled(i) && String(items[i].label).toLowerCase().startsWith(key.toLowerCase());
      const after = items.map((_, i) => (current.current + 1 + i) % items.length);
      goTo(after.find(begins) ?? -1);
    }
  };

  return (
    <ScrollView
      ref={scroll}
      onKeyDown={onKeyDown}
      style={{ height }}
      contentContainerStyle={{ paddingVertical: PADDING }}>
      {items.map((item, i) => {
        const disabled = item.enabled === false;
        const look = StyleSheet.flatten([itemStyle, item.style]) ?? {};
        const isChosen = i === index;
        return (
          <Pressable
            key={i}
            ref={(row) => void (rows.current[i] = row)}
            disabled={disabled}
            onPress={() => onChoose(i)}
            accessibilityRole="button"
            accessibilityState={{ selected: isChosen, disabled }}
            style={({ hovered, pressed }) => [
              styles.row,
              (isChosen || hovered || pressed) && { backgroundColor: colors.button },
              look.backgroundColor && !isChosen && { backgroundColor: look.backgroundColor },
              disabled && { opacity: 0.4 },
            ]}>
            <Text
              numberOfLines={1}
              style={{
                color: item.color ?? look.color ?? colors.text,
                fontFamily: item.fontFamily ?? look.fontFamily,
                fontSize: look.fontSize ?? 14,
                fontWeight: look.fontWeight,
              }}>
              {item.label}
            </Text>
          </Pressable>
        );
      })}
    </ScrollView>
  );
}

// The modes are Android's; there is one list here, so they are only named.
Picker.MODE_DIALOG = 'dialog';
Picker.MODE_DROPDOWN = 'dropdown';
Picker.Item = PickerItem;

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
  label: { flexShrink: 1, fontSize: 14 },
  row: { height: ROW, paddingHorizontal: 12, justifyContent: 'center', borderRadius: 4, marginHorizontal: 4 },
});

export default Picker;
