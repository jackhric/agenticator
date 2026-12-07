import type { Socket } from 'node:net';
import type { MessagePortMain } from 'electron';
import { encodeFrame, FrameDecoder } from './frame.ts';

/** Moves frames between a host connection and a renderer port without reading them. */
export function pipeHost(socket: Socket, port: MessagePortMain): void {
  const decoder = new FrameDecoder();
  socket.on('data', (chunk: Buffer) => {
    try {
      for (const frame of decoder.push(chunk)) port.postMessage(frame);
    } catch {
      socket.destroy();
    }
  });
  socket.on('error', () => {
    socket.destroy();
  });
  socket.on('close', () => {
    port.close();
  });
  port.on('message', (event) => {
    if (typeof event.data !== 'string') return;
    try {
      socket.write(encodeFrame(event.data));
    } catch {
      socket.destroy();
    }
  });
  port.on('close', () => {
    socket.destroy();
  });
  port.start();
}
