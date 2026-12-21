"use strict";
// Input bounds are checked before selecting either engine. Never expose fingerprints to a network.
const shader = `
@group(0) @binding(0) var<storage, read> data: array<u32>;
@group(0) @binding(1) var<storage, read_write> hits: array<u32>;
@compute @workgroup_size(8, 8)
fn compare(@builtin(global_invocation_id) idx: vec3u) {
  let i = idx.x; let j = idx.y;
  let count = data[0];
  if (i >= j || j >= count) { return; }
  let baseA = i * 97u + 1u; let baseB = j * 97u + 1u;
  let m = data[baseA]; let n = data[baseB];
  var x = 0u; var y = 0u; var k = 0u;
  while (x<m && y<n) {
    let a = data[baseA+1u+x]; let b = data[baseB+1u+y];
    if(a<b){x++;} else if(a>b){y++;} else {x++;y++;k++;}
  }
  hits[i*count+j] = select(0u,k,k>=4u && k*3u >= m+n);
}`;

async function createRunner(gpu) {
  let dev, reason = '', run, adapterInfo = null;
  function drop(message) {
    reason ||= message;
    dev?.destroy();
    dev = null;
  }
  try {
    const a = await gpu?.requestAdapter();
    if (!a || a.info?.isFallbackAdapter) throw Error("no hardware adapter");
    adapterInfo = [a.info.vendor,a.info.architecture,a.info.isFallbackAdapter];
    dev = await a.requestDevice();
    dev.lost.then(()=>drop('device lost'));
    const module = dev.createShaderModule({code:shader});
    const pipeline = await dev.createComputePipelineAsync({layout:'auto',compute:{module,entryPoint:'compare'}});
    const buf = (size,usage)=>dev.createBuffer({size,usage});
    const U = GPUBufferUsage;
    const input = buf((1+96*97)*4,U.STORAGE|U.COPY_DST);
    const output = buf(96*96*4,U.STORAGE|U.COPY_SRC);
    const staging = buf(96*96*4,U.COPY_DST|U.MAP_READ);
    const group = dev.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
      {binding:0,resource:{buffer:input}},{binding:1,resource:{buffer:output}}
    ]});
    run = async ({sets})=>{
      const n = sets.length;
      const data = new Uint32Array(1+97*n);
      data[0] = n;
      sets.forEach((values,i)=>{data[1+97*i]=values.length;data.set(values,2+97*i)});
      dev.pushErrorScope("validation");
      dev.queue.writeBuffer(input,0,data);
      const encoder=dev.createCommandEncoder(),pass=encoder.beginComputePass();
      pass.setPipeline(pipeline);
      pass.setBindGroup(0,group);
      pass.dispatchWorkgroups(Math.ceil(n/8),Math.ceil(n/8));
      pass.end();
      encoder.copyBufferToBuffer(output,0,staging,0,4*n*n);
      dev.queue.submit([encoder.finish()]);
      const [error]=await Promise.all([dev.popErrorScope(),staging.mapAsync(GPUMapMode.READ,0,4*n*n)]);
      if(error) throw Error('GPU validation failed');
      const out=new Uint32Array(staging.getMappedRange(0,4*n*n));
      const pairs=[];
      for(let i=0;i<n;i++)for(let j=i+1;j<n;j++){
        const k = out[i*n+j];
        if(k) pairs.push([i,j,k]);
      }
      staging.unmap();
      return {pairs};
    };
  } catch(e) {drop(e.message)}
  return {
    adapterInfo,
    get fallback(){return reason},
    async match(packet){
      if(!dev) throw Error("GPU unavailable");

      try{return await run(packet)}catch(e){drop(e.message);throw e}
    },

    close(){drop('closed')}
  };
}

// The Android host supplies only validated unsigned integers, no credentials or URLs.
const runner = createRunner(navigator.gpu);
let result = null;
async function begin(packet) {
  result = null;
  try { result = await (await runner).match(packet); }
  catch (_) { result = false; }
}
