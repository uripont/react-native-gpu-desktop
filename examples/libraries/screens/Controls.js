// The controls of iOS and Android that React Native leaves to libraries.
import DateTimePicker from '@react-native-community/datetimepicker';
import Slider from '@react-native-community/slider';
import { Picker } from '@react-native-picker/picker';
import { useState } from 'react';
import { StyleSheet, Text, View } from 'react-native';
import PagerView from 'react-native-pager-view';

import { report, Row } from '../Row';

export default function Controls() {
  const [size, setSize] = useState('medium');
  const [date, setDate] = useState(new Date(2026, 5, 15));
  return (
    <View>
      <Row name="slider">
        <Slider
          style={styles.slider}
          value={0.25}
          step={0.25}
          onSlidingComplete={(value) => report(`slid to ${value}`)}
        />
      </Row>
      <Row name="picker">
        <Picker
          style={styles.picker}
          itemStyle={styles.item}
          selectedValue={size}
          onValueChange={(value) => {
            setSize(value);
            report(`picked ${value}`);
          }}
        >
          {['small', 'medium', 'large'].map((name) => (
            <Picker.Item key={name} label={name} value={name} />
          ))}
        </Picker>
      </Row>
      <Row name="datetimepicker">
        <DateTimePicker value={date} mode="date" onChange={(_, chosen) => chosen && setDate(chosen)} />
        <Text>{date.toISOString().slice(0, 4)}</Text>
      </Row>
      <Row name="pager-view">
        <PagerView style={styles.pager} onPageSelected={({ nativeEvent }) => report(`paged to ${nativeEvent.position}`)}>
          {['gold', 'tomato', 'seagreen'].map((color) => (
            <View key={color} style={{ backgroundColor: color }} />
          ))}
        </PagerView>
      </Row>
    </View>
  );
}

const styles = StyleSheet.create({
  slider: { width: 400, height: 40 },
  picker: { width: 200, height: 80 },
  item: { height: 80 },
  pager: { width: 400, height: 60 },
});
