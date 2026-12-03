export const channels = {
  openFolder: 'folder:open',
  folderOpened: 'folder:opened',
} as const;

export interface DesktopApi {
  openFolder(): Promise<void>;
  onFolderOpened(listener: (path: string) => void): () => void;
}

const maxPathLength = 4096;
const absolutePath = /^(?:\/|[A-Za-z]:[\\/]|\\\\)/;

export function parseFolderPath(value: unknown): string | null {
  if (typeof value !== 'string') return null;
  if (value.length === 0 || value.length > maxPathLength) return null;
  if (value.includes('\0')) return null;
  return absolutePath.test(value) ? value : null;
}

export function parseNoArgs(args: readonly unknown[]): void {
  if (args.length > 0) throw new Error('unexpected arguments');
}

export const rendererHost = 'renderer';
export const appScheme = 'app';

export function isTrustedUrl(url: string | undefined, devOrigin: string | undefined): boolean {
  if (url === undefined) return false;
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  if (devOrigin !== undefined && parsed.origin === devOrigin) return true;
  return parsed.protocol === `${appScheme}:` && parsed.host === rendererHost;
}
