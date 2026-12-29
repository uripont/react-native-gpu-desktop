// react-native-device-info over a native module in JavaScript. What the
// host does not read from the system has the library's own value for
// "unknown".
const { NativeModules, TurboModuleRegistry } = require('react-native');

const app = TurboModuleRegistry.getEnforcing('RNGPUApplication').getConstants();
const { systemName, osVersion, machine } = NativeModules.DeviceInfo.getConstants();

// Random, made on the first run and kept: it names this installation.
function uniqueId() {
  const store = TurboModuleRegistry.getEnforcing('RNGPUKeyValue');
  const KEY = 'react-native-device-info.uniqueId';
  let id = store.getItem(KEY);
  if (!id) {
    id = globalThis.crypto.randomUUID().toUpperCase();
    store.setItem(KEY, id);
  }
  return id;
}

const getters = {
  getUniqueId: uniqueId,
  getSupportedAbis: () => [machine],
  getBuildId: () => 'unknown',
  getCarrier: () => 'unknown',
  getDeviceName: () => 'unknown',
  getInstallerPackageName: () => 'unknown',
  getIpAddress: () => 'unknown',
  getUserAgent: () => 'unknown',
  getBatteryLevel: () => -1,
  getBrightness: () => -1,
  getFirstInstallTime: () => -1,
  getFreeDiskStorage: () => -1,
  getStartupTime: () => -1,
  getTotalDiskCapacity: () => -1,
  getTotalMemory: () => -1,
  getUsedMemory: () => -1,
  getFontScale: () => 1,
  getPowerState: () => ({}),
  getAvailableLocationProviders: () => ({}),
  isBatteryCharging: () => false,
  isBluetoothHeadphonesConnected: () => false,
  isEmulator: () => false,
  isHeadphonesConnected: () => false,
  isLocationEnabled: () => false,
  isPinOrFingerprintSet: () => false,
};

const native = {
  appName: app.name ?? 'unknown',
  appVersion: app.version ?? 'unknown',
  buildNumber: app.version ?? 'unknown',
  bundleId: app.id ?? 'unknown',
  brand: 'unknown',
  model: 'unknown',
  deviceId: 'unknown',
  deviceType: 'Desktop',
  isTablet: false,
  isLowRamDevice: false,
  isDisplayZoomed: false,
  systemName,
  systemVersion: osVersion,
  addListener() {},
  removeListeners() {},
};
for (const [name, get] of Object.entries(getters)) {
  native[name] = async () => get();
  native[`${name}Sync`] = get;
}

globalThis.__rngpuProvideModule('RNDeviceInfo', native);
module.exports = require('react-native-device-info');
