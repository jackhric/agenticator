import type { ComponentProps } from 'react';

export type CodeProps = Omit<ComponentProps<'code'>, 'className'>;

export function Code(props: CodeProps) {
  return (
    <code className="rounded-sm bg-raised px-xs font-mono text-sm text-foreground" {...props} />
  );
}
