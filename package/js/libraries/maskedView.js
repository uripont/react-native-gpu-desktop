// @react-native-masked-view/masked-view: shows its children only where
// `maskElement` paints, as strongly as it does. The shell's RNGPUMaskedView
// takes its first child for the mask of the others.
import * as React from 'react';
import { StyleSheet, View } from 'react-native';
import { get } from 'react-native/Libraries/NativeComponent/NativeComponentRegistry';

const NativeMaskedView = get('RNGPUMaskedView', () => ({
  uiViewClassName: 'RNGPUMaskedView',
  validAttributes: {},
}));

/**
 * @param {import('react-native').ViewProps & { maskElement: React.ReactElement }} props
 */
export default function MaskedView({ maskElement, children, ...rest }) {
  if (!React.isValidElement(maskElement)) {
    console.warn('MaskedView: maskElement is not a React element, so nothing is masked.');
    return <View {...rest}>{children}</View>;
  }
  return (
    <NativeMaskedView {...rest}>
      <View aria-hidden collapsable={false} pointerEvents="none" style={StyleSheet.absoluteFill}>
        {maskElement}
      </View>
      {children}
    </NativeMaskedView>
  );
}
