// Optional local host bridge makes GPU initialization observable outside the page.
function report(detail) {
 document.querySelector('#status').textContent=detail;
 window.ReactNativeWebView?.postMessage(JSON.stringify({detail}));
}
const canvas=document.querySelector('canvas'),status=document.querySelector('#status');
const selftest = new URLSearchParams(location.search).get('selftest') === '1';
let disposed = false;
try {
 report('Browser harness loaded; checking WebGPU.');
 if(!navigator.gpu) throw Error('WebGPU unavailable. Use a WebGPU browser over localhost or HTTPS.');
 report('Requesting browser WebGPU adapter.');
 const adapter=await navigator.gpu.requestAdapter();if(!adapter)throw Error('No WebGPU adapter');
 report('WebGPU adapter ready; requesting device.');
 const device=await adapter.requestDevice();device.lost.then(info=>{if(!disposed)report(`Device lost: ${info.message}`);});
 report('WebGPU device ready; configuring canvas.');
 const context=canvas.getContext('webgpu'),format=navigator.gpu.getPreferredCanvasFormat();
 const colorFormat=`${format}-srgb`;
 context.configure({device,format,viewFormats:[colorFormat],alphaMode:'opaque',usage:GPUTextureUsage.RENDER_ATTACHMENT|(selftest?GPUTextureUsage.COPY_SRC:0)});
 report('Loading shared WGSL shader.');
 const shader=device.createShaderModule({code:await(await fetch('../sample-app/desktop/src/cube.wgsl')).text()});
 const messages=await shader.getCompilationInfo();const errors=messages.messages.filter(m=>m.type==='error');if(errors.length)throw Error(errors.map(e=>e.message).join('\n'));
 report('Shader validated; creating WebGPU render pipeline.');
 const pipeline=await device.createRenderPipelineAsync({layout:'auto',vertex:{module:shader,entryPoint:'vs_main'},fragment:{module:shader,entryPoint:'fs_main',targets:[{format:colorFormat}]},primitive:{topology:'triangle-list'},depthStencil:{format:'depth32float',depthWriteEnabled:true,depthCompare:'less'}});
 report('WebGPU pipeline ready; preparing first frame.');
 const uniform=device.createBuffer({size:16,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
 const bind=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[{binding:0,resource:{buffer:uniform}}]});
 let depth,animated=true,angle=0,yaw=0,last=performance.now(),frame=0,drag=null,small=false,first=true;
 function draw(now,readback=false){frame=0;if(animated)angle+=Math.min((now-last)/1000,.1)*.65;last=now;
  const rect=canvas.getBoundingClientRect(),w=Math.max(1,Math.ceil(rect.width*devicePixelRatio)),h=Math.max(1,Math.ceil(rect.height*devicePixelRatio));
  if(canvas.width!==w||canvas.height!==h||!depth){canvas.width=w;canvas.height=h;depth?.destroy();depth=device.createTexture({size:[w,h],format:'depth32float',usage:GPUTextureUsage.RENDER_ATTACHMENT});}
  device.queue.writeBuffer(uniform,0,new Float32Array([angle+yaw,w/h,.45,0]));
  const current=context.getCurrentTexture();
  const encoder=device.createCommandEncoder(),pass=encoder.beginRenderPass({colorAttachments:[{view:current.createView({format:colorFormat}),clearValue:{r:.012,g:.018,b:.03,a:1},loadOp:'clear',storeOp:'store'}],depthStencilAttachment:{view:depth.createView(),depthClearValue:1,depthLoadOp:'clear',depthStoreOp:'store'}});
  pass.setPipeline(pipeline);pass.setBindGroup(0,bind);pass.draw(36);pass.end();
  let snapshot;
  if(readback){
   const stride=Math.ceil(w*4/256)*256;
   const buffer=device.createBuffer({size:stride*h,usage:GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ});
   encoder.copyTextureToBuffer({texture:current},{buffer,bytesPerRow:stride,rowsPerImage:h},[w,h]);
   snapshot={buffer,w,h,stride};
  }
  device.queue.submit([encoder.finish()]);if(first){first=false;report('First WebGPU frame submitted; waiting for GPU completion.');device.queue.onSubmittedWorkDone().then(()=>report('WebGPU ready: shared WGSL compiled and first GPU frame completed.'));}if(animated)requestDraw();return snapshot;
 }
 function requestDraw(){if(disposed||selftest)return;if(!frame)frame=requestAnimationFrame(draw);}
 document.querySelector('#pause').onclick=()=>{animated=!animated;last=performance.now();document.querySelector('#pause').textContent=animated?'Pause':'Resume';requestDraw();};
 document.querySelector('#rotate').onclick=()=>{yaw+=.5;requestDraw();};
 document.querySelector('#resize').onclick=()=>{small=!small;canvas.style.width=small?'360px':'620px';canvas.style.height=small?'230px':'390px';requestDraw();};
 canvas.onpointerdown=e=>{drag=e.clientX;if(!selftest||e.isTrusted)canvas.setPointerCapture(e.pointerId);};canvas.onpointermove=e=>{if(drag!==null){yaw+=(e.clientX-drag)*.01;drag=e.clientX;requestDraw();}};canvas.onpointerup=canvas.onpointercancel=()=>{drag=null;};
 // Submit once without waiting for rAF, which hidden native windows can suspend.
 const observer=new ResizeObserver(requestDraw);observer.observe(canvas);draw(performance.now());
 if(!selftest)requestAnimationFrame(()=>window.ReactNativeWebView?.postMessage(JSON.stringify({detail:'WebGPU animation frame arrived; visibility: '+document.visibilityState})));
 if(selftest){
  // This opt-in driver advances render time explicitly: hidden/occluded
  // WebViews may suppress rAF. It tests real WebGPU output and DOM handlers,
  // not OS input synthesis or live display-rate animation scheduling.
  const started=performance.now();let clock=last;const buffers=new Set();
  const assert=(condition,message)=>{if(!condition)throw Error('Browser GPU acceptance failed: '+message);};
  const equal=(a,b)=>a.length===b.length&&a.every((v,i)=>v===b[i]);
  async function capture(){
   assert(performance.now()-started<10000,'10 second test budget exceeded');
   clock=Math.max(clock,last)+60;const shot=draw(clock,true);buffers.add(shot.buffer);
   await shot.buffer.mapAsync(GPUMapMode.READ);
   const source=new Uint8Array(shot.buffer.getMappedRange());
   const pixels=new Uint8Array(shot.w*shot.h*4);
   for(let row=0;row<shot.h;row++)pixels.set(source.subarray(row*shot.stride,row*shot.stride+shot.w*4),row*shot.w*4);
   shot.buffer.unmap();shot.buffer.destroy();buffers.delete(shot.buffer);
   return {...shot,pixels};
  }
  async function acceptance(){
   device.pushErrorScope('validation');
   const before=await capture(),phase=angle;
   const animatedImage=await capture();
   assert(angle>phase&&!equal(before.pixels,animatedImage.pixels),'explicit animated frames must change phase and GPU pixels');
   document.querySelector('#pause').click();assert(!animated,'DOM Pause click did not update animation');
   const paused=await capture(),pausedPhase=angle,pausedAgain=await capture();
   assert(angle===pausedPhase&&equal(paused.pixels,pausedAgain.pixels),'Pause did not freeze GPU output');
   const oldYaw=yaw;document.querySelector('#rotate').click();const rotated=await capture();
   assert(yaw!==oldYaw&&!equal(rotated.pixels,paused.pixels),'DOM Rotate click did not change real GPU output');
   const rect=canvas.getBoundingClientRect(),x=rect.left+rect.width/2,y=rect.top+rect.height/2;
   canvas.dispatchEvent(new PointerEvent('pointerdown',{pointerId:7,clientX:x,clientY:y,bubbles:true}));
   canvas.dispatchEvent(new PointerEvent('pointermove',{pointerId:7,clientX:x+35,clientY:y,bubbles:true}));
   canvas.dispatchEvent(new PointerEvent('pointerup',{pointerId:7,clientX:x+35,clientY:y,bubbles:true}));
   const dragged=await capture();
   assert(drag===null&&yaw!==oldYaw+.5&&!equal(dragged.pixels,rotated.pixels),'synthetic DOM pointer routing did not rotate GPU output');
   const previousDepth=depth;
   document.querySelector('#resize').click();const resized=await capture();
   const bounds=canvas.getBoundingClientRect();
   assert(resized.w===Math.max(1,Math.ceil(bounds.width*devicePixelRatio))&&resized.h===Math.max(1,Math.ceil(bounds.height*devicePixelRatio)),'resize physical allocation mismatch');
   assert((resized.w!==dragged.w||resized.h!==dragged.h)&&depth!==previousDepth,'DOM Resize did not replace physical/depth targets');
   assert(resized.pixels.some((value,index)=>index%4!==3&&value>70),'resized GPU output has no rendered cube');
   document.querySelector('#resize').click();const restored=await capture();
   assert(restored.w===dragged.w&&restored.h===dragged.h&&equal(restored.pixels,dragged.pixels),'repeat resize failed to restore paused GPU scene');
   document.querySelector('#pause').click();const resumePhase=angle,resumed=await capture();
   assert(animated&&angle>resumePhase&&!equal(resumed.pixels,restored.pixels),'DOM Resume failed');
   const error=await device.popErrorScope();assert(!error,error?.message||'GPU validation error');
   await device.queue.onSubmittedWorkDone();
   disposed=true;observer.disconnect();if(frame)cancelAnimationFrame(frame);frame=0;
   depth.destroy();depth=null;uniform.destroy();context.unconfigure();
   assert(context.getConfiguration()===null&&depth===null&&buffers.size===0,'explicit lifecycle cleanup failed');
   device.destroy();await device.lost;
   report('Browser GPU acceptance: ALL PASS — explicit GPU animation frames, DOM Pause/Rotate/Resize/Resume, synthetic DOM pointer drag, readback pixels, depth replacement and explicit device/canvas cleanup. rAF/live OS input not tested.');
  }
  let timer;
  try {
   await Promise.race([acceptance(),new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error('Browser GPU acceptance failed: 10 second deadline')),10000);})]);
  } catch(error){
   disposed=true;observer.disconnect();if(frame)cancelAnimationFrame(frame);
   for(const buffer of buffers)buffer.destroy();depth?.destroy();uniform.destroy();context.unconfigure();device.destroy();throw error;
  } finally {clearTimeout(timer);}
 }

} catch(error){report(String(error));console.error(error);}
