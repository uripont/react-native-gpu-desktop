// ------------------------------------------------------------- 2 layout

import React from 'react';
import {Text, View} from 'react-native';
import {Section, tokens} from './shared';
import {styles} from './styles';

export function LayoutScreen(): React.JSX.Element {
  return (
    <View style={styles.screen}>
      <Section title="Row with gap 12">
        <View style={styles.row}>
          <View style={[styles.tile, {backgroundColor: tokens.accent}]}>
            <Text style={styles.tileText}>flex 1</Text>
          </View>
          <View style={[styles.tile, {backgroundColor: tokens.good}]}>
            <Text style={styles.tileText}>flex 1</Text>
          </View>
          <View style={[styles.tile, {backgroundColor: tokens.warn, flex: 2}]}>
            <Text style={styles.tileText}>flex 2</Text>
          </View>
        </View>
      </Section>

      <Section title="Column with gap 8, justify/align">
        <View style={styles.rowTop}>
          <View style={styles.colBox}>
            <View style={styles.dotA} />
            <View style={styles.dotB} />
            <View style={styles.dotC} />
          </View>
          <View style={[styles.colBox, {alignItems: 'center'}]}>
            <View style={styles.dotA} />
            <View style={styles.dotB} />
          </View>
          <View style={[styles.colBox, {alignItems: 'flex-end', justifyContent: 'space-between'}]}>
            <View style={styles.dotA} />
            <View style={styles.dotC} />
          </View>
        </View>
      </Section>

      <Section
        title="Borders and per-corner radius"
        hint="each side has its own width and color; sides meet on a diagonal">
        <View style={styles.rowTop}>
          <View style={styles.borderSides}>
            <Text style={styles.tileText}>per-side widths</Text>
          </View>
          <View style={styles.borderCorners}>
            <Text style={styles.tileText}>TL 0 / TR 18 / BR 4 / BL 24</Text>
          </View>
          <View style={styles.borderDashed}>
            <Text style={styles.tileText}>dashed 2</Text>
          </View>
          <View style={styles.borderDotted}>
            <Text style={styles.tileText}>dotted 4</Text>
          </View>
        </View>
      </Section>

      <Section title="overflow: hidden + borderRadius 24" hint="children stop at the rounded corners">
        <View style={styles.clipBox}>
          <View style={styles.clipChild} />
          <Text style={styles.tileText}>child overflows on every side</Text>
        </View>
      </Section>

      <Section title="Nested opacity" hint="0.6 inside 0.6 should read as 0.36">
        <View style={styles.rowTop}>
          <View style={[styles.opacityBox, {opacity: 1}]}>
            <Text style={styles.tileText}>1.0</Text>
          </View>
          <View style={[styles.opacityBox, {opacity: 0.6}]}>
            <Text style={styles.tileText}>0.6</Text>
          </View>
          <View style={[styles.opacityBox, {opacity: 0.6}]}>
            <View style={[styles.opacityInner, {opacity: 0.6}]}>
              <Text style={styles.tileText}>0.6 x 0.6</Text>
            </View>
          </View>
        </View>
      </Section>

      <Section title="Absolute positioning">
        <View style={styles.absRoot}>
          <Text style={styles.tileText}>position: relative parent</Text>
          <View style={[styles.absBadge, {top: 6, left: 6, backgroundColor: tokens.accent}]}>
            <Text style={styles.badgeText}>TL</Text>
          </View>
          <View style={[styles.absBadge, {top: 6, right: 6, backgroundColor: tokens.good}]}>
            <Text style={styles.badgeText}>TR</Text>
          </View>
          <View style={[styles.absBadge, {bottom: 6, left: 6, backgroundColor: tokens.warn}]}>
            <Text style={styles.badgeText}>BL</Text>
          </View>
          <View style={[styles.absBadge, {bottom: 6, right: 6, backgroundColor: tokens.bad}]}>
            <Text style={styles.badgeText}>BR</Text>
          </View>
          <View style={styles.absCenter} />
        </View>
      </Section>

      <Section title="transform">
        <View style={styles.transformRow}>
          <View style={styles.transformCell}>
            <View style={[styles.xform, {backgroundColor: tokens.panelBorder}]}>
              <Text style={styles.tileText}>none</Text>
            </View>
            <Text style={styles.label}>baseline</Text>
          </View>
          <View style={styles.transformCell}>
            <View
              style={[
                styles.xform,
                {backgroundColor: tokens.accent, transform: [{translateX: 24}]},
              ]}>
              <Text style={styles.tileText}>tx</Text>
            </View>
            <Text style={styles.label}>transform translateX 24</Text>
          </View>
          <View style={styles.transformCell}>
            <View
              style={[
                styles.xform,
                {backgroundColor: tokens.good, transform: [{scale: 1.35}]},
              ]}>
              <Text style={styles.tileText}>sx</Text>
            </View>
            <Text style={styles.label}>transform scale 1.35</Text>
          </View>
          <View style={styles.transformCell}>
            <View
              style={[
                styles.xform,
                {backgroundColor: tokens.warn, transform: [{rotate: '20deg'}]},
              ]}>
              <Text style={styles.tileText}>rot</Text>
            </View>
            <Text style={styles.label}>transform rotate 20deg</Text>
          </View>
          <View style={styles.transformCell}>
            <View
              style={[
                styles.xform,
                {
                  backgroundColor: tokens.bad,
                  transform: [{translateY: 10}, {rotate: '-12deg'}, {scale: 0.8}],
                },
              ]}>
              <Text style={styles.tileText}>all</Text>
            </View>
            <Text style={styles.label}>transform combined</Text>
          </View>
        </View>
      </Section>
    </View>
  );
}
