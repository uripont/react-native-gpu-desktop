// Desktop version of react-native/Libraries/ReactNative/AppContainer-prod,
// the component every root is wrapped in: React Native's own, plus the
// place where dialogs show (Dialogs.js): Alert and the action and share
// sheets, and the listeners for keys (../keyboard.ts), which bubble up to here.
import * as React from 'react';
import { View } from 'react-native';
import AppContainer from 'react-native/Libraries/ReactNative/AppContainer-prod';
import { rootKeyHandlers } from '../keyboard';
import { DialogHost } from './Dialogs';

export default function DesktopAppContainer({ children, ...props }) {
  return (
    <AppContainer {...props}>
      <View {...rootKeyHandlers} pointerEvents="box-none" style={{ flex: 1 }}>
        {children}
        <DialogHost />
      </View>
    </AppContainer>
  );
}
