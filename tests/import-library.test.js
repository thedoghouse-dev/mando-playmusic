import {test} from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp,mkdir,writeFile,readFile,rm,readdir,symlink} from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import {planImport,executeImport,cleanName} from '../desktop/import-library.mjs';
import {scanFolder} from '../desktop/library.mjs';
import {trackFromFile} from '../src/library.js';
import {taggedWav,sineWav,artwork} from './fixtures/tagged-audio.js';
async function fixture(run) {
 const root=await mkdtemp(path.join(os.tmpdir(),'mando-import-'));
 const source=path.join(root,'Source'),destination=path.join(root,'Music');
 await mkdir(source);await mkdir(destination);
 const put=async(name,bytes)=>{const file=path.join(source,name);await mkdir(path.dirname(file),{recursive:true});await writeFile(file,bytes);return file;};
 try{await run({root,source,destination,put});}finally{await rm(root,{recursive:true,force:true});}
}
test('copies tagged tracks, verifies bytes, normalizes artwork, preserves originals and skips repeat imports',()=>fixture(async({source,destination,put})=>{
 const bytes=taggedWav(sineWav(.1),{title:'New Song',artist:'Singer',albumArtist:'Album Artist',album:'Record',trackNumber:2});
 const original=await put('Old Band/Old Album/messy.wav',bytes);
 const plan=await planImport(source,destination);
 assert.equal(plan.entries[0].relative,path.join('Album Artist','Record','02 - New Song.wav'));
 const progress=[];
 const result=await executeImport(plan,{artwork:async()=>artwork,onProgress:p=>progress.push(p)});
 assert.equal(result.copied,1);assert.equal(result.failed,0);assert.equal(progress[0].checked,1);
 const target=path.join(destination,plan.entries[0].relative);
 assert.deepEqual(await readFile(target),bytes);assert.deepEqual(await readFile(original),bytes);
 assert.deepEqual(await readFile(path.join(path.dirname(target),'cover.png')),artwork);
 const repeat=await executeImport(await planImport(source,destination));
 assert.equal(repeat.duplicates,1);assert.equal(repeat.copied,0);
 assert.equal((await scanFolder(destination)).library.tracks.length,1);
}));
test('keeps conflicting audio and skips matching numbered variants when retried',()=>fixture(async({source,destination,put})=>{
 await put('Band/Album/01 - Song.MP3','new recording');
 const plan=await planImport(source,destination),target=path.join(destination,plan.entries[0].relative);
 await mkdir(path.dirname(target),{recursive:true});await writeFile(target,'old recording');
 const result=await executeImport(plan);assert.equal(result.copied,1);
 assert.equal(await readFile(target,'utf8'),'old recording');
 assert.equal(await readFile(path.join(path.dirname(target),'01 - Song (2).mp3'),'utf8'),'new recording');
 assert.equal((await executeImport(plan)).duplicates,1);
}));
test('handles multidisc tags and untagged disc folder names consistently',()=>fixture(async({source,destination,put})=>{
 for(const disc of [1,2])await put('Band/Album/Disc '+disc+'/01 - Song.mp3','disc '+disc);
 const plan=await planImport(source,destination);
 assert.deepEqual(plan.entries.map(e=>e.relative),[path.join('Band','Album','Disc 1','01 - Song.mp3'),path.join('Band','Album','Disc 2','01 - Song.mp3')]);
 await executeImport(plan);
 const {library}=await scanFolder(destination);
 for(const track of library.tracks){const fallback=trackFromFile({name:track.name},track.path);assert.equal(fallback.artist,'Band');assert.equal(fallback.album,'Album');assert.ok([1,2].includes(fallback.discNumber));}
}));
test('stops between files, resumes without duplicates and reports missing files',()=>fixture(async({source,destination,put})=>{
 await put('Band/Album/01 - A.mp3','a');await put('Band/Album/02 - B.mp3','b');
 const plan=await planImport(source,destination);let stop=false;
 const first=await executeImport(plan,{stopped:()=>stop,onProgress:()=>{stop=true;}});
 assert.equal(first.copied,1);assert.equal(first.stopped,true);
 assert.equal((await executeImport(plan)).copied,1);
 await rm(plan.entries[0].source);
 const retry=await executeImport(plan);
 assert.equal(retry.failed,1);assert.equal(retry.duplicates,1);assert.equal(retry.errors.length,1);
}));
test('rejects overlapping roots and linked destination folders',()=>fixture(async({root,source,destination,put})=>{
 await put('Band/Album/01 - A.mp3','a');
 await assert.rejects(planImport(source,source),/outside/);
 const nested=path.join(source,'Nested');await mkdir(nested);
 await assert.rejects(planImport(source,nested),/outside/);
 await assert.rejects(planImport(nested,source),/outside/);
 const external=path.join(root,'Elsewhere');await mkdir(external);
 await symlink(external,path.join(destination,'Band'),'junction');
 const result=await executeImport(await planImport(source,destination));
 assert.equal(result.failed,1);assert.deepEqual(await readdir(external),[]);
}));
test('sanitizes Windows names and preserves Unicode',()=>{
 assert.equal(cleanName('CON'),'_CON');assert.equal(cleanName('../A:B?'),'.._A_B_');
 assert.equal(cleanName('  Björk  '),'Björk');assert.equal(cleanName('...'),'Unknown');
 assert.equal(cleanName('album. '),'album');assert.ok(cleanName('a'.repeat(300)).length<=100);
});
