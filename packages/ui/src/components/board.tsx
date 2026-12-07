import type { ComponentProps, ReactNode } from 'react';

export type BoardProps = Omit<ComponentProps<'div'>, 'className'>;

export function Board(props: BoardProps) {
  return (
    <div
      data-slot="board"
      className="grid min-h-none flex-1 auto-cols-fr grid-flow-col gap-md overflow-x-auto p-md"
      {...props}
    />
  );
}

export type BoardColumnProps = Omit<ComponentProps<'section'>, 'className' | 'title'> & {
  title: string;
  count: number;
};

export function BoardColumn({ title, count, children, ...props }: BoardColumnProps) {
  return (
    <section
      aria-label={title}
      data-slot="board-column"
      className="flex min-h-none min-w-pane-sm flex-col gap-sm rounded-lg bg-raised p-sm"
      {...props}
    >
      <header className="flex items-center justify-between px-xs">
        <h2 className="text-sm font-semibold text-foreground">{title}</h2>
        <span className="text-xs text-muted">{count}</span>
      </header>
      <div className="flex min-h-none flex-1 flex-col gap-sm overflow-y-auto">{children}</div>
    </section>
  );
}

export type BoardCardProps = Omit<ComponentProps<'button'>, 'className' | 'type' | 'title'> & {
  title: string;
  children?: ReactNode;
};

export function BoardCard({ title, children, ...props }: BoardCardProps) {
  return (
    <button
      type="button"
      data-slot="board-card"
      className="flex flex-col items-start gap-xs rounded-md border bg-surface p-md text-left shadow-raised outline-none hover:bg-hover focus-visible:ring-2 focus-visible:ring-accent"
      {...props}
    >
      <span className="text-base font-medium text-foreground">{title}</span>
      {children}
    </button>
  );
}
