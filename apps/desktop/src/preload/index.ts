import { contextBridge, ipcRenderer } from 'electron';
import { channels, hostPortMessage, parseFolderPath, type DesktopApi } from '../shared/ipc.ts';

const api: DesktopApi = {
  openFolder: async () => {
    await ipcRenderer.invoke(channels.openFolder);
  },
  onFolderOpened: (listener) => {
    const handler = (_event: unknown, payload: unknown) => {
      const path = parseFolderPath(payload);
      if (path !== null) listener(path);
    };
    ipcRenderer.on(channels.folderOpened, handler);
    return () => {
      ipcRenderer.removeListener(channels.folderOpened, handler);
    };
  },
  connectHost: async (hostId) => {
    await ipcRenderer.invoke(channels.connectHost, hostId);
  },
};

// contextBridge cannot carry a MessagePort, so it is handed to the page as a transferable.
ipcRenderer.on(channels.hostPort, (event, hostId: unknown) => {
  if (typeof hostId !== 'string') return;
  window.postMessage(hostPortMessage(hostId), window.location.origin, event.ports);
});

contextBridge.exposeInMainWorld('api', api);
