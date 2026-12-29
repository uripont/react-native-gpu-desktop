// expo's own fetch, which it installs as the global one, needs a native
// module; React Native's does the same work here.
import { fetch as reactNativeFetch } from 'react-native/Libraries/Network/fetch';

export const fetch = (input, init) => reactNativeFetch(input, init);
