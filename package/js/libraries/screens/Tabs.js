// react-native-screens' `Tabs.Host` and `Tabs.Screen`, the native tab bar of
// Expo Router's `NativeTabs` and React Navigation's native bottom tabs. Its
// own version without a native module is a pair of plain Views.
//
// A bar along the bottom edge, with labels beside the icons once there is
// room, as on an iPad. An SF Symbol and an image of an asset catalog have
// nothing to draw them here, so those tabs show their label alone.
import { Children, createContext, useContext, useEffect, useLayoutEffect, useMemo, useState } from 'react';
import { Image, Pressable, StyleSheet, Text, useColorScheme, useWindowDimensions, View } from 'react-native';

const HostContext = createContext(null);
const IndexContext = createContext(0);

const ROOM_FOR_INLINE_LABELS = 600;
const COLORS = {
  light: { bar: '#ffffff', line: '#d8d8d8', normal: '#6b6b6b', selected: '#007aff', badge: '#ff3b30' },
  dark: { bar: '#121212', line: '#272729', normal: '#98989d', selected: '#0a84ff', badge: '#ff453a' },
};

function TabsHost(props) {
  const { children, navStateRequest, tabBarHidden, colorScheme, nativeContainerStyle, ios } = props;
  const { selectedScreenKey, baseProvenance = 0 } = navStateRequest;
  // What each screen says about its tab, by its place among the children.
  const [tabs, setTabs] = useState({});
  const systemScheme = useColorScheme();
  const colors = COLORS[colorScheme && colorScheme !== 'inherit' ? colorScheme : systemScheme] ?? COLORS.light;

  const host = useMemo(() => ({ selectedScreenKey, setTabs }), [selectedScreenKey]);
  // The same elements while only `tabs` changes, so that a screen telling
  // about its tab is not rendered again for it.
  const screens = useMemo(
    () => Children.map(children, (child, index) => <IndexContext value={index}>{child}</IndexContext>),
    [children],
  );

  const select = (tab) => {
    if (tab.preventNativeSelection) {
      const preventedScreenKey = tab.screenKey;
      props.onTabSelectionPrevented?.({
        nativeEvent: { selectedScreenKey, provenance: baseProvenance, preventedScreenKey },
      });
      return;
    }
    props.onTabSelected?.({
      nativeEvent: {
        selectedScreenKey: tab.screenKey,
        provenance: baseProvenance + 1,
        isRepeated: tab.screenKey === selectedScreenKey,
        hasTriggeredSpecialEffect: false,
        actionOrigin: 'user',
      },
    });
  };

  const items = Object.values(tabs);
  const appearance = items.find((tab) => tab.screenKey === selectedScreenKey)?.ios?.standardAppearance;
  const bar = {
    backgroundColor: appearance?.tabBarBackgroundColor ?? colors.bar,
    borderTopColor: appearance?.tabBarShadowColor ?? colors.line,
  };

  return (
    <HostContext value={host}>
      <View style={[styles.host, nativeContainerStyle]}>
        <View style={styles.host}>{screens}</View>
        {ios?.bottomAccessory?.('regular')}
        {!tabBarHidden && (
          <View role="tablist" style={[styles.bar, bar]}>
            {items.map((tab) => (
              <TabItem
                key={tab.screenKey}
                tab={tab}
                selected={tab.screenKey === selectedScreenKey}
                tintColor={ios?.tabBarTintColor}
                colors={colors}
                onPress={() => select(tab)}
              />
            ))}
          </View>
        )}
      </View>
    </HostContext>
  );
}

function TabItem({ tab, selected, tintColor, colors, onPress }) {
  const inline = useWindowDimensions().width >= ROOM_FOR_INLINE_LABELS;
  const { icon, selectedIcon, standardAppearance, systemItem } = tab.ios ?? {};
  const states = standardAppearance?.[inline ? 'inline' : 'stacked'];
  const look = states?.[selected ? 'selected' : 'normal'] ?? {};
  const color = (selected && tintColor) || (selected ? colors.selected : colors.normal);
  const shownIcon = (selected && selectedIcon) || icon;
  const source = shownIcon?.templateSource ?? shownIcon?.imageSource;
  const title = tab.title ?? (systemItem ? titleOf(systemItem) : '');

  return (
    <Pressable
      role="tab"
      aria-selected={selected}
      aria-label={tab.tabBarItemAccessibilityLabel ?? title}
      testID={tab.tabBarItemTestID}
      onPress={onPress}
      style={[styles.item, inline && styles.inlineItem]}
    >
      {source && (
        <Image
          source={source}
          resizeMode="contain"
          style={[styles.icon, shownIcon.templateSource && { tintColor: look.tabBarItemIconColor ?? color }]}
        />
      )}
      {title !== '' && (
        <Text
          numberOfLines={1}
          style={{
            color: look.tabBarItemTitleFontColor ?? color,
            fontFamily: look.tabBarItemTitleFontFamily,
            fontSize: look.tabBarItemTitleFontSize ?? (inline ? 13 : 10),
            fontStyle: look.tabBarItemTitleFontStyle,
            fontWeight: look.tabBarItemTitleFontWeight ?? '500',
          }}
        >
          {title}
        </Text>
      )}
      {!!tab.badgeValue && (
        <View style={[styles.badge, { backgroundColor: look.tabBarItemBadgeBackgroundColor ?? colors.badge }]}>
          {tab.badgeValue !== ' ' && <Text style={styles.badgeText}>{tab.badgeValue}</Text>}
        </View>
      )}
    </Pressable>
  );
}

/** `mostRecent` is "Most Recent". */
function titleOf(systemItem) {
  return systemItem.replace(/^./, (c) => c.toUpperCase()).replace(/(?=[A-Z])\B/g, ' ');
}

function TabsScreen({ children, style, onWillAppear, onDidAppear, onWillDisappear, onDidDisappear, ...tab }) {
  const { selectedScreenKey, setTabs } = useContext(HostContext);
  const index = useContext(IndexContext);
  const selected = tab.screenKey === selectedScreenKey;

  useLayoutEffect(() => setTabs((tabs) => ({ ...tabs, [index]: tab })));
  useLayoutEffect(() => () => setTabs(({ [index]: _, ...others }) => others), [index, setTabs]);

  useEffect(() => {
    if (!selected) return undefined;
    const event = { nativeEvent: {} };
    onWillAppear?.(event);
    onDidAppear?.(event);
    return () => {
      onWillDisappear?.(event);
      onDidDisappear?.(event);
    };
    // Only for a change of the selection, not of the handlers.
  }, [selected]);

  return <View style={[style, StyleSheet.absoluteFill, !selected && styles.hidden]}>{children}</View>;
}

const styles = StyleSheet.create({
  host: { flex: 1 },
  hidden: { display: 'none' },
  bar: {
    height: 49,
    flexDirection: 'row',
    justifyContent: 'center',
    borderTopWidth: StyleSheet.hairlineWidth,
  },
  item: { flexGrow: 1, maxWidth: 200, alignItems: 'center', justifyContent: 'center', gap: 2 },
  inlineItem: { flexDirection: 'row', gap: 8 },
  icon: { width: 24, height: 24 },
  badge: { minWidth: 8, minHeight: 8, borderRadius: 9 },
  badgeText: { color: '#ffffff', fontSize: 11, lineHeight: 16, paddingHorizontal: 5, textAlign: 'center' },
});

export const Tabs = { Host: TabsHost, Screen: TabsScreen };
