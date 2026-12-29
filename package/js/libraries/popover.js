// The pop-up of a field that opens, shared by the picker and the date picker:
// a card over the window beside the field, under it, or above it when it only
// fits there. A click outside it, or Escape, closes it: the
// owner stops showing it.
import * as React from 'react';
import { Modal, Pressable, StyleSheet, useWindowDimensions, View } from 'react-native';

const GAP = 4;

/**
 * The card beside the field `anchor`, `width` wide (the field's by default)
 * and `height` high where there is room for it. `children` is called with the height the card may have on its side.
 */
export function Popover({ anchor, width, height, colors, onClose, children }) {
  const window = useWindowDimensions();
  const [field, setField] = React.useState(null);
  // Measured when it opens: the field may have moved since it was drawn.
  React.useEffect(() => {
    anchor.current?.measureInWindow((x, y, w, h) => setField({ x, y, w, h }));
  }, []);
  if (!field) return null;

  const roomBelow = window.height - field.y - field.h - GAP;
  const roomAbove = field.y - GAP;
  const below = roomBelow >= Math.min(height, roomAbove);
  const cardWidth = width ?? field.w;
  const left = Math.min(Math.max(field.x, GAP), window.width - cardWidth - GAP);
  // Above the field the card is anchored by its bottom edge, so its height
  // does not need to be known.
  const side = below ? { top: field.y + field.h + GAP } : { bottom: window.height - field.y + GAP };

  return (
    <Modal transparent animationType="none" visible onRequestClose={onClose}>
      <Pressable accessible={false} onPress={onClose} style={StyleSheet.absoluteFill}>
        <View
          // A click on the card is not a click outside it.
          onStartShouldSetResponder={() => true}
          style={[styles.card, { left, width: cardWidth, backgroundColor: colors.card, borderColor: colors.line }, side]}>
          {children(below ? roomBelow : roomAbove)}
        </View>
      </Pressable>
    </Modal>
  );
}

/** A chevron drawn with borders, so that no font is needed: 'down', 'left' or 'right'. */
export function Chevron({ color, direction = 'down' }) {
  const turn = { down: '45deg', left: '135deg', right: '-45deg' }[direction];
  return (
    <View
      style={{
        width: 6,
        height: 6,
        marginHorizontal: 4,
        borderRightWidth: 1.5,
        borderBottomWidth: 1.5,
        borderColor: color,
        transform: [{ rotate: turn }],
      }}
    />
  );
}

const styles = StyleSheet.create({
  card: {
    position: 'absolute',
    overflow: 'hidden',
    borderRadius: 8,
    borderWidth: StyleSheet.hairlineWidth,
    boxShadow: '0 8px 24px #00000033',
  },
});
