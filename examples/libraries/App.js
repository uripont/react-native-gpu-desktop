// An ordinary Expo app made of the libraries most apps use. Nothing in it is
// written for the desktop: the same screens run on iOS and Android.
//
// dev/libraries-check.mjs opens each tab by its link, uses it and compares
// what the screens `report`.
import Ionicons from '@expo/vector-icons/Ionicons';
import { createBottomTabNavigator } from '@react-navigation/bottom-tabs';
import { NavigationContainer } from '@react-navigation/native';
import { GestureHandlerRootView } from 'react-native-gesture-handler';
import { SafeAreaProvider } from 'react-native-safe-area-context';

import Controls from './screens/Controls';
import Graphics from './screens/Graphics';
import Lists from './screens/Lists';
import Motion from './screens/Motion';
import Pages from './screens/Pages';
import Storage from './screens/Storage';

const Tab = createBottomTabNavigator();

const tabs = [
  ['Pages', Pages, 'documents-outline'],
  ['Controls', Controls, 'options-outline'],
  ['Motion', Motion, 'move-outline'],
  ['Graphics', Graphics, 'color-palette-outline'],
  ['Lists', Lists, 'list-outline'],
  ['Storage', Storage, 'server-outline'],
];

const linking = {
  prefixes: ['rngpu-libraries://'],
  config: {
    initialRouteName: 'Pages',
    screens: {
      Pages: { screens: { Contents: '', Page: 'page/:number' }, initialRouteName: 'Contents' },
      Controls: 'controls',
      Motion: 'motion',
      Graphics: 'graphics',
      Lists: 'lists',
      Storage: 'storage',
    },
  },
};

export default function App() {
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider>
        <NavigationContainer linking={linking}>
          <Tab.Navigator screenOptions={{ headerShown: false, sceneStyle: { backgroundColor: 'white' } }}>
            {tabs.map(([name, component, icon]) => (
              <Tab.Screen
                key={name}
                name={name}
                component={component}
                options={{ tabBarIcon: ({ color, size }) => <Ionicons name={icon} color={color} size={size} /> }}
              />
            ))}
          </Tab.Navigator>
        </NavigationContainer>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
