import { contextBridge, ipcRenderer } from 'electron';
import { channels, parseFolderPath, type DesktopApi } from '../shared/ipc.ts';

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
};

contextBridge.exposeInMainWorld('api', api);
