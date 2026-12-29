import * as React from 'react';
import { Image, Platform, ScrollView } from 'react-native';
import { css, html } from 'react-strict-dom';
import { ActivityDemo } from './showcase/ActivityDemo';
import { Button } from './showcase/Controls';

export default function App({ viewport: Viewport, runtime }: { viewport?: React.ComponentType; runtime?: string }) {
  const [view, setView] = React.useState<'viewport' | 'activity'>(Viewport ? 'viewport' : 'activity');

  return (
    <html.div style={s.root}>
      <html.div style={s.header}>
        <html.div style={s.brand}>
          <Image source={require('../assets/icon.png')} style={{ width: 40, height: 40 }} />
          <html.div style={s.brandText}>
            <html.h1 style={s.title}>React Native GPU Desktop</html.h1>
            <html.span style={s.subtitle}>{Platform.OS === 'web' ? 'React Strict DOM · WebGPU' : Viewport ? 'Fabric · Yoga · wgpu' : 'React Native sample activity'}</html.span>
          </html.div>
        </html.div>
        {Viewport && runtime && <html.span style={s.runtime}>{runtime}</html.span>}
      </html.div>
      {Viewport && (
        <html.div style={s.navigation} role="group" aria-label="Showcase">
          <Button label="GPU viewport" selected={view === 'viewport'} onPress={() => setView('viewport')} />
          <Button label="Activity" selected={view === 'activity'} onPress={() => setView('activity')} />
        </html.div>
      )}
      <ScrollView style={{ flex: 1 }} contentContainerStyle={{ padding: 20 }}>
        <html.div style={s.content}>
          {view === 'viewport' && Viewport && <Viewport />}
          <html.div style={view !== 'activity' && s.hidden}>
            <ActivityDemo active={view === 'activity'} />
          </html.div>
        </html.div>
      </ScrollView>
    </html.div>
  );
}

const s = css.create({
  root: { display: 'flex', flexDirection: 'column', minHeight: 0, width: '100%', height: '100%', backgroundColor: '#10191d', fontFamily: 'Inter' },
  header: {
    display: 'flex', flexDirection: 'row', flexWrap: 'wrap', justifyContent: 'space-between', alignItems: 'center',
    paddingLeft: 20, paddingRight: 20, paddingTop: 16, paddingBottom: 14, gap: 8,
    borderBottomWidth: 1, borderBottomStyle: 'solid', borderBottomColor: '#303c43',
  },
  brand: { display: 'flex', flexDirection: 'row', alignItems: 'center', gap: 10, flexShrink: 1 },
  brandText: { display: 'flex', flexDirection: 'column', gap: 3, flexShrink: 1 },
  title: { color: '#edf2ee', fontSize: 23, fontWeight: 700, margin: 0 },
  subtitle: { color: '#aebebd', fontSize: 13 },
  runtime: { color: '#aebebd', fontSize: 12 },
  navigation: { display: 'flex', flexDirection: 'row', flexWrap: 'wrap', paddingLeft: 20, paddingRight: 20, paddingTop: 12, gap: 8 },
  content: { width: '100%', maxWidth: 1320, alignSelf: 'center' },
  hidden: { display: 'none' },
});
