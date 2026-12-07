import { describe, expect, it } from 'vitest';
import { parseDaemonInfo, resolveDataDir } from './daemon.ts';

describe('parseDaemonInfo', () => {
  it('reads what the daemon writes', () => {
    const text = '{"pid": 42, "socket": "/data/daemon.sock", "version": "0.1.0"}';
    expect(parseDaemonInfo(text)).toEqual({
      pid: 42,
      socket: '/data/daemon.sock',
      version: '0.1.0',
    });
  });

  it.each(['', 'null', '[]', '{"pid":"42","socket":"/s","version":"1"}', '{"pid":1}'])(
    'rejects %j',
    (text) => {
      expect(parseDaemonInfo(text)).toBeNull();
    },
  );
});

describe('resolveDataDir', () => {
  it('prefers AGT_DATA_DIR, then XDG_DATA_HOME, then the home directory', () => {
    expect(resolveDataDir({ AGT_DATA_DIR: '/d', XDG_DATA_HOME: '/x' }, '/home/u')).toBe('/d');
    expect(resolveDataDir({ AGT_DATA_DIR: '', XDG_DATA_HOME: '/x' }, '/home/u')).toBe('/x/agt');
    expect(resolveDataDir({}, '/home/u')).toBe('/home/u/.local/share/agt');
  });
});
