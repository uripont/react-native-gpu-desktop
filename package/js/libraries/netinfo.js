// The native module of @react-native-community/netinfo. The system tells
// whether this machine is connected, not through what, so the type is
// `other`. Whether the internet answers is the library's own request.
import { DeviceEventEmitter, TurboModuleRegistry } from 'react-native';

const POLL_MS = 3000;

const native = TurboModuleRegistry.getEnforcing('RNGPUNetwork');

const state = () => {
  const isConnected = native.isConnected();
  return {
    type: isConnected ? 'other' : 'none',
    isConnected,
    details: isConnected ? { isConnectionExpensive: false } : null,
  };
};

let listeners = 0;
let timer = null;
let last = null;

function poll() {
  const next = state();
  if (next.isConnected === last) return;
  last = next.isConnected;
  DeviceEventEmitter.emit('netInfo.networkStatusDidChange', next);
}

export default {
  configure() {},
  getCurrentState: async () => state(),
  addListener() {
    listeners += 1;
    if (timer) return;
    last = native.isConnected();
    timer = setInterval(poll, POLL_MS);
  },
  removeListeners(count) {
    listeners = Math.max(0, listeners - count);
    if (listeners > 0) return;
    clearInterval(timer);
    timer = null;
  },
};
