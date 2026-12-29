// react-native-gesture-handler/src/components/GestureHandlerRootView.
import { StyleSheet, View } from 'react-native';
import GestureHandlerRootViewContext from 'react-native-gesture-handler/src/GestureHandlerRootViewContext';

import { rootProps } from './pointer';

export default function GestureHandlerRootView({ style, ...rest }) {
  return (
    <GestureHandlerRootViewContext.Provider value>
      <View style={style ?? styles.container} {...rootProps} {...rest} />
    </GestureHandlerRootViewContext.Provider>
  );
}

const styles = StyleSheet.create({ container: { flex: 1 } });
