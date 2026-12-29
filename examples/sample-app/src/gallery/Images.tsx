// ------------------------------------------------------------- 7 images

import React from 'react';
import {Image, Text, View} from 'react-native';
import {BADGE_URI, ICON, ICON_URI, MARK, Section, tokens} from './shared';
import {styles} from './styles';

const RESIZE_MODES = ['cover', 'contain', 'stretch', 'center', 'repeat'] as const;

export function ImagesScreen(): React.JSX.Element {
  return (
    <View style={styles.screen}>
      <Section title="Sources">
        <View style={styles.rowTop}>
          <View style={styles.imageCell}>
            <Image source={ICON_URI} style={styles.image64} />
            <Text style={styles.label}>{'{uri: \'assets/icon.png\'}'}</Text>
            <Text style={styles.label}>relative, resolved next to bundle</Text>
          </View>
          <View style={styles.imageCell}>
            <Image source={ICON} style={styles.image64} />
            <Text style={styles.label}>require('../assets/icon.png')</Text>
            <Text style={styles.label}>asset registry, resolved via scriptURL</Text>
          </View>
          <View style={styles.imageCell}>
            <Image source={{uri: BADGE_URI}} style={styles.image64} />
            <Text style={styles.label}>data: URI</Text>
          </View>
        </View>
      </Section>

      <Section
        title="Intrinsic size"
        hint="the host ImageManager reads the source header, so Yoga measures the image like a CSS replaced element">
        <View style={styles.rowTop}>
          <View style={styles.intrinsicBox}>
            <Image source={{uri: BADGE_URI}} />
            <Text style={styles.label}>no width/height: 48x48, its own size</Text>
          </View>
          <View style={styles.intrinsicBox}>
            <Image source={ICON_URI} style={styles.widthOnly} />
            <Text style={styles.label}>width 48 only: height from aspect</Text>
          </View>
        </View>
      </Section>

      <Section
        title="resizeMode, 96x56 frames"
        hint="center is contain that never scales up; repeat tiles the source, scaled down to fit the frame first">
        <View style={styles.rowTop}>
          {RESIZE_MODES.map(mode => (
            <View key={mode} style={styles.imageCell}>
              <View style={styles.imageFrame}>
                <Image
                  source={ICON_URI}
                  resizeMode={mode}
                  style={styles.imageFill}
                />
              </View>
              <Text style={styles.label}>{mode}</Text>
            </View>
          ))}
        </View>
      </Section>

      <Section
        title="tintColor and borderRadius"
        hint="tintColor recolors every pixel and keeps its alpha, so a transparent source keeps its shape and an opaque one fills">
        <View style={styles.rowTop}>
          <View style={styles.imageCell}>
            <Image source={MARK} style={styles.image64} />
            <Text style={styles.label}>none (transparent source)</Text>
          </View>
          <View style={styles.imageCell}>
            <Image
              source={MARK}
              style={[styles.image64, {tintColor: tokens.accent}]}
            />
            <Text style={styles.label}>tintColor accent</Text>
          </View>
          <View style={styles.imageCell}>
            <Image
              source={MARK}
              style={[styles.image64, {tintColor: tokens.bad}]}
            />
            <Text style={styles.label}>tintColor red</Text>
          </View>
          <View style={styles.imageCell}>
            <Image
              source={ICON_URI}
              style={[styles.image64, {tintColor: tokens.good}]}
            />
            <Text style={styles.label}>opaque source: fills, as RN does</Text>
          </View>
          <View style={styles.imageCell}>
            <Image source={ICON_URI} style={[styles.image64, {borderRadius: 32}]} />
            <Text style={styles.label}>borderRadius 32</Text>
          </View>
        </View>
      </Section>
    </View>
  );
}
