// Component gallery: the "typical React Native surface" this desktop host
// has to support, laid out one concern per screen so a screenshot of any
// screen is a regression test for a slice of the renderer. Plain React
// Native primitives only (no react-strict-dom), so nothing here is
// desktop-specific: the same file runs on iOS, Android and RN-web unchanged.
// A section's hint says where the host still differs.
//
// Bundle with:
//   node ../../package/js/bundle-metro.mjs --entry index.desktop-gallery.js --out app-fabric-gallery

import React from 'react';
import {Pressable, ScrollView, Text, View} from 'react-native';
import {PressState} from './gallery/shared';
import {styles} from './gallery/styles';
import {TypographyScreen} from './gallery/Typography';
import {LayoutScreen} from './gallery/Layout';
import {ShadowsScreen} from './gallery/Shadows';
import {InputsScreen} from './gallery/Inputs';
import {ListsScreen} from './gallery/Lists';
import {AnimatedScreen} from './gallery/Animated';
import {ImagesScreen} from './gallery/Images';
import {OverlaysScreen} from './gallery/Overlays';
import {InteractionScreen} from './gallery/Interaction';

// ----------------------------------------------------------------- shell

type Screen = {
  key: string;
  title: string;
  note: string;
  scroll: boolean;
  render: () => React.JSX.Element;
};

const SCREENS: Screen[] = [
  {
    key: 'typography',
    title: '1 Typography',
    note: 'nested spans, numberOfLines, lineHeight, letterSpacing, alignment',
    scroll: true,
    render: () => <TypographyScreen />,
  },
  {
    key: 'layout',
    title: '2 Layout',
    note: 'flex, gap, borders, radii, overflow, opacity, absolute, transforms',
    scroll: true,
    render: () => <LayoutScreen />,
  },
  {
    key: 'shadows',
    title: '3 Shadows',
    note: 'shadowColor/Offset/Opacity/Radius and elevation',
    scroll: true,
    render: () => <ShadowsScreen />,
  },
  {
    key: 'inputs',
    title: '4 Inputs',
    note: 'TextInput variants, Switch, press and hover feedback',
    scroll: true,
    render: () => <InputsScreen />,
  },
  {
    key: 'lists',
    title: '5 Lists',
    note: '200-row ScrollView, horizontal strip, 500-item FlatList',
    scroll: false,
    render: () => <ListsScreen />,
  },
  {
    key: 'animated',
    title: '6 Animated',
    note: 'timing/spring/loop, native vs JS driver, rAF frame counter',
    scroll: true,
    render: () => <AnimatedScreen />,
  },
  {
    key: 'images',
    title: '7 Images',
    note: 'sources, intrinsic size, resizeMode, tintColor',
    scroll: true,
    render: () => <ImagesScreen />,
  },
  {
    key: 'overlays',
    title: '8 Modal + spinner',
    note: 'Modal and ActivityIndicator behind buttons',
    scroll: true,
    render: () => <OverlaysScreen />,
  },
  {
    key: 'interaction',
    title: '9 Interaction',
    note: 'press coordinates, accessible counter, three-field form',
    scroll: true,
    render: () => <InteractionScreen />,
  },
];

export default function AppGallery(): React.JSX.Element {
  const [activeKey, setActiveKey] = React.useState(SCREENS[0].key);
  const active = SCREENS.find(s => s.key === activeKey) ?? SCREENS[0];
  const body = active.render();

  return (
    <View style={styles.root}>
      <View style={styles.sidebar}>
        <Text style={styles.sidebarTitle}>Component gallery</Text>
        <Text style={styles.sidebarSubtitle}>plain React Native</Text>
        <ScrollView style={styles.sidebarScroll}>
          {SCREENS.map(screen => {
            const selected = screen.key === activeKey;
            return (
              <Pressable
                key={screen.key}
                accessible={true}
                accessibilityRole="button"
                accessibilityLabel={`Show ${screen.title}`}
                accessibilityState={{selected}}
                onPress={() => setActiveKey(screen.key)}
                style={({pressed}: PressState) => [
                  styles.navItem,
                  selected && styles.navItemActive,
                  pressed && styles.navItemPressed,
                ]}>
                <Text
                  style={[styles.navText, selected && styles.navTextActive]}
                  numberOfLines={1}>
                  {screen.title}
                </Text>
              </Pressable>
            );
          })}
        </ScrollView>
      </View>

      <View style={styles.main}>
        <View style={styles.mainHeader}>
          <Text style={styles.mainTitle}>{active.title}</Text>
          <Text style={styles.mainNote}>{active.note}</Text>
        </View>
        {active.scroll ? (
          <ScrollView style={styles.mainScroll}>{body}</ScrollView>
        ) : (
          <View style={styles.mainScroll}>{body}</View>
        )}
      </View>
    </View>
  );
}
