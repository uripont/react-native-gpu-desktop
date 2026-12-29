// The native module of expo-secure-store, over the operating system's
// credential store (RNGPUSecrets). A key is kept under the service the app
// names with `keychainService`, which the store scopes to the app's id.
//
// This desktop cannot ask for the user's authentication, so a value that
// requires it is refused rather than kept without it.
import { TurboModuleRegistry } from 'react-native';

const DEFAULT_SERVICE = 'default';

const store = () => TurboModuleRegistry.getEnforcing('RNGPUSecrets');

const refuseAuthentication = (options = {}) => {
  if (options.requireAuthentication === true) {
    throw new Error(
      'requireAuthentication is not supported on the desktop: a value kept with it could not be read back here.',
    );
  }
};

const serviceOf = (options = {}) => options.keychainService ?? DEFAULT_SERVICE;

// The store answers undefined for a value it does not have.
const getValue = (key, options) => {
  refuseAuthentication(options);
  return store().get(serviceOf(options), key) ?? null;
};

const setValue = (value, key, options) => {
  refuseAuthentication(options);
  store().set(serviceOf(options), key, value);
  return true;
};

const deleteValue = (key, options) => {
  store().remove(serviceOf(options), key);
};

export const secureStoreFactories = {
  ExpoSecureStore: () => ({
    // The values of the iOS constants that SecureStore.ts reads.
    AFTER_FIRST_UNLOCK: 0,
    AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY: 1,
    ALWAYS: 2,
    WHEN_PASSCODE_SET_THIS_DEVICE_ONLY: 3,
    ALWAYS_THIS_DEVICE_ONLY: 4,
    WHEN_UNLOCKED: 5,
    WHEN_UNLOCKED_THIS_DEVICE_ONLY: 6,

    canUseBiometricAuthentication: () => false,
    getValueWithKeyAsync: async (key, options) => getValue(key, options),
    getValueWithKeySync: (key, options) => getValue(key, options),
    setValueWithKeyAsync: async (value, key, options) => setValue(value, key, options),
    setValueWithKeySync: (value, key, options) => setValue(value, key, options),
    deleteValueWithKeyAsync: async (key, options) => deleteValue(key, options),
  }),
};
