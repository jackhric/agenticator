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

describe('style nonce', () => {
  it('allows only nonced inline styles when packaged', () => {
    const policy = contentSecurityPolicy(undefined, 'abc123');
    expect(policy).toContain("style-src 'self' 'nonce-abc123'");
    expect(policy).not.toContain('unsafe-inline');
  });

  it('is left out in development, where a nonce would switch unsafe-inline off', () => {
    const policy = contentSecurityPolicy('http://localhost:5173', 'abc123');
    expect(policy).not.toContain('nonce-');
    expect(policy).toContain("style-src 'self' 'unsafe-inline'");
  });
});
