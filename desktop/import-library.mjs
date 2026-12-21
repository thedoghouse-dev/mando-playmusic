import { scanFolder } from './library.mjs';
import { trackFromFile } from '../src/library.js';
import { applyMetadata } from '../shared/metadata.js';
import { mkdir, realpath, lstat, copyFile, unlink, writeFile } from 'node:fs/promises';
import { createReadStream, constants } from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';

export function cleanName(value, fallback = 'Unknown') {
  let name = String(value || '').normalize('NFC').replace(/[<>:"/\\|?*\x00-\x1f]/g, '_').replace(/\s+/g, ' ').trim().replace(/[. ]+$/g, '');
  if (!name || name === '.' || name === '..') name = fallback;
  if (/^(con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(name)) name = '_' + name;
  return name.slice(0, 100).replace(/[. ]+$/g, '') || fallback;
}
const inside = (parent, child) => { const relative = path.relative(parent, child); return !relative || (!relative.startsWith('..' + path.sep) && relative !== '..' && !path.isAbsolute(relative)); };
async function digest(file) {
  const hash = createHash('sha256');
  for await (const bytes of createReadStream(file)) hash.update(bytes);
  return hash.digest('hex');
}
export async function planImport(source, destination) {
  source = await realpath(source); destination = await realpath(destination);
  if (inside(source, destination) || inside(destination, source)) throw Error('Choose a source folder outside your current music library.');
  const { library, allowed } = await scanFolder(source);
  const entries = library.tracks.map(track => {
    const metadata = applyMetadata(trackFromFile({name:track.name}, track.path), track.metadata);
    // Disc folders without tags still retain their artist and album hierarchy.
    const parts = track.path.split('/');
    const discFolder = /^disc\s*(\d+)$/i.exec(parts.at(-2));
    if (discFolder && parts.length >= 5) {
      if (!track.metadata.artist) metadata.artist = parts.at(-4);
      if (!track.metadata.album) metadata.album = parts.at(-3);
      if (!metadata.discNumber) metadata.discNumber = Number(discFolder[1]);
    }
    const artist = cleanName(metadata.albumArtist || metadata.artist, 'Unknown artist');
    const album = cleanName(metadata.album, 'Unknown album');
    const filename = (metadata.trackNumber ? String(metadata.trackNumber).padStart(2,'0') + ' - ' : '') +
      cleanName(metadata.title, 'Untitled') + path.extname(track.name).toLowerCase();
    return { source:allowed.get(track.url.split('/').at(-1)), artist, album, disc:metadata.discNumber || 1, filename };
  });
  const multi = new Set(entries.filter(entry=>entry.disc > 1).map(entry=>JSON.stringify([entry.artist,entry.album])));
  for (const entry of entries) entry.relative = path.join(entry.artist, entry.album,
    ...(multi.has(JSON.stringify([entry.artist,entry.album])) ? ['Disc ' + entry.disc] : []), entry.filename);
  return {source,destination,entries,skipped:library.skipped};
}
async function safeDirectory(root, relative) {
  let directory = root;
  for (const part of relative.split(path.sep)) {
    if (!part || part === '.' || part === '..') throw Error('Invalid import destination.');
    directory = path.join(directory,part);
    try { await mkdir(directory); } catch(error) { if(error.code !== 'EEXIST') throw error; }
    const info = await lstat(directory);
    if (!info.isDirectory() || info.isSymbolicLink() || !inside(root,await realpath(directory))) throw Error('The destination contains a linked or invalid folder.');
  }
  return directory;
}
export async function executeImport(plan, {stopped=()=>false,onProgress=()=>{},artwork=async()=>null}={}) {
  if(await realpath(plan.destination) !== plan.destination) throw Error('The music folder has changed. Choose it again.');
  const summary = {copied:0,duplicates:0,failed:0,checked:0,total:plan.entries.length,stopped:false,errors:[],paths:[],skipped:plan.skipped};
  const covered = new Set();
  for (const entry of plan.entries) {
    if(stopped()) break;
    let created;
    try {
      const source = await realpath(entry.source), info = await lstat(entry.source);
      if(source !== entry.source || !info.isFile() || !inside(plan.source,source)) throw Error('The source file changed or is unavailable.');
      const directory = await safeDirectory(plan.destination,path.dirname(entry.relative));
      const hash = await digest(source);
      let target, duplicate=false;
      for(let suffix=0;;suffix++) {
        target = path.join(directory, suffix ? path.basename(entry.filename,path.extname(entry.filename)) + ' (' + (suffix+1) + ')' + path.extname(entry.filename) : entry.filename);
        try {
          const existing = await lstat(target);
          if(existing.isFile() && !existing.isSymbolicLink() && await digest(target) === hash) {duplicate=true;break;}
        } catch(error) { if(error.code !== 'ENOENT') throw error;
          try {await copyFile(source,target,constants.COPYFILE_EXCL);created=target;break;}
          catch(copyError) {if(copyError.code !== 'EEXIST')throw copyError;}
        }
      }
      if(!duplicate) {
        if(await digest(target) !== hash) throw Error('Copy verification failed; retry this file.');
        created=undefined;summary.copied++;
      } else summary.duplicates++;
      summary.paths.push(target);
      if(!covered.has(directory)) {
        try {
          const image=await artwork(source);
          if(image) {
            try {await writeFile(path.join(directory,'cover.png'),image,{flag:'wx'});}
            catch(error) {if(error.code !== 'EEXIST')throw error;}
            covered.add(directory);
          }
        } catch(error) {summary.errors.push({file:entry.relative,error:'Artwork: '+error.message});}
      }
    } catch(error) {
      if(created) await unlink(created).catch(()=>{});
      summary.failed++;summary.errors.push({file:entry.relative,error:error.message});
    }
    summary.checked++;
    onProgress({...summary,errors:undefined,paths:undefined,current:entry.relative});
  }
  summary.stopped=stopped();
  return summary;
}
