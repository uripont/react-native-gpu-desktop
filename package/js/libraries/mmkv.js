// What react-native-mmkv's web version stores in and how it turns a buffer
// into a string: the store keeps strings only.
import { TurboModuleRegistry } from 'react-native';

const native = TurboModuleRegistry.getEnforcing('RNGPUKeyValue');

export const LOCAL_STORAGE_KEY_WILDCARD = '\\';

// The library lists the keys with Object.keys().
const storage = new Proxy(
  {
    getItem: (key) => native.getItem(key) ?? null,
    setItem: (key, value) => native.setItem(key, value),
    removeItem: (key) => native.removeItem(key),
  },
  {
    ownKeys: () => native.keys(),
    getOwnPropertyDescriptor: (_, key) => ({ value: native.getItem(key), enumerable: true, configurable: true }),
  }
);

export const getLocalStorage = () => storage;

// A buffer that is UTF-8 is kept as its text, so that it also reads as a
// string. Any other has one character per byte after this mark.
const BYTES = '\0bytes:';

export const createTextDecoder = () => ({
  decode: (buffer) => {
    try {
      return new TextDecoder('utf-8', { fatal: true }).decode(buffer);
    } catch {
      return BYTES + Array.from(new Uint8Array(buffer), (byte) => String.fromCharCode(byte)).join('');
    }
  },
});

export const createTextEncoder = () => ({
  encode: (text) =>
    text.startsWith(BYTES)
      ? Uint8Array.from(text.slice(BYTES.length), (char) => char.charCodeAt(0))
      : new TextEncoder().encode(text),
});
