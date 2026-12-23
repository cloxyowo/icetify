const { contextBridge, ipcRenderer } = require('electron')
const call = name => (...args) => ipcRenderer.invoke(name, ...args)
contextBridge.exposeInMainWorld('ice', {
  load: call('load'), save: call('save'), saveAt: call('saveAt'), search: call('search'), stream: call('stream'),
  importPlaylist: call('import'), covers: call('covers'), lyrics: call('lyrics')
})
