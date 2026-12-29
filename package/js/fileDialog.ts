// The system's dialogs to open and save files. The pickers of the libraries
// use them (libraries/), and an app can too:
//
//   import { openFiles, saveFile } from 'react-native-gpu-desktop/fileDialog';
//
// A file is used where it is; nothing is copied, so deleting it deletes the user's. A file URL that they answer
// can be read with fetch or expo-file-system and shown by Image.
import { TurboModuleRegistry, type TurboModule } from 'react-native';

export type PickedFile = {
  uri: string;
  name: string;
  /** In bytes; null for a folder. */
  size: number | null;
  /** Milliseconds since 1970. */
  lastModified: number | null;
  /** By the file's extension; null for one that is not known. */
  mimeType: string | null;
};

type Options = {
  title?: string;
  /** Only files with one of these extensions, written without the dot. */
  extensions?: string[];
};

interface FileDialog extends TurboModule {
  open(options: object): Promise<PickedFile[] | null>;
  save(options: object): Promise<string | null>;
}

const dialog = () => TurboModuleRegistry.getEnforcing<FileDialog>('RNGPUFileDialog');

/** The files, or folders, that the user picks; null when they cancel. */
export function openFiles(options: Options & { multiple?: boolean; directory?: boolean } = {}) {
  return dialog().open(options);
}

/**
 * The same with copies in the app's cache folder, for the picker libraries:
 * apps written for a phone move or delete what those answer.
 */
export function openCopies(options: Options & { multiple?: boolean } = {}) {
  return dialog().open({ ...options, copy: true });
}

/** The file URL to write to; null when the user cancels. `name` is a suggestion. */
export function saveFile(options: Options & { name?: string } = {}) {
  return dialog().save(options);
}
