import { describe, expect, it } from 'vitest';
import { isTrustedUrl, parseFolderPath, parseNoArgs } from './ipc.ts';

describe('parseFolderPath', () => {
  it.each(['/home/me/project', 'C:\\Users\\me\\project', 'D:/work', '\\\\server\\share'])(
    'accepts %s',
    (value) => {
      expect(parseFolderPath(value)).toBe(value);
    },
  );

  it.each([
    undefined,
    null,
    42,
    {},
    [],
    '',
    'relative/path',
    '../up',
    '/a\0b',
    `/${'a'.repeat(5000)}`,
  ])('rejects %j', (value) => {
    expect(parseFolderPath(value)).toBeNull();
  });
});

describe('parseNoArgs', () => {
  it('accepts no arguments', () => {
    expect(() => parseNoArgs([])).not.toThrow();
  });

  it('rejects any argument', () => {
    expect(() => parseNoArgs(['x'])).toThrow();
  });
});

describe('isTrustedUrl', () => {
  it('trusts the packaged renderer', () => {
    expect(isTrustedUrl('app://renderer/index.html', undefined)).toBe(true);
  });

  it('rejects other hosts, schemes and garbage', () => {
    expect(isTrustedUrl('app://evil/index.html', undefined)).toBe(false);
    expect(isTrustedUrl('https://renderer/index.html', undefined)).toBe(false);
    expect(isTrustedUrl('file:///etc/passwd', undefined)).toBe(false);
    expect(isTrustedUrl('not a url', undefined)).toBe(false);
    expect(isTrustedUrl(undefined, undefined)).toBe(false);
  });

  it('trusts the dev server only when one is given', () => {
    expect(isTrustedUrl('http://localhost:5173/', undefined)).toBe(false);
    expect(isTrustedUrl('http://localhost:5173/', 'http://localhost:5173')).toBe(true);
    expect(isTrustedUrl('http://localhost:5174/', 'http://localhost:5173')).toBe(false);
  });
});
