// ------------------------------------------------------------ 3 shadows

import React from 'react';
import {Text, View} from 'react-native';
import {Section, tokens} from './shared';
import {styles} from './styles';

const SHADOWS = [
  {label: 'no shadow', style: {}},
  {
    label: 'offset 0/2 r4 op .4',
    style: {
      shadowColor: '#000000',
      shadowOffset: {width: 0, height: 2},
      shadowOpacity: 0.4,
      shadowRadius: 4,
    },
  },
  {
    label: 'offset 0/8 r16 op .6',
    style: {
      shadowColor: '#000000',
      shadowOffset: {width: 0, height: 8},
      shadowOpacity: 0.6,
      shadowRadius: 16,
    },
  },
  {
    label: 'colored 8/8 r10',
    style: {
      shadowColor: tokens.accent,
      shadowOffset: {width: 8, height: 8},
      shadowOpacity: 0.9,
      shadowRadius: 10,
    },
  },
  {
    label: 'elevation 8 (android)',
    style: {elevation: 8, shadowColor: tokens.good},
  },
  {
    label: 'tight 0/1 r1',
    style: {
      shadowColor: '#000000',
      shadowOffset: {width: 0, height: 1},
      shadowOpacity: 1,
      shadowRadius: 1,
    },
  },
];

export function ShadowsScreen(): React.JSX.Element {
  return (
    <View style={styles.screen}>
      <Section title="shadowColor / shadowOffset / shadowOpacity / shadowRadius">
        <View style={styles.shadowGrid}>
          {SHADOWS.map(item => (
            <View key={item.label} style={styles.shadowCell}>
              <View style={[styles.shadowCard, item.style]}>
                <Text style={styles.tileText}>card</Text>
              </View>
              <Text style={styles.label}>{item.label}</Text>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title="Shadow on text and on a rounded panel"
        hint="textShadowColor, Offset and Radius blur the glyphs themselves">
        <View style={styles.rowTop}>
          <Text
            style={[
              styles.body,
              {
                fontSize: 22,
                fontWeight: '700',
                textShadowColor: tokens.bad,
                textShadowOffset: {width: 2, height: 2},
                textShadowRadius: 3,
              },
            ]}>
            textShadow
          </Text>
          <View
            style={[
              styles.shadowCard,
              {
                borderRadius: 20,
                shadowColor: tokens.warn,
                shadowOffset: {width: 0, height: 6},
                shadowOpacity: 0.8,
                shadowRadius: 12,
              },
            ]}>
            <Text style={styles.tileText}>radius 20</Text>
          </View>
        </View>
      </Section>
    </View>
  );
}
