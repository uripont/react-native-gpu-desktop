import * as React from 'react';
import { NativeComponentRegistry, type ViewProps } from 'react-native';

export interface GPUViewportProps extends ViewProps {
  /** Names the scene the app's registered SceneProvider draws here. Without
   * a scene, or without a provider that claims it, the viewport is empty. */
  scene?: string;
  /** Per-viewport props for the provider, as a string (JSON by convention).
   * It reaches the provider as `SceneView::command` whenever it changes. */
  command?: string;
}

const NativeViewport = NativeComponentRegistry.get<GPUViewportProps>('RNGPUGPUViewport', () => ({
  uiViewClassName: 'RNGPUGPUViewport',
  validAttributes: { scene: true, command: true },
}));

export default React.forwardRef<React.ElementRef<typeof NativeViewport>, GPUViewportProps>(
  function GPUViewport(props, ref) {
    return <NativeViewport {...props} ref={ref} />;
  },
);
