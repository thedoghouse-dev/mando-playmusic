import fs from 'node:fs';
import {createRequire} from 'node:module';
import {zipSync,strToU8} from 'fflate';
const require=createRequire(import.meta.url);
globalThis.window=globalThis;
const extra={};
for(const pack of ['Extra','Extra2','MD1']){
 const lib=require('butterchurn-presets/lib/butterchurnPresets'+pack+'.min.js').getPresets();

 extra[pack+'.json']=strToU8(JSON.stringify(lib));
}
fs.writeFileSync('assets/Additional.zip',zipSync(extra));
