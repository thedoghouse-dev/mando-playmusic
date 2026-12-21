// Generate optional GPU test inputs from the installed Butterchurn libraries.
import {createRequire} from "node:module";
import {mkdirSync,writeFileSync} from "node:fs";
const require=createRequire(import.meta.url);
globalThis.window=globalThis;
mkdirSync(new URL("./target/",import.meta.url),{recursive:true});
for(const name of ["Extra","Extra2","MD1"]){
    const library=require("butterchurn-presets/lib/butterchurnPresets"+name+".min.js");
    writeFileSync(new URL("./target/"+name+".json",import.meta.url),JSON.stringify(library.getPresets()));
}
