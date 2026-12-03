import type { ComponentProps } from 'react';

export type KbdProps = Omit<ComponentProps<'kbd'>, 'className'>;

export function Kbd(props: KbdProps) {
  return (
    <kbd
      className="inline-flex min-w-icon-lg items-center justify-center rounded-sm border bg-raised px-xs font-mono text-xs text-muted"
      {...props}
    />
  );
}
