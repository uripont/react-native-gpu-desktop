// react-native-keychain over the operating system's credential store
// (RNGPUSecrets), with the library's own functions and enums. A generic
// password and an internet credential are each one value: their username
// and password as JSON, under a namespace of their own and the service or
// server that names them.
//
// This desktop cannot ask for the user's authentication, so a request that
// asks for access control is refused rather than kept without it. Where the
// library answers for a platform with no such feature (biometrics, shared
// web credentials, listing services), this answers the same way.
import { TurboModuleRegistry } from 'react-native';
import {
  ACCESS_CONTROL,
  ACCESSIBLE,
  AUTHENTICATION_TYPE,
  BIOMETRY_TYPE,
  ERROR_CODE,
  SECURITY_LEVEL,
  STORAGE_TYPE,
} from 'react-native-keychain/src/enums';

export * from 'react-native-keychain/src/enums';

const GENERIC = 'react-native-keychain.generic';
const INTERNET = 'react-native-keychain.internet';
const DEFAULT_NAME = 'default';
const STORAGE = 'keychain';

const store = () => TurboModuleRegistry.getEnforcing('RNGPUSecrets');

const refuseAccessControl = (options = {}) => {
  if (options.accessControl) {
    throw new Error(
      'accessControl is not supported on the desktop: a credential kept with it could not be read back here.',
    );
  }
};

const read = (namespace, name) => {
  const text = store().get(namespace, name);
  return text == null ? null : JSON.parse(text);
};

const write = (namespace, name, username, password) => {
  store().set(namespace, name, JSON.stringify({ username, password }));
  return { service: name, storage: STORAGE };
};

const remove = (namespace, name) => {
  store().remove(namespace, name);
  return true;
};

const found = (namespace, name, extra) => {
  const credentials = read(namespace, name);
  return credentials ? { ...extra, ...credentials, storage: STORAGE } : false;
};

const unsupported = (what) => Promise.reject(new Error(`${what} is not supported on the desktop yet.`));

export async function setGenericPassword(username, password, options = {}) {
  refuseAccessControl(options);
  return write(GENERIC, options.service ?? DEFAULT_NAME, username, password);
}

export async function getGenericPassword(options = {}) {
  refuseAccessControl(options);
  const service = options.service ?? DEFAULT_NAME;
  return found(GENERIC, service, { service });
}

export async function hasGenericPassword(options = {}) {
  refuseAccessControl(options);
  return read(GENERIC, options.service ?? DEFAULT_NAME) !== null;
}

export async function resetGenericPassword(options = {}) {
  return remove(GENERIC, options.service ?? DEFAULT_NAME);
}

export async function setInternetCredentials(server, username, password, options = {}) {
  refuseAccessControl(options);
  return write(INTERNET, server, username, password);
}

export async function getInternetCredentials(server, options = {}) {
  refuseAccessControl(options);
  return found(INTERNET, server, { server });
}

export async function hasInternetCredentials(options) {
  refuseAccessControl(options);
  return read(INTERNET, options.server) !== null;
}

export async function resetInternetCredentials(options) {
  return remove(INTERNET, options.server);
}

export async function getSupportedBiometryType() {
  return null;
}

export async function canImplyAuthentication() {
  return false;
}

export async function getSecurityLevel() {
  return null;
}

export async function isPasscodeAuthAvailable() {
  return false;
}

export function getAllGenericPasswordServices() {
  return unsupported('Listing the generic passwords');
}

export function getAllInternetCredentialServers() {
  return unsupported('Listing the internet credentials');
}

export function requestSharedWebCredentials() {
  return unsupported('Shared web credentials');
}

export function setSharedWebCredentials() {
  return unsupported('Shared web credentials');
}

export default {
  SECURITY_LEVEL,
  ACCESSIBLE,
  ACCESS_CONTROL,
  AUTHENTICATION_TYPE,
  BIOMETRY_TYPE,
  STORAGE_TYPE,
  ERROR_CODE,
  getSecurityLevel,
  canImplyAuthentication,
  getSupportedBiometryType,
  setInternetCredentials,
  isPasscodeAuthAvailable,
  getInternetCredentials,
  hasInternetCredentials,
  resetInternetCredentials,
  setGenericPassword,
  getGenericPassword,
  hasGenericPassword,
  getAllGenericPasswordServices,
  getAllInternetCredentialServers,
  resetGenericPassword,
  requestSharedWebCredentials,
  setSharedWebCredentials,
};
