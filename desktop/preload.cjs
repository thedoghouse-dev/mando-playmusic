const { contextBridge, ipcRenderer } = require('electron');
contextBridge.exposeInMainWorld('mandoDesktop', Object.freeze({
  restoreVisualizer: () => ipcRenderer.invoke('visualizer:restore'),
  openVisualizer: () => ipcRenderer.invoke('visualizer:open'),
  onVisualizerClosed: callback => {const listener=()=>callback();ipcRenderer.on('visualizer:closed',listener);return()=>ipcRenderer.removeListener('visualizer:closed',listener);},
  hasAlbumArtwork: urls => ipcRenderer.invoke('covers:has-artwork',urls),
  searchCovers: (artist,album) => ipcRenderer.invoke('covers:search',artist,album),
  previewCover: id => ipcRenderer.invoke('covers:preview',id),
  saveCover: (id,urls) => ipcRenderer.invoke('covers:save',id,urls),
  filesReady: () => ipcRenderer.invoke('player:ready'),
  onFiles: callback => {const listener=(_event,library)=>callback(library);ipcRenderer.on('player:files',listener);return()=>ipcRenderer.removeListener('player:files',listener);},
  planImport: () => ipcRenderer.invoke('library:plan-import'),
  runImport: () => ipcRenderer.invoke('library:run-import'),
  stopImport: () => ipcRenderer.invoke('library:stop-import'),
  onImportProgress: callback => {const listener=(_event,progress)=>callback(progress);ipcRenderer.on('library:import-progress',listener);return()=>ipcRenderer.removeListener('library:import-progress',listener);},
  chooseFolder: () => ipcRenderer.invoke('library:choose'),
  restoreFolder: () => ipcRenderer.invoke('library:restore'),
  onCommand: callback => { const listener = (_event, command) => callback(command); ipcRenderer.on('player:command', listener); return () => ipcRenderer.removeListener('player:command', listener); }
}));
