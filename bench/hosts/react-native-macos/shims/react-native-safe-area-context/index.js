// Stand-in for react-native-safe-area-context on react-native-macos, which has no native
// module for it. Insets are zero and the provider and view render their children unchanged.
import React from 'react';
import { View } from 'react-native';

const zeroInsets = { top: 0, right: 0, bottom: 0, left: 0 };
const zeroFrame = { x: 0, y: 0, width: 800, height: 600 };

export function SafeAreaProvider({ children }) {
  return children;
}

export function SafeAreaView(props) {
  return <View {...props} />;
}

export function useSafeAreaInsets() {
  return zeroInsets;
}

export function useSafeAreaFrame() {
  return zeroFrame;
}
