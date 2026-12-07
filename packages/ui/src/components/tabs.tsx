import type { ReactNode } from 'react';
import { Tabs as TabsPrimitive } from 'radix-ui';

export interface TabItem {
  value: string;
  label: string;
}

export interface TabsProps {
  label: string;
  items: readonly TabItem[];
  value: string | undefined;
  onValueChange: (value: string) => void;
  actions?: ReactNode;
  children: ReactNode;
}

/** A tab bar over one content area. It fills its flex parent; the content shown is the caller's to pick from `value`. */
export function Tabs({ label, items, value, onValueChange, actions, children }: TabsProps) {
  return (
    <TabsPrimitive.Root
      value={value ?? ''}
      onValueChange={onValueChange}
      className="flex min-h-none flex-1 flex-col"
    >
      <div className="flex shrink-0 items-center justify-between gap-sm border-b bg-surface px-sm">
        <TabsPrimitive.List aria-label={label} className="flex min-w-none overflow-x-auto">
          {items.map((item) => (
            <TabsPrimitive.Trigger
              key={item.value}
              value={item.value}
              className="h-control-lg border-b-2 border-transparent px-md text-sm whitespace-nowrap text-muted outline-none hover:text-foreground focus-visible:bg-hover aria-selected:border-accent aria-selected:text-foreground"
            >
              {item.label}
            </TabsPrimitive.Trigger>
          ))}
        </TabsPrimitive.List>
        {actions === undefined ? null : (
          <div className="flex shrink-0 items-center gap-sm">{actions}</div>
        )}
      </div>
      {value === undefined ? (
        <div className="flex min-h-none flex-1 flex-col">{children}</div>
      ) : (
        <TabsPrimitive.Content
          value={value}
          className="flex min-h-none flex-1 flex-col outline-none"
        >
          {children}
        </TabsPrimitive.Content>
      )}
    </TabsPrimitive.Root>
  );
}
