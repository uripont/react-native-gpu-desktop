// The native half of expo-modules-core: `globalThis.expo`, with the classes
// Expo's packages extend and the modules they ask for. The library has the
// classes in JavaScript, for the web; the modules are in modules.js.
import { installExpoGlobalPolyfill } from 'expo-modules-core/src/polyfill/dangerous-internal';
import { moduleFactories } from './modules';

installExpoGlobalPolyfill();

for (const [name, create] of Object.entries(moduleFactories)) {
  let module;
  Object.defineProperty(globalThis.expo.modules, name, {
    enumerable: true,
    get: () => (module ??= create(globalThis.expo)),
  });
}

// A native view this host does not have is a plain View with its children.
globalThis.expo.getViewConfig = () => ({ validAttributes: {}, directEventTypes: {} });
