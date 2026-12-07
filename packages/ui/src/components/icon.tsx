import type { ComponentProps } from 'react';
import { cva, type VariantProps } from 'class-variance-authority';
import {
  ArrowLeft,
  TriangleAlert,
  Check,
  ChevronDown,
  ChevronRight,
  Folder,
  FolderOpen,
  GitBranch,
  Info,
  Play,
  Plus,
  Search,
  Settings,
  Square,
  Terminal,
  X,
} from 'lucide-react';
import { cn } from '../lib/cn.ts';

export const icons = {
  'alert-triangle': TriangleAlert,
  'arrow-left': ArrowLeft,
  check: Check,
  'chevron-down': ChevronDown,
  'chevron-right': ChevronRight,
  folder: Folder,
  'folder-open': FolderOpen,
  'git-branch': GitBranch,
  info: Info,
  play: Play,
  plus: Plus,
  search: Search,
  settings: Settings,
  square: Square,
  terminal: Terminal,
  x: X,
} as const;

export type IconName = keyof typeof icons;

export const iconNames = Object.keys(icons).filter((name): name is IconName => name in icons);

const icon = cva('shrink-0', {
  variants: {
    size: { sm: 'size-icon-sm', md: 'size-icon-md', lg: 'size-icon-lg' },
  },
  defaultVariants: { size: 'md' },
});

export type IconProps = Omit<ComponentProps<'svg'>, 'className' | 'name'> &
  VariantProps<typeof icon> & { name: IconName; label?: string };

export function Icon({ name, size, label, ...props }: IconProps) {
  const Glyph = icons[name];
  const a11y = label === undefined ? { 'aria-hidden': true } : { role: 'img', 'aria-label': label };
  return <Glyph className={cn(icon({ size }))} {...a11y} {...props} />;
}
