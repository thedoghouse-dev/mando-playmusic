import {createRequire} from "node:module";
import {writeFileSync,readFileSync} from "node:fs";
import {zipSync,strToU8} from "fflate";
globalThis.window=globalThis;
const require=createRequire(import.meta.url);
const library=require("butterchurn-presets").getPresets();
const contents={"LICENSE.txt":readFileSync(require.resolve("butterchurn-presets/LICENSE"))};
for(const [name,data] of Object.entries(library)) contents[name.replaceAll("/","-")+".json"]=strToU8(JSON.stringify(data));
writeFileSync(new URL("./assets/Classic.zip",import.meta.url),zipSync(contents));
