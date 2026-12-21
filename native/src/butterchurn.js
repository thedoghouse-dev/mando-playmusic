// Presets are data, never host scripts. Limit imported equations to the
// numeric subset used by Butterchurn before its Function compiler runs.
(()=>{
const host=chrome.webview;
const fail=e=>host.postMessage("error: "+String(e).slice(0,350));
const functions=new Set("abs acos asin atan atan2 ceil cos exp floor log log10 max min pow round sign sin sqrt tan above below equal sqr div mod rand randint bitand bitor band bor bnot sigmoid".split(" "));
function prop(node) {
 const key=node.computed?node.property.value:node.property.name;
 if(typeof key!=="string"||!/^[a-zA-Z_]\w*$/.test(key)||key in Object.prototype||key==="prototype")throw Error("Unsupported equation property");
 return key;
}
function validate(src,limit){
 if(!src)return src;
 const patches=[];let loops=0,nesting=0;
 const ast=acorn.parse(src,{ecmaVersion:2020});
 let budget=50000;
 function check(n,depth=0){
  if(!n||depth>100||--budget<0)throw Error("Equation complexity limit");
  const visit=x=>check(x,depth+1);
  switch(n.type){
   case "Program":n.body.forEach(visit);return;
   case "ForStatement":{
    // Only accept the counter form emitted by the EEL converter. No counters
    // are accessible inside the numeric body, and all nested loops share a work budget.
    const decl=n.init?.declarations?.[0],id=decl?.id?.name;
    if(!limit||nesting>=3||++loops>16||!/^mdparser_idx\d+$/.test(id)||
       n.init.kind!=="var"||n.init.declarations.length!==1||decl.init?.value!==0||
       n.test?.type!=="BinaryExpression"||n.test.operator!=="<"||n.test.left.name!==id||
       n.update?.type!=="UpdateExpression"||n.update.operator!=="++"||n.update.argument.name!==id||
       n.body.type!=="BlockStatement")break;
    nesting++;
    const before=budget;
    visit(n.test.right);
    n.body.body.forEach(visit);
    nesting--;
    const cost=before-budget;
    patches.push([n.test.start,id+"<"+limit+"&&(mdWork-="+cost+")>=0&&"]);
    return;
   }
   case "EmptyStatement":return;
   case "ExpressionStatement":visit(n.expression);return;
   case "Literal":if(typeof n.value==="number"&&Number.isFinite(n.value))return;break;
   case "Identifier":if(["NaN","Infinity"].includes(n.name))return;break;
   case "MemberExpression":
    if(n.object.type==="Identifier"&&n.object.name==="a"){prop(n);return}
    if(n.object.type==="Identifier"&&n.object.name==="Math"&&["PI","E"].includes(prop(n)))return;
    if(n.computed&&n.object.type==="MemberExpression"&&n.object.object.name==="a"&&["megabuf","gmegabuf"].includes(prop(n.object))){visit(n.property);return}
    break;
   case "AssignmentExpression":if(n.left.type!=="MemberExpression"||n.left.object.name==="Math")break;
   case "BinaryExpression":case "LogicalExpression":visit(n.left);visit(n.right);return;
   case "ConditionalExpression":visit(n.test);visit(n.consequent);visit(n.alternate);return;
   case "SequenceExpression":n.expressions.forEach(visit);return;
   case "UnaryExpression":if(["!","~","+","-"].includes(n.operator)){visit(n.argument);return}break;
   case "CallExpression":{
    const f=n.callee;
    const key=f.type==="Identifier"?f.name:f.type==="MemberExpression"&&f.object.name==="Math"?prop(f):null;
    if(!functions.has(key))break;
    n.arguments.forEach(visit);return;
   }
  }
  throw Error("Unsupported equation syntax: "+n.type);
 }
 check(ast);
 for(const [pos,prefix] of patches.sort((a,b)=>b[0]-a[0]))src=src.slice(0,pos)+prefix+src.slice(pos);
 return loops?"var mdWork=8000000;"+src:src;
}
function clean(item,keys,trusted){
 const out={baseVals:{}};
 for(const [key,val] of Object.entries(item.baseVals||{})){
  if(!/^[a-zA-Z_]\w*$/.test(key)||key in Object.prototype||key==="prototype")throw Error("Invalid field");
  if(val===undefined)out.baseVals[key]=undefined;
  else if(typeof val==="number"||typeof val==="boolean")out.baseVals[key]=Number(val);
 }
 for(const key of keys){

  let value=item[key+"_eqs_str"]??"";
  if(typeof value!=="string")throw Error("Invalid equation");
  if(!trusted)value=validate(value,key==="init"?100000:key==="frame"?16384:0);
  out[key+"_eqs_str"]=value.trim()&&!value.trimEnd().endsWith(";")?value+"\n;":value;
 }
 return out;
}
async function decode(text,trusted){
 const source=text.trimStart().startsWith("{")?JSON.parse(text):await convertMilk(text);
 const p=clean(source,["init","frame","pixel"],trusted);
 for(const key of ["comp","warp"])p[key]=typeof source[key]==="string"?source[key]:"";
 for(const key of ["shapes","waves"]){
  const rows=source[key]||[];
  p[key]=rows.slice(0,4).map(row=>clean(row,["init","frame","point"],trusted));
  if(p[key].length)while(p[key].length<4)p[key].push({baseVals:{enabled:0}});
 }
 return Object.fromEntries([...new Set([...Object.keys(source),...Object.keys(p)])].filter(k=>Object.hasOwn(p,k)).map(k=>[k,p[k]]));
}
let seed=1;
Math.random=()=>((seed=Math.imul(1664525,seed)+1013904223>>>0)/4294967296);
for(const k of Object.getOwnPropertyNames(Math))if(typeof Math[k]==="function")window[k]=Math[k];
Object.assign(window,{sqr:x=>x*x,div:(a,b)=>b?a/b:0,mod:(a,b)=>b?a%b:0,above:(a,b)=>+(a>b),below:(a,b)=>+(a<b),equal:(a,b)=>+(Math.abs(a-b)<.00001),rand:n=>Math.random()*n});
let context;
const originals=new Map();
const surface=document.createElement('canvas');
const output=surface.getContext('2d',{willReadFrequently:true});
let canvas,v,buffer;
host.addEventListener('sharedbufferreceived',e=>{
 buffer=new Uint8Array(e.getBuffer());host.postMessage("buffer");
});
let textures=[],rawMilk=false,blackTime=0;
host.addEventListener('message',async ({data})=>{
 try{
 if(data.texture){textures.push(data.texture);host.postMessage("texture");return}
 const {source,trusted,width,height,blend,pcm,mono,dt,rate}=data;
 context??=new AudioContext({sampleRate:rate||44100});
 if(!v||(!rate&&source&&!blend)){
  originals.clear();
  v?.renderer.gl.getExtension('WEBGL_lose_context')?.loseContext();
  seed=1;
  canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;
  v=(window.butterchurn.default||window.butterchurn).createVisualizer(context,canvas,{width,height,pixelRatio:1});
  const images=v.renderer.image;
  await Promise.all([images.emptyImage,images.clouds2Image].map(i=>i.decode()));
  await new Promise(resolve=>setTimeout(resolve,0));
 }
 if(canvas.width!==width||canvas.height!==height){canvas.width=width;canvas.height=height;v.setRendererSize(width,height,{pixelRatio:1})}
 if(source){
  const p=await decode(source,trusted);
  rawMilk=!trusted&&!source.trimStart().startsWith("{");
  blackTime=0;
  wavePoints(v,rawMilk);
  const images=v.renderer.image;
  for(const [name,original] of originals){
   v.renderer.gl.deleteTexture(images.samplers[name]);
   if(original)images.samplers[name]=original;
   else delete images.samplers[name];
  }
  originals.clear();
  for(const [name,w,h,base64] of textures){
   if(name in Object.prototype||name==="prototype")continue;
   const raw=Uint8ClampedArray.from(atob(base64),x=>x.charCodeAt(0));
   const tile=document.createElement("canvas");tile.width=w;tile.height=h;
   tile.getContext("2d").putImageData(new ImageData(raw,w,h),0,0);
   originals.set(name,images.samplers[name]);
   images.samplers[name]=v.renderer.gl.createTexture();
   images.bindTexture(images.samplers[name],tile,w,h);
  }
  textures=[];
  v.loadPreset(p,v.loaded?blend:0);v.loaded=true;
 }
 const l=new Uint8Array(1024),r=new Uint8Array(1024),m=new Uint8Array(1024);
 for(let i=0;i<1024;i++){l[i]=pcm[2*i];r[i]=pcm[2*i+1];m[i]=mono?mono[i]:(l[i]+r[i])>>1}
 v.render({elapsedTime:dt,audioLevels:{timeByteArray:m,timeByteArrayL:l,timeByteArrayR:r}});
 if(surface.width!==width||surface.height!==height){surface.width=width;surface.height=height}
 output.drawImage(canvas,0,0);
 const pixels=output.getImageData(0,0,width,height).data;
 let feedback=null;
 if(rawMilk&&data.recover&&!v.renderer.blending){
  const words=new Uint32Array(pixels.buffer);
  let i=0;
  while(i<words.length&&words[i]===0xff000000)i++;
  // Short flashes should not restart a long blackout. Always display
  // nonblack composites, then clear the timer as detail returns.
  if(i===words.length){
   blackTime=Math.min(1,blackTime+dt);
   if(blackTime>=0.75)feedback=feedbackImage(v,width,height);
  }else blackTime=Math.max(0,blackTime-2*dt);
 }
 buffer.set(feedback||pixels);
 host.postMessage("frame");
 }catch(e){textures=[];fail(e)}
});
host.postMessage("ready");
})();