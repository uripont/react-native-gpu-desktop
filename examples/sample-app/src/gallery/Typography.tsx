// --------------------------------------------------------- 1 typography

import React from 'react';
import {Text, View} from 'react-native';
import {LOREM, Section, tokens} from './shared';
import {styles} from './styles';

export function TypographyScreen(): React.JSX.Element {
  return (
    <View style={styles.screen}>
      <Section
        title="Nested spans"
        hint="each span keeps its own color, weight, size and italic; the line box grows to the tallest span">
        <Text style={styles.body}>
          outer default{' '}
          <Text style={styles.spanAccent}>accent 700</Text>{' '}
          <Text style={styles.spanBig}>22px green</Text>{' '}
          <Text style={styles.spanSmall}>11px dim italic</Text> tail
        </Text>
      </Section>

      <Section
        title="Emoji, other scripts and fontFamily"
        hint="Inter has none of these: the shell takes the system's fonts for what the app's own lack">
        <Text style={styles.body}>
          Emoji 👋🏽 👩‍💻 🇪🇸 1️⃣ ❤️ in a line, <Text style={{fontWeight: '700'}}>bold 🚀 too</Text>
        </Text>
        <Text style={styles.body}>日本語のテキスト · 简体中文 · 한국어 · हिन्दी · ไทย · עברית · العربية</Text>
        <Text style={[styles.body, {fontFamily: 'monospace'}]}>
          monospace <Text style={{fontWeight: '700'}}>bold 0O1lI</Text>
        </Text>
        <Text style={[styles.body, {fontFamily: 'serif'}]}>
          serif <Text style={{fontStyle: 'italic'}}>italic</Text>
        </Text>
      </Section>

      <Section title="textTransform, fontVariant, span background, textShadow">
        <Text style={styles.body}>
          <Text style={{textTransform: 'uppercase'}}>uppercase straße</Text>{' '}
          <Text style={{textTransform: 'capitalize'}}>every word</Text>{' '}
          <Text style={{backgroundColor: tokens.warn, color: tokens.bg}}>marked</Text>{' '}
          <Text
            style={{
              textDecorationLine: 'underline',
              textDecorationColor: tokens.bad,
            }}>
            red underline
          </Text>
        </Text>
        <Text style={styles.body}>111.11 proportional</Text>
        <Text style={[styles.body, {fontVariant: ['tabular-nums']}]}>111.11 tabular</Text>
        <Text style={[styles.body, styles.textShadow]}>
          Shadow, 2 px down and right, radius 3
        </Text>
      </Section>

      <Section title="numberOfLines" hint="ellipsizeMode tail, clamped to 2">
        <Text style={styles.body} numberOfLines={2}>
          {LOREM}
        </Text>
      </Section>

      <Section title="lineHeight">
        <View style={styles.row}>
          <View style={styles.half}>
            <Text style={styles.label}>default</Text>
            <Text style={styles.body}>{LOREM}</Text>
          </View>
          <View style={styles.half}>
            <Text style={styles.label}>lineHeight 28</Text>
            <Text style={[styles.body, {lineHeight: 28}]}>{LOREM}</Text>
          </View>
        </View>
      </Section>

      <Section
        title="letterSpacing"
        hint="applied at shaping time (px converted to EM), so the four lines differ in width">
        <Text style={[styles.body, {letterSpacing: 0}]}>letterSpacing 0</Text>
        <Text style={[styles.body, {letterSpacing: 2}]}>letterSpacing 2</Text>
        <Text style={[styles.body, {letterSpacing: 6}]}>letterSpacing 6</Text>
        <Text style={[styles.body, {letterSpacing: -1}]}>letterSpacing -1</Text>
      </Section>

      <Section title="textAlign">
        <Text style={[styles.aligned, {textAlign: 'left'}]}>left aligned</Text>
        <Text style={[styles.aligned, {textAlign: 'center'}]}>center aligned</Text>
        <Text style={[styles.aligned, {textAlign: 'right'}]}>right aligned</Text>
        <Text style={[styles.aligned, {textAlign: 'justify'}]}>{LOREM}</Text>
      </Section>

      <Section title="Weight and size ladder">
        <Text style={[styles.body, {fontWeight: '300'}]}>300 light</Text>
        <Text style={[styles.body, {fontWeight: '400'}]}>400 regular</Text>
        <Text style={[styles.body, {fontWeight: '600'}]}>600 semibold</Text>
        <Text style={[styles.body, {fontWeight: '800'}]}>800 heavy</Text>
        <Text style={[styles.body, {fontSize: 11}]}>11px</Text>
        <Text style={[styles.body, {fontSize: 17}]}>17px</Text>
        <Text style={[styles.body, {fontSize: 28}]}>28px</Text>
      </Section>
    </View>
  );
}
