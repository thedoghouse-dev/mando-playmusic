import {downloadMissingCovers} from '../shared/cover-batch.js';
import {groupAlbums} from './albums.js';
import {trackFromFile} from './library.js';
import {applyMetadata} from '../shared/metadata.js';

export async function showLibraryImport({onBusy,onImported,onArtwork}) {
  if(document.querySelector('.library-import-dialog'))return;
  const api=window.mandoDesktop,dialog=document.createElement('dialog');
  dialog.className='library-import-dialog cover-search-dialog';
  dialog.setAttribute('aria-label','Import into library');
  dialog.innerHTML='<div class="dialog-heading"><h2>Import into library</h2><button class="icon-button import-close" aria-label="Close import">×</button></div><p>Copy music into your current music folder. Original files stay in place. Existing library files keep their names.</p><p class="import-location"></p><p>Names: Artist / Album / 01 - Title.ext. Multidisc albums use Disc 1, Disc 2 folders. Tags take priority; missing tags use folders and filenames. Tracks without a number keep their title.</p><div class="bulk-log import-preview" tabindex="0" aria-label="Import preview"></div><label><input type="checkbox" class="import-covers" checked> Find missing covers after copying</label><p>Existing covers are preserved. Missing covers use exact artist and album matches from MusicBrainz and the Cover Art Archive. Artist and album names are sent online; music stays on this computer.</p><progress class="import-progress"></progress><p class="import-status" role="status" aria-live="polite">Choose a source folder…</p><div class="bulk-log import-errors" tabindex="0" aria-label="Import results"></div><div class="playlist-dialog-actions"><button class="secondary import-stop" hidden>Stop</button><button class="primary import-start" disabled>Copy into library</button></div>';
  const status=dialog.querySelector('.import-status'),start=dialog.querySelector('.import-start'),stop=dialog.querySelector('.import-stop'),progress=dialog.querySelector('progress'),covers=dialog.querySelector('.import-covers');
  let running=false,cancelled=false,planning=true;
  const clean=value=>String(value||'').replace(/^Error invoking remote method '[^']+': Error: /,'');
  const cancel=()=>{cancelled=true;stop.disabled=true;status.textContent='Stopping after the current file or artwork request…';api.stopImport().catch(()=>{});};
  dialog.querySelector('.import-close').onclick=()=>{if(running)cancel();else if(!planning)dialog.close();};
  dialog.addEventListener('cancel',event=>{if(running||planning){event.preventDefault();if(running)cancel();}});
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  document.body.append(dialog);dialog.showModal();onBusy(true);
  const unsubscribe=api.onImportProgress(update=>{
    progress.max=Math.max(1,update.total);progress.value=update.checked;
    status.textContent=update.checked+' / '+update.total+' checked · '+update.copied+' copied · '+update.duplicates+' duplicates · '+update.failed+' failed · '+update.current;
  });
  let plan;
  try {
    plan=await api.planImport();
    if(!plan){dialog.close();return;}
    dialog.querySelector('.import-location').textContent='From: '+plan.source+'\nTo: '+plan.destination;
    const preview=dialog.querySelector('.import-preview');
    for(const sample of plan.samples){const row=document.createElement('p');row.textContent=sample;preview.append(row);}
    status.textContent=plan.total+' music files found'+(plan.skipped?' · '+plan.skipped+' unreadable folders skipped':'')+'. Identical files at their organized destination are skipped; different files get a numbered suffix.';
    progress.max=Math.max(1,plan.total);progress.value=0;start.disabled=!plan.total;
  } catch(error){status.textContent=clean(error.message);}
  finally{planning=false;onBusy(false);unsubscribe();}
  if(!plan)return;
  start.onclick=async()=>{
    if(running)return;
    running=true;cancelled=false;onBusy(true);status.textContent='Copying and verifying music files…';start.hidden=true;stop.hidden=false;covers.disabled=true;
    const unsubscribe=api.onImportProgress(update=>{
      progress.max=Math.max(1,update.total);progress.value=update.checked;
      status.textContent=update.checked+' / '+update.total+' checked · '+update.copied+' copied · '+update.duplicates+' duplicates · '+update.failed+' failed · '+update.current;
    });
    try {
      const result=await api.runImport();
      if(!result)throw Error('The library is busy. Close this dialog and try again.');
      onImported(result.library);
      const summary=result.summary;
      const message=(summary.stopped?'Stopped. ':'Copy finished. ')+summary.copied+' copied · '+summary.duplicates+' duplicates skipped · '+summary.failed+' failed'+(summary.skipped?' · '+summary.skipped+' unreadable folders skipped':'')+'.';
      const log=dialog.querySelector('.import-errors');
      for(const error of summary.errors){const row=document.createElement('p');row.textContent=error.file+': '+error.error;log.append(row);}
      if(covers.checked&&!cancelled&&!summary.stopped) {
        const urls=new Set(result.importedUrls);
        const albums=groupAlbums(result.library.tracks.filter(track=>urls.has(track.url)).map(track=>applyMetadata({...trackFromFile({name:track.name},track.path),url:track.url},track.metadata)));
        const art=await downloadMissingCovers(albums,{
          hasArtwork:album=>api.hasAlbumArtwork(album.tracks.map(track=>track.url)),search:api.searchCovers,preview:api.previewCover,
          save:(id,album)=>api.saveCover(id,album.tracks.map(track=>track.url)),stopped:()=>cancelled,onSaved:onArtwork,
          onProgress:update=>{
            progress.max=Math.max(1,update.total);progress.value=update.checked;
            status.textContent=message+' Covers: '+update.checked+' / '+update.total+' checked · '+update.saved+' downloaded'+(update.album?' · '+update.album.artist+' — '+update.album.title:'');
          }
        });
        status.textContent=message+' Covers: '+art.saved+' downloaded · '+art.existing+' already present · '+art.unmatched+' unmatched · '+art.failed+' failed.'+(art.stopped?' Cover search stopped.':'')+(art.reason?' '+clean(art.reason):'');
      } else status.textContent=message;
      start.textContent='Done';start.hidden=false;start.disabled=false;start.onclick=()=>dialog.close();
    }catch(error){status.textContent=clean(error.message)+' Close this dialog and import again to retry; completed copies are preserved.';}
    finally{running=false;onBusy(false);unsubscribe();stop.hidden=true;}
  };
  stop.onclick=cancel;
}
