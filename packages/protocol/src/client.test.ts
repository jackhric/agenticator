import { describe, expect, it } from 'vitest';
import { RpcClient, RpcFailure, type Transport } from './client.ts';
import type { EventEnvelope, Project } from './generated/index.ts';

function fakeTransport() {
  const sent: unknown[] = [];
  const frameListeners: ((text: string) => void)[] = [];
  const closeListeners: (() => void)[] = [];
  const transport: Transport = {
    send: (text) => sent.push(JSON.parse(text)),
    onFrame: (listener) => frameListeners.push(listener),
    onClose: (listener) => closeListeners.push(listener),
    close: () => sent.push('closed'),
  };
  return {
    transport,
    sent,
    deliver: (message: unknown) => {
      for (const listener of frameListeners) listener(JSON.stringify(message));
    },
    close: () => {
      for (const listener of closeListeners) listener();
    },
  };
}

const project: Project = { id: 'p1', name: 'repo', root: '/repo', default_branch: 'main' };

describe('RpcClient', () => {
  it('sends a JSON-RPC request and resolves with the matching result', async () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);

    const list = client.call('project.list', null);
    const open = client.call('project.open', { root: '/repo' });
    expect(wire.sent).toEqual([
      { jsonrpc: '2.0', id: 1, method: 'project.list', params: null },
      { jsonrpc: '2.0', id: 2, method: 'project.open', params: { root: '/repo' } },
    ]);

    wire.deliver({ jsonrpc: '2.0', id: 2, result: project });
    wire.deliver({ jsonrpc: '2.0', id: 1, result: [project] });
    await expect(open).resolves.toEqual(project);
    await expect(list).resolves.toEqual([project]);
  });

  it('rejects with the error kind the daemon reported', async () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);

    const call = client.call('task.start', { task: 'missing' });
    wire.deliver({
      jsonrpc: '2.0',
      id: 1,
      error: { code: -32001, message: 'no such task', data: { kind: 'not_found' } },
    });

    const failure = await call.catch((error: unknown) => error);
    expect(failure).toBeInstanceOf(RpcFailure);
    expect(failure).toMatchObject({ kind: 'not_found', message: 'no such task' });
  });

  it('delivers events to listeners until they unsubscribe', () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);
    const seen: EventEnvelope[] = [];
    const unsubscribe = client.onEvent((envelope) => seen.push(envelope));
    const envelope: EventEnvelope = {
      seq: 7,
      event: { type: 'agent', attempt: 'a1', event: { type: 'message', text: 'hi' } },
    };

    wire.deliver({ jsonrpc: '2.0', method: 'event', params: envelope });
    unsubscribe();
    wire.deliver({ jsonrpc: '2.0', method: 'event', params: envelope });

    expect(seen).toEqual([envelope]);
  });

  it('ignores frames that are not JSON-RPC', () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);
    const seen: EventEnvelope[] = [];
    client.onEvent((envelope) => seen.push(envelope));

    wire.transport.send('{}');
    wire.deliver('nonsense');
    wire.deliver({ jsonrpc: '2.0', id: 99, result: null });
    wire.deliver({ jsonrpc: '2.0', method: 'other', params: {} });

    expect(seen).toEqual([]);
  });

  it('fails pending and later calls once the connection closes', async () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);
    let closed = false;
    client.onClose(() => {
      closed = true;
    });

    const pending = client.call('project.list', null);
    wire.close();

    await expect(pending).rejects.toMatchObject({ kind: 'disconnected' });
    await expect(client.call('project.list', null)).rejects.toMatchObject({
      kind: 'disconnected',
    });
    expect(closed).toBe(true);
  });

  it('closes the transport and notifies listeners once', async () => {
    const wire = fakeTransport();
    const client = new RpcClient(wire.transport);
    let closes = 0;
    client.onClose(() => {
      closes += 1;
    });

    const pending = client.call('project.list', null);
    client.close();
    wire.close();

    await expect(pending).rejects.toMatchObject({ kind: 'disconnected' });
    expect(wire.sent.at(-1)).toBe('closed');
    expect(closes).toBe(1);
  });
});
