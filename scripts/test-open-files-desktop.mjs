import {_electron as electron,expect} from '@playwright/test';
import fs from 'node:fs/promises';
import path from 'node:path';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
const root=path.resolve('.desktop-test/open-files'+(process.env.MANDO_TEST_EXECUTABLE?'-packaged':''));
const outside=path.join(root,'Outside music folder');
const music=path.join(root,'Saved Music');
await fs.mkdir(outside,{recursive:true});await fs.mkdir(music,{recursive:true});
const rate=22050,buffer=Buffer.alloc(44+rate*30*2);
buffer.write('RIFF');buffer.writeUInt32LE(buffer.length-8,4);buffer.write('WAVE',8);buffer.write('fmt ',12);buffer.writeUInt32LE(16,16);buffer.writeUInt16LE(1,20);buffer.writeUInt16LE(1,22);buffer.writeUInt32LE(rate,24);buffer.writeUInt32LE(rate*2,28);buffer.writeUInt16LE(2,32);buffer.writeUInt16LE(16,34);buffer.write('data',36);buffer.writeUInt32LE(buffer.length-44,40);
for(let i=0;i<rate*30;i++)buffer.writeInt16LE(Math.sin(i/rate*Math.PI*440)*3000,44+i*2);
const first=path.join(outside,'Explorer song ü.wav'),second=path.join(outside,'Another song.wav');
await fs.writeFile(first,buffer);await fs.writeFile(second,buffer);await fs.writeFile(path.join(music,'Library song.wav'),buffer);
const executable=process.env.MANDO_TEST_EXECUTABLE?path.resolve(process.env.MANDO_TEST_EXECUTABLE):undefined;
let instance;const errors=[];
async function audible(page,title){
 await expect(page.locator('#now-title')).toHaveText(title);
 await expect(page.locator('#play')).toHaveAttribute('aria-label','Pause');
 await expect.poll(()=>instance.evaluate(({BrowserWindow})=>BrowserWindow.getAllWindows()[0].webContents.isCurrentlyAudible())).toBe(true);
 await expect.poll(()=>page.locator('#elapsed').textContent()).not.toBe('0:00');
}
try{
 for(const saved of [false,true]){
  const profile=path.join(root,saved?'saved-profile':'empty-profile');await fs.mkdir(profile,{recursive:true});
  if(saved)await fs.writeFile(path.join(profile,'music-folder.json'),JSON.stringify({folder:music}));
  const env={...process.env,MANDO_TEST_PROFILE:profile};
  instance=await electron.launch({...(executable?{executablePath:executable}:{}),args:[...(executable?[]:['.']),path.join(outside,'missing.wav'),first],env,timeout:30000});
  const page=await instance.firstWindow();page.on('pageerror',e=>errors.push(e.message));
  await audible(page,'Explorer song ü');
  await expect(page.locator('.track-row')).toHaveCount(saved?2:1);
  // A real second process must forward its argv to the existing player and exit.
  const child=spawn(executable||path.resolve('node_modules/electron/dist/electron.exe'),[...(executable?[]:['.']),second],{env,stdio:'ignore',windowsHide:true});
  await new Promise((resolve,reject)=>{const timer=setTimeout(()=>{child.kill();reject(Error('Second instance did not exit'));},15000);child.once('error',reject);child.once('exit',code=>{clearTimeout(timer);code===0?resolve():reject(Error('Second instance exited '+code));});});
  await audible(page,'Another song');await expect(page.locator('.track-row')).toHaveCount(saved?3:2);
  await instance.evaluate(({app},file)=>app.emit('second-instance',{},[process.execPath,...(app.isPackaged?[]:['.']),file],process.cwd()),second);
  await expect(page.locator('.track-row')).toHaveCount(saved?3:2);
  const denied=await page.evaluate(async()=> (await fetch('mando://music/not-authorized')).status);assert.equal(denied,404);
  if(saved)assert.deepEqual(JSON.parse(await fs.readFile(path.join(profile,'music-folder.json'),'utf8')),{folder:music});
  await instance.close();instance=null;
  instance=await electron.launch({...(executable?{executablePath:executable}:{}),args:executable?[]:['.'],env,timeout:30000});
  const restarted=await instance.firstWindow();
  if(saved){await expect(restarted.locator('.track-row')).toHaveCount(1);await expect(restarted.locator('#folder-name')).toHaveText('Saved Music');}
  else await expect(restarted.locator('.track-row')).toHaveCount(0);
  await expect(restarted.locator('#now-title')).toHaveText('A little silence, for now.');
  await instance.close();instance=null;
 }
 assert.deepEqual(errors,[]);console.log('Explorer checks passed: cold launch, saved folder restoration, real second-instance forwarding, Unicode/spaces, audible autoplay, deduplication, missing files, denied tokens, and session-only tracks.');
}finally{if(instance)await instance.close();}
