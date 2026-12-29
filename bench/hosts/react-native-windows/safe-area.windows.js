// What the benchmark's apps use of react-native-safe-area-context (see
// metro.config.js).
import { View } from 'react-native';

const insets = { top: 0, right: 0, bottom: 0, left: 0 };

export const SafeAreaProvider = ({ children }) => <View style={{ flex: 1 }}>{children}</View>;
export const useSafeAreaInsets = () => insets;
