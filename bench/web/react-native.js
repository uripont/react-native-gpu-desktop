// What `react-native` means in the web build: react-native-web, plus the one
// export the React Native template's screen needs that it does not have.
import { version } from 'react-native/package.json';

export * from 'react-native-web';

export const ReactNativeVersion = { getVersionString: () => version };
