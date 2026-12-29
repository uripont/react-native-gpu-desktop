import * as React from 'react';
import { Platform, StyleSheet, Text, View, useWindowDimensions, type GestureResponderEvent } from 'react-native';
import { css, html } from 'react-strict-dom';
import GPUViewport from './GPUViewport';
import { Button } from './Controls';

export function ViewportDemo() {
  const { width, height } = useWindowDimensions();
  const wide = width >= 800;
  const [animated, setAnimated] = React.useState(true);
  const [yaw, setYaw] = React.useState(0);
  const [compact, setCompact] = React.useState(false);
  const [mounted, setMounted] = React.useState(true);
  const [transformed, setTransformed] = React.useState(false);
  const drag = React.useRef<number | null>(null);
  const endDrag = () => { drag.current = null; };
  const dragTo = (event: GestureResponderEvent | { nativeEvent: { clientX: number } }) => {
    if (drag.current === null) return;
    const native = event.nativeEvent;
    const x = 'clientX' in native ? native.clientX : native.pageX;
    const delta = x - drag.current;
    drag.current = x;
    setYaw(value => value + delta * 0.01);
  };
  const maxHeight = Platform.OS === 'web' && !wide ? Math.min(width * 0.8, height * 0.36) : 470;
  const presentationHeight = Math.max(236, Math.min(height - 238, maxHeight));
  const frameHeight = compact ? Math.round(presentationHeight * 0.66) : presentationHeight;

  return (
    <html.div style={[s.layout, wide && s.layoutWide]}>
      <html.div style={s.stage}>
        <View style={[native.surface, { height: presentationHeight }]}>
          <View style={[native.frame, { height: frameHeight, width: compact ? '72%' : '100%' }]}>
            {mounted && (
              <GPUViewport
                scene="cube"
                command={JSON.stringify({ animated, yaw })}
                accessible
                accessibilityLabel={Platform.OS === 'web' ? 'WebGPU cube' : 'Native GPU cube. Drag horizontally or use Rotate.'}
                style={[native.viewport, transformed && native.transformed]}
                onTouchStart={(event: GestureResponderEvent) => { drag.current = event.nativeEvent.pageX; }}
                {...Platform.OS === 'web' && {
                  onPointerDown: event => { drag.current = event.nativeEvent.clientX; },
                  onPointerUp: endDrag,
                  onPointerCancel: endDrag,
                }}
                onPointerMove={dragTo}
                onTouchEnd={endDrag}
                onTouchCancel={endDrag}
                onPointerLeave={endDrag}
              />
            )}
            <Text pointerEvents="none" style={native.overlay}>
              {mounted ? 'Drag to rotate' : 'Viewport unmounted'}
            </Text>
          </View>
        </View>
      </html.div>
      <html.div style={[s.panel, wide && s.panelWide]}>
        <html.h2 style={s.heading}>Viewport controls</html.h2>
        <html.p style={s.body}>
          {Platform.OS === 'web'
            ? 'WebGPU draws this depth-tested cube with the same shader as the desktop app.'
            : 'This app’s own Rust scene provider draws a depth-tested cube directly into a texture on the compositor’s GPU device.'}
        </html.p>
        <html.div style={s.buttons}>
          <Button label={animated ? 'Pause' : 'Resume'} primary onPress={() => setAnimated(value => !value)} />
          <Button label="Rotate" disabled={!mounted} onPress={() => setYaw(value => value + 0.5)} />
        </html.div>
        <html.div style={s.buttons}>
          <Button label="Resize" selected={compact} onPress={() => setCompact(value => !value)} />
          <Button label="Transform" onPress={() => setTransformed(value => !value)} />
          <Button label={mounted ? 'Unmount' : 'Mount'} onPress={() => { endDrag(); setMounted(value => !value); }} />
        </html.div>
        <html.span role="status" style={s.status}>
          {mounted ? (animated ? 'Animating' : 'Paused') : 'Texture released'}
        </html.span>
      </html.div>
    </html.div>
  );
}

const native = StyleSheet.create({
  surface: { backgroundColor: '#0e151b', alignItems: 'center', justifyContent: 'center' },
  frame: { overflow: 'hidden', borderRadius: 16, backgroundColor: '#111b23' },
  viewport: { height: '100%', width: '100%', borderRadius: 16 },
  transformed: { transform: [{ rotate: '8deg' }, { scale: 1.1 }] },
  overlay: {
    position: 'absolute', top: 16, left: 16, paddingHorizontal: 10, paddingVertical: 6,
    borderRadius: 5, backgroundColor: '#263640', color: '#eff4f1', fontFamily: 'Inter', fontSize: 12,
  },
});

const s = css.create({
  layout: { display: 'flex', flexDirection: 'column', gap: 16 },
  layoutWide: { flexDirection: 'row', alignItems: 'stretch' },
  stage: { flexGrow: 1, flexShrink: 1, minWidth: 0, borderRadius: 16, overflow: 'hidden' },
  panel: {
    display: 'flex', flexDirection: 'column', gap: 14, padding: 18,
    backgroundColor: '#172025', borderWidth: 1, borderStyle: 'solid', borderColor: '#303c43', borderRadius: 14,
  },
  panelWide: { width: 272, flexShrink: 0 },
  heading: { color: '#edf2ee', fontSize: 17, fontWeight: 700, margin: 0 },
  body: { color: '#aebebd', fontSize: 13, lineHeight: 1.5, margin: 0 },
  buttons: { display: 'flex', flexDirection: 'row', flexWrap: 'wrap', gap: 7 },
  status: { color: '#7FDDF7', fontSize: 12, marginTop: 2 },
});
