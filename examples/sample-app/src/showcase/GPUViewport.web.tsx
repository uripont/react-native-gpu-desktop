/// <reference types="@webgpu/types" />
import * as React from 'react';
import { View } from 'react-native';
import type { GPUViewportProps } from 'react-native-gpu-desktop/GPUViewport';

export default function GPUViewport({ scene, command, ...props }: GPUViewportProps) {
  const canvas = React.useRef<HTMLCanvasElement>(null);
  const controls = React.useRef({ animated: true, yaw: 0 });
  const redraw = React.useRef(() => {});
  const [unavailable, setUnavailable] = React.useState(false);

  React.useEffect(() => {
    if (command) controls.current = JSON.parse(command);
    redraw.current();
  }, [command]);

  React.useEffect(() => {
    const target = canvas.current!;
    let disposed = false;
    let device: GPUDevice | undefined;
    let observer: ResizeObserver | undefined;
    let frame = 0;

    function stop() {
      disposed = true;
      observer?.disconnect();
      cancelAnimationFrame(frame);
      device?.destroy();
    }

    async function start() {
      const adapter = await navigator.gpu?.requestAdapter();
      if (!adapter) throw Error('No WebGPU adapter');
      const gpu = await adapter.requestDevice();
      if (disposed) return gpu.destroy();
      device = gpu;
      gpu.lost.then(fail);
      const response = await fetch('cube.wgsl');
      if (!response.ok) throw Error('Shader unavailable');
      const code = await response.text();
      if (disposed) return;
      const module = gpu.createShaderModule({ code });
      const format = navigator.gpu.getPreferredCanvasFormat();
      const color = `${format}-srgb` as GPUTextureFormat;
      const pipeline = await gpu.createRenderPipelineAsync({
        layout: 'auto',
        vertex: { module, entryPoint: 'vs_main' },
        fragment: { module, entryPoint: 'fs_main', targets: [{ format: color }] },
        depthStencil: { format: 'depth32float', depthWriteEnabled: true, depthCompare: 'less' },
      });
      if (disposed) return;
      const context = target.getContext('webgpu')!;
      context.configure({ device: gpu, format, viewFormats: [color] });
      const uniform = gpu.createBuffer({ size: 16, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
      const group = gpu.createBindGroup({
        layout: pipeline.getBindGroupLayout(0), entries: [{ binding: 0, resource: { buffer: uniform } }],
      });
      let depth: GPUTexture;
      let angle = 0;
      let last = performance.now();

      function draw(now: number) {
        frame = 0;
        const { animated, yaw } = controls.current;
        if (animated) angle += Math.min((now - last) / 1000, 0.1) * 0.65;
        last = now;
        const w = Math.max(1, Math.round(target.clientWidth * devicePixelRatio));
        const h = Math.max(1, Math.round(target.clientHeight * devicePixelRatio));
        if (!depth || target.width !== w || target.height !== h) {
          target.width = w;
          target.height = h;
          depth?.destroy();
          depth = gpu.createTexture({ size: [w, h], format: 'depth32float', usage: GPUTextureUsage.RENDER_ATTACHMENT });
        }
        gpu.queue.writeBuffer(uniform, 0, new Float32Array([angle + yaw, w / h, 0.45, 0]));
        const encoder = gpu.createCommandEncoder();
        const pass = encoder.beginRenderPass({
          colorAttachments: [{
            view: context.getCurrentTexture().createView({ format: color }),
            clearValue: [0.012, 0.018, 0.03, 1], loadOp: 'clear', storeOp: 'store',
          }],
          depthStencilAttachment: {
            view: depth.createView(), depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'discard',
          },
        });
        pass.setPipeline(pipeline);
        pass.setBindGroup(0, group);
        pass.draw(36);
        pass.end();
        gpu.queue.submit([encoder.finish()]);
        if (animated) redraw.current();
      }

      redraw.current = () => {
        if (!disposed && !frame) frame = requestAnimationFrame(draw);
      };
      observer = new ResizeObserver(redraw.current);
      observer.observe(target);
    }

    function fail() {
      if (disposed) return;
      stop();
      setUnavailable(true);
    }
    if (scene === 'cube') start().catch(fail);
    return stop;
  }, [scene]);

  return (
    <View {...props}>
      {unavailable
        ? <p style={{ color: '#edf2ee', margin: 'auto', padding: 24 }}>This browser could not start WebGPU, which draws the cube.</p>
        : <canvas ref={canvas} style={{ width: '100%', height: '100%', touchAction: 'pan-y' }} />}
    </View>
  );
}
