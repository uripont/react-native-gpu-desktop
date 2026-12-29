// Where apps keep things, and what they ask the system. Each one writes and
// reads back when the screen opens.
import AsyncStorage from '@react-native-async-storage/async-storage';
import NetInfo from '@react-native-community/netinfo';
import * as Clipboard from 'expo-clipboard';
import { File, Paths } from 'expo-file-system';
import * as SecureStore from 'expo-secure-store';
import * as SQLite from 'expo-sqlite';
import { useEffect, useState } from 'react';
import { Text, View } from 'react-native';
import { createMMKV } from 'react-native-mmkv';

import { report, Row } from '../Row';

const kinds = {
  async 'async-storage'() {
    await AsyncStorage.setItem('greeting', 'hello');
    return AsyncStorage.getItem('greeting');
  },
  async mmkv() {
    const storage = createMMKV({ id: 'example' });
    storage.set('answer', 42);
    return storage.getNumber('answer');
  },
  async 'secure-store'() {
    await SecureStore.setItemAsync('token', 'secret');
    const token = await SecureStore.getItemAsync('token');
    await SecureStore.deleteItemAsync('token');
    return token;
  },
  async sqlite() {
    const db = await SQLite.openDatabaseAsync('example.db');
    await db.execAsync('CREATE TABLE IF NOT EXISTS visit (at INTEGER); DELETE FROM visit;');
    await db.runAsync('INSERT INTO visit VALUES (?), (?)', 1, 2);
    const { total } = await db.getFirstAsync('SELECT sum(at) AS total FROM visit');
    return total;
  },
  async 'file-system'() {
    const file = new File(Paths.cache, 'example.txt');
    file.write('written');
    // It takes the place of another file.
    const older = new File(Paths.cache, 'older.txt');
    older.write('older');
    await file.move(older, { overwrite: true });
    const text = await older.text();
    file.delete();
    return `${text} ${older.exists}`;
  },
  async clipboard() {
    return typeof (await Clipboard.hasStringAsync());
  },
  async netinfo() {
    return typeof (await NetInfo.fetch()).isConnected;
  },
};

export default function Storage() {
  const [results, setResults] = useState({});
  useEffect(() => {
    (async () => {
      for (const [name, use] of Object.entries(kinds)) {
        const result = await use().catch((error) => `failed: ${error.message}`);
        report(`${name} ${result}`);
        setResults((others) => ({ ...others, [name]: String(result) }));
      }
    })();
  }, []);
  return (
    <View>
      {Object.keys(kinds).map((name) => (
        <Row key={name} name={name}>
          <Text>{results[name]}</Text>
        </Row>
      ))}
    </View>
  );
}
