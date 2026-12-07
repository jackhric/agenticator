import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { _electron as electron, type ElectronApplication, type Page } from 'playwright';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

const appDir = path.resolve(import.meta.dirname, '..');
const scratch = mkdtempSync(path.join(os.tmpdir(), 'agt-e2e-'));
const repo = path.join(scratch, 'repo');
const dataDir = path.join(scratch, 'data');
const scriptPath = path.join(scratch, 'script.json');
const taskTitle = 'Add CONTRIBUTING.md';
const binary = process.env['AGT_BIN'] ?? path.resolve(appDir, '../../target/debug/agt');

const fakeAgent = {
  turns: [
    [
      {
        step: 'permission',
        request: {
          request: 'perm-1',
          tool: 'Bash',
          description: 'List the repository',
          input_json: '{"command":"ls"}',
          tool_use: null,
        },
        on_allow: [{ type: 'message', text: 'Looked around.' }],
        on_deny: [{ type: 'message', text: 'Working blind.' }],
      },
      { step: 'write_file', path: 'CONTRIBUTING.md', content: 'Be kind.\n' },
      { step: 'emit', event: { type: 'message', text: 'Wrote the guide.' } },
    ],
    [
      { step: 'write_file', path: 'CONTRIBUTING.md', content: 'Be kind.\nRun the tests.\n' },
      { step: 'emit', event: { type: 'message', text: 'Added the testing rule.' } },
    ],
  ],
};

function daemonPid(): number | null {
  try {
    const info: unknown = JSON.parse(readFileSync(path.join(dataDir, 'daemon.json'), 'utf8'));
    const known = typeof info === 'object' && info !== null && 'pid' in info;
    return known && typeof info.pid === 'number' ? info.pid : null;
  } catch {
    return null;
  }
}

function git(...args: string[]): string {
  return execFileSync('git', args, { cwd: repo, encoding: 'utf8' }).trim();
}

let app: ElectronApplication;
let page: Page;
const styleViolations: string[] = [];

beforeAll(async () => {
  if (!existsSync(binary)) {
    throw new Error(`${binary} is missing: run \`cargo build -p agt\` or set AGT_BIN`);
  }
  mkdirSync(repo);
  git('init', '--quiet', '--initial-branch=main');
  git('config', 'user.name', 'Test');
  git('config', 'user.email', 'test@example.invalid');
  git('config', 'commit.gpgsign', 'false');
  writeFileSync(path.join(repo, 'README.md'), 'hello\n');
  git('add', '--all');
  git('commit', '--quiet', '-m', 'initial');
  writeFileSync(scriptPath, JSON.stringify(fakeAgent));

  const inherited = Object.fromEntries(
    Object.entries(process.env).filter(
      (entry): entry is [string, string] =>
        entry[1] !== undefined && entry[0] !== 'VITE_DEV_SERVER_URL',
    ),
  );
  app = await electron.launch({
    args: ['.'],
    cwd: appDir,
    env: {
      ...inherited,
      AGT_BIN: binary,
      AGT_DATA_DIR: dataDir,
      AGT_PROVIDER: `fake:${scriptPath}`,
    },
    chromiumSandbox: process.env['AGT_E2E_SANDBOX'] === '1',
  });
  page = await app.firstWindow();
  page.on('console', (message) => {
    const text = message.text();
    if (text.includes('Content Security Policy') && text.includes('style')) {
      styleViolations.push(text);
    }
  });
  await page.waitForLoadState('domcontentloaded');
  await app.evaluate(({ dialog }, selected) => {
    dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [selected] });
  }, repo);
});

afterAll(async () => {
  // The daemon goes first: it is detached and inherits Playwright's debugging
  // pipes through Electron, and `app.close()` waits for those pipes to close.
  const pid = daemonPid();
  if (pid !== null) process.kill(pid);
  await app.close();
  rmSync(scratch, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
});

describe('desktop shell', () => {
  it('connects to a daemon it started and renders from the app:// protocol', async () => {
    expect(page.url()).toBe('app://renderer/');
    await page.getByTestId('no-project').waitFor();
    const button = page.getByRole('button', { name: 'Open Folder…' }).first();
    await expect(button.getAttribute('data-slot')).resolves.toBe('button');
  });

  it('is hardened', async () => {
    const exposed = await page.evaluate(() => ({
      api: Object.keys(window.api).toSorted(),
      require: 'require' in window,
      process: 'process' in window,
    }));
    expect(exposed).toEqual({
      api: ['connectHost', 'onFolderOpened', 'openFolder'],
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
    const outcomes = await app.evaluate(async ({ BrowserWindow }) => {
      const stranger = new BrowserWindow({
        show: false,
        webPreferences: { preload: `${process.cwd()}/dist-electron/preload.cjs`, sandbox: true },
      });
      await stranger.loadURL('data:text/html,<title>stranger</title>');
      const attempt = async (call: string) => {
        try {
          await stranger.webContents.executeJavaScript(call);
          return 'accepted';
        } catch (error) {
          return error instanceof Error ? error.message : String(error);
        }
      };
      try {
        return [
          await attempt('window.api.openFolder()'),
          await attempt('window.api.connectHost("local")'),
        ];
      } finally {
        stranger.destroy();
      }
    });
    expect(outcomes).toHaveLength(2);
    for (const outcome of outcomes) expect(outcome).toContain('untrusted sender');
  });

  it('opens a project through the button and through the File menu', async () => {
    await page.getByRole('button', { name: 'Open Folder…' }).first().click();
    await page.getByRole('tab', { name: 'repo' }).waitFor();
    await Promise.all(
      ['Building', 'Validating', 'In Review', 'Ready'].map((column) =>
        page.getByRole('region', { name: column }).waitFor(),
      ),
    );

    await app.evaluate(({ Menu }) => {
      Menu.getApplicationMenu()?.getMenuItemById('open-folder')?.click();
    });
    await page.waitForTimeout(300);
    await expect(page.getByRole('tab').count()).resolves.toBe(1);
  });

  it('drives a fake attempt from the task dialog to Ready', async () => {
    await page.getByRole('button', { name: 'New task' }).click();
    const dialog = page.getByRole('dialog', { name: 'New task' });
    await dialog.getByLabel('Title').fill(taskTitle);
    await dialog.getByLabel('Prompt').fill('Write a short one.');
    await dialog.getByRole('button', { name: 'Create and start' }).click();
    await dialog.waitFor({ state: 'detached' });

    await page.getByRole('button', { name: new RegExp(taskTitle) }).click();
    const column = page.getByTestId('task-column');
    const transcript = page.getByRole('log', { name: 'Transcript' });

    const permission = page.getByRole('region', { name: 'Permission request: Bash' });
    await permission.getByText('List the repository').waitFor();
    await expect(column.textContent()).resolves.toBe('Building');
    await permission.getByRole('button', { name: 'Allow' }).click();

    await column.filter({ hasText: 'In Review' }).waitFor();
    await transcript.getByText('Looked around.').waitFor();
    await transcript.getByText('Wrote the guide.').waitFor();
    await expect(permission.count()).resolves.toBe(0);
    const file = page.getByRole('region', { name: 'CONTRIBUTING.md' });
    await file.getByText('Be kind.').waitFor();

    await page.getByRole('button', { name: 'Reject…' }).click();
    const reject = page.getByRole('dialog', { name: 'Reject and send back' });
    await reject.getByLabel('Feedback').fill('Mention the tests.');
    await reject.getByRole('button', { name: 'Reject' }).click();
    await transcript.getByText('Added the testing rule.').waitFor();
    await column.filter({ hasText: 'In Review' }).waitFor();
    await file.getByText('Run the tests.').waitFor();

    await page.getByRole('button', { name: 'Approve' }).click();
    await column.filter({ hasText: 'Ready' }).waitFor();
    expect(git('show', 'main:CONTRIBUTING.md')).toBe('Be kind.\nRun the tests.');
    expect(git('rev-list', '--merges', '--count', 'main')).toBe('1');

    await page.getByRole('button', { name: 'Board' }).click();
    const ready = page.getByRole('region', { name: 'Ready' });
    await ready.getByRole('button', { name: new RegExp(taskTitle) }).waitFor();
  });

  it('rendered the diff without tripping the style policy', () => {
    expect(styleViolations).toEqual([]);
  });

  it('reconnects to a new daemon after the old one dies, with the board intact', async () => {
    const pid = daemonPid();
    expect(pid).not.toBeNull();
    if (pid !== null) process.kill(pid);
    await page.getByRole('alert').filter({ hasText: 'The daemon disconnected.' }).waitFor();

    await page.getByRole('button', { name: 'Reconnect' }).click();
    const ready = page.getByRole('region', { name: 'Ready' });
    await ready.getByRole('button', { name: new RegExp(taskTitle) }).waitFor();
    expect(daemonPid()).not.toBe(pid);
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
