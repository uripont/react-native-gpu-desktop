// Desktop version of expo-image/src/ExpoImage: the native view under its
// Image, here React Native's Image over a placeholder. The library has
// resolved the props by now: sources are lists, `contentFit` has a value.
//
// Not supported: `contentPosition`, effects of `transition` other than a
// fade, and SF Symbols.
import * as React from 'react';
import { Animated, Image, StyleSheet, View } from 'react-native';
import decodeBlurhash from 'expo-image/src/utils/blurhash/decode';
import { rgbaToDataURL, thumbHashStringToDataURL } from 'expo-image/src/utils/thumbhash/thumbhash';

const RESIZE_MODES = { contain: 'contain', cover: 'cover', fill: 'stretch', none: 'none', 'scale-down': 'center' };

/** The picture a blurhash or thumbhash stands for, as a data: URL. */
function picture(source) {
  const [, scheme, hash] = source?.uri?.match(/^(blurhash|thumbhash):\/(.*)$/s) ?? [];
  if (!scheme) return source;
  try {
    const text = decodeURIComponent(hash);
    if (scheme === 'thumbhash') return { uri: thumbHashStringToDataURL(text.replace(/\\/g, '/')) };
    const { width = 16, height = 16 } = source;
    return { uri: rgbaToDataURL(width, height, decodeBlurhash(text, width, height)) };
  } catch (error) {
    console.warn(`[expo-image] ${error.message}`);
    return undefined;
  }
}

/** The largest of the sources: it is sharp at any size. */
function best(sources) {
  const usable = (sources ?? []).filter(({ uri }) => uri && !uri.startsWith('sf:'));
  const width = (source) => source.width ?? 0;
  return usable.reduce((a, b) => (width(b) > width(a) ? b : a), usable[0]);
}

export default function ExpoImage({
  style,
  source,
  placeholder,
  contentFit,
  placeholderContentFit = 'scale-down',
  tintColor,
  blurRadius,
  transition,
  alt,
  accessibilityLabel,
  onLoadStart,
  onLoad,
  onProgress,
  onError,
  onLoadEnd,
  onDisplay,
  nativeViewRef,
  containerViewRef,
  ...props
}) {
  const main = best(source);
  const waiting = best(placeholder);
  const image = React.useMemo(() => picture(main), [main?.uri, main?.headers]);
  const before = React.useMemo(() => picture(waiting), [waiting?.uri]);
  const [loaded, setLoaded] = React.useState(null);
  const shown = loaded === image?.uri;

  const duration = transition?.duration ?? 0;
  const [opacity] = React.useState(() => new Animated.Value(duration ? 0 : 1));
  React.useEffect(() => {
    if (!duration || !shown) return undefined;
    opacity.setValue(0);
    const fade = Animated.timing(opacity, { toValue: 1, duration, useNativeDriver: true });
    fade.start();
    return () => fade.stop();
  }, [shown, duration, opacity]);

  const { tintColor: tintStyle, ...container } = StyleSheet.flatten(style) ?? {};
  const fill = [StyleSheet.absoluteFill, styles.fill];
  return (
    <View
      {...props}
      ref={nativeViewRef}
      accessibilityLabel={accessibilityLabel ?? alt}
      style={[styles.container, container]}
    >
      {before && !shown && (
        <Image source={before} resizeMode={RESIZE_MODES[placeholderContentFit]} style={fill} />
      )}
      {image && (
        <Animated.Image
          source={image}
          resizeMode={RESIZE_MODES[contentFit]}
          blurRadius={blurRadius}
          style={[fill, { opacity, tintColor: tintColor ?? tintStyle }]}
          onLoadStart={onLoadStart}
          onLoad={({ nativeEvent: { source: size } }) => {
            setLoaded(image.uri);
            onLoad?.({
              cacheType: 'none',
              source: { url: main.uri, width: size.width, height: size.height, mediaType: null, isAnimated: false },
            });
            onDisplay?.();
          }}
          onError={({ nativeEvent }) => onError?.({ error: String(nativeEvent.error) })}
          onLoadEnd={onLoadEnd}
        />
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  container: { overflow: 'hidden' },
  // A packaged image otherwise brings its own size.
  fill: { width: '100%', height: '100%' },
});
