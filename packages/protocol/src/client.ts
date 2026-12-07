import { eventMethod } from './generated/constants.ts';
import type { ErrorKind, EventEnvelope, Methods } from './generated/index.ts';

type MethodName = keyof Methods;

/** One JSON-RPC message per frame; the transport owns framing and delivery order. */
export interface Transport {
  send(frame: string): void;
  onFrame(listener: (frame: string) => void): void;
  onClose(listener: () => void): void;
  close(): void;
}

export class RpcFailure extends Error {
  readonly kind: ErrorKind | 'disconnected';

  constructor(kind: ErrorKind | 'disconnected', message: string) {
    super(message);
    this.name = 'RpcFailure';
    this.kind = kind;
  }
}

interface Pending {
  resolve(value: unknown): void;
  reject(error: RpcFailure): void;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null;
}

const errorKinds: Record<ErrorKind, true> = {
  invalid: true,
  not_found: true,
  conflict: true,
  auth: true,
  unsupported: true,
  transient: true,
  internal: true,
};

function isErrorKind(value: unknown): value is ErrorKind {
  return typeof value === 'string' && value in errorKinds;
}

function isEnvelope(value: unknown): value is EventEnvelope {
  if (!isRecord(value) || typeof value['seq'] !== 'number') return false;
  const event = value['event'];
  return isRecord(event) && typeof event['type'] === 'string';
}

function failureFrom(error: unknown): RpcFailure {
  if (!isRecord(error)) return new RpcFailure('internal', 'malformed error response');
  const data = isRecord(error['data']) ? error['data']['kind'] : undefined;
  const message = typeof error['message'] === 'string' ? error['message'] : 'request failed';
  return new RpcFailure(isErrorKind(data) ? data : 'internal', message);
}

export class RpcClient {
  readonly #transport: Transport;
  readonly #pending = new Map<number, Pending>();
  readonly #eventListeners = new Set<(envelope: EventEnvelope) => void>();
  readonly #closeListeners = new Set<() => void>();
  #nextId = 1;
  #closed = false;

  constructor(transport: Transport) {
    this.#transport = transport;
    transport.onFrame((frame) => {
      this.#receive(frame);
    });
    transport.onClose(() => {
      this.#disconnect();
    });
  }

  close(): void {
    this.#transport.close();
    this.#disconnect();
  }

  #disconnect(): void {
    if (this.#closed) return;
    this.#closed = true;
    const failure = new RpcFailure('disconnected', 'the daemon connection closed');
    for (const pending of this.#pending.values()) pending.reject(failure);
    this.#pending.clear();
    for (const listener of this.#closeListeners) listener();
  }

  call<M extends MethodName>(
    method: M,
    params: Methods[M]['params'],
  ): Promise<Methods[M]['result']> {
    if (this.#closed) {
      return Promise.reject(new RpcFailure('disconnected', 'the daemon connection closed'));
    }
    const id = this.#nextId;
    this.#nextId += 1;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      this.#transport.send(JSON.stringify({ jsonrpc: '2.0', id, method, params }));
    });
  }

  onEvent(listener: (envelope: EventEnvelope) => void): () => void {
    this.#eventListeners.add(listener);
    return () => {
      this.#eventListeners.delete(listener);
    };
  }

  onClose(listener: () => void): () => void {
    this.#closeListeners.add(listener);
    return () => {
      this.#closeListeners.delete(listener);
    };
  }

  #receive(frame: string): void {
    let message: unknown;
    try {
      message = JSON.parse(frame);
    } catch {
      return;
    }
    if (!isRecord(message)) return;
    if (typeof message['id'] === 'number') {
      const pending = this.#pending.get(message['id']);
      if (pending === undefined) return;
      this.#pending.delete(message['id']);
      if ('error' in message) pending.reject(failureFrom(message['error']));
      else pending.resolve(message['result']);
      return;
    }
    const envelope = message['params'];
    if (message['method'] === eventMethod && isEnvelope(envelope)) {
      for (const listener of this.#eventListeners) listener(envelope);
    }
  }
}
