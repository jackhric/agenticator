import path from 'node:path';
import { _electron as electron, type ElectronApplication, type Page } from 'playwright';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

const appDir = path.resolve(import.meta.dirname, '..');
const folder = '/tmp/agt-e2e-folder';

let app: ElectronApplication;
let page: Page;

beforeAll(async () => {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] =>
        entry[1] !== undefined && entry[0] !== 'VITE_DEV_SERVER_URL',
    ),
  );
  app = await electron.launch({
    args: ['.'],
    cwd: appDir,
    env,
    chromiumSandbox: process.env['AGT_E2E_SANDBOX'] === '1',
  });
  page = await app.firstWindow();
  await page.waitForLoadState('domcontentloaded');
  await app.evaluate(({ dialog }, selected) => {
    dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [selected] });
  }, folder);
});

afterAll(async () => {
  await app.close();
});

describe('desktop shell', () => {
  it('renders @agt/ui content from the app:// protocol', async () => {
    expect(page.url()).toBe('app://renderer/');
    await expect(
      page.getByRole('heading', { name: 'Agenticator', level: 1 }).isVisible(),
    ).resolves.toBe(true);
    const button = page.getByRole('button', { name: 'Open Folder…' });
    await expect(button.getAttribute('data-slot')).resolves.toBe('button');
    await expect(page.getByTestId('folder-empty').isVisible()).resolves.toBe(true);
  });

  it('is hardened', async () => {
    const exposed = await page.evaluate(() => ({
      api: Object.keys(window.api).toSorted(),
      require: 'require' in window,
      process: 'process' in window,
    }));
    expect(exposed).toEqual({
      api: ['onFolderOpened', 'openFolder'],
      require: false,
      process: false,
    });

    const violation = await page.evaluate(
      () =>
        new Promise<string>((resolve) => {
          document.addEventListener('securitypolicyviolation', (event) => {
            resolve(event.violatedDirective);
          });
          const script = document.createElement('script');
          script.textContent = 'window.injected = true';
          document.head.append(script);
          setTimeout(() => {
            resolve('none');
          }, 2000);
        }),
    );
    expect(violation).toMatch(/^script-src/);
  });

  it('rejects IPC from an untrusted sender', async () => {
    const outcome = await app.evaluate(async ({ BrowserWindow }) => {
      const stranger = new BrowserWindow({
        show: false,
        webPreferences: { preload: `${process.cwd()}/dist-electron/preload.cjs`, sandbox: true },
      });
      await stranger.loadURL('data:text/html,<title>stranger</title>');
      try {
        await stranger.webContents.executeJavaScript('window.api.openFolder()');
        return 'accepted';
      } catch (error) {
        return error instanceof Error ? error.message : String(error);
      } finally {
        stranger.destroy();
      }
    });
    expect(outcome).toContain('untrusted sender');
  });

  it('shows the folder chosen through the button', async () => {
    await page.getByRole('button', { name: 'Open Folder…' }).click();
    await expect(page.getByTestId('folder-path').textContent()).resolves.toBe(folder);
  });

  it('shows the folder chosen through the File menu', async () => {
    await page.reload();
    await expect(page.getByTestId('folder-empty').isVisible()).resolves.toBe(true);
    await app.evaluate(({ Menu }) => {
      Menu.getApplicationMenu()?.getMenuItemById('open-folder')?.click();
    });
    await page.getByTestId('folder-path').waitFor();
    await expect(page.getByTestId('folder-path').textContent()).resolves.toBe(folder);
  });

  it('denies window.open and blocks navigation', async () => {
    const opened = await page.evaluate(() => window.open('https://example.com') === null);
    expect(opened).toBe(true);
    expect(app.windows()).toHaveLength(1);

    await page.evaluate(() => {
      window.location.href = 'https://example.com/';
    });
    await page.waitForTimeout(500);
    expect(page.url()).toBe('app://renderer/');
  });
});
