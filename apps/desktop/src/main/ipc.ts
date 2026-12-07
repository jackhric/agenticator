import {
  dialog,
  ipcMain,
  MessageChannelMain,
  type BrowserWindow,
  type IpcMainInvokeEvent,
} from 'electron';
import {
  channels,
  isTrustedUrl,
  parseFolderPath,
  parseHostId,
  parseNoArgs,
} from '../shared/ipc.ts';
import { connectDaemon, type DaemonOptions } from './daemon.ts';
import { pipeHost } from './host.ts';

export function isTrustedSender(event: IpcMainInvokeEvent, devOrigin: string | undefined): boolean {
  const frame = event.senderFrame;
  return frame !== null && frame === event.sender.mainFrame && isTrustedUrl(frame.url, devOrigin);
}

export async function pickFolder(window: BrowserWindow): Promise<void> {
  const result = await dialog.showOpenDialog(window, {
    title: 'Open Folder',
    properties: ['openDirectory'],
  });
  const selected = result.canceled ? null : parseFolderPath(result.filePaths[0]);
  if (selected !== null && !window.isDestroyed()) {
    window.webContents.send(channels.folderOpened, selected);
  }
}

export function registerIpc(
  getWindow: () => BrowserWindow | null,
  devOrigin: string | undefined,
  daemon: DaemonOptions,
) {
  ipcMain.handle(channels.openFolder, async (event, ...args: unknown[]) => {
    if (!isTrustedSender(event, devOrigin)) throw new Error('untrusted sender');
    parseNoArgs(args);
    const window = getWindow();
    if (window === null || event.sender !== window.webContents) throw new Error('unknown window');
    await pickFolder(window);
  });

  ipcMain.handle(channels.connectHost, async (event, ...args: unknown[]) => {
    if (!isTrustedSender(event, devOrigin)) throw new Error('untrusted sender');
    const hostId = parseHostId(args);
    const socket = await connectDaemon(daemon);
    if (event.sender.isDestroyed()) {
      socket.destroy();
      return;
    }
    const { port1, port2 } = new MessageChannelMain();
    pipeHost(socket, port1);
    event.sender.postMessage(channels.hostPort, hostId, [port2]);
  });
}
