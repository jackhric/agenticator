import type { ComponentProps } from 'react';

export type CodeBlockProps = Omit<ComponentProps<'pre'>, 'className'>;

export function CodeBlock(props: CodeBlockProps) {
  return (
    <pre
      data-slot="code-block"
      className="max-h-pane-sm overflow-auto rounded-md bg-raised p-sm font-mono text-xs wrap-break-word whitespace-pre-wrap text-foreground"
      {...props}
    />
  );
}
