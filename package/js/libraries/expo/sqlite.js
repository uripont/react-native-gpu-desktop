// The native module of expo-sqlite, over the host's RNGPUSQLite: each object
// holds the number of a database or a statement there. SQLite is in the shell
// when it is built with the `sqlite` feature, which the packaging tool adds
// for an app that has expo-sqlite.
//
// Sessions (changesets), extensions and libSQL are not in this build of it.
import { NativeEventEmitter, TurboModuleRegistry } from 'react-native';

import { fromBase64, toBase64 } from './base64';

const unsupported = (what) => () => {
  throw new Error(`expo-sqlite: ${what} not supported on the desktop.`);
};

const bytesOf = (data) => (ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : new Uint8Array(data));
const toBlob = (data) => ({ blob: toBase64(bytesOf(data)) });
const fromBlob = ({ blob }) => fromBase64(blob);

// A blob is the only value of a row that comes as an object. The library
// makes its Uint8Array from the ArrayBuffer.
const fromRow = (row) => row?.map((value) => (value !== null && typeof value === 'object' ? fromBlob(value).buffer : value));
const fromResult = (result) => ({ ...result, firstRowValues: fromRow(result.firstRowValues) });

/**
 * Gives a class the methods the library calls, `<name>Sync` and
 * `<name>Async`. Each names the operation, with its arguments and what to do
 * with the answer.
 */
function define(Class, native, methods) {
  for (const [name, method] of Object.entries(methods)) {
    Class.prototype[`${name}Sync`] = function (...args) {
      const [call, then = (answer) => answer] = method(this, ...args);
      return then(native.call(...call));
    };
    Class.prototype[`${name}Async`] = async function (...args) {
      const [call, then = (answer) => answer] = method(this, ...args);
      return then(await native.callLater(...call));
    };
  }
}

export const sqliteFactories = {
  ExpoSQLite: ({ NativeModule, SharedObject }) => {
    const native = TurboModuleRegistry.get('RNGPUSQLite');
    if (!native) {
      throw new Error('expo-sqlite needs SQLite in the app: "desktop": { "features": { "sqlite": true } } in package.json, or the feature `sqlite` in the Cargo.toml of the app.');
    }

    class NativeDatabase extends SharedObject {
      constructor(path, options = {}, serializedData) {
        super();
        const { useNewConnection = false, enableChangeListener = false } = options;
        this.listens = enableChangeListener;
        this.id = serializedData
          ? native.call('deserialize', toBlob(serializedData))
          : native.call('open', path, useNewConnection, enableChangeListener);
      }
    }
    define(NativeDatabase, native, {
      // The constructor has opened it.
      init: (db) => (db.listens ? [['listen', db.id]] : [['inTransaction', db.id], () => undefined]),
      isInTransaction: (db) => [['inTransaction', db.id]],
      close: (db) => [['close', db.id]],
      exec: (db, sql) => [['exec', db.id, sql]],
      serialize: (db, name) => [['serialize', db.id, name], fromBlob],
      prepare: (db, statement, sql) => [
        ['prepare', db.id, sql],
        (id) => {
          statement.id = id;
          return statement;
        },
      ],
      createSession: unsupported('sessions are'),
      loadExtension: unsupported('loading an extension is'),
    });

    class NativeStatement extends SharedObject {}
    define(NativeStatement, native, {
      run: (statement, db, params, blobs, asArray) => {
        const values = { ...params };
        for (const [key, data] of Object.entries(blobs)) values[key] = toBlob(data);
        return [['run', statement.id, values, asArray], fromResult];
      },
      step: (statement) => [['step', statement.id], fromRow],
      getAll: (statement) => [['all', statement.id], (rows) => rows.map(fromRow)],
      reset: (statement) => [['reset', statement.id]],
      getColumnNames: (statement) => [['columnNames', statement.id]],
      finalize: (statement) => [['finalize', statement.id]],
    });

    class ExpoSQLite extends NativeModule {
      defaultDatabaseDirectory = native.getConstants().directory;
      bundledExtensions = {};
      NativeDatabase = NativeDatabase;
      NativeStatement = NativeStatement;
      NativeSession = class extends SharedObject {};

      // Opening a database makes its folder.
      ensureDatabasePathExistsSync() {}
      async ensureDatabasePathExistsAsync() {}
      importAssetDatabaseAsync = (to, from, overwrite) => native.callLater('import', to, from, overwrite);
    }
    define(ExpoSQLite, native, {
      deleteDatabase: (_, path) => [['delete', path]],
      backupDatabase: (_, to, toName, from, fromName) => [['backup', to.id, toName, from.id, fromName]],
    });

    const module = new ExpoSQLite();
    new NativeEventEmitter(native).addListener('RNGPUSQLiteChange', (change) => module.emit('onDatabaseChange', change));
    return module;
  },
};
