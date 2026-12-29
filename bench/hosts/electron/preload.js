// window.benchLog(line): the main process writes the line to standard output.
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('benchLog', (line) => {
  ipcRenderer.send('bench:log', String(line));
});
