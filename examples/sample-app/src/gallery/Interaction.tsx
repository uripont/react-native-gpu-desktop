// -------------------------------------------------------- 9 interaction

import React from 'react';
import {Pressable, Text, TextInput, View} from 'react-native';
import {Button, PressState, Section, tokens} from './shared';
import {styles} from './styles';

export function InteractionScreen(): React.JSX.Element {
  const [coords, setCoords] = React.useState('(no press yet)');
  const [count, setCount] = React.useState(0);
  const [first, setFirst] = React.useState('');
  const [last, setLast] = React.useState('');
  const [note, setNote] = React.useState('');
  const [result, setResult] = React.useState('(not submitted)');

  return (
    <View style={styles.screen}>
      <Section title="Press coordinates" hint="locationX / locationY from the touch event">
        <Pressable
          accessible={true}
          accessibilityRole="button"
          accessibilityLabel="Coordinate probe area"
          onPress={e => {
            const {locationX, locationY, pageX, pageY} = e.nativeEvent;
            setCoords(
              `location ${Math.round(locationX)},${Math.round(locationY)}  page ${Math.round(pageX)},${Math.round(pageY)}`,
            );
          }}
          style={({pressed}: PressState) => [
            styles.probeArea,
            pressed && {borderColor: tokens.accent},
          ]}>
          <Text style={styles.value}>{coords}</Text>
        </Pressable>
      </Section>

      <Section title="Counter" hint="three accessible buttons; Tab moves focus, Enter/Space activates">
        <View style={styles.rowTop}>
          <Button label="Decrement" onPress={() => setCount(n => n - 1)} tone="plain" />
          <Button label="Increment" onPress={() => setCount(n => n + 1)} />
          <Button label="Reset counter" onPress={() => setCount(0)} tone="bad" />
          <View style={styles.counterBox}>
            <Text style={styles.counterValue}>{count}</Text>
          </View>
        </View>
      </Section>

      <Section title="Form">
        <Text style={styles.label}>first name</Text>
        <TextInput
          style={styles.input}
          value={first}
          onChangeText={setFirst}
          placeholder="Ada"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="First name"
        />
        <Text style={styles.label}>last name</Text>
        <TextInput
          style={styles.input}
          value={last}
          onChangeText={setLast}
          placeholder="Lovelace"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="Last name"
        />
        <Text style={styles.label}>note</Text>
        <TextInput
          style={styles.input}
          value={note}
          onChangeText={setNote}
          placeholder="anything"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="Note"
          onSubmitEditing={() =>
            setResult(`${first || '(empty)'} | ${last || '(empty)'} | ${note || '(empty)'}`)
          }
        />
        <View style={styles.rowTop}>
          <Button
            label="Submit form"
            onPress={() =>
              setResult(
                `${first || '(empty)'} | ${last || '(empty)'} | ${note || '(empty)'}`,
              )
            }
          />
          <Button
            label="Clear form"
            tone="plain"
            onPress={() => {
              setFirst('');
              setLast('');
              setNote('');
              setResult('(not submitted)');
            }}
          />
        </View>
        <Text style={styles.value}>submitted: {result}</Text>
      </Section>
    </View>
  );
}
