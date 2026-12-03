import { describe, expect, it } from 'vite-plus/test';
import { cn } from './cn.ts';

describe('cn', () => {
  it('keeps the last of conflicting token utilities', () => {
    expect(cn('p-sm', 'p-md')).toBe('p-md');
    expect(cn('bg-surface', 'bg-raised')).toBe('bg-raised');
    expect(cn('text-muted', 'text-foreground')).toBe('text-foreground');
  });

  it('keeps utilities that do not conflict', () => {
    expect(cn('text-sm', 'text-muted')).toBe('text-sm text-muted');
  });

  it('drops falsy values', () => {
    expect(cn('flex', false, undefined, 'gap-sm')).toBe('flex gap-sm');
  });
});
