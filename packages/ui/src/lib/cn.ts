import { clsx, type ClassValue } from 'clsx';
import { extendTailwindMerge } from 'tailwind-merge';

const twMerge = extendTailwindMerge({
  extend: {
    theme: {
      color: [
        'canvas',
        'surface',
        'raised',
        'hover',
        'foreground',
        'muted',
        'border',
        'accent',
        'accent-foreground',
        'danger',
        'danger-foreground',
        'success',
        'warning',
      ],
      spacing: [
        'none',
        'xs',
        'sm',
        'md',
        'lg',
        'xl',
        '2xl',
        '3xl',
        'control-sm',
        'control-md',
        'control-lg',
        'icon-sm',
        'icon-md',
        'icon-lg',
        'pane-sm',
        'pane-md',
        'pane-lg',
      ],
      radius: ['none', 'sm', 'md', 'lg', 'full'],
      shadow: ['raised', 'overlay'],
    },
  },
});

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
