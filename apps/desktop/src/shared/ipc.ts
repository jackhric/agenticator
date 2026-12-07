export const channels = {
  openFolder: 'folder:open',
  folderOpened: 'folder:opened',
  connectHost: 'host:connect',
  hostPort: 'host:port',
} as const;

export interface DesktopApi {
  openFolder(): Promise<void>;
  onFolderOpened(listener: (path: string) => void): () => void;
  /** The port arrives as a window `message` event that satisfies `isHostPortMessage`. */
  connectHost(hostId: string): Promise<void>;
}

export const localHostId = 'local';

export function parseHostId(args: readonly unknown[]): string {
  if (args.length !== 1 || args[0] !== localHostId) throw new Error('unknown host');
  return localHostId;
}

const hostPortType = 'agt:host-port';

export interface HostPortMessage {
  type: typeof hostPortType;
  hostId: string;
}

export function hostPortMessage(hostId: string): HostPortMessage {
  return { type: hostPortType, hostId };
}

export function isHostPortMessage(value: unknown, hostId: string): value is HostPortMessage {
  if (typeof value !== 'object' || value === null) return false;
  return (
    'type' in value && value.type === hostPortType && 'hostId' in value && value.hostId === hostId
  );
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
