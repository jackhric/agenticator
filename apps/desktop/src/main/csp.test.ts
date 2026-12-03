import { describe, expect, it } from 'vitest';
import { contentSecurityPolicy } from './csp.ts';

describe('contentSecurityPolicy', () => {
  it('is strict when packaged', () => {
    const policy = contentSecurityPolicy(undefined);
    expect(policy).toContain("default-src 'none'");
    expect(policy).toContain("script-src 'self'");
    expect(policy).not.toContain('unsafe');
  });

  it('only loosens scripts and connections for the dev server', () => {
    const policy = contentSecurityPolicy('http://localhost:5173');
    expect(policy).toContain('connect-src');
    expect(policy).toContain('ws://localhost:5173');
    expect(policy).not.toContain('unsafe-eval');
  });
});
