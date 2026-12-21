import fs from 'node:fs';
import {execFileSync} from 'node:child_process';
const revision="0180df21f5e0bd39b9060cc5de420ed2f1f9e509";
const base="https://raw.githubusercontent.com/projectM-visualizer/presets-cream-of-the-crop/"+revision+"/";
const paths=["Dancer/Lasers/Rovastar - Parallel Universe.milk","Geometric/Stripes/Dbleja - Horizontology (Blue Mix).milk","Fractal/Lattice Mirror/Rovastar & StudioMusic - Spider's Dance.milk","Particles/Grid/Ondras - Radar.milk","Dancer/Aurora/$$$ Royal - Mashup (257).milk"];
fs.mkdirSync('target/imports',{recursive:true});
for(const [i,file] of paths.entries())execFileSync('curl.exe',['-fsSL',base+file.split('/').map(encodeURIComponent).join('/'),'-o','target/imports/'+i+'.milk']);
fs.writeFileSync('target/imports/paths.json',JSON.stringify(paths));