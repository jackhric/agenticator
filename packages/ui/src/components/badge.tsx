import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';

const badge = cva(
  'inline-flex items-center rounded-full border px-sm text-xs font-medium whitespace-nowrap',
  {
    variants: {
      tone: {
        neutral: 'bg-raised text-muted',
        accent: 'border-accent text-accent',
        success: 'border-success text-success',
        warning: 'border-warning text-warning',
        danger: 'border-danger text-danger',
      },
    },
    defaultVariants: { tone: 'neutral' },
  },
);

export type BadgeProps = Omit<ComponentProps<'span'>, 'className'> & VariantProps<typeof badge>;

export function Badge({ tone, ...props }: BadgeProps) {
  return <span data-slot="badge" className={cn(badge({ tone }))} {...props} />;
}
