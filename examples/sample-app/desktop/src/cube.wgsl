// Shared by native wgpu and browser WebGPU: yaw, aspect, tilt, reserved.
struct Params { value: vec4f }; @group(0) @binding(0) var<uniform> params: Params;
struct Out { @builtin(position) position: vec4f, @location(0) color: vec3f };
@vertex fn vs_main(@builtin(vertex_index) i: u32) -> Out {
  let corners = array<vec3f,8>(vec3f(-1,-1,-1),vec3f(1,-1,-1),vec3f(1,1,-1),vec3f(-1,1,-1),vec3f(-1,-1,1),vec3f(1,-1,1),vec3f(1,1,1),vec3f(-1,1,1));
  let indices = array<u32,36>(0,2,1,0,3,2,4,5,6,4,6,7,0,4,7,0,7,3,1,2,6,1,6,5,3,7,6,3,6,2,0,1,5,0,5,4);
  let colors = array<vec3f,6>(vec3f(.18,.45,.85),vec3f(.3,.75,1),vec3f(.95,.35,.18),vec3f(.95,.65,.15),vec3f(.45,.9,.5),vec3f(.2,.45,.3));
  let p = corners[indices[i]] * .75;
  let c = cos(params.value.x); let s = sin(params.value.x);
  let q = vec3f(c*p.x+s*p.z,p.y,-s*p.x+c*p.z);
  let ct = cos(params.value.z); let st = sin(params.value.z);
  let v = vec3f(q.x,ct*q.y-st*q.z,st*q.y+ct*q.z);
  let z = 4.0-v.z;
  var out: Out;
  out.position = vec4f(v.x*2.1/params.value.y, v.y*2.1, z*100.0/99.9-10.0/99.9,z);
  out.color = colors[i/6u]; return out;
}
@fragment fn fs_main(in: Out) -> @location(0) vec4f { return vec4f(in.color,1); }
