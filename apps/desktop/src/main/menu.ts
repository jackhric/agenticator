import { Menu, type BrowserWindow, type MenuItemConstructorOptions } from 'electron';
import { pickFolder } from './ipc.ts';

export const openFolderMenuId = 'open-folder';

export function installMenu(getWindow: () => BrowserWindow | null): void {
  const template: MenuItemConstructorOptions[] = [
    {
      label: 'File',
      submenu: [
        {
          id: openFolderMenuId,
          label: 'Open Folder…',
          accelerator: 'CommandOrControl+O',
          click: () => {
            const window = getWindow();
            if (window !== null) void pickFolder(window);
          },
        },
        { type: 'separator' },
        { role: 'quit' },
      ],
    },
    { role: 'editMenu' },
    { role: 'viewMenu' },
    { role: 'windowMenu' },
  ];
  Menu.setApplicationMenu(Menu.buildFromTemplate(template));
}
