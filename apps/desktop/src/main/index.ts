import os from 'node:os';
import path from 'node:path';
import { app, BrowserWindow, nativeTheme, session } from 'electron';
import { appScheme, rendererHost } from '../shared/ipc.ts';
import { contentSecurityPolicy } from './csp.ts';
import { resolveDataDir, type DaemonOptions } from './daemon.ts';
import { registerIpc } from './ipc.ts';
import { installMenu } from './menu.ts';
import { registerAppScheme, serveRenderer } from './protocol.ts';

const devOrigin = app.isPackaged
  ? undefined
  : process.env['VITE_DEV_SERVER_URL']?.replace(/\/$/, '');
const appRoot = path.join(import.meta.dirname, '..');
const daemon: DaemonOptions = {
  binary:
    process.env['AGT_BIN'] ??
    (app.isPackaged
      ? path.join(process.resourcesPath, 'agt')
      : path.join(appRoot, '../../target/debug/agt')),
  dataDir: resolveDataDir(process.env, os.homedir()),
  provider: process.env['AGT_PROVIDER'],
};

let mainWindow: BrowserWindow | null = null;

registerAppScheme();

if (!app.requestSingleInstanceLock()) app.quit();

app.on('web-contents-created', (_event, contents) => {
  contents.setWindowOpenHandler(() => ({ action: 'deny' }));
  contents.on('will-navigate', (event) => {
    event.preventDefault();
  });
  contents.on('will-redirect', (event) => {
    event.preventDefault();
  });
  contents.on('will-attach-webview', (event) => {
    event.preventDefault();
  });
});

function createWindow(): BrowserWindow {
  const window = new BrowserWindow({
    width: 1100,
    height: 720,
    show: false,
    backgroundColor: nativeTheme.shouldUseDarkColors ? '#0b0b0f' : '#ffffff',
    webPreferences: {
      preload: path.join(import.meta.dirname, 'preload.cjs'),
      contextIsolation: true,
      sandbox: true,
      nodeIntegration: false,
      webSecurity: true,
      allowRunningInsecureContent: false,
    },
  });
  window.once('ready-to-show', () => {
    window.show();
  });
  window.on('closed', () => {
    mainWindow = null;
  });
  void window.loadURL(devOrigin ?? `${appScheme}://${rendererHost}/`);
  return window;
}

app
  .whenReady()
  .then(() => {
    session.defaultSession.setPermissionRequestHandler((_contents, _permission, callback) => {
      callback(false);
    });
    if (devOrigin === undefined) {
      serveRenderer(path.join(appRoot, 'dist'));
    } else {
      const policy = contentSecurityPolicy(devOrigin);
      session.defaultSession.webRequest.onHeadersReceived((details, callback) => {
        callback({
          responseHeaders: { ...details.responseHeaders, 'Content-Security-Policy': [policy] },
        });
      });
    }
    registerIpc(() => mainWindow, devOrigin, daemon);
    installMenu(() => mainWindow);
    mainWindow = createWindow();
  })
  .catch((error: unknown) => {
    console.error(error);
    app.exit(1);
  });

app.on('second-instance', () => {
  if (mainWindow === null) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.focus();
});

app.on('window-all-closed', () => {
  app.quit();
});
