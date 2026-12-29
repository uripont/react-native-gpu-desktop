// @react-navigation/native-stack: pages over one another, with a header.
import { createNativeStackNavigator } from '@react-navigation/native-stack';
import { useEffect } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { report } from '../Row';

const Stack = createNativeStackNavigator();

function Contents({ navigation }) {
  useEffect(() => navigation.addListener('focus', () => report('contents')), [navigation]);
  return (
    <View>
      {[1, 2, 3].map((number) => (
        <Pressable
          key={number}
          style={({ hovered }) => [styles.link, hovered && styles.hovered]}
          onPress={() => navigation.navigate('Page', { number })}
        >
          <Text style={styles.title}>Page {number}</Text>
        </Pressable>
      ))}
    </View>
  );
}

function Page({ route }) {
  const { number } = route.params;
  useEffect(() => report(`page ${number}`), [number]);
  return (
    <View style={styles.page}>
      <Text selectable>This is page {number}. Its text can be selected.</Text>
    </View>
  );
}

export default function Pages() {
  return (
    <Stack.Navigator>
      <Stack.Screen name="Contents" component={Contents} />
      <Stack.Screen name="Page" component={Page} options={({ route }) => ({ title: `Page ${route.params.number}` })} />
    </Stack.Navigator>
  );
}

const styles = StyleSheet.create({
  link: { height: 60, justifyContent: 'center', paddingHorizontal: 20 },
  hovered: { backgroundColor: '#eef2ff' },
  title: { fontSize: 18 },
  page: { padding: 20 },
});
