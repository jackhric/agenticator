import type { ReactNode } from 'react';
import { Dialog as DialogPrimitive } from 'radix-ui';

export interface DialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description?: string;
  children: ReactNode;
}

export function Dialog({ open, onOpenChange, title, description, children }: DialogProps) {
  const undescribed = description === undefined ? { 'aria-describedby': undefined } : {};
  return (
    <DialogPrimitive.Root open={open} onOpenChange={onOpenChange}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-none z-10 grid place-items-center overflow-y-auto bg-foreground/40 p-lg">
          <DialogPrimitive.Content
            data-slot="dialog"
            className="flex w-full max-w-pane-lg flex-col gap-md rounded-lg border bg-surface p-lg text-foreground shadow-overlay outline-none"
            {...undescribed}
          >
            <DialogPrimitive.Title className="text-lg font-semibold">{title}</DialogPrimitive.Title>
            {description === undefined ? null : (
              <DialogPrimitive.Description className="text-sm text-muted">
                {description}
              </DialogPrimitive.Description>
            )}
            {children}
          </DialogPrimitive.Content>
        </DialogPrimitive.Overlay>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}
