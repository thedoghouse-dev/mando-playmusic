import {_electron as electron,expect} from '@playwright/test';
import fs from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
import {sineWav,taggedWav,artwork} from '../tests/fixtures/tagged-audio.js';
await fs.mkdir('.desktop-test',{recursive:true});
const root=await fs.mkdtemp(path.resolve('.desktop-test/import-')),source=path.join(root,'Source'),music=path.join(root,'Music'),profile=path.join(root,'profile');
await fs.mkdir(profile,{recursive:true});await fs.mkdir(music);
await fs.writeFile(path.join(music,'Existing.wav'),sineWav(.2));
for(const album of ['Embedded','Folder','Missing']){
 const folder=path.join(source,'Test Artist',album);await fs.mkdir(folder,{recursive:true});
 await fs.writeFile(path.join(folder,'01 - Song.wav'),album==='Embedded'?taggedWav(sineWav(.2),{title:'Song',artist:'Test Artist',album,trackNumber:1}):sineWav(.2));
 if(album==='Folder')await fs.writeFile(path.join(folder,'folder.jpg'),artwork);
}
const id='12345678-1234-1234-1234-123456789abc';
let app;
async function launch(){app=await electron.launch({args:['.'],env:{...process.env,MANDO_TEST_PROFILE:profile}});const page=await app.firstWindow();await page.waitForLoadState();return page;}
try{
 let page=await launch();const errors=[];page.on('pageerror',error=>errors.push(error.message));
 await page.locator('#import-library').click();await expect(page.locator('.import-status')).toContainText('Open your destination');
 await page.locator('.import-close').click();
 await app.evaluate(({dialog},folder)=>{dialog.showOpenDialog=async()=>({canceled:false,filePaths:[folder]});},music);
 await page.locator('#add-folder').click();await expect(page.locator('.track-row')).toHaveCount(1);
 await app.evaluate(({dialog},data)=>{
  dialog.showOpenDialog=async()=>({canceled:false,filePaths:[data.source]});
  globalThis.importRequests=[];globalThis.fetch=async url=>{
   const address=String(url);globalThis.importRequests.push(address);
   if(address.startsWith('https://musicbrainz.org/'))return new Response(JSON.stringify({'release-groups':[{id:data.id,title:'Missing','artist-credit':[{name:'Test Artist'}]}]}));
   if(address.includes('coverartarchive.org'))return new Response(Buffer.from(data.artwork,'base64'));
   throw Error('Unexpected request');
  };
 },{source,id,artwork:artwork.toString('base64')});
 await page.locator('#import-library').click();await expect(page.locator('.import-status')).toContainText('3 music files found');
 await expect(page.locator('.import-location')).toContainText(music);
 await expect(page.locator('.import-preview')).toContainText('01 - Song.wav');
 assert.deepEqual(await fs.readdir(music),['Existing.wav']);
 await page.screenshot({path:path.join(root,'import-preview.png')});
 await page.locator('.import-start').click();
 await expect(page.locator('.import-status')).toContainText('Copy finished. 3 copied',{timeout:30000});
 await expect(page.locator('.import-status')).toContainText('1 downloaded · 2 already present · 0 unmatched · 0 failed',{timeout:30000});
 assert.equal(await app.evaluate(()=>globalThis.importRequests.length),2);
 await expect(page.locator('.track-row')).toHaveCount(4);
 assert.deepEqual(await fs.readFile(path.join(source,'Test Artist','Missing','01 - Song.wav')),await fs.readFile(path.join(music,'Test Artist','Missing','01 - Song.wav')));
 await page.screenshot({path:path.join(root,'import-complete.png')});
 await page.locator('.import-start').click();
 await page.locator('#import-library').click();await expect(page.locator('.import-status')).toContainText('3 music files found');
 await page.locator('.import-start').click();
 await expect(page.locator('.import-status')).toContainText('0 copied · 3 duplicates skipped',{timeout:30000});
 await expect(page.locator('.import-status')).toContainText('0 downloaded · 3 already present',{timeout:30000});
 await page.locator('.import-start').click();assert.deepEqual(errors,[]);
 await app.close();app=null;page=await launch();
 await expect(page.locator('.track-row')).toHaveCount(4);
 await page.locator('#nav-albums').click();
 await expect(page.locator('.album-card img')).toHaveCount(3);
 console.log('Import desktop checks passed: preview without writes, destination validation, existing library retained, verified originals, embedded/folder/online covers, duplicate retry, no extra requests, and restart restoration.');
 console.log('Screenshots:',root);
}finally{if(app)await app.close();}
