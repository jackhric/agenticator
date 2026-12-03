import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import { cn } from '../lib/cn.ts';
import { paddingVariants } from '../lib/variants.ts';

const panel = cva('rounded-lg border text-foreground', {
  variants: {
    variant: {
      surface: 'bg-surface',
      raised: 'bg-raised shadow-raised',
      inset: 'bg-canvas',
    },
    padding: paddingVariants,
  },
  defaultVariants: { variant: 'surface', padding: 'lg' },
});

export type PanelProps = Omit<ComponentProps<'section'>, 'className'> & VariantProps<typeof panel>;

export function Panel({ variant, padding, ...props }: PanelProps) {
  return <section className={cn(panel({ variant, padding }))} {...props} />;
}
