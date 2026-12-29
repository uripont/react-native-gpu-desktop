// expo-file-system over the host's RNGPUFiles: the classes of its new API and
// the functions of its legacy one, both on paths and file URIs. The host
// answers at once, so the synchronous methods are synchronous here too.
// Watching, file handles and the free disk space have no desktop version:
// each fails with a message that says so.
import { TurboModuleRegistry } from 'react-native';

import { openFiles } from '../../fileDialog';
import { extensionsOf } from '../pickedMedia';
import { fromBase64, toBase64 } from './base64';
import { download, upload } from './transfers';

let host;
const native = () => (host ??= TurboModuleRegistry.getEnforcing('RNGPUFiles'));

const unavailable = (what) => new Error(`expo-file-system: ${what}: not available on desktop`);
const unavailableClass = (what) =>
  class {
    constructor() {
      throw unavailable(what);
    }
  };

// Of URIs as RNGPUFiles gives them, without a slash at the end.
const nameOf = (uri) => decodeURIComponent(uri.slice(uri.lastIndexOf('/') + 1));
const parentOf = (uri) => uri.slice(0, uri.lastIndexOf('/'));

// The bytes of everything in a folder, counted down through its folders.
const totalSize = (uri) =>
  native().list(uri).reduce((sum, entry) => {
    return sum + (entry.isDirectory ? totalSize(entry.uri) : native().stat(entry.uri).size);
  }, 0);

// Copies or moves `from` to `to` and returns the new URI.
function relocate(move, from, to, { overwrite = false, into = true } = {}) {
  const files = native();
  const source = files.resolve(from, null);
  let target = files.resolve(to, null);
  if (!files.stat(source)) throw new Error(`${source} does not exist`);
  if (into && files.stat(target)?.isDirectory) target = files.resolve(target, nameOf(source));
  if (target === source) throw new Error(`${source} is the same file`);
  // The host replaces what is there, once the new one is complete.
  if (!overwrite && files.stat(target)) throw new Error(`${target} already exists`);
  if (move) files.move(source, target);
  else files.copy(source, target);
  return target;
}

// What a file and a folder share: the URI, and what moves or copies it.
class Entry {
  #uri;

  constructor(uri) {
    this.#uri = uri;
  }

  get uri() {
    return this.#uri;
  }

  validatePath() {
    this.#uri = native().resolve(this.#uri, null);
  }

  delete() {
    native().remove(this.#uri);
  }

  copySync(destination, options) {
    relocate(false, this.#uri, destination.uri, options);
  }

  async copy(destination, options) {
    this.copySync(destination, options);
  }

  moveSync(destination, options) {
    this.#uri = relocate(true, this.#uri, destination.uri, options);
  }

  async move(destination, options) {
    this.moveSync(destination, options);
  }

  rename(newName) {
    const target = native().resolve(parentOf(this.#uri), newName);
    if (target === this.#uri) return;
    if (native().stat(target)) throw new Error(`${target} already exists`);
    native().move(this.#uri, target);
    this.#uri = target;
  }
}

class FileSystemFile extends Entry {
  get exists() {
    return native().stat(this.uri)?.isDirectory === false;
  }

  get size() {
    return native().stat(this.uri)?.size ?? 0;
  }

  get modificationTime() {
    return native().stat(this.uri)?.modified ?? null;
  }

  get lastModified() {
    return this.modificationTime;
  }

  get creationTime() {
    return native().stat(this.uri)?.created ?? null;
  }

  // Not computed on desktop.
  get md5() {
    return null;
  }

  get type() {
    return native().mimeType(this.uri) ?? '';
  }

  textSync() {
    return native().read(this.uri, 'utf8');
  }

  async text() {
    return this.textSync();
  }

  base64Sync() {
    return native().read(this.uri, 'base64');
  }

  async base64() {
    return this.base64Sync();
  }

  bytesSync() {
    return fromBase64(this.base64Sync());
  }

  async bytes() {
    return this.bytesSync();
  }

  write(content, options) {
    const append = options?.append ?? false;
    if (typeof content === 'string') {
      native().write(this.uri, content, options?.encoding ?? 'utf8', append);
    } else {
      native().write(this.uri, toBase64(content), 'base64', append);
    }
  }

  info() {
    const found = native().stat(this.uri);
    if (!found) return { exists: false };
    if (found.isDirectory) throw new Error(`${this.uri} is a directory`);
    return {
      exists: true,
      uri: this.uri,
      size: found.size,
      modificationTime: found.modified,
      creationTime: found.created,
    };
  }

  create({ intermediates = false, overwrite = false } = {}) {
    const files = native();
    if (files.stat(this.uri)) {
      if (!overwrite) throw new Error(`${this.uri} already exists`);
      files.remove(this.uri);
    }
    if (intermediates) files.makeDirectory(parentOf(this.uri), true);
    files.write(this.uri, '', 'utf8', false);
  }

  // The streams and the handle read and write through this.
  open() {
    throw unavailable('file handles');
  }
}

class FileSystemDirectory extends Entry {
  // As on a phone, so that a name can be added to it.
  get uri() {
    return super.uri.replace(/\/?$/, '/');
  }

  get exists() {
    return native().stat(this.uri)?.isDirectory === true;
  }

  get size() {
    return this.exists ? totalSize(this.uri) : null;
  }

  info() {
    const found = native().stat(this.uri);
    if (!found) return { exists: false };
    if (!found.isDirectory) throw new Error(`${this.uri} is not a directory`);
    return {
      exists: true,
      uri: this.uri,
      size: totalSize(this.uri),
      modificationTime: found.modified,
      creationTime: found.created,
      files: native().list(this.uri).map((entry) => entry.name),
    };
  }

  create({ intermediates = false, overwrite = false, idempotent = false } = {}) {
    const files = native();
    const found = files.stat(this.uri);
    if (found) {
      if (idempotent && found.isDirectory) return;
      if (!overwrite) throw new Error(`${this.uri} already exists`);
      files.remove(this.uri);
    }
    files.makeDirectory(this.uri, intermediates);
  }

  createFile(name) {
    const file = new FileSystemFile(native().resolve(this.uri, name));
    file.create();
    return file;
  }

  createDirectory(name) {
    const directory = new FileSystemDirectory(native().resolve(this.uri, name));
    directory.create();
    return directory;
  }

  listAsRecords() {
    return native().list(this.uri);
  }
}

/** Where a download goes: the file, or a file in the folder named by the URL. */
function destinationOf(url, { uri }, overwrite) {
  const files = native();
  const name = decodeURIComponent(url.split(/[?#]/)[0].split('/').pop()) || 'download';
  const target = files.stat(uri)?.isDirectory ? files.resolve(uri, name) : uri;
  if (!overwrite && files.stat(target)) throw new Error(`${target} already exists`);
  return target;
}

function assertDownloaded(url, { status }) {
  if (status < 200 || status > 299) {
    throw new Error(`UnableToDownload: ${url} answered with status ${status}`);
  }
}

// The classes of the tasks, which are event emitters.
const taskClasses = ({ SharedObject }) => ({
  FileSystemUploadTask: class extends SharedObject {
    start(url, file, options) {
      return upload(url, file.uri, options, {
        onProgress: (bytesSent, totalBytes) => this.emit('progress', { bytesSent, totalBytes }),
        setup: (xhr) => {
          this.cancel = () => xhr.abort();
        },
      });
    }

    cancel() {}
  },

  FileSystemDownloadTask: class extends SharedObject {
    async start(url, destination, { headers }) {
      const target = destinationOf(url, destination, true);
      try {
        const result = await download(
          url,
          (answer) => {
            assertDownloaded(url, answer);
            return target;
          },
          {
            headers,
            onProgress: (bytesWritten, totalBytes) => this.emit('progress', { bytesWritten, totalBytes }),
            setup: (xhr) => {
              this.cancel = () => xhr.abort();
            },
          },
        );
        return result.uri;
      } catch (error) {
        if (!this.paused) throw error;
        this.paused = false;
        return null;
      }
    }

    // What has arrived is not kept: a paused download starts over.
    pause() {
      this.paused = true;
      this.cancel();
      return { resumeData: 'start over' };
    }

    resume(url, destination, _resumeData, options) {
      return this.start(url, destination, options);
    }

    cancel() {}
  },
});

// The module `expo-file-system` reads as `FileSystem`.
export function newApi(expo) {
  const downloads = new Map();
  const { documentDirectory, cacheDirectory, bundleDirectory } = native().getConstants();
  const module = Object.assign(new expo.NativeModule(), {
    documentDirectory,
    cacheDirectory,
    bundleDirectory,
    FileSystemFile,
    FileSystemDirectory,
    ...taskClasses(expo),
    FileSystemWatcher: unavailableClass('watching files'),
    info(uri) {
      const found = native().stat(uri);
      return found
        ? { exists: true, isDirectory: found.isDirectory }
        : { exists: false, isDirectory: null };
    },
    async downloadFileAsync(url, destination, options, uuid) {
      const target = destinationOf(url, destination, options?.idempotent);
      try {
        const result = await download(
          url,
          (answer) => {
            assertDownloaded(url, answer);
            return target;
          },
          {
            headers: options?.headers,
            onProgress: (bytesWritten, totalBytes) =>
              module.emit('downloadProgress', { uuid, data: { bytesWritten, totalBytes } }),
            setup: (xhr) => downloads.set(uuid, xhr),
          },
        );
        return result.uri;
      } finally {
        downloads.delete(uuid);
      }
    },
    cancelDownloadAsync: (uuid) => downloads.get(uuid)?.abort(),
    async pickDirectoryAsync() {
      const picked = await openFiles({ directory: true });
      if (!picked) throw new Error('The folder picker was canceled.');
      return picked[0];
    },
    async pickFileAsync({ multipleFiles = false, mimeTypes = '*/*' }) {
      const picked = await openFiles({ multiple: multipleFiles, extensions: extensionsOf([mimeTypes].flat()) });
      if (!picked) throw new Error('The file picker was canceled.');
      return multipleFiles ? picked : picked[0];
    },
  });
  return module;
}

// The module `expo-file-system/legacy` reads as `ExponentFileSystem`.
export function legacyApi(expo) {
  const tasks = new Map();
  const { documentDirectory, cacheDirectory, bundleDirectory } = native().getConstants();

  // Runs a task that can be stopped by its name. One that was has no result.
  async function run(uuid, transfer) {
    let stopped = false;
    const setup = (xhr) => {
      tasks.set(uuid, () => {
        stopped = true;
        xhr.abort();
      });
    };
    try {
      return await transfer(setup);
    } catch (error) {
      if (stopped) return undefined;
      throw error;
    } finally {
      tasks.delete(uuid);
    }
  }
  const progress = (name, uuid, data) => module.emit(`expo-file-system.${name}Progress`, { uuid, data });

  const module = Object.assign(new expo.NativeModule(), {
    documentDirectory,
    cacheDirectory,
    bundleDirectory,
    getFreeDiskStorageAsync: async () => {
      throw unavailable('free disk space');
    },
    async getInfoAsync(uri) {
      const found = native().stat(uri);
      if (!found) return { exists: false, isDirectory: false };
      return {
        exists: true,
        uri,
        isDirectory: found.isDirectory,
        size: found.isDirectory ? totalSize(uri) : found.size,
        // Seconds, in the legacy API.
        modificationTime: (found.modified ?? 0) / 1000,
      };
    },
    async readAsStringAsync(uri, options = {}) {
      return native().read(uri, options.encoding ?? 'utf8', options.position, options.length);
    },
    async writeAsStringAsync(uri, contents, options = {}) {
      native().write(uri, contents, options.encoding ?? 'utf8', options.append ?? false);
    },
    async deleteAsync(uri, options = {}) {
      if (options.idempotent && !native().stat(uri)) return;
      native().remove(uri);
    },
    // `to` is the very place, and what is there goes.
    async moveAsync({ from, to }) {
      relocate(true, from, to, { overwrite: true, into: false });
    },
    async copyAsync({ from, to }) {
      relocate(false, from, to, { overwrite: true, into: false });
    },
    async makeDirectoryAsync(uri, options = {}) {
      native().makeDirectory(uri, options.intermediates ?? false);
    },
    async readDirectoryAsync(uri) {
      return native().list(uri).map((entry) => entry.name);
    },
    downloadAsync: (url, fileUri, { headers }) => download(url, () => fileUri, { headers }),
    downloadResumableStartAsync: (url, fileUri, uuid, { headers }) =>
      run(uuid, (setup) =>
        download(url, () => fileUri, {
          headers,
          setup,
          onProgress: (totalBytesWritten, totalBytesExpectedToWrite) =>
            progress('download', uuid, { totalBytesWritten, totalBytesExpectedToWrite }),
        }),
      ),
    // What has arrived is not kept: a paused download starts over.
    async downloadResumablePauseAsync(uuid) {
      tasks.get(uuid)?.();
      return {};
    },
    uploadAsync: upload,
    uploadTaskStartAsync: (url, fileUri, uuid, options) =>
      run(uuid, (setup) =>
        upload(url, fileUri, options, {
          setup,
          onProgress: (totalBytesSent, totalBytesExpectedToSend) =>
            progress('upload', uuid, { totalBytesSent, totalBytesExpectedToSend }),
        }),
      ),
    async networkTaskCancelAsync(uuid) {
      tasks.get(uuid)?.();
    },
  });
  return module;
}
