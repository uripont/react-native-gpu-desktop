// Icons, SVG, gradients, masks and images.
import Ionicons from '@expo/vector-icons/Ionicons';
import MaterialCommunityIcons from '@expo/vector-icons/MaterialCommunityIcons';
import MaskedView from '@react-native-masked-view/masked-view';
import { Image } from 'expo-image';
import { LinearGradient } from 'expo-linear-gradient';
import { StyleSheet, Text, View } from 'react-native';
import Svg, { Circle, Defs, Path, RadialGradient, Stop } from 'react-native-svg';

import { report, Row } from '../Row';

const PIXEL =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';

export default function Graphics() {
  return (
    <View>
      <Row name="vector-icons">
        <Ionicons name="planet" size={40} color="rebeccapurple" />
        <MaterialCommunityIcons name="robot-happy" size={40} color="teal" />
      </Row>
      <Row name="svg">
        <Svg width={60} height={60} viewBox="0 0 60 60">
          <Defs>
            <RadialGradient id="ball" cx="35%" cy="35%" r="70%">
              <Stop offset="0" stopColor="#ffd27d" />
              <Stop offset="1" stopColor="#e4572e" />
            </RadialGradient>
          </Defs>
          <Circle cx="30" cy="30" r="28" fill="url(#ball)" />
          <Path d="M16 34 Q30 48 44 34" stroke="white" strokeWidth="4" strokeLinecap="round" fill="none" />
        </Svg>
      </Row>
      <Row name="linear-gradient">
        <LinearGradient colors={['#ff0080', '#7928ca', '#0070f3']} start={{ x: 0, y: 0 }} end={{ x: 1, y: 0 }} style={styles.gradient} />
      </Row>
      <Row name="masked-view">
        <MaskedView style={styles.mask} maskElement={<Text style={styles.maskText}>Gradient text</Text>}>
          <LinearGradient colors={['#ff0080', '#0070f3']} start={{ x: 0, y: 0 }} end={{ x: 1, y: 0 }} style={{ flex: 1 }} />
        </MaskedView>
      </Row>
      <Row name="expo-image">
        <Image source={{ uri: PIXEL }} style={styles.image} onLoad={({ source }) => report(`image ${source.width}x${source.height}`)} />
        <Image source={{ blurhash: 'LEHV6nWB2yk8pyo0adR*.7kCMdnj' }} style={styles.image} />
      </Row>
    </View>
  );
}

const styles = StyleSheet.create({
  gradient: { width: 400, height: 50, borderRadius: 25 },
  mask: { width: 400, height: 60 },
  maskText: { fontSize: 42, fontWeight: '800' },
  image: { width: 90, height: 60, borderRadius: 8 },
});
