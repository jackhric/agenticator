import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { resolveAppPath } from './app-path.ts';

const root = path.resolve('/srv/app/dist');

describe('resolveAppPath', () => {
  it('maps / to index.html', () => {
    expect(resolveAppPath(root, '/')).toBe(path.join(root, 'index.html'));
  });

  it('resolves nested assets', () => {
    expect(resolveAppPath(root, '/assets/index.js')).toBe(path.join(root, 'assets', 'index.js'));
  });

  it.each(['/../secret', '/%2e%2e/secret', '/assets/../../secret', '/%00', '/%E0%A4%A'])(
    'rejects %s',
    (pathname) => {
      expect(resolveAppPath(root, pathname)).toBeNull();
    },
  );
});
