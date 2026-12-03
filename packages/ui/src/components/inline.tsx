import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';
import { alignVariants, gapVariants, justifyVariants } from '../lib/variants.ts';

const inline = cva('flex flex-row', {
  variants: {
    gap: gapVariants,
    align: alignVariants,
    justify: justifyVariants,
    wrap: { true: 'flex-wrap', false: 'flex-nowrap' },
  },
  defaultVariants: { gap: 'sm', align: 'center', justify: 'start', wrap: false },
});

export type InlineProps = Omit<ComponentProps<'div'>, 'className'> & VariantProps<typeof inline>;

export function Inline({ gap, align, justify, wrap, ...props }: InlineProps) {
  return <div className={cn(inline({ gap, align, justify, wrap }))} {...props} />;
}
