import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';

const toolbar = cva('flex flex-row items-center gap-sm bg-surface px-md py-sm', {
  variants: {
    edge: { top: 'border-b', bottom: 'border-t', none: '' },
    justify: { start: 'justify-start', between: 'justify-between', end: 'justify-end' },
  },
  defaultVariants: { edge: 'top', justify: 'start' },
});

export type ToolbarProps = Omit<ComponentProps<'div'>, 'className' | 'role'> &
  VariantProps<typeof toolbar>;

export function Toolbar({ edge, justify, ...props }: ToolbarProps) {
  return <div role="toolbar" className={cn(toolbar({ edge, justify }))} {...props} />;
}
