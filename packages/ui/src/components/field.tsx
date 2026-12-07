import type { ComponentProps } from 'react';

const label = 'flex flex-col gap-xs text-sm font-medium text-foreground';
const control =
  'rounded-md border bg-surface px-sm text-base font-normal text-foreground outline-none placeholder:text-muted focus-visible:ring-2 focus-visible:ring-accent disabled:opacity-50';

export type TextFieldProps = Omit<ComponentProps<'input'>, 'className' | 'type'> & {
  label: string;
};

export function TextField({ label: text, ...props }: TextFieldProps) {
  return (
    <label className={label}>
      {text}
      <input type="text" data-slot="text-field" className={`h-control-md ${control}`} {...props} />
    </label>
  );
}

export type TextAreaProps = Omit<ComponentProps<'textarea'>, 'className'> & { label: string };

export function TextArea({ label: text, rows = 4, ...props }: TextAreaProps) {
  return (
    <label className={label}>
      {text}
      <textarea
        data-slot="text-area"
        rows={rows}
        className={`resize-y py-xs ${control}`}
        {...props}
      />
    </label>
  );
}
