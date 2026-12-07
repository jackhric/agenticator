export const maxFrameLength = 16 * 1024 * 1024;
const headerLength = 4;

export function encodeFrame(text: string): Buffer {
  const body = Buffer.from(text, 'utf8');
  if (body.length > maxFrameLength) throw new RangeError('frame too large');
  const header = Buffer.alloc(headerLength);
  header.writeUInt32BE(body.length);
  return Buffer.concat([header, body]);
}

export class FrameDecoder {
  #buffer: Buffer = Buffer.alloc(0);

  push(chunk: Buffer): string[] {
    this.#buffer = this.#buffer.length === 0 ? chunk : Buffer.concat([this.#buffer, chunk]);
    const frames: string[] = [];
    while (this.#buffer.length >= headerLength) {
      const length = this.#buffer.readUInt32BE(0);
      if (length > maxFrameLength) throw new RangeError('frame too large');
      const end = headerLength + length;
      if (this.#buffer.length < end) break;
      frames.push(this.#buffer.toString('utf8', headerLength, end));
      this.#buffer = this.#buffer.subarray(end);
    }
    return frames;
  }
}
