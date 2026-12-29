// The native modules of expo-image-picker and expo-document-picker, over the
// system's file dialog. There is no camera to launch.
import { openCopies, openFiles } from '../../fileDialog';
import { base64Of, extensionsOf, sizeOf } from '../pickedMedia';

const permission = (granted) => async () => ({
  status: granted ? 'granted' : 'denied',
  granted,
  canAskAgain: false,
  expires: 'never',
  accessPrivileges: granted ? 'all' : 'none',
});
const canceled = { canceled: true, assets: null };

// The name of each media type. A live photo is its picture.
const MEDIA = { images: 'image/*', livePhotos: 'image/*', videos: 'video/*' };

const within = (files, limit) => (limit > 0 ? files.slice(0, limit) : files);

export const pickerFactories = {
  ExponentImagePicker: () => ({
    getCameraPermissionsAsync: permission(false),
    requestCameraPermissionsAsync: permission(false),
    getMediaLibraryPermissionsAsync: permission(true),
    requestMediaLibraryPermissionsAsync: permission(true),

    launchCameraAsync: async () => {
      throw new Error('There is no camera on the desktop: use launchImageLibraryAsync.');
    },

    launchImageLibraryAsync: async ({ mediaTypes = 'images', allowsMultipleSelection, selectionLimit, base64 }) => {
      const picked = await openCopies({
        multiple: allowsMultipleSelection === true,
        extensions: extensionsOf([mediaTypes].flat().map((media) => MEDIA[media])),
      });
      if (!picked) return canceled;
      const assets = within(picked, selectionLimit).map(async (file) => ({
        uri: file.uri,
        ...(await sizeOf(file)),
        assetId: null,
        fileName: file.name,
        fileSize: file.size,
        mimeType: file.mimeType,
        type: file.mimeType?.startsWith('video/') ? 'video' : 'image',
        ...(base64 && { base64: base64Of(file.uri) }),
      }));
      return { canceled: false, assets: await Promise.all(assets) };
    },
  }),

  ExpoDocumentPicker: () => ({
    getDocumentAsync: async ({ type = '*/*', multiple = false, base64, copyToCacheDirectory = true }) => {
      const open = copyToCacheDirectory ? openCopies : openFiles;
      const picked = await open({ multiple, extensions: extensionsOf([type].flat()) });
      if (!picked) return canceled;
      const assets = picked.map((file) => (base64 ? { ...file, base64: base64Of(file.uri) } : file));
      return { canceled: false, assets };
    },
  }),
};
