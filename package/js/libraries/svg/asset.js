// Where react-native-svg finds an image: as React Native's own Image does,
// not at a URL of a web server.
import { Image } from 'react-native';

export const resolveAssetUri = (source) =>
  typeof source === 'string' ? { uri: source } : Image.resolveAssetSource(source);
