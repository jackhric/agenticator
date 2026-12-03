import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';
import { gapVariants } from '../lib/variants.ts';

const grid = cva('grid', {
  variants: {
    gap: gapVariants,
    columns: {
      1: 'grid-cols-1',
      2: 'grid-cols-2',
      3: 'grid-cols-3',
      4: 'grid-cols-4',
      6: 'grid-cols-6',
      12: 'grid-cols-12',
    },
  },
  defaultVariants: { gap: 'md', columns: 2 },
});

export type GridProps = Omit<ComponentProps<'div'>, 'className'> & VariantProps<typeof grid>;

export function Grid({ gap, columns, ...props }: GridProps) {
  return <div className={cn(grid({ gap, columns }))} {...props} />;
}
