import type { ComponentProps } from 'react';

export type AppShellProps = Omit<ComponentProps<'div'>, 'className'>;

export function AppShell(props: AppShellProps) {
  return <div className="flex h-screen flex-col bg-canvas text-foreground" {...props} />;
}
