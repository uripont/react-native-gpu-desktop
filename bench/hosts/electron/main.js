// Electron host: one 800x600 window showing the app's web build, which is
// packaged with it (no network, no dev server).
const { app, BrowserWindow, ipcMain } = require('electron');
const path = require('node:path');

// window.benchLog(line), from preload.js.
ipcMain.on('bench:log', (_event, line) => {
  process.stdout.write(String(line) + '\n');
});

app.whenReady().then(() => {
  const win = new BrowserWindow({
    width: 800,
    height: 600,
    useContentSize: true,
    resizable: false,
    title: 'Bench',
    backgroundColor: '#F4F5F7',
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });
  win.loadFile(path.join(__dirname, 'web', 'index.html'));
});

app.on('window-all-closed', () => app.quit());
