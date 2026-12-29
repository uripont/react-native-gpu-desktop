import { StyleSheet, Text, View } from 'react-native';

/** Tells dev/libraries-check.mjs that something happened. */
export function report(what) {
  console.log(`library: ${what}`);
}

/** A named row. All are as tall, so the check knows where each one is. */
export function Row({ name, children }) {
  return (
    <View style={styles.row}>
      <Text style={styles.name} numberOfLines={1} adjustsFontSizeToFit>
        {name}
      </Text>
      <View style={styles.content}>{children}</View>
    </View>
  );
}

const styles = StyleSheet.create({
  row: {
    height: 80,
    paddingHorizontal: 20,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 20,
    borderBottomWidth: StyleSheet.hairlineWidth,
    borderColor: '#ccd',
  },
  name: { width: 160, color: '#556' },
  content: { flex: 1, height: 80, flexDirection: 'row', alignItems: 'center', gap: 16 },
});
