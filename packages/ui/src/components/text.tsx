import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';

const text = cva('', {
  variants: {
    size: { xs: 'text-xs', sm: 'text-sm', base: 'text-base', lg: 'text-lg' },
    tone: {
      default: 'text-foreground',
      muted: 'text-muted',
      danger: 'text-danger',
      success: 'text-success',
      warning: 'text-warning',
    },
    weight: { normal: 'font-normal', medium: 'font-medium', semibold: 'font-semibold' },
    whitespace: { normal: '', pre: 'wrap-break-word whitespace-pre-wrap' },
  },
  defaultVariants: { size: 'base', tone: 'default', weight: 'normal', whitespace: 'normal' },
});

export type TextProps = Omit<ComponentProps<'span'>, 'className' | 'ref'> &
  VariantProps<typeof text> & { as?: 'span' | 'p' };

export function Text({ as = 'span', size, tone, weight, whitespace, ...props }: TextProps) {
  const className = cn(text({ size, tone, weight, whitespace }));
  return as === 'p' ? (
    <p className={className} {...props} />
  ) : (
    <span className={className} {...props} />
  );
}
