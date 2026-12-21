// Independent browser reference. Only the fixed test corpus is used here.
import {chromium} from 'playwright';
import {createRequire} from 'node:module';
import fs from 'node:fs';
const require=createRequire(import.meta.url);
const browser=await chromium.launch({channel:'msedge',headless:true,args:['--enable-gpu','--use-angle=d3d11']});
try {
 const page=await browser.newPage();
 await page.route('**/*',route=>route.abort());
 console.log(await page.evaluate(()=>{const gl=document.createElement('canvas').getContext('webgl2');return gl.getParameter(gl.getExtension('WEBGL_debug_renderer_info').UNMASKED_RENDERER_WEBGL)}));
 await page.addScriptTag({path:require.resolve('butterchurn')});
 await page.addScriptTag({path:require.resolve('milkdrop-preset-converter')});
 await page.addScriptTag({path:'src/compat.js'});
 const render=async function render(preset){
 const milk=typeof preset==='string';if(milk)preset=await convertMilk(preset);
 let seed=1;
 Math.random=()=>((seed=Math.imul(1664525,seed)+1013904223>>>0)/4294967296);
 for(const k of Object.getOwnPropertyNames(Math))if(typeof Math[k]==='function')window[k]=Math[k];
 Object.assign(window,{sqr:x=>x*x,div:(a,b)=>b?a/b:0,mod:(a,b)=>b?a%b:0,above:(a,b)=>+(a>b),below:(a,b)=>+(a<b),equal:(a,b)=>+(Math.abs(a-b)<.00001),rand:n=>Math.random()*n});
 for(const k of ['waves','shapes'])if(preset[k]?.length)while(preset[k].length<4)preset[k].push({baseVals:{enabled:0}});
 const canvas=document.createElement('canvas');canvas.width=320;canvas.height=180;
 const context=window.ctx??=new AudioContext({sampleRate:44100});
 const v=(window.butterchurn.default||window.butterchurn).createVisualizer(context,canvas,{width:320,height:180,pixelRatio:1});
 const images=v.renderer.image;
 await Promise.all([images.emptyImage,images.clouds2Image].map(image=>image.decode()));
 await new Promise(resolve=>setTimeout(resolve,0));
 const gl=v.renderer.gl;
 const link=gl.linkProgram.bind(gl);
 gl.linkProgram=program=>{
  link(program);
  if(window.framesToDraw>=10&&!gl.getProgramParameter(program,gl.LINK_STATUS)){
   const reason=gl.getAttachedShaders(program).map(s=>gl.getShaderInfoLog(s)).join(" ");
   throw Error(reason||gl.getProgramInfoLog(program));
  }
 };
 wavePoints(v,milk);v.loadPreset(preset,0);
 const tone=Uint8Array.from({length:1024},(_,i)=>128+Math.round(40*Math.sin(i*0.1)));
 let black=0;
 const sample=document.createElement('canvas');sample.width=320;sample.height=180;
 const probe=sample.getContext('2d',{willReadFrequently:true});
 for(let i=0;i<(window.framesToDraw||6);i++){
 if(window.pulse)for(let j=0;j<1024;j++){
 const t=i*1470+j;
 tone[j]=128+Math.round((60*Math.sin(t*.013)+40*Math.sin(t*.13)+20*Math.sin(t*1.3))*(1-i%15/16));
 }
 v.render({elapsedTime:1/30,audioLevels:{timeByteArray:tone,timeByteArrayL:tone,timeByteArrayR:tone}});
 if(window.framesToDraw>=10){
  probe.drawImage(canvas,0,0);
  const blank=new Uint32Array(probe.getImageData(0,0,320,180).data.buffer).every(p=>p===0xff000000);
  black=Math.min(30,Math.max(0,black+(blank?1:-2)));
 }
 }
 const c=document.createElement('canvas');c.width=320;c.height=180;
 const ctx=c.getContext('2d');ctx.drawImage(canvas,0,0);
 const bytes=ctx.getImageData(0,0,320,180).data;
 function encode(data){
  let raw='';for(let i=0;i<data.length;i+=8192)raw+=String.fromCharCode(...data.subarray(i,i+8192));
  return btoa(raw);
 }
 let feedback=null;
 if(black>=23&&new Uint32Array(bytes.buffer).every(p=>p===0xff000000)){
  const copy=new Uint8Array(bytes.length);
  gl.bindFramebuffer(gl.FRAMEBUFFER,v.renderer.targetFrameBuffer);
  gl.readPixels(0,0,320,180,gl.RGBA,gl.UNSIGNED_BYTE,copy);
  for(let i=3;i<copy.length;i+=4)copy[i]=255;
  feedback=encode(copy);
 }
 v.renderer.gl.getExtension('WEBGL_lose_context')?.loseContext();
 return window.framesToDraw>=10?[encode(bytes),feedback]:encode(bytes);
}

 if(process.argv.includes('--collection')){
  const extended=!!process.env.MANDO_EXTENDED;const pulse=extended||!!process.env.MANDO_PULSED;
  await page.evaluate(([p,e])=>{window.framesToDraw=e?120:30;window.pulse=p},[pulse,extended]);
  let passed=0;
  for(let i=0;i<160;i++){
   if(extended&&![98,100].includes(i))continue;
   const stem='target/collection/'+(extended?'extended/':pulse?'pulse/':'')+i;
   if(!fs.existsSync(stem+'.milk'))continue;
   try {
    for(let frame=extended?10:30;frame<=(extended?120:30);frame+=10){
    if(extended)await page.evaluate(n=>window.framesToDraw=n,frame);
    const file=extended?stem+'-'+frame:stem;
    const [composite,feedback]=await page.evaluate(render,fs.readFileSync(stem+'.milk','utf8'));
    const original=Buffer.from(composite,'base64');
    fs.writeFileSync(file+'.composite',original);
    const actual=fs.readFileSync(file+'.rgba');
    const bytes=feedback?Buffer.from(feedback,'base64'):original;
    if(bytes!==original)console.log("Feedback",i);
    fs.writeFileSync(file+'.ref',bytes);
    if(!bytes.equals(actual))console.log('Mismatch',i);else passed++;
    }
   }catch(e){console.log(i,e.message)}
  }
  console.log('Matching frames',passed);if(passed!==(extended?24:160))process.exitCode=1;
 }else{
 for(let i=0;i<5;i++){
  const milk=fs.readFileSync('target/imports/'+i+'.milk','utf8');
  const json=await page.evaluate(async text=>JSON.stringify(await milkdropPresetConverter.convertPreset(text)),milk);
  fs.writeFileSync('target/imports/'+i+'.json',json);
  for(const [ext,input] of [['milk',milk],['json',JSON.parse(json)]]){
   const frame=await page.evaluate(render,input);
   fs.writeFileSync('target/imports/'+i+'.'+ext+'.ref',Buffer.from(frame,'base64'));
  }
 }
 if(!process.argv.includes('--imports')){
 globalThis.window=globalThis;
 fs.mkdirSync('target/edge',{recursive:true});
 for(const pack of ['Classic','Extra','Extra2','MD1']){
  const library=pack==='Classic'?require('butterchurn-presets').getPresets():require('butterchurn-presets/lib/butterchurnPresets'+pack+'.min.js').getPresets();
  const entries=Object.entries(library).map(([name,v])=>[pack==='Classic'?name.replaceAll('/','-'):name,v]).sort(([a],[b])=>Buffer.compare(Buffer.from(a),Buffer.from(b)));
  const fd=fs.openSync('target/edge/'+pack+'.rgba','w');
  try{
   for(const [,preset] of entries){
    const data=Buffer.from(await page.evaluate(render,preset),'base64');
    if(data.length!==230400)throw Error('Unexpected frame size');
    fs.writeSync(fd,data);
   }
  }finally{fs.closeSync(fd)}
  fs.writeFileSync('target/edge/'+pack+'.names',JSON.stringify(entries.map(([name])=>name)));
  console.log(pack,entries.length);
 }
 await page.evaluate(()=>{window.framesToDraw=3});
 for(const [id,eq,body] of [
  ['arithmetic','a.q1=div(mod(5.5,2),3);a.q2=div(1,0);','ret = vec3(q1,q2,0.5);'],
  ['gradient','a.q1=0.25;','ret = vec3(uv.x,uv.y,q1);'],
  ['conditional','a.q1=.00001<Math.abs(a.zoom)?0.75:0.125;','ret = vec3(q1,0.25,0.5);']
 ]){
 const preset={baseVals:{zoom:1,warp:0,mv_a:0},shapes:[],waves:[],init_eqs_str:'',pixel_eqs_str:'',frame_eqs_str:eq,warp:'',comp:'shader_body { '+body+' }'};
 fs.writeFileSync('target/'+id+'.json',JSON.stringify(preset));
 fs.writeFileSync('target/'+id+'.rgba',Buffer.from(await page.evaluate(render,preset),'base64'));
 }
 }
}
}finally{await browser.close()}
