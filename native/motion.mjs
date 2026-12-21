// Replay a smoke build's live PCM and clock through a separate stock Butterchurn instance.
import {chromium} from 'playwright';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import assert from 'node:assert/strict';
const require=createRequire(import.meta.url);
const frames=fs.readFileSync('target/live9.jsonl','utf8').trim().split(/\r?\n/).map(line=>JSON.parse(line));
const browser=await chromium.launch({channel:'msedge',headless:true,args:['--enable-gpu','--use-angle=d3d11']});
try{
 const page=await browser.newPage();
 await page.route('**/*',route=>route.abort());
 await page.addScriptTag({path:require.resolve('butterchurn')});
 await page.addScriptTag({path:require.resolve('milkdrop-preset-converter')});
 await page.addScriptTag({path:'src/compat.js'});
 await page.evaluate(async ({width,height,rate})=>{
  let seed=1;
  Math.random=()=>((seed=Math.imul(1664525,seed)+1013904223>>>0)/4294967296);
  for(const k of Object.getOwnPropertyNames(Math))if(typeof Math[k]==='function')window[k]=Math[k];
  Object.assign(window,{sqr:x=>x*x,div:(a,b)=>b?a/b:0,mod:(a,b)=>b?a%b:0,above:(a,b)=>+(a>b),below:(a,b)=>+(a<b),equal:(a,b)=>+(Math.abs(a-b)<.00001),rand:n=>Math.random()*n});
  const canvas=document.createElement('canvas');
  const output=document.createElement('canvas');
  output.width=canvas.width=width;output.height=canvas.height=height;
  const ctx=output.getContext('2d',{willReadFrequently:true});
  const context=new AudioContext({sampleRate:rate});
  const v=(window.butterchurn.default||window.butterchurn).createVisualizer(context,canvas,{width,height,pixelRatio:1});
  const images=v.renderer.image;
  await Promise.all([images.emptyImage,images.clouds2Image].map(i=>i.decode()));
  await new Promise(resolve=>setTimeout(resolve,0));
  let loaded=false;
  window.replay=async ({source,blend,dt,pcm,mono})=>{
   if(source){
    const preset=source.trimStart().startsWith('{')?JSON.parse(source):await convertMilk(source);
    for(const k of ['waves','shapes'])if(preset[k]?.length)while(preset[k].length<4)preset[k].push({baseVals:{enabled:0}});
    wavePoints(v,!source.trimStart().startsWith('{'));v.loadPreset(preset,loaded?blend:0);loaded=true;
   }
   const channel=j=>Uint8Array.from(pcm.filter((_,i)=>i%2===j));
   v.render({elapsedTime:dt,audioLevels:{timeByteArray:Uint8Array.from(mono),timeByteArrayL:channel(0),timeByteArrayR:channel(1)}});
   ctx.drawImage(canvas,0,0);
   const bytes=ctx.getImageData(0,0,width,height).data;
   let raw='';
   for(let i=0;i<bytes.length;i+=8192)raw+=String.fromCharCode(...bytes.subarray(i,i+8192));
   return [btoa(raw),v.renderer.blending];
  };
 },frames[0]);
 const report=['Frame,Rate,Seconds,Event,Blending,WebView2 SHA256,Edge SHA256'];
 let matches=0,blends=0;
 for(const [i,frame] of frames.entries()){
  const [raw,blending]=await page.evaluate(f=>window.replay(f),frame);
  const hash=createHash('sha256').update(Buffer.from(raw,'base64')).digest('hex');
  const event=frame.source?(i===0?'start':frame.blend?'blend':'cut'):'';
  if(hash===frame.sha)matches++;
  if(blending)blends++;
  report.push([i,frame.rate,frame.dt,event,blending,frame.sha,hash].join(','));
 }
 console.log({matches,frames:frames.length,blends,changes:frames.flatMap((f,i)=>f.source?[i]:[])});
 fs.writeFileSync('../release/Mando-Play-Music-Native-0.9.1-Live.csv',report.join('\n')+'\n');
 assert.equal(matches,frames.length);
 assert.ok(blends && frames.some(f=>f.source&&!f.trusted) && frames.some(f=>f.source&&!f.blend));
 assert.ok(frames.some(f=>f.pcm.some(v=>v!==128)));
}finally{await browser.close()}
