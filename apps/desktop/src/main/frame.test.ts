import { describe, expect, it } from 'vitest';
import { encodeFrame, FrameDecoder, maxFrameLength } from './frame.ts';

describe('frames', () => {
  it('prefixes the UTF-8 body with its big-endian length', () => {
    expect([...encodeFrame('hé')]).toEqual([0, 0, 0, 3, 0x68, 0xc3, 0xa9]);
  });

  it('decodes frames split and joined at arbitrary byte boundaries', () => {
    const stream = Buffer.concat([encodeFrame('{"a":1}'), encodeFrame(''), encodeFrame('héllo')]);
    for (let size = 1; size <= stream.length; size += 1) {
      const decoder = new FrameDecoder();
      const frames: string[] = [];
      for (let offset = 0; offset < stream.length; offset += size) {
        frames.push(...decoder.push(stream.subarray(offset, offset + size)));
      }
      expect(frames).toEqual(['{"a":1}', '', 'héllo']);
    }
  });

  it('rejects a frame over the size limit before buffering it', () => {
    const header = Buffer.alloc(4);
    header.writeUInt32BE(maxFrameLength + 1);
    expect(() => new FrameDecoder().push(header)).toThrow(RangeError);
  });
});
