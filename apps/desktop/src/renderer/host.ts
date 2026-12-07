import { protocolVersion, RpcClient, type Transport } from '@agt/protocol';
import { isHostPortMessage, localHostId } from '../shared/ipc.ts';

function receivePort(hostId: string): Promise<MessagePort> {
  return new Promise((resolve, reject) => {
    const onMessage = (event: MessageEvent) => {
      const port = event.ports[0];
      if (event.source !== window || port === undefined) return;
      if (!isHostPortMessage(event.data, hostId)) return;
      window.removeEventListener('message', onMessage);
      resolve(port);
    };
    window.addEventListener('message', onMessage);
    window.api.connectHost(hostId).catch((error: unknown) => {
      window.removeEventListener('message', onMessage);
      reject(error instanceof Error ? error : new Error(String(error)));
    });
  });
}

function portTransport(port: MessagePort): Transport {
  return {
    send: (frame) => {
      port.postMessage(frame);
    },
    onFrame: (listener) => {
      port.addEventListener('message', (event) => {
        if (typeof event.data === 'string') listener(event.data);
      });
    },
    onClose: (listener) => {
      port.addEventListener('close', listener);
    },
    close: () => {
      port.close();
    },
  };
}

export async function connectLocalDaemon(): Promise<RpcClient> {
  const port = await receivePort(localHostId);
  const client = new RpcClient(portTransport(port));
  port.start();
  await client.call('daemon.hello', { protocol: protocolVersion });
  return client;
}
