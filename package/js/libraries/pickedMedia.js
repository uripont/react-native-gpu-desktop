// What the picker libraries have in common: MIME types as the extensions the
// file dialog knows, and what they tell about a picture.
import { Image, TurboModuleRegistry } from 'react-native';

const EXTENSIONS = {
  'image/*': ['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp', 'heic', 'heif', 'tif', 'tiff', 'svg'],
  'video/*': ['mp4', 'm4v', 'mov', 'webm', 'avi', 'mkv'],
  'audio/*': ['mp3', 'm4a', 'wav', 'ogg', 'flac', 'aac'],
  'text/*': ['txt', 'md', 'csv', 'html', 'htm', 'json', 'xml'],
  'application/json': ['json'],
  'application/pdf': ['pdf'],
  'application/zip': ['zip'],
  'audio/mpeg': ['mp3'],
  'image/gif': ['gif'],
  'image/jpeg': ['jpg', 'jpeg'],
  'image/jpg': ['jpg', 'jpeg'],
  'image/png': ['png'],
  'image/webp': ['webp'],
  'text/csv': ['csv'],
  'text/plain': ['txt'],
  'video/mp4': ['mp4'],
  'video/quicktime': ['mov'],
};

/** The extensions of all `mimeTypes`; none, which is every file, if one is not known. */
export function extensionsOf(mimeTypes) {
  const known = mimeTypes.map((type) => EXTENSIONS[type]);
  return known.includes(undefined) ? [] : [...new Set(known.flat())];
}

export const base64Of = (uri) => TurboModuleRegistry.getEnforcing('RNGPUFiles').read(uri, 'base64');

/** Zero for a file that is not an image, or cannot be measured. */
export async function sizeOf({ uri, mimeType }) {
  const unknown = { width: 0, height: 0 };
  return mimeType?.startsWith('image/') ? Image.getSize(uri).catch(() => unknown) : unknown;
}
