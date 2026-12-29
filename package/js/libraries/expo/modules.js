// The native modules of Expo's packages, by the names the packages ask for.
// Each is made on first use, from the classes in `globalThis.expo`.
//
// A package whose module is missing here throws "Cannot find native module"
// when it is imported, as in an iOS app that lacks the package's native
// half. An app can provide one itself: a Rust module of the same name
// (rngpu_shell::native_module) is found too.
import { Image, Linking, NativeModules, TurboModuleRegistry } from 'react-native';

import { locale } from '../locale';
import { legacyApi, newApi } from './fileSystem';
import { pickerFactories } from './pickers';
import { secureStoreFactories } from './secureStore';
import { sqliteFactories } from './sqlite';

const application = () => TurboModuleRegistry.getEnforcing('RNGPUApplication').getConstants();
const nothing = async () => {};

/** A module that also emits events nobody sends here. */
const withEvents = ({ NativeModule }, methods) => Object.assign(new NativeModule(), methods);

export const moduleFactories = {
  ...pickerFactories,
  ...secureStoreFactories,
  ...sqliteFactories,

  // Assets are files beside the bundle, or URLs that load when they are used.
  ExpoAsset: () => ({ downloadAsync: async (url) => url }),

  ExpoApplication: () => {
    const { name, id, version } = application();
    return {
      applicationName: name,
      applicationId: id,
      nativeApplicationVersion: version,
      nativeBuildVersion: version,
    };
  },

  ExpoClipboard: (expo) => {
    const clipboard = TurboModuleRegistry.getEnforcing('Clipboard');
    return withEvents(expo, {
      isPasteButtonAvailable: false,
      getStringAsync: () => clipboard.getString(),
      setStringAsync: async (text) => {
        clipboard.setString(text);
        return true;
      },
      hasStringAsync: async () => (await clipboard.getString()) !== '',
      hasImageAsync: async () => false,
      hasUrlAsync: async () => false,
    });
  },

  // __rngpuExpoConfig is the app's own configuration (app.json), which
  // bundle-metro.mjs puts before the bundle.
  ExponentConstants: () => {
    const manifest = globalThis.__rngpuExpoConfig ?? {};
    return {
      appOwnership: null,
      executionEnvironment: 'bare',
      sessionId: globalThis.expo.uuidv4(),
      isHeadless: false,
      expoVersion: null,
      expoRuntimeVersion: manifest.sdkVersion ?? null,
      deviceName: null,
      systemFonts: [],
      statusBarHeight: 0,
      debugMode: __DEV__,
      manifest,
      getWebViewUserAgentAsync: async () => null,
    };
  },

  ExponentFileSystem: legacyApi,

  ExpoDevice: () => {
    const { machine, systemName, osVersion } = NativeModules.DeviceInfo.getConstants();
    const DESKTOP = 3;
    return {
      isDevice: true,
      brand: null,
      manufacturer: null,
      modelName: null,
      deviceYearClass: null,
      deviceType: DESKTOP,
      totalMemory: null,
      supportedCpuArchitectures: [machine],
      osName: systemName,
      osVersion,
      osBuildId: null,
      osInternalBuildId: null,
      deviceName: null,
      getDeviceTypeAsync: async () => DESKTOP,
      isRootedExperimentalAsync: async () => false,
    };
  },

  ExpoFontLoader: () => {
    const fonts = TurboModuleRegistry.getEnforcing('RNGPUFonts');
    return {
      getLoadedFonts: () => fonts.loaded(),
      loadAsync: (name, uri) => fonts.load(name, uri),
    };
  },

  FileSystem: newApi,

  // No desktop vibrates.
  ExpoHaptics: () => ({
    notificationAsync: nothing,
    impactAsync: nothing,
    selectionAsync: nothing,
    performHapticsAsync: nothing,
  }),

  // What ExpoImage.js beside this file draws; see there.
  ExpoImage: ({ SharedRef }) => {
    class ImageRef extends SharedRef {
      nativeRefType = 'image';
      scale = 1;
      mediaType = null;
      constructor(source) {
        super();
        Object.assign(this, source);
      }
      // What the library passes to its view in place of the reference.
      get __expo_shared_object_id__() {
        return [this];
      }
    }
    return {
      Image: ImageRef,
      prefetch: async (urls) => {
        const loaded = await Promise.allSettled(urls.map((url) => Image.prefetch(url)));
        return loaded.every(({ status }) => status === 'fulfilled');
      },
      loadAsync: async ({ uri, headers }) => {
        const { width, height } = await Image.getSizeWithHeaders(uri, headers ?? {});
        return new ImageRef({ uri, headers, width, height });
      },
      clearMemoryCache: async () => false,
      clearDiskCache: async () => false,
      getCachePathAsync: async () => null,
      readFromCacheAsync: async () => null,
      configureCache() {},
    };
  },

  ExpoKeepAwake: (expo) => withEvents(expo, { activate: nothing, deactivate: nothing, isActivated: async () => false }),

  // The link that started the app, and then the latest one.
  ExpoLinking: (expo) => {
    let current = application().initialURL;
    const linking = withEvents(expo, {
      getLinkingURL: () => current,
      clearInitialURL() {
        current = null;
      },
    });
    Linking.addEventListener('url', ({ url }) => {
      current = url;
      linking.emit('onURLReceived', { url });
    });
    return linking;
  },

  ExpoLocalization: (expo) => {
    const { language, region, currency } = locale;
    const languageAndRegion = {
      languageTag: locale.languageTag,
      languageCode: language,
      languageScriptCode: locale.script,
      regionCode: region,
      languageRegionCode: region,
      textDirection: locale.isRTL ? 'rtl' : 'ltr',
      digitGroupingSeparator: locale.groupingSeparator,
      decimalSeparator: locale.decimalSeparator,
      measurementSystem: locale.usesMetricSystem ? (region === 'GB' ? 'uk' : 'metric') : 'us',
      currencyCode: currency,
      currencySymbol: null,
      languageCurrencyCode: currency,
      languageCurrencySymbol: null,
      temperatureUnit: locale.usesFahrenheit ? 'fahrenheit' : 'celsius',
    };
    const calendar = {
      calendar: 'gregory',
      timeZone: locale.timeZone,
      uses24hourClock: locale.uses24HourClock,
      firstWeekday: locale.firstWeekday,
    };
    return withEvents(expo, { getLocales: () => [languageAndRegion], getCalendars: () => [calendar] });
  },

  ExpoNetwork: (expo) => {
    const network = TurboModuleRegistry.getEnforcing('RNGPUNetwork');
    return withEvents(expo, {
      getNetworkStateAsync: async () => {
        const isConnected = network.isConnected();
        return { type: isConnected ? 'OTHER' : 'NONE', isConnected, isInternetReachable: isConnected };
      },
    });
  },

  ExpoSystemUI: () => ({ getBackgroundColorAsync: async () => null, setBackgroundColorAsync: nothing }),

  // Pages open in the user's own browser, which tells the app nothing back.
  ExpoWebBrowser: () => ({
    openBrowserAsync: async (url) => {
      await Linking.openURL(url);
      return { type: 'opened' };
    },
  }),
};
