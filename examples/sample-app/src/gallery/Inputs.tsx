// ------------------------------------------------------------- 4 inputs

import React from 'react';
import {Pressable, Switch, Text, TextInput, View} from 'react-native';
import {PressState, Section, tokens} from './shared';
import {styles} from './styles';

export function InputsScreen(): React.JSX.Element {
  const [plain, setPlain] = React.useState('');
  const [secret, setSecret] = React.useState('');
  const [multi, setMulti] = React.useState('two\nlines');
  const [submitted, setSubmitted] = React.useState('(nothing submitted yet)');
  const [presses, setPresses] = React.useState(0);
  const [hoverIn, setHoverIn] = React.useState(0);
  const [hoverOut, setHoverOut] = React.useState(0);
  const [hovering, setHovering] = React.useState(false);
  const [switchOn, setSwitchOn] = React.useState(true);

  return (
    <View style={styles.screen}>
      <Section title="TextInput variants">
        <Text style={styles.label}>placeholder + onChangeText</Text>
        <TextInput
          style={styles.input}
          value={plain}
          placeholder="type here"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="Plain text field"
          onChangeText={setPlain}
        />
        <Text style={styles.label}>secureTextEntry</Text>
        <TextInput
          style={styles.input}
          value={secret}
          secureTextEntry={true}
          placeholder="password"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="Password field"
          onChangeText={setSecret}
        />
        <Text style={styles.label}>multiline (3 lines tall)</Text>
        <TextInput
          style={[styles.input, styles.inputMulti]}
          value={multi}
          multiline={true}
          numberOfLines={3}
          accessibilityLabel="Multiline field"
          onChangeText={setMulti}
        />
        <Text style={styles.label}>editable=false</Text>
        <TextInput
          style={[styles.input, styles.inputDisabled]}
          value="read only value"
          editable={false}
          accessibilityLabel="Read only field"
        />
        <Text style={styles.label}>onSubmitEditing (press Enter)</Text>
        <TextInput
          style={styles.input}
          placeholder="submit me with Enter"
          placeholderTextColor={tokens.textDim}
          accessibilityLabel="Submit field"
          onSubmitEditing={e => setSubmitted(e.nativeEvent.text)}
        />
        <Text style={styles.value}>submitted: {submitted}</Text>
        <Text style={styles.value}>
          live: plain="{plain}" secret={String(secret.length)} chars
        </Text>
      </Section>

      <Section title="Switch">
        <View style={styles.rowMiddle}>
          <Switch
            value={switchOn}
            onValueChange={setSwitchOn}
            accessibilityLabel="Demo switch"
          />
          <Text style={styles.value}>value: {String(switchOn)}</Text>
        </View>
      </Section>

      <Section
        title="Pressable feedback"
        hint="style is a function of ({pressed}); hover comes from onHoverIn / onHoverOut">
        <View style={styles.rowTop}>
          <Pressable
            accessible={true}
            accessibilityRole="button"
            accessibilityLabel="Feedback button"
            onPress={() => setPresses(n => n + 1)}
            onHoverIn={() => {
              setHoverIn(n => n + 1);
              setHovering(true);
            }}
            onHoverOut={() => {
              setHoverOut(n => n + 1);
              setHovering(false);
            }}
            style={({pressed, hovered}: PressState) => [
              styles.feedbackButton,
              (hovered ?? hovering) && styles.feedbackButtonHovered,
              pressed && styles.feedbackButtonPressed,
            ]}>
            {({pressed}: PressState) => (
              <Text style={styles.buttonText}>
                {pressed ? 'pressed' : hovering ? 'hovered' : 'idle'}
              </Text>
            )}
          </Pressable>
          <View style={styles.counterBox}>
            <Text style={styles.value}>onPress: {presses}</Text>
            <Text style={styles.value}>onHoverIn: {hoverIn}</Text>
            <Text style={styles.value}>onHoverOut: {hoverOut}</Text>
          </View>
        </View>
      </Section>
    </View>
  );
}
