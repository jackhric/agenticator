import { spawn } from 'node:child_process';
import { closeSync, mkdirSync, openSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import net from 'node:net';
import path from 'node:path';

export interface DaemonInfo {
  pid: number;
  socket: string;
  version: string;
}

export interface DaemonOptions {
  binary: string;
  dataDir: string;
  provider: string | undefined;
}

const infoFile = 'daemon.json';
const logFile = 'daemon.log';
const startTimeoutMs = 15_000;
const pollMs = 50;

export function parseDaemonInfo(text: string): DaemonInfo | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null) return null;
  if (!('pid' in value) || !('socket' in value) || !('version' in value)) return null;
  const { pid, socket, version } = value;
  if (typeof pid !== 'number' || typeof socket !== 'string' || typeof version !== 'string') {
    return null;
  }
  return { pid, socket, version };
}

/** Mirrors `default_data_dir` in the `agt` binary, so the CLI and the app share one daemon. */
export function resolveDataDir(env: Record<string, string | undefined>, home: string): string {
  const explicit = env['AGT_DATA_DIR'];
  if (explicit !== undefined && explicit !== '') return explicit;
  const dataHome = env['XDG_DATA_HOME'];
  if (dataHome !== undefined && dataHome !== '') return path.join(dataHome, 'agt');
  return path.join(home, '.local/share/agt');
}

function openSocket(socketPath: string): Promise<net.Socket> {
  return new Promise((resolve, reject) => {
    const socket = net.connect(socketPath);
    socket.once('connect', () => {
      socket.removeAllListeners('error');
      resolve(socket);
    });
    socket.once('error', reject);
  });
}

async function connectRunning(dataDir: string): Promise<net.Socket | null> {
  try {
    const info = parseDaemonInfo(await readFile(path.join(dataDir, infoFile), 'utf8'));
    return info === null ? null : await openSocket(info.socket);
  } catch {
    return null;
  }
}

async function startAndConnect(options: DaemonOptions): Promise<net.Socket> {
  mkdirSync(options.dataDir, { recursive: true, mode: 0o700 });
  const log = openSync(path.join(options.dataDir, logFile), 'a', 0o600);
  const args = ['--data-dir', options.dataDir, 'daemon'];
  if (options.provider !== undefined) args.push('--provider', options.provider);
  let failure: string | null = null;
  try {
    const child = spawn(options.binary, args, { detached: true, stdio: ['ignore', log, log] });
    child.once('error', (error) => {
      failure = `could not start ${options.binary}: ${error.message}`;
    });
    child.once('exit', (code) => {
      failure = `the daemon exited with code ${String(code)}; see ${logFile} in ${options.dataDir}`;
    });
    child.unref();
  } finally {
    closeSync(log);
  }

  const deadline = Date.now() + startTimeoutMs;
  const poll = async (): Promise<net.Socket> => {
    if (failure !== null) throw new Error(failure);
    const socket = await connectRunning(options.dataDir);
    if (socket !== null) return socket;
    if (Date.now() >= deadline) throw new Error('the daemon did not come up in time');
    await new Promise((resolve) => setTimeout(resolve, pollMs));
    return poll();
  };
  return poll();
}

let queue: Promise<unknown> = Promise.resolve();

/** Connects to the daemon for `dataDir`, starting one if none answers. Calls run one at a time so two windows cannot both start a daemon. */
export function connectDaemon(options: DaemonOptions): Promise<net.Socket> {
  const attempt = queue.then(async () => {
    const running = await connectRunning(options.dataDir);
    return running ?? (await startAndConnect(options));
  });
  queue = attempt.catch(() => {});
  return attempt;
}
