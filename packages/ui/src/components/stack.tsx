import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';
import { alignVariants, gapVariants, justifyVariants, paddingVariants } from '../lib/variants.ts';

const stack = cva('flex flex-col', {
  variants: {
    gap: gapVariants,
    align: alignVariants,
    justify: justifyVariants,
    padding: paddingVariants,
  },
  defaultVariants: { gap: 'md', align: 'stretch', justify: 'start', padding: 'none' },
});

export type StackProps = Omit<ComponentProps<'div'>, 'className'> & VariantProps<typeof stack>;

export function Stack({ gap, align, justify, padding, ...props }: StackProps) {
  return <div className={cn(stack({ gap, align, justify, padding }))} {...props} />;
}
