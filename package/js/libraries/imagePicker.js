// react-native-image-picker, over the system's file dialog. A desktop has no
// camera, which is an answer the library knows.
import { openCopies } from '../fileDialog';
import { base64Of, extensionsOf, sizeOf } from './pickedMedia';

const MEDIA = { photo: ['image/*'], video: ['video/*'], mixed: ['image/*', 'video/*'] };

async function pick({ mediaType = 'photo', selectionLimit = 1, includeBase64, restrictMimeTypes = [] }) {
  const types = restrictMimeTypes.length > 0 ? restrictMimeTypes : MEDIA[mediaType];
  // A limit of 0 is none. The dialog knows no other than one.
  const picked = await openCopies({ multiple: selectionLimit !== 1, extensions: extensionsOf(types) });
  if (!picked) return { didCancel: true };
  const files = selectionLimit > 0 ? picked.slice(0, selectionLimit) : picked;
  const assets = files.map(async (file) => ({
    uri: file.uri,
    ...(await sizeOf(file)),
    fileName: file.name,
    fileSize: file.size,
    type: file.mimeType,
    ...(includeBase64 && { base64: base64Of(file.uri) }),
  }));
  return { assets: await Promise.all(assets) };
}

// The library answers with a promise, and through the callback if there is one.
async function answer(response, callback) {
  const result = await response.catch((error) => ({ errorCode: 'others', errorMessage: error.message }));
  callback?.(result);
  return result;
}

export const launchImageLibrary = (options = {}, callback) => answer(pick(options), callback);

export const launchCamera = (options, callback) =>
  answer(Promise.resolve({ errorCode: 'camera_unavailable' }), callback);
