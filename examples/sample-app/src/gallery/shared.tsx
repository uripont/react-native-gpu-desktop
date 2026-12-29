// Shared gallery pieces: asset constants, LOREM, Button and Section.

import React from 'react';
import {Pressable, Text, View} from 'react-native';
import {styles} from './styles';
export {tokens} from './tokens';

// require()d asset: Metro rewrites it to an asset descriptor, which
// resolves against the bundle's own directory (the host reports it as
// SourceCode.scriptURL) and which bundle-metro.mjs copies there in
// Metro's own layout.
export const ICON = require('../../assets/icon.png');
// The path the other desktop apps use: a relative URI the shell
// resolves next to the bundle (bundle-metro.mjs copies icon.png there).
export const ICON_URI = {uri: 'assets/icon.png'};
// A require()d asset that is mostly transparent, so tintColor has a
// shape to recolor: RN's tint replaces the RGB of every pixel and keeps
// its alpha, which on an opaque source is a flat rectangle by design.
export const MARK = require('../../assets/android-icon-foreground.png');

// Inline data URI: independent of any asset pipeline, so it isolates
// "can the renderer decode and paint an image" from "can it find one".
export const BADGE_URI =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAIAAADYYG7QAAAA70lEQVR42sXXsQ0CQRBD0S0MiUIISOiGGugC0RFIRNABXIQQ3O3Neuyx9GPrhTPtdn982p1ecNvLkVL7BmVMKhBsEoIwEw00bVFMTBDFRAblTXxQ0iQBZUwqEGwSgjCTFgSY5KBRUwVoyFQEipvqQEFTKShiqgatmgygvskD6phsoCWTEyQ1NfiqF5la5vVRmNr1sM80a3qeN3BZEN1EAHFNHBDRRANNWxQTE0QxkUF5Ex+UNElAGZMKBJuEIMykBQEmOWjUVAEaMhWB4qY6UNBUCoqYqkGrJgOob/KAOiYbaMnkBM2azKB/kx/0Y3oDCWrNNeS1Q34AAAAASUVORK5CYII=';

export const LOREM =
  'React Native ships one component tree to every platform; the desktop host paints it on the GPU from the same Fabric mutations the mobile mounting layer consumes, which is why this gallery is the regression target.';

// ---------------------------------------------------------------- utils

// Pressable's style callback only carries `pressed` in core RN (RN-web
// and react-native-macos add `hovered`), so hover is also tracked from
// onHoverIn/onHoverOut.
export type PressState = {pressed: boolean; hovered?: boolean};

export function Button({
  label,
  onPress,
  tone = 'accent',
}: {
  label: string;
  onPress: () => void;
  tone?: 'accent' | 'bad' | 'plain';
}): React.JSX.Element {
  const [hover, setHover] = React.useState(false);
  const base =
    tone === 'bad'
      ? styles.buttonBad
      : tone === 'plain'
        ? styles.buttonPlain
        : styles.button;
  return (
    <Pressable
      accessible={true}
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      onHoverIn={() => setHover(true)}
      onHoverOut={() => setHover(false)}
      style={({pressed, hovered}: PressState) => [
        base,
        (hovered ?? hover) && styles.buttonHovered,
        pressed && styles.buttonPressed,
      ]}>
      <Text style={styles.buttonText}>{label}</Text>
    </Pressable>
  );
}

export function Section({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: string;
  children: React.ReactNode;
}): React.JSX.Element {
  return (
    <View style={styles.section}>
      <Text style={styles.sectionTitle}>{title}</Text>
      {hint ? <Text style={styles.sectionHint}>{hint}</Text> : null}
      <View style={styles.sectionBody}>{children}</View>
    </View>
  );
}
