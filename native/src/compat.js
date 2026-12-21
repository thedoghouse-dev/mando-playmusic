// hlslparser-js loses the operator after the first binary operation in a
// chain. Make HLSL precedence explicit before handing off to the converter.
(()=>{
const priorities=["||","&&","|","^","&","== !=","< <= > >=",">> <<","+ -","* / %"].map(s=>s.split(" "));
function group(tokens){
 const values=[],ops=[];
 function reduce(){
  const op=ops.pop(),b=values.pop(),a=values.pop();
  values.push("("+a+" "+op.symbol+" "+b+")");
 }
 let value="";
 for(const token of tokens){
  const rank=priorities.findIndex(set=>set.includes(token));
  if(rank<0||!value){value+=token;continue}
  values.push(value);value="";
  while(ops.length&&ops.at(-1).rank>=rank)reduce();
  ops.push({symbol:token,rank});
 }
 values.push(value);
 while(ops.length)reduce();
 return values[0];
}
function shader(text){
 const tokens=text.replace(/\/\*[\s\S]*?\*\//g," ").replace(/\/\/[^\n]*/g,"").match(/#[^\n]*|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?[fFuU]?|\w+|\+\+|--|[+\-*/%<>=!&|^]=|&&|\|\||<<|>>|\S/g)||[];
 let i=0;
 function parse(depth=0){
  if(depth>100)throw Error("Shader nesting limit");
  let out="",expr=[];
  function flush(){out+=group(expr);expr=[]}
  while(i<tokens.length){
   const t=tokens[i++];
   if(t===")"||t==="]"){flush();return out+t}
   if(t==="return"||t==="else"){flush();out+=t+" ";continue}
   if(t==="("||t==="["){
    const block=t+parse(depth+1);
    if(t==="("&&/^GetBlur[123]$/.test(expr.at(-1))){
     const n=expr.pop().slice(-1);
     expr.push("((tex2D(sampler_blur"+n+","+block.slice(1,-1)+").xyz*scale"+n+")+bias"+n+")");
    }else if(["if","for","while"].includes(expr.at(-1))){flush();out+=block+" "}
    else expr.push(block);
   }else if(t.startsWith("#")){flush();out+="\n"+t+"\n"}
   else if(/^(?:[{};,?:]|[+\-*/%&|^]?=)$/.test(t)){flush();out+=t+" "}
   else{
    if(/^\w/.test(t)&&/\w$/.test(expr.at(-1)||""))flush(),out+=" ";
    expr.push(t);
   }
  }
  flush();return out;
 }
 return parse().replace(/\bstatic const int (\w+)\s*=\s*(\d+)\s*;/g,"\n#define $1 $2\n");
}
function prepare(text){
 const parts={warp:[],comp:[]};
 const body=text.replace(/^(warp|comp)_\d+\s*=\s*\x60?([^\r\n]*)/gim,(_,pass,line)=>{
  parts[pass.toLowerCase()].push(line);return "";
 }).replace(/^((?:per_|wave_|shape_)[^\r\n]*?=)(.*)$/gim,(_,key,line)=>key+line.replace(/-\s*\+(?=\s*[\w.(])/g,"-"));
 return body+"\n"+Object.entries(parts).map(([pass,lines])=>lines.length?shader(lines.join("\n")).split("\n").map((line,i)=>pass+"_"+(i+1)+"=\x60"+line).join("\n"):"").join("\n");
}
function glsl(s,pass){
 if(!s?.includes("main_shader_sentinel"))return s;
 const args={rad:"float",ang:"float",...(pass==="comp"?{hue_shader:"vec3",uv_orig:"vec2"}:{})};
 let params="",inputs="";
 for(const [name,type] of Object.entries(args)){
  if(new RegExp("\\b"+name+"\\b").test(s)&&!new RegExp("\\b"+type+"\\s+"+name+"\\b").test(s)){
   params+=", "+type+" "+name;inputs+=", "+name;
  }
 }
 for(const name of new Set(s.match(/\bq(?:[1-9]|[12]\d|3[0-2])\b(?=\s*[+*/-]?=(?!=))/g))){
  s=s.replace(new RegExp("\\b"+name+"\\b","g"),"local_"+name);
  params+=", float local_"+name;inputs+=", "+name;
 }
 // A zero zoom uniform can turn an entire color expression into NaN.
 s=s.replace(/\/ vec([234]) \((\w*zoom\w*)\)/gi,"/ vec$1 ($2 == 0.0 ? 1.0 : $2)");
 let init="";
 s=s.replace(/^(mat[234]|vec[234]|float|int) (\w+) = (.+);$/gm,(_,type,name,rhs)=>{
  init+=name+" = "+rhs+";\n";return type+" "+name+";";
 });
 for(const [name,type] of Object.entries({rand_preset:"vec4",texsize:"vec4",...(pass==="warp"?{uv_orig:"vec2"}:{})})){
  if(new RegExp("\\b"+name+"\\)?(?:\\.\\w+)?\\s*[+*/-]?=(?!=)").test(s)){
   params+=", "+type+" "+name;inputs+=", "+name;
  }
 }
 return s.replace(/^sampler2D sampler_pw_noise_lq;$/gm,"")
  .replace(/^sampler2D (\w+).*;$/gm,"uniform sampler2D $1;")
  .replace(/\(int \(([^;\n]+?)\) % (\d+)\)/g,"float (int ($1) % $2)")
  .replace("vec4 result = main_shader_sentinel",()=>init+"vec4 result = main_shader_sentinel")
  .replace("main_shader_sentinel(vec2 uv)","main_shader_sentinel(vec2 uv"+params+")")
  .replace("main_shader_sentinel(uv)","main_shader_sentinel(uv"+inputs+")");
}
window.convertMilk=async text=>{
 const p=await milkdropPresetConverter.convertPreset(prepare(text));
 for(const pass of ["warp","comp"])p[pass]=glsl(p[pass],pass);
 return p;
};
})();// BasicWaveform uses POINTS without setting gl_PointSize. Recompile only
// this program when switching between imported MilkDrop and stock presets.
window.wavePoints=(v,enabled)=>{
 const {gl,basicWaveform:wave}=v.renderer;
 if(!!wave.explicitPoints===enabled)return;
 const old=wave.shaderProgram;
 const original=gl.shaderSource;
 try{
  if(enabled)gl.shaderSource=function(shader,src){
   original.call(this,shader,src.replace("gl_Position =","gl_PointSize = 1.0; gl_Position ="));
  };
  wave.createShader();
  wave.explicitPoints=enabled;
 }finally{gl.shaderSource=original}
 for(const shader of gl.getAttachedShaders(old))gl.deleteShader(shader);
 gl.deleteProgram(old);
};

// Read only the preset's own feedback image, without changing what feeds
// the next frame. MilkDrop's composite UVs invert the WebGL vertical axis.
window.feedbackImage=(v,width,height)=>{
 const {gl,targetFrameBuffer,texsizeX,texsizeY}=v.renderer;
 if(width!==texsizeX||height!==texsizeY)return null;
 const prev=gl.getParameter(gl.READ_FRAMEBUFFER_BINDING);
 const bytes=new Uint8Array(width*height*4);
 try{
  gl.bindFramebuffer(gl.READ_FRAMEBUFFER,targetFrameBuffer);
  gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,bytes);
 }finally{gl.bindFramebuffer(gl.READ_FRAMEBUFFER,prev)}
 for(let i=3;i<bytes.length;i+=4)bytes[i]=255;
 return bytes;
};