import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';

const heading = cva('font-semibold text-foreground', {
  variants: {
    size: {
      sm: 'text-sm',
      base: 'text-base',
      lg: 'text-lg',
      xl: 'text-xl',
      '2xl': 'text-2xl',
    },
  },
  defaultVariants: { size: 'lg' },
});

export type HeadingProps = Omit<ComponentProps<'h2'>, 'className'> &
  VariantProps<typeof heading> & { level?: 1 | 2 | 3 | 4 | 5 | 6 };

export function Heading({ level = 2, size, ...props }: HeadingProps) {
  const Tag = `h${level}` as const;
  return <Tag className={cn(heading({ size }))} {...props} />;
}
