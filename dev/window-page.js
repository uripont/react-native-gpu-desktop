// The page of dev/window-check.mjs: rows of 50 points, each of which logs what
// reached it from the real mouse, keyboard and window.
import { useEffect, useState } from 'react';
import { AppRegistry, Linking, Pressable, ScrollView, Text, TextInput, useWindowDimensions, View } from 'react-native';
import { openFiles } from 'react-native-gpu-desktop/fileDialog';

const log = (what) => console.log(`window: ${what}`);
const row = { height: 50 };

function Field() {
  const [text, setText] = useState('');
  const change = (next) => {
    setText(next);
    log(`text ${next}`);
  };
  return <TextInput style={[row, { fontSize: 20 }]} value={text} onChangeText={change} />;
}

function Page() {
  const { width, height } = useWindowDimensions();
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => log(`size ${Math.round(width)}x${Math.round(height)}`), [width, height]);
  useEffect(() => {
    const links = Linking.addEventListener('url', ({ url }) => log(`link ${url}`));
    return () => links.remove();
  }, []);
  useEffect(() => {
    if (scrolled) log('scrolled');
  }, [scrolled]);
  const pick = async () => {
    const files = await openFiles();
    log(files ? `picked ${files[0].name}` : 'picked nothing');
  };
  return (
    <View style={{ flex: 1, backgroundColor: 'white' }}>
      <Pressable
        style={[row, { backgroundColor: 'tomato' }]}
        onHoverIn={() => log('hovered')}
        onPress={() => log('pressed')}
      />
      <Field />
      <Pressable style={row} onPress={pick}>
        <Text>Open a file</Text>
      </Pressable>
      <ScrollView style={{ flex: 1 }} onScroll={(e) => e.nativeEvent.contentOffset.y > 0 && setScrolled(true)}>
        <View style={{ height: 5000, backgroundColor: 'skyblue' }} />
      </ScrollView>
    </View>
  );
}

AppRegistry.registerComponent('rngpu', () => Page);
