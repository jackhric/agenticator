import type { ComponentProps, ReactNode } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';

const split = cva('flex min-h-none min-w-none flex-1', {
  variants: {
    orientation: { horizontal: 'flex-row', vertical: 'flex-col' },
  },
  defaultVariants: { orientation: 'horizontal' },
});

const start = cva('shrink-0 overflow-auto', {
  variants: {
    orientation: { horizontal: 'border-r', vertical: 'border-b' },
    size: { sm: '', md: '', lg: '' },
  },
  compoundVariants: [
    { orientation: 'horizontal', size: 'sm', class: 'w-pane-sm' },
    { orientation: 'horizontal', size: 'md', class: 'w-pane-md' },
    { orientation: 'horizontal', size: 'lg', class: 'w-pane-lg' },
    { orientation: 'vertical', size: 'sm', class: 'h-pane-sm' },
    { orientation: 'vertical', size: 'md', class: 'h-pane-md' },
    { orientation: 'vertical', size: 'lg', class: 'h-pane-lg' },
  ],
  defaultVariants: { orientation: 'horizontal', size: 'md' },
});

export type SplitProps = Omit<ComponentProps<'div'>, 'className'> &
  VariantProps<typeof split> &
  VariantProps<typeof start> & { start: ReactNode };

export function Split({ orientation, size, start: startPane, children, ...props }: SplitProps) {
  return (
    <div className={cn(split({ orientation }))} {...props}>
      <div className={cn(start({ orientation, size }))}>{startPane}</div>
      <div className="min-h-none min-w-none flex-1 overflow-auto">{children}</div>
    </div>
  );
}
